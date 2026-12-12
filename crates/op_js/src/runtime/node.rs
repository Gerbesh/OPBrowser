//! Shared DOM node interfaces. Native tree identity stays in the page-owned
//! node table, including nodes staged before the host commits DOM mutations.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CharacterMethod {
    Substring,
    Append,
    Insert,
    Delete,
    Replace,
}

impl JsRuntime {
    pub(super) fn checked_dom_namespace(
        arguments: &[JsValue],
    ) -> Result<(String, Option<String>), JsError> {
        let namespace = match arguments.first() {
            None | Some(JsValue::Undefined | JsValue::Null) => None,
            Some(value) => {
                let text = value.to_js_string();
                if text.is_empty() { None } else { Some(text) }
            }
        };
        if namespace.as_ref().is_some_and(|ns| ns.len() > 512) {
            return Err(JsError::execution_limit("DOM namespace length exceeded"));
        }
        let Some(name) = arguments.get(1) else {
            return Err(JsError::type_error(
                "createElementNS requires qualified name",
            ));
        };
        let qualified_name = name.to_js_string();
        if qualified_name.is_empty() || qualified_name.len() > 128 {
            return Err(JsError::type_error("invalid qualified DOM name"));
        }
        let parts = qualified_name.split(':').collect::<Vec<_>>();
        let valid = (parts.len() == 1 || parts.len() == 2)
            && parts.iter().all(|part| {
                let mut chars = part.chars();
                chars
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                    && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
            });
        if !valid {
            return Err(JsError::type_error("invalid qualified DOM name"));
        }
        let prefix = (parts.len() == 2).then_some(parts[0]);
        let xml_uri = "http://www.w3.org/XML/1998/namespace";
        let xmlns_uri = "http://www.w3.org/2000/xmlns/";
        if prefix.is_some() && namespace.is_none()
            || prefix == Some("xml") && namespace.as_deref() != Some(xml_uri)
            || (prefix == Some("xmlns") || qualified_name == "xmlns")
                && namespace.as_deref() != Some(xmlns_uri)
            || namespace.as_deref() == Some(xmlns_uri)
                && prefix != Some("xmlns")
                && qualified_name != "xmlns"
        {
            return Err(JsError::type_error(
                "invalid DOM namespace/prefix combination",
            ));
        }
        Ok((qualified_name, namespace))
    }

    pub(super) fn checked_html_tag(arguments: &[JsValue]) -> Result<String, JsError> {
        let Some(value) = arguments.first() else {
            return Err(JsError::type_error("createElement requires tag name"));
        };
        let tag = value.to_js_string().to_ascii_lowercase();
        if tag.is_empty()
            || tag.len() > 64
            || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || !tag.as_bytes()[0].is_ascii_alphabetic()
        {
            return Err(JsError::type_error("invalid DOM tag name"));
        }
        Ok(tag)
    }

    fn install_node_interface(
        &mut self,
        name: &str,
        builtin: BuiltinFunction,
        parent: ObjectId,
    ) -> Result<(ObjectId, ObjectId), JsError> {
        let constructor = self.allocate_lifecycle_method(name, builtin)?;
        let prototype = self.allocate_object(
            ObjectKind::Ordinary,
            Some(parent),
            HashMap::from([("constructor".into(), JsValue::Object(constructor))]),
        )?;
        self.object_mut(constructor)?.properties.extend([
            ("length".into(), JsValue::Number(0.0)),
            ("prototype".into(), JsValue::Object(prototype)),
        ]);
        if let JsValue::Object(parent_ctor) = self.get_object_property(parent, "constructor")? {
            self.object_mut(constructor)?.prototype = Some(parent_ctor);
        }
        self.set_property_attributes(
            constructor,
            PropertyKey::Name("prototype".into()),
            PropertyAttributes {
                writable: false,
                enumerable: false,
                configurable: false,
            },
        )?;
        self.set_property_attributes(
            prototype,
            PropertyKey::Name("constructor".into()),
            PropertyAttributes {
                enumerable: false,
                ..Default::default()
            },
        )?;
        self.install_global_binding(
            name,
            JsValue::Object(constructor),
            false,
            VariableKind::Const,
        );
        Ok((constructor, prototype))
    }

