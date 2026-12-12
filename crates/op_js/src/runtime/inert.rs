//! DOMImplementation.createHTMLDocument creates a scripting-disabled tree.
//! These nodes are JS handles only: they never acquire a page NodeId, schedule
//! a host DOM operation, load a resource, or run the contents of a script.
use super::*;

const HTML: &str = "http://www.w3.org/1999/xhtml";
const SVG: &str = "http://www.w3.org/2000/svg";
const MAX_NODES: usize = 4096;
const MAX_STRING: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Document,
    Doctype,
    Element,
    Text,
    Comment,
    Fragment,
}

#[derive(Clone, Debug)]
struct Node {
    document: ObjectId,
    parent: Option<ObjectId>,
    children: Vec<ObjectId>,
    kind: Kind,
    name: String,
    namespace: Option<String>,
    attrs: HashMap<String, String>,
    text: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    nodes: HashMap<ObjectId, Node>,
    // Method functions are shared by inert wrappers and weakly cached.
    methods: HashMap<&'static str, ObjectId>,
}

impl State {
    pub(super) fn trace(&self, id: ObjectId, pending: &mut Vec<TraceWork>) {
        if let Some(node) = self.nodes.get(&id) {
            pending.push(TraceWork::Object(node.document));
            pending.extend(
                node.parent
                    .into_iter()
                    .chain(node.children.iter().copied())
                    .map(TraceWork::Object),
            );
        }
    }

    pub(super) fn sweep(&mut self, alive: impl Fn(&ObjectId) -> bool) {
        self.nodes.retain(|id, _| alive(id));
        self.methods.retain(|_, method| alive(method));
    }

    fn child(&self, id: ObjectId, kind: Kind, name: &str) -> Option<ObjectId> {
        self.nodes[&id].children.iter().copied().find(|child| {
            let node = &self.nodes[child];
            node.kind == kind
                && node.name == name
                && (kind != Kind::Element || node.namespace.as_deref() == Some(HTML))
        })
    }

    fn part(&self, doc: ObjectId, name: &str) -> Option<ObjectId> {
        let html = self.child(doc, Kind::Element, "html")?;
        match name {
            "documentElement" => Some(html),
            "head" | "body" => self.child(html, Kind::Element, name),
            "title" => self.child(
                self.child(html, Kind::Element, "head")?,
                Kind::Element,
                "title",
            ),
            _ => None,
        }
    }

    fn descendants(&self, root: ObjectId) -> Vec<ObjectId> {
        let mut result = Vec::new();
        let mut pending = self.nodes[&root].children.clone();
        pending.reverse();
        while let Some(node) = pending.pop() {
            result.push(node);
            pending.extend(self.nodes[&node].children.iter().rev());
        }
        result
    }

    fn text(&self, root: ObjectId) -> Result<String, JsError> {
        let mut value = String::new();
        for child in self.descendants(root) {
            if self.nodes[&child].kind != Kind::Text {
                continue;
            }
            let text = &self.nodes[&child].text;
            if value.len() + text.len() > MAX_STRING {
                return Err(JsError::execution_limit("inert text budget exceeded"));
            }
            value.push_str(text);
        }
        Ok(value)
    }

    fn root(&self, mut id: ObjectId) -> ObjectId {
        while let Some(parent) = self.nodes[&id].parent {
            id = parent;
        }
        id
    }

    fn contains(&self, root: ObjectId, mut id: ObjectId) -> bool {
        loop {
            if id == root {
                return true;
            }
            let Some(parent) = self.nodes.get(&id).and_then(|n| n.parent) else {
                return false;
            };
            id = parent;
        }
    }

    fn detach(&mut self, id: ObjectId) {
        if let Some(parent) = self.nodes.get_mut(&id).and_then(|n| n.parent.take()) {
            self.nodes
                .get_mut(&parent)
                .unwrap()
                .children
                .retain(|child| *child != id);
        }
    }

    fn link(&mut self, parent: ObjectId, child: ObjectId, before: Option<ObjectId>) {
        self.detach(child);
        self.nodes.get_mut(&child).unwrap().parent = Some(parent);
        let list = &mut self.nodes.get_mut(&parent).unwrap().children;
        let index = before
            .and_then(|before| list.iter().position(|&id| id == before))
            .unwrap_or(list.len());
        list.insert(index, child);
    }
}

fn object(id: Option<ObjectId>) -> JsValue {
    id.map_or(JsValue::Null, JsValue::Object)
}

impl JsRuntime {
    pub(super) fn install_document_implementation(
        &mut self,
        document: ObjectId,
    ) -> Result<(), JsError> {
        let method = self.allocate_lifecycle_method(
            "createHTMLDocument",
            BuiltinFunction::DomCreateHtmlDocument,
        )?;
        self.object_mut(method)?
            .properties
            .insert("length".into(), JsValue::Number(0.0));
        let implementation = self.allocate_object(
            ObjectKind::DomImplementation,
            Some(self.object_prototype),
            HashMap::from([("createHTMLDocument".into(), JsValue::Object(method))]),
        )?;
        self.object_mut(document)?
            .properties
            .insert("implementation".into(), JsValue::Object(implementation));
        self.set_property_attributes(
            document,
            PropertyKey::Name("implementation".into()),
            PropertyAttributes {
                writable: false,
                enumerable: true,
                configurable: false,
            },
        )
    }

    fn inert_node(
        &mut self,
        doc: Option<ObjectId>,
        kind: Kind,
        name: &str,
        namespace: Option<&str>,
    ) -> Result<ObjectId, JsError> {
        use BuiltinFunction::*;
        if self.inert.nodes.len() >= MAX_NODES {
            return Err(JsError::execution_limit("inert DOM node budget exceeded"));
        }
        let interface = match kind {
            Kind::Document => "Document",
            Kind::Doctype => "Node",
            Kind::Fragment => "DocumentFragment",
            Kind::Text => "Text",
            Kind::Comment => "Comment",
            Kind::Element => match namespace {
                Some(HTML) => "HTMLElement",
                Some(SVG) => "SVGElement",
                _ => "Element",
            },
        };
        let mut methods = Vec::new();
        if matches!(kind, Kind::Document | Kind::Element) {
            methods.push(("getElementsByTagName", DomGetElementsByTagName, 1));
        }
        if kind == Kind::Document {
            methods.extend([
                ("createElement", DomCreateElement, 1),
                ("createElementNS", DomCreateElementNS, 2),
                ("createTextNode", DomCreateTextNode, 1),
            ]);
        }
        if matches!(kind, Kind::Document | Kind::Fragment) {
            methods.push(("getElementById", DomGetElementById, 1));
        }
        if matches!(kind, Kind::Document | Kind::Fragment | Kind::Element) {
            methods.extend([
                ("querySelector", DomQuerySelector, 1),
                ("querySelectorAll", DomQuerySelectorAll, 1),
            ]);
        }
        if kind == Kind::Element {
            methods.extend([
                ("setAttribute", DomSetAttribute, 2),
                ("getAttribute", DomGetAttribute, 1),
                ("removeAttribute", DomRemoveAttribute, 1),
                ("hasAttribute", DomHasAttribute, 1),
                ("hasAttributes", DomHasAttributes, 0),
                ("append", DomAppend, 0),
                ("remove", DomRemoveSelf, 0),
            ]);
        }
        let mut props = HashMap::new();
        for (name, op, length) in methods {
            let method = if let Some(&id) = self.inert.methods.get(name) {
                id
            } else {
                let id = self.allocate_lifecycle_method(name, op)?;
                self.object_mut(id)?
                    .properties
                    .insert("length".into(), JsValue::Number(length.into()));
                self.inert.methods.insert(name, id);
                id
            };
            props.insert(name.into(), JsValue::Object(method));
        }
        let id = self.allocate_object(
            ObjectKind::InertNode,
            Some(self.node_interface_prototype(interface)?),
            props,
        )?;
        self.inert.nodes.insert(
            id,
            Node {
                document: doc.unwrap_or(id),
                parent: None,
                children: Vec::new(),
                kind,
                name: name.into(),
                namespace: namespace.map(str::to_owned),
                attrs: HashMap::new(),
                text: String::new(),
            },
        );
        Ok(id)
    }

    fn inert_text(&mut self, doc: ObjectId, text: String) -> Result<ObjectId, JsError> {
        if text.len() > MAX_STRING {
            return Err(JsError::execution_limit("inert text budget exceeded"));
        }
        let id = self.inert_node(Some(doc), Kind::Text, "#text", None)?;
        self.inert.nodes.get_mut(&id).unwrap().text = text;
        Ok(id)
    }