    pub(super) fn install_node_interfaces(&mut self) -> Result<(), JsError> {
        let (_, window) = self.install_node_interface(
            "Window",
            BuiltinFunction::DomNodeConstructor,
            self.event_target_prototype,
        )?;
        self.object_mut(self.global_object)?.prototype = Some(window);
        let (node, proto) = self.install_node_interface(
            "Node",
            BuiltinFunction::DomNodeConstructor,
            self.event_target_prototype,
        )?;
        for (name, value) in [
            ("ELEMENT_NODE", 1),
            ("ATTRIBUTE_NODE", 2),
            ("TEXT_NODE", 3),
            ("CDATA_SECTION_NODE", 4),
            ("ENTITY_REFERENCE_NODE", 5),
            ("ENTITY_NODE", 6),
            ("PROCESSING_INSTRUCTION_NODE", 7),
            ("COMMENT_NODE", 8),
            ("DOCUMENT_NODE", 9),
            ("DOCUMENT_TYPE_NODE", 10),
            ("DOCUMENT_FRAGMENT_NODE", 11),
            ("NOTATION_NODE", 12),
            ("DOCUMENT_POSITION_DISCONNECTED", 1),
            ("DOCUMENT_POSITION_PRECEDING", 2),
            ("DOCUMENT_POSITION_FOLLOWING", 4),
            ("DOCUMENT_POSITION_CONTAINS", 8),
            ("DOCUMENT_POSITION_CONTAINED_BY", 16),
            ("DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC", 32),
        ] {
            for id in [node, proto] {
                self.object_mut(id)?
                    .properties
                    .insert(name.into(), JsValue::Number(value.into()));
                self.set_property_attributes(
                    id,
                    PropertyKey::Name(name.into()),
                    PropertyAttributes {
                        writable: false,
                        configurable: false,
                        enumerable: true,
                    },
                )?;
            }
        }
        for (name, builtin, length) in [
            ("appendChild", BuiltinFunction::DomAppendChild, 1),
            ("insertBefore", BuiltinFunction::DomInsertBefore, 2),
            ("removeChild", BuiltinFunction::DomRemoveChild, 1),
            ("replaceChild", BuiltinFunction::DomReplaceChild, 2),
            ("contains", BuiltinFunction::DomContains, 1),
            ("getRootNode", BuiltinFunction::DomGetRootNode, 0),
        ] {
            let function = self.allocate_lifecycle_method(name, builtin)?;
            self.object_mut(function)?
                .properties
                .insert("length".into(), JsValue::Number(length.into()));
            self.object_mut(proto)?
                .properties
                .insert(name.into(), JsValue::Object(function));
        }
        let (_, element) =
            self.install_node_interface("Element", BuiltinFunction::DomElementConstructor, proto)?;
        self.install_node_interface(
            "HTMLElement",
            BuiltinFunction::DomElementConstructor,
            element,
        )?;
        self.install_node_interface(
            "SVGElement",
            BuiltinFunction::DomElementConstructor,
            element,
        )?;
        for (name, builtin) in [
            ("click", BuiltinFunction::DomClick),
            ("focus", BuiltinFunction::DomFocus),
            ("blur", BuiltinFunction::DomBlur),
        ] {
            let function = self.allocate_lifecycle_method(name, builtin)?;
            self.object_mut(function)?
                .properties
                .insert("length".into(), JsValue::Number(0.0));
            self.object_mut(element)?
                .properties
                .insert(name.into(), JsValue::Object(function));
        }
        let (_, data) = self.install_node_interface(
            "CharacterData",
            BuiltinFunction::DomNodeConstructor,
            proto,
        )?;
        let (_, text) =
            self.install_node_interface("Text", BuiltinFunction::DomTextConstructor, data)?;
        self.install_node_interface("Comment", BuiltinFunction::DomCommentConstructor, data)?;
        // HTML exposes these non-constructible interface objects, including
        // their prototype chains. XML parsing and document factories for
        // CDATA and processing instructions are outside this HTML DOM.
        self.install_node_interface("CDATASection", BuiltinFunction::DomNodeConstructor, text)?;
        self.install_node_interface(
            "ProcessingInstruction",
            BuiltinFunction::DomNodeConstructor,
            data,
        )?;
        for (name, operation, length) in [
            ("substringData", CharacterMethod::Substring, 2),
            ("appendData", CharacterMethod::Append, 1),
            ("insertData", CharacterMethod::Insert, 2),
            ("deleteData", CharacterMethod::Delete, 2),
            ("replaceData", CharacterMethod::Replace, 3),
        ] {
            let method =
                self.allocate_lifecycle_method(name, BuiltinFunction::DomCharacterData(operation))?;
            self.object_mut(method)?
                .properties
                .insert("length".into(), JsValue::Number(length.into()));
            self.object_mut(data)?
                .properties
                .insert(name.into(), JsValue::Object(method));
        }
        let (_, document) =
            self.install_node_interface("Document", BuiltinFunction::DomNodeConstructor, proto)?;
        let comment =
            self.allocate_lifecycle_method("createComment", BuiltinFunction::DomCreateComment)?;
        self.object_mut(comment)?
            .properties
            .insert("length".into(), JsValue::Number(1.0));
        self.object_mut(document)?
            .properties
            .insert("createComment".into(), JsValue::Object(comment));
        let (_, fragment) = self.install_node_interface(
            "DocumentFragment",
            BuiltinFunction::DomFragmentConstructor,
            proto,
        )?;
        self.install_fragment_methods(document, fragment)?;
        Ok(())
    }