    pub(super) fn create_html_document(
        &mut self,
        receiver: JsValue,
        args: &[JsValue],
    ) -> Result<CallOutcome, JsError> {
        if !matches!(receiver,JsValue::Object(id) if self.object(id)?.kind==ObjectKind::DomImplementation)
        {
            return Err(JsError::type_error("DOMImplementation receiver required"));
        }
        let document = self.inert_node(None, Kind::Document, "#document", None)?;
        self.install_document_implementation(document)?;
        let doctype = self.inert_node(Some(document), Kind::Doctype, "html", None)?;
        let html = self.inert_node(Some(document), Kind::Element, "html", Some(HTML))?;
        let head = self.inert_node(Some(document), Kind::Element, "head", Some(HTML))?;
        let body = self.inert_node(Some(document), Kind::Element, "body", Some(HTML))?;
        self.inert.link(document, doctype, None);
        self.inert.link(document, html, None);
        self.inert.link(html, head, None);
        self.inert.link(html, body, None);
        if let Some(title) = args.first()
            && !matches!(title, JsValue::Undefined)
        {
            self.set_inert_property(document, "title", title)?;
        }
        Ok(CallOutcome::Value(JsValue::Object(document)))
    }

    fn inert_list(&mut self, values: Vec<ObjectId>) -> Result<JsValue, JsError> {
        let mut props = HashMap::from([("length".into(), JsValue::Number(values.len() as f64))]);
        for (index, id) in values.into_iter().enumerate() {
            props.insert(index.to_string(), JsValue::Object(id));
        }
        self.allocate_object(ObjectKind::Array, Some(self.array_prototype), props)
            .map(JsValue::Object)
    }