    pub(super) fn character_data(
        &mut self,
        operation: CharacterMethod,
        receiver: JsValue,
        args: &[JsValue],
    ) -> Result<CallOutcome, JsError> {
        use CharacterMethod::*;
        let JsValue::Object(id) = receiver else {
            return Err(JsError::type_error("expected CharacterData"));
        };
        let input = match self.object(id)?.kind {
            ObjectKind::DomCharacterData(node) => {
                self.dom_text.get(&node).map_or("", String::as_str)
            }
            ObjectKind::InertNode => self
                .inert_character_data(id)
                .ok_or_else(|| JsError::type_error("expected CharacterData"))?,
            _ => return Err(JsError::type_error("expected CharacterData")),
        };
        let argument = |index: usize| {
            args.get(index)
                .ok_or_else(|| JsError::type_error("missing CharacterData argument"))
        };
        if input.len() > 64 * 1024 {
            return Err(JsError::execution_limit("DOM text length budget exceeded"));
        }
        let mut units = input.encode_utf16().collect::<Vec<_>>();
        let start = if operation == Append {
            units.len()
        } else {
            to_int32(argument(0)?) as u32 as usize
        };
        if start > units.len() {
            return Err(JsError::type_error("CharacterData offset out of range"));
        }
        let end = if matches!(operation, Insert | Append) {
            start
        } else {
            start
                .saturating_add(to_int32(argument(1)?) as u32 as usize)
                .min(units.len())
        };
        let decode = |slice: &[u16]| {
            String::from_utf16(slice)
                .map(JsValue::String)
                .map_err(|_| JsError::type_error("split UTF-16 surrogate is not representable"))
        };
        if operation == Substring {
            return decode(&units[start..end]).map(CallOutcome::Value);
        }
        let text = match operation {
            Append => argument(0)?.to_js_string(),
            Insert => argument(1)?.to_js_string(),
            Replace => argument(2)?.to_js_string(),
            _ => String::new(),
        };
        if text.len() > 64 * 1024 {
            return Err(JsError::execution_limit("DOM text length budget exceeded"));
        }
        units.splice(start..end, text.encode_utf16());
        self.set_property(&receiver, "data", decode(&units)?)?;
        Ok(CallOutcome::Value(JsValue::Undefined))
    }

    pub(super) fn element_interface_prototype(&self, node: usize) -> Result<ObjectId, JsError> {
        let interface = match self
            .dom_namespaces
            .get(&node)
            .map(|namespace| namespace.as_deref())
        {
            Some(Some("http://www.w3.org/2000/svg")) => "SVGElement",
            Some(Some("http://www.w3.org/1999/xhtml")) => "HTMLElement",
            _ => "Element",
        };
        self.node_interface_prototype(interface)
    }

    pub(super) fn node_interface_prototype(&self, name: &str) -> Result<ObjectId, JsError> {
        if let Some(JsValue::Object(constructor)) = self.global(name)
            && let JsValue::Object(prototype) =
                self.get_object_property(*constructor, "prototype")?
        {
            return Ok(prototype);
        }
        Err(JsError::type_error("DOM node prototype is unavailable"))
    }