    pub(super) fn inert_property(
        &mut self,
        id: ObjectId,
        key: &str,
    ) -> Result<Option<JsValue>, JsError> {
        let state = &self.inert;
        let node = &state.nodes[&id];
        let element = node.kind == Kind::Element;
        let document = node.kind == Kind::Document;
        let value = match key {
            "nodeType" => JsValue::Number(match node.kind {
                Kind::Element => 1.0,
                Kind::Text => 3.0,
                Kind::Comment => 8.0,
                Kind::Document => 9.0,
                Kind::Doctype => 10.0,
                Kind::Fragment => 11.0,
            }),
            "nodeName" | "tagName" if key == "nodeName" || element => {
                JsValue::String(if node.namespace.as_deref() == Some(HTML) {
                    node.name.to_ascii_uppercase()
                } else {
                    node.name.clone()
                })
            }
            "ownerDocument" => object((!document).then_some(node.document)),
            "parentNode" => object(node.parent),
            "parentElement" => object(
                node.parent
                    .filter(|parent| state.nodes[parent].kind == Kind::Element),
            ),
            "isConnected" => JsValue::Boolean(state.root(id) == node.document),
            "firstChild" => object(node.children.first().copied()),
            "lastChild" => object(node.children.last().copied()),
            "firstElementChild" | "lastElementChild" | "childElementCount" | "children" => {
                let elements = node
                    .children
                    .iter()
                    .copied()
                    .filter(|child| state.nodes[child].kind == Kind::Element);
                match key {
                    "firstElementChild" => object(elements.into_iter().next()),
                    "lastElementChild" => object(elements.into_iter().next_back()),
                    "childElementCount" => JsValue::Number(elements.count() as f64),
                    _ => self.inert_list(elements.collect())?,
                }
            }
            "childNodes" => self.inert_list(node.children.clone())?,
            "previousSibling" | "nextSibling" => object(node.parent.and_then(|parent| {
                let list = &state.nodes[&parent].children;
                let index = list.iter().position(|&child| child == id)?;
                let sibling = if key == "previousSibling" {
                    index.checked_sub(1)?
                } else {
                    index + 1
                };
                list.get(sibling).copied()
            })),
            "textContent" | "data" | "nodeValue"
                if matches!(node.kind, Kind::Text | Kind::Comment) =>
            {
                JsValue::String(node.text.clone())
            }
            "length" if matches!(node.kind, Kind::Text | Kind::Comment) => {
                JsValue::Number(node.text.encode_utf16().count() as f64)
            }
            "textContent" if matches!(node.kind, Kind::Element | Kind::Fragment) => {
                JsValue::String(state.text(id)?)
            }
            "textContent" | "nodeValue" => JsValue::Null,
            "namespaceURI" if element => node
                .namespace
                .clone()
                .map_or(JsValue::Null, JsValue::String),
            "localName" if element => {
                JsValue::String(node.name.rsplit(':').next().unwrap_or("").into())
            }
            "prefix" if element => node
                .name
                .split_once(':')
                .map_or(JsValue::Null, |(prefix, _)| JsValue::String(prefix.into())),
            "id" | "className" if element => JsValue::String(
                node.attrs
                    .get(if key == "id" { "id" } else { "class" })
                    .cloned()
                    .unwrap_or_default(),
            ),
            "name" if node.kind == Kind::Doctype => JsValue::String(node.name.clone()),
            "doctype" if document => object(state.child(id, Kind::Doctype, "html")),
            "head" | "body" | "documentElement" if document => object(state.part(id, key)),
            "title" if document => {
                let title = state
                    .part(id, key)
                    .map(|id| state.text(id))
                    .transpose()?
                    .unwrap_or_default();
                JsValue::String(title.split_ascii_whitespace().collect::<Vec<_>>().join(" "))
            }
            "defaultView" | "location" if document => JsValue::Null,
            "URL" | "documentURI" | "baseURI" if document => JsValue::String("about:blank".into()),
            "contentType" if document => JsValue::String("text/html".into()),
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    fn set_inert_attribute(
        &mut self,
        id: ObjectId,
        name: String,
        value: String,
    ) -> Result<(), JsError> {
        let node = self.inert.nodes.get_mut(&id).unwrap();
        if name.is_empty()
            || name.len() > 256
            || value.len() > MAX_STRING
            || node.attrs.len() >= 256 && !node.attrs.contains_key(&name)
        {
            return Err(JsError::execution_limit("inert attribute limit exceeded"));
        }
        node.attrs.insert(name, value);
        Ok(())
    }

    pub(super) fn set_inert_property(
        &mut self,
        id: ObjectId,
        key: &str,
        value: &JsValue,
    ) -> Result<bool, JsError> {
        let doc = self.inert.nodes[&id].document;
        let kind = self.inert.nodes[&id].kind;
        match key {
            "title" if kind == Kind::Document => {
                let title = if let Some(title) = self.inert.part(doc, "title") {
                    title
                } else {
                    let Some(head) = self.inert.part(doc, "head") else {
                        return Ok(true);
                    };
                    let title = self.inert_node(Some(doc), Kind::Element, "title", Some(HTML))?;
                    self.inert.link(head, title, None);
                    title
                };
                self.set_inert_property(
                    title,
                    "textContent",
                    &JsValue::String(value.to_js_string()),
                )?;
            }
            "id" | "className" if kind == Kind::Element => {
                let name = if key == "id" { "id" } else { "class" };
                self.set_inert_attribute(id, name.into(), value.to_js_string())?;
            }
            "textContent" | "nodeValue" | "data" if matches!(kind, Kind::Text | Kind::Comment) => {
                let text = if key != "data" && matches!(value, JsValue::Null) {
                    String::new()
                } else {
                    value.to_js_string()
                };
                if text.len() > MAX_STRING {
                    return Err(JsError::execution_limit("inert text budget exceeded"));
                }
                self.inert.nodes.get_mut(&id).unwrap().text = text;
            }
            "textContent" if matches!(kind, Kind::Element | Kind::Fragment) => {
                let text = if matches!(value, JsValue::Null) {
                    String::new()
                } else {
                    value.to_js_string()
                };
                let new = if text.is_empty() {
                    None
                } else {
                    Some(self.inert_text(doc, text)?)
                };
                let old = std::mem::take(&mut self.inert.nodes.get_mut(&id).unwrap().children);
                for child in old {
                    self.inert.nodes.get_mut(&child).unwrap().parent = None;
                }
                if let Some(new) = new {
                    self.inert.link(id, new, None);
                }
            }
            "innerHTML" | "outerHTML" => {
                return Err(JsError::type_error("inert HTML parsing is not supported"));
            }
            "nodeType" | "ownerDocument" | "parentNode" | "parentElement" | "textContent"
            | "documentElement" | "head" | "body" | "defaultView" | "location" | "URL"
            | "documentURI" | "baseURI" | "cookie" => {}
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn inert_move(
        &mut self,
        parent: ObjectId,
        op: BuiltinFunction,
        args: &[JsValue],
    ) -> Result<JsValue, JsError> {
        use BuiltinFunction::*;
        let destination = &self.inert.nodes[&parent];
        let doc = destination.document;
        if !matches!(destination.kind, Kind::Element | Kind::Fragment) {
            return Err(JsError::type_error("inert element or fragment required"));
        }
        let child = |value: Option<&JsValue>| -> Result<ObjectId, JsError> {
            if let Some(JsValue::Object(id)) = value
                && let Some(n) = self.inert.nodes.get(id)
                && n.document == doc
                && matches!(
                    n.kind,
                    Kind::Element | Kind::Text | Kind::Comment | Kind::Fragment
                )
            {
                return Ok(*id);
            }
            Err(JsError::type_error(
                "insertion requires a node from the same document",
            ))
        };
        let reference = match op {
            DomRemoveChild => Some(child(args.first())?),
            DomInsertBefore if matches!(args.get(1), Some(JsValue::Null)) => None,
            DomInsertBefore | DomReplaceChild => Some(child(args.get(1))?),
            _ => None,
        };
        if reference.is_some_and(|id| self.inert.nodes[&id].parent != Some(parent)) {
            return Err(JsError::type_error("reference is not a direct child"));
        }
        let mut inserted = Vec::new();
        if op != DomRemoveChild {
            let count = if op == DomAppend { args.len() } else { 1 };
            if count > 256 {
                return Err(JsError::execution_limit(
                    "inert append argument limit exceeded",
                ));
            }
            for index in 0..count {
                let item = args.get(index);
                if op == DomAppend && !matches!(item, Some(JsValue::Object(_))) {
                    inserted.push(Err(args[index].to_js_string()));
                } else {
                    let id = child(item)?;
                    if Some(id) == reference {
                        return Ok(JsValue::Object(id));
                    }
                    if self.inert.contains(id, parent) {
                        return Err(JsError::type_error("cyclic DOM insertion"));
                    }
                    if self.inert.nodes[&id].kind == Kind::Fragment {
                        let children = &self.inert.nodes[&id].children;
                        if inserted.len() + children.len() > MAX_NODES {
                            return Err(JsError::execution_limit(
                                "inert append node limit exceeded",
                            ));
                        }
                        inserted.extend(children.iter().copied().map(Ok));
                    } else {
                        inserted.push(Ok(id));
                    }
                }
            }
        }
        let nodes = inserted
            .into_iter()
            .map(|value| value.or_else(|text| self.inert_text(doc, text)))
            .collect::<Result<Vec<_>, _>>()?;
        for id in nodes {
            self.inert.link(parent, id, reference);
        }
        if matches!(op, DomRemoveChild | DomReplaceChild)
            && let Some(old) = reference
        {
            self.inert.detach(old);
            return Ok(JsValue::Object(old));
        }
        Ok(if op == DomAppend {
            JsValue::Undefined
        } else {
            args[0].clone()
        })
    }

    pub(super) fn inert_character_data(&self, id: ObjectId) -> Option<&str> {
        let node = self.inert.nodes.get(&id)?;
        matches!(node.kind, Kind::Text | Kind::Comment).then_some(node.text.as_str())
    }

    pub(super) fn call_inert(
        &mut self,
        id: ObjectId,
        op: BuiltinFunction,
        args: &[JsValue],
    ) -> Result<Option<CallOutcome>, JsError> {
        use BuiltinFunction::*;
        let node = &self.inert.nodes[&id];
        let doc = node.document;
        let argument = |index: usize| {
            args.get(index)
                .ok_or_else(|| JsError::type_error("missing DOM method argument"))
        };
        let value = match op {
            DomCreateElement | DomCreateElementNS | DomCreateTextNode | DomCreateComment
            | DomCreateFragment => {
                if node.kind != Kind::Document {
                    return Err(JsError::type_error("Document receiver required"));
                }
                let created = match op {
                    DomCreateElement => {
                        let tag = Self::checked_html_tag(args)?;
                        self.inert_node(Some(doc), Kind::Element, &tag, Some(HTML))?
                    }
                    DomCreateElementNS => {
                        let (name, namespace) = Self::checked_dom_namespace(args)?;
                        self.inert_node(Some(doc), Kind::Element, &name, namespace.as_deref())?
                    }
                    DomCreateTextNode => self.inert_text(doc, argument(0)?.to_js_string())?,
                    DomCreateComment => {
                        let data = argument(0)?.to_js_string();
                        if data.len() > MAX_STRING {
                            return Err(JsError::execution_limit("comment limit exceeded"));
                        }
                        let comment =
                            self.inert_node(Some(doc), Kind::Comment, "#comment", None)?;
                        self.inert.nodes.get_mut(&comment).unwrap().text = data;
                        comment
                    }
                    _ => self.inert_node(Some(doc), Kind::Fragment, "#document-fragment", None)?,
                };
                JsValue::Object(created)
            }
            DomGetRootNode => JsValue::Object(self.inert.root(id)),
            DomContains => JsValue::Boolean(
                matches!(args.first(),Some(JsValue::Object(other)) if self.inert.contains(id,*other)),
            ),
            DomAppendChild | DomAppend | DomInsertBefore | DomRemoveChild | DomReplaceChild => {
                self.inert_move(id, op, args)?
            }
            DomRemoveSelf => {
                if node.kind != Kind::Element {
                    return Err(JsError::type_error("Element receiver required"));
                }
                self.inert.detach(id);
                JsValue::Undefined
            }
            DomGetElementById
            | DomQuerySelector
            | DomQuerySelectorAll
            | DomGetElementsByTagName => {
                let query = argument(0)?.to_js_string();
                let groups = if matches!(op, DomQuerySelector | DomQuerySelectorAll) {
                    Self::selector_groups(&query)?
                } else {
                    Vec::new()
                };
                let found = self.inert.descendants(id).into_iter().filter(|&candidate| {
                    let node = &self.inert.nodes[&candidate];
                    if node.kind != Kind::Element {
                        return false;
                    }
                    match op {
                        DomGetElementById => {
                            !query.is_empty() && node.attrs.get("id") == Some(&query)
                        }
                        DomGetElementsByTagName => {
                            query == "*" || node.name.eq_ignore_ascii_case(&query)
                        }
                        _ => groups.iter().any(|group| {
                            selectors::matches_chain(
                                candidate,
                                id,
                                group,
                                |n| self.inert.nodes[&n].parent,
                                |n, selector| {
                                    let data = &self.inert.nodes[&n];
                                    data.kind == Kind::Element
                                        && selector.matches(&data.name, Some(&data.attrs))
                                },
                            )
                        }),
                    }
                });
                if matches!(op, DomQuerySelectorAll | DomGetElementsByTagName) {
                    self.inert_list(found.collect())?
                } else {
                    object(found.into_iter().next())
                }
            }
            DomGetAttribute | DomSetAttribute | DomRemoveAttribute | DomHasAttribute
            | DomHasAttributes => {
                if node.kind != Kind::Element {
                    return Err(JsError::type_error("Element receiver required"));
                }
                let name = if op == DomHasAttributes {
                    String::new()
                } else {
                    argument(0)?.to_js_string().to_ascii_lowercase()
                };
                match op {
                    DomGetAttribute => node
                        .attrs
                        .get(&name)
                        .cloned()
                        .map_or(JsValue::Null, JsValue::String),
                    DomHasAttribute => JsValue::Boolean(node.attrs.contains_key(&name)),
                    DomHasAttributes => JsValue::Boolean(!node.attrs.is_empty()),
                    DomSetAttribute => {
                        self.set_inert_attribute(id, name, argument(1)?.to_js_string())?;
                        JsValue::Undefined
                    }
                    _ => {
                        self.inert.nodes.get_mut(&id).unwrap().attrs.remove(&name);
                        JsValue::Undefined
                    }
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(CallOutcome::Value(value)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> JsRuntime {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "same".into(),
            text_content: "live".into(),
        }])
        .unwrap();
        vm.sync_dom_tag(1, "main".into());
        vm.eval_script(
            r#"
             var live=document.getElementById('same'), api=document.implementation;
             var first=api.createHTMLDocument('A   title'), second=api.createHTMLDocument();
        "#,
        )
        .unwrap();
        vm
    }

    fn check(vm: &mut JsRuntime, script: &str) {
        assert_eq!(
            vm.eval_script(script).unwrap(),
            JsValue::Boolean(true),
            "{script}"
        );
    }

    #[test]
    fn inert_document_has_its_own_tree_namespace_and_title() {
        let mut vm = setup();
        for script in [
            "first instanceof Document && first instanceof Node && first!==document && first!==second",
            "first.ownerDocument===null && first.defaultView===null && first.location===null && first.URL==='about:blank'",
            "first.nodeType===9 && first.doctype.name==='html' && first.doctype.nodeType===10 && first.firstChild===first.doctype",
            "first.documentElement.tagName==='HTML' && first.documentElement.parentNode===first && first.documentElement.isConnected",
            "first.documentElement.firstChild===first.head && first.head.nextSibling===first.body && first.body.ownerDocument===first",
            "first.title==='A title' && first.head.firstChild.textContent==='A   title' && second.head.firstChild===null",
            "second.title='Changed'; second.head.firstChild.firstChild.data==='Changed' && first.title==='A title'",
            "var c=first.createElement('BUTTON'); c.id='same'; c.textContent='only'; c.className='ok'; first.body.appendChild(c)===c",
            "first.getElementById('same')===c && second.getElementById('same')===null && document.getElementById('same')===live",
            "first.querySelector('body > button.ok[id=same]')===c && first.body.querySelectorAll('button').length===1",
            "first.getElementsByTagName('button')[0]===c && c.getRootNode()===first && first.contains(c) && !document.contains(c)",
            "var v=first.createElementNS('http://www.w3.org/2000/svg','svg:path');v instanceof SVGElement && v.localName==='path' && v.prefix==='svg' && v.ownerDocument===first",
            "var f=first.createDocumentFragment(); f.append(v,first.createTextNode('ok')); first.body.insertBefore(f,c)===f && f.firstChild===null",
            "first.body.firstChild===v && first.body.lastChild===c && first.body.textContent==='okonly' && first.body.children.length===2",
            "first.body.removeChild(c)===c && !c.isConnected && c.ownerDocument===first && first.getElementById('same')===null",
            "first.body.replaceChild(c,v)===v && first.body.firstChild===c && !v.isConnected",
        ] {
            check(&mut vm, script);
        }
        assert!(vm.take_dom_operations().is_empty());
    }

    #[test]
    fn inert_nodes_never_stage_host_operations_or_cross_document_moves() {
        let mut vm = setup();
        check(
            &mut vm,
            r#"
            var script=first.createElement('script'),img=first.createElement('img'),ran=false;
            script.textContent='ran=true';
            img.setAttribute('src','/must-remain-inert');
            first.body.append(script,img);
            !ran && first.body.childNodes.length===2 && !first.getElementById('same')
        "#,
        );
        for source in [
            "first.body.appendChild(live)",
            "first.body.append(live)",
            "second.body.appendChild(img)",
            "live.appendChild(script)",
            "live.append(img)",
            "img.appendChild(first.body)",
            "second.createElementNS(null,'x:y')",
            "first.body.innerHTML='<script>ran=true</script>'",
            "new api.createHTMLDocument()",
        ] {
            assert_eq!(
                vm.eval_script(source).unwrap_err().kind,
                JsErrorKind::Type,
                "{source}"
            );
        }
        check(
            &mut vm,
            "!ran && live.textContent==='live' && live.firstChild===null && first.body.lastChild===img && second.body.firstChild===null",
        );
        assert!(vm.take_dom_operations().is_empty());
        assert!(vm.take_dom_mutations().is_empty());
    }

    #[test]
    fn inert_graph_traces_owner_and_releases_unreachable_documents() {
        let mut vm = setup();
        vm.eval_script(
            "var held=first.createElement('p');first.body.appendChild(held);first=null;second=null",
        )
        .unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        check(
            &mut vm,
            "held.ownerDocument.title==='A title' && held.parentNode===held.ownerDocument.body",
        );
        vm.eval_script("held.remove();held=null").unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.inert.nodes.is_empty());
        assert!(vm.inert.methods.is_empty());
        check(&mut vm, "api.createHTMLDocument().body.firstChild===null");
    }
}