    pub(super) fn node_root(&mut self, receiver: ObjectId) -> Result<ObjectId, JsError> {
        if self.dom_document == Some(receiver) {
            return Ok(receiver);
        }
        let mut current = match self.object(receiver)?.kind {
            ObjectKind::DomElement(node)
            | ObjectKind::DomCharacterData(node)
            | ObjectKind::DomFragment(node) => node,
            _ => return Err(JsError::type_error("getRootNode requires a DOM node")),
        };
        for _ in 0..=20_000 {
            if self.dom_document_root.unwrap_or(0) == current
                && let Some(document) = self.dom_document
            {
                return Ok(document);
            }
            let Some(&parent) = self.dom_pending_parents.get(&current) else {
                return self.dom_any_node_object(current);
            };
            current = parent;
        }
        Err(JsError::execution_limit("DOM ancestor depth exceeded"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_are_character_data_and_xml_interfaces_cannot_be_constructed() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        assert_eq!(
            vm.eval_script(
                r#"
                var c=new Comment('a');
                c.appendData('b');
                var doc=document.implementation.createHTMLDocument();
                var hidden=doc.createComment('x');
                hidden.insertData(0,'prefix');
                doc.body.append(hidden);
                c instanceof CharacterData && c instanceof Node && !(c instanceof Text)
                    && c.data==='ab' && c.nodeName==='#comment' && c.nodeType===Node.COMMENT_NODE
                    && hidden instanceof Comment && hidden.ownerDocument===doc
                    && hidden.textContent==='prefixx' && doc.body.textContent===''
                    && CDATASection.prototype instanceof Text
                    && ProcessingInstruction.prototype instanceof CharacterData
            "#
            )
            .unwrap(),
            JsValue::Boolean(true)
        );
        for source in [
            "Comment()",
            "new CDATASection()",
            "new ProcessingInstruction()",
        ] {
            assert_eq!(vm.eval_script(source).unwrap_err().kind, JsErrorKind::Type);
        }
    }

    #[test]
    fn the_global_window_inherits_event_target_and_cannot_be_constructed() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        assert_eq!(vm.eval_script("window===globalThis && window instanceof Window && window instanceof EventTarget && !(document instanceof Window) && Object.getPrototypeOf(window)===Window.prototype && Window.prototype.constructor===Window").unwrap(),JsValue::Boolean(true));
        assert_eq!(
            vm.eval_script("new Window()").unwrap_err().kind,
            JsErrorKind::Type
        );
    }

    #[test]
    fn node_specializations_follow_namespace_and_character_data_uses_utf16() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        let result = vm
            .eval_script(
                r#"
            var html=document.createElement('button');
            var svg=document.createElementNS('http://www.w3.org/2000/svg','path');
            var t=new Text('a🙂b');
            var chars=t instanceof CharacterData && t.length===4 && t.substringData(1,2)==='🙂';
            t.replaceData(1,2,'X');t.appendData('!');t.deleteData(0,1);t.insertData(1,'-');
            html instanceof HTMLElement && !(html instanceof SVGElement) &&
                svg instanceof SVGElement && !(svg instanceof HTMLElement) &&
                svg instanceof Element && html instanceof Node && chars &&
                t.textContent==='X-b!' && t.nodeValue===t.data && t.length===4
        "#,
            )
            .unwrap();
        assert_eq!(result, JsValue::Boolean(true));
        assert!(vm.eval_script("t.deleteData(9,1)").is_err());
    }

    #[test]
    fn native_node_interfaces_share_tree_methods_and_detached_root_identity() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([DomElementSnapshot {
            node: 1,
            id: "host".into(),
            text_content: String::new(),
        }])
        .unwrap();
        vm.set_dom_document_root(0);
        vm.sync_dom_existing_node(1, Some(0), vec![]);
        vm.sync_dom_tag(1, "section".into());
        let result=vm.eval_script(r#"
            var parent=document.getElementById('host'), e=document.createElement('span');
            var t=new Text('a');
            var inserted=Node.prototype.appendChild.call(e,t);
            var detached=t.getRootNode()===e && !document.contains(t) && e.contains(t);
            parent.appendChild(e);
            var linked=document.contains(t) && t.getRootNode()===document && document.contains(document);
            e.removeChild(t);
            inserted===t && detached && linked && !document.contains(t) && t.getRootNode()===t &&
                parent instanceof Element && parent instanceof Node && parent instanceof EventTarget &&
                document instanceof Document && document instanceof Node && !(document instanceof Element) &&
                document.nodeType===Node.DOCUMENT_NODE && document.nodeName==='#document' &&
                e.nodeType===Node.ELEMENT_NODE && t.nodeType===Node.TEXT_NODE && t.data==='a' &&
                t instanceof Text && t instanceof Node && !(t instanceof Element) &&
                e.appendChild===Node.prototype.appendChild && !e.hasOwnProperty('appendChild') &&
                document.createTextNode('b') instanceof Text && new Text().data===''
        "#).unwrap();
        assert_eq!(result, JsValue::Boolean(true));
        for script in [
            "new Node()",
            "Node()",
            "Text()",
            "new Element()",
            "Node.prototype.getRootNode.call({})",
        ] {
            assert_eq!(
                vm.eval_script(script).unwrap_err().kind,
                JsErrorKind::Type,
                "{script}"
            );
        }
    }
}
