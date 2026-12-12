//! Live DOM traversal using the same staged parent/child tables as Node.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Method {
    Interface,
    Create,
    Parent,
    First,
    Last,
    NextSibling,
    PreviousSibling,
    Next,
    Previous,
}

impl JsRuntime {
    pub(super) fn install_tree_walker(&mut self) -> Result<(), JsError> {
        let filter = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::new(),
        )?;
        for (name, value) in [
            ("FILTER_ACCEPT", 1u32),
            ("FILTER_REJECT", 2),
            ("FILTER_SKIP", 3),
            ("SHOW_ALL", u32::MAX),
            ("SHOW_ELEMENT", 1),
            ("SHOW_ATTRIBUTE", 2),
            ("SHOW_TEXT", 4),
            ("SHOW_CDATA_SECTION", 8),
            ("SHOW_ENTITY_REFERENCE", 16),
            ("SHOW_ENTITY", 32),
            ("SHOW_PROCESSING_INSTRUCTION", 64),
            ("SHOW_COMMENT", 128),
            ("SHOW_DOCUMENT", 256),
            ("SHOW_DOCUMENT_TYPE", 512),
            ("SHOW_DOCUMENT_FRAGMENT", 1024),
            ("SHOW_NOTATION", 2048),
        ] {
            self.object_mut(filter)?
                .properties
                .insert(name.into(), JsValue::Number(value.into()));
            self.set_property_attributes(
                filter,
                PropertyKey::Name(name.into()),
                PropertyAttributes {
                    enumerable: true,
                    writable: false,
                    configurable: false,
                },
            )?;
        }
        self.install_global_binding(
            "NodeFilter",
            JsValue::Object(filter),
            false,
            VariableKind::Const,
        );
        let ctor = self
            .allocate_lifecycle_method("TreeWalker", BuiltinFunction::Walker(Method::Interface))?;
        let proto = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::from([("constructor".into(), JsValue::Object(ctor))]),
        )?;
        self.object_mut(ctor)?
            .properties
            .insert("prototype".into(), JsValue::Object(proto));
        self.install_global_binding(
            "TreeWalker",
            JsValue::Object(ctor),
            false,
            VariableKind::Const,
        );
        let document = self.node_interface_prototype("Document")?;
        for (name, method) in [
            ("createTreeWalker", Method::Create),
            ("parentNode", Method::Parent),
            ("firstChild", Method::First),
            ("lastChild", Method::Last),
            ("nextSibling", Method::NextSibling),
            ("previousSibling", Method::PreviousSibling),
            ("nextNode", Method::Next),
            ("previousNode", Method::Previous),
        ] {
            let function = self.allocate_lifecycle_method(name, BuiltinFunction::Walker(method))?;
            let parent = if method == Method::Create {
                document
            } else {
                proto
            };
            self.object_mut(function)?.properties.insert(
                "length".into(),
                JsValue::Number(if method == Method::Create { 1.0 } else { 0.0 }),
            );
            self.object_mut(parent)?
                .properties
                .insert(name.into(), JsValue::Object(function));
        }
        Ok(())
    }

    pub(super) fn walker_node(&self, value: &JsValue) -> Result<usize, JsError> {
        if let JsValue::Object(id) = value {
            if Some(*id) == self.dom_document {
                return Ok(self.dom_document_root.unwrap_or(0));
            }
            if let ObjectKind::DomElement(n)
            | ObjectKind::DomCharacterData(n)
            | ObjectKind::DomFragment(n) = self.object(*id)?.kind
            {
                return Ok(n);
            }
        }
        Err(JsError::type_error("TreeWalker needs a DOM node"))
    }

    fn walker_object(&mut self, node: usize) -> Result<JsValue, JsError> {
        if node == self.dom_document_root.unwrap_or(0)
            && let Some(document) = self.dom_document
        {
            return Ok(JsValue::Object(document));
        }
        self.dom_any_node_object(node).map(JsValue::Object)
    }

    pub(super) fn call_walker(
        &mut self,
        method: Method,
        receiver: JsValue,
        args: &[JsValue],
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let JsValue::Object(id) = receiver else {
            return Err(JsError::type_error("invalid traversal receiver"));
        };
        if method == Method::Create {
            if Some(id) != self.dom_document {
                return Err(JsError::type_error("createTreeWalker needs a document"));
            }
            let root = args
                .first()
                .ok_or_else(|| JsError::type_error("missing walker root"))?;
            self.walker_node(root)?;
            let show = match args.get(1) {
                None | Some(JsValue::Undefined) => u32::MAX,
                Some(value) => to_int32(value) as u32,
            };
            let filter = match args.get(2) {
                None | Some(JsValue::Null | JsValue::Undefined) => JsValue::Null,
                Some(obj @ JsValue::Object(_)) => obj.clone(),
                _ => return Err(JsError::type_error("invalid node filter")),
            };
            let walker = self.allocate_object(
                ObjectKind::DomTreeWalker(false),
                Some(self.node_interface_prototype("TreeWalker")?),
                HashMap::from([
                    ("currentNode".into(), root.clone()),
                    ("root".into(), root.clone()),
                    ("whatToShow".into(), JsValue::Number(show.into())),
                    ("filter".into(), filter),
                ]),
            )?;
            for key in ["root", "currentNode", "whatToShow", "filter"] {
                self.set_property_attributes(
                    walker,
                    PropertyKey::Name(key.into()),
                    PropertyAttributes {
                        enumerable: true,
                        writable: key == "currentNode",
                        configurable: false,
                    },
                )?;
            }
            return Ok(CallOutcome::Value(JsValue::Object(walker)));
        }
        if method == Method::Interface || self.object(id)?.kind != ObjectKind::DomTreeWalker(false)
        {
            return Err(JsError::type_error("illegal or active TreeWalker receiver"));
        }
        let root = self.walker_node(&self.get_object_property(id, "root")?)?;
        let current = self.walker_node(&self.get_object_property(id, "currentNode")?)?;
        let mask = self.get_object_property(id, "whatToShow")?.to_number() as u32;
        let filter = self.get_object_property(id, "filter")?;
        self.object_mut(id)?.kind = ObjectKind::DomTreeWalker(true);
        let result = Walk {
            vm: self,
            root,
            mask,
            filter,
            steps,
            depth,
            remaining: 20_000,
        }
        .traverse(current, method);
        self.object_mut(id)?.kind = ObjectKind::DomTreeWalker(false);
        let Some(node) = result? else {
            return Ok(CallOutcome::Value(JsValue::Null));
        };
        let found = self.walker_object(node)?;
        self.object_mut(id)?
            .properties
            .insert("currentNode".into(), found.clone());
        Ok(CallOutcome::Value(found))
    }
}

struct Walk<'a> {
    vm: &'a mut JsRuntime,
    root: usize,
    mask: u32,
    filter: JsValue,
    steps: &'a mut usize,
    depth: usize,
    remaining: usize,
}

impl Walk<'_> {
    fn tick(&mut self) -> Result<(), JsError> {
        self.remaining = self
            .remaining
            .checked_sub(1)
            .ok_or_else(|| JsError::execution_limit("TreeWalker traversal budget exceeded"))?;
        Ok(())
    }

    fn accept(&mut self, node: usize) -> Result<u16, JsError> {
        self.tick()?;
        let flag = if node == self.vm.dom_document_root.unwrap_or(0) {
            256
        } else if self.vm.dom_comment_nodes.contains(&node) {
            128
        } else if self.vm.dom_text_nodes.contains(&node) {
            4
        } else if self.vm.is_fragment_parent(node) {
            1024
        } else if self.vm.dom_tags.contains_key(&node)
            || self.vm.dom_node_objects.contains_key(&node)
        {
            1
        } else {
            return Ok(3);
        };
        if flag & self.mask == 0 {
            return Ok(3);
        }
        let JsValue::Object(id) = self.filter else {
            return Ok(1);
        };
        let (callback, receiver) = if self.vm.object(id)?.function.is_some() {
            (self.filter.clone(), JsValue::Undefined)
        } else {
            (
                self.vm.get_property(&self.filter, "acceptNode")?,
                self.filter.clone(),
            )
        };
        let object = self.vm.walker_object(node)?;
        match self
            .vm
            .call_value(callback, receiver, vec![object], self.steps, self.depth + 1)?
        {
            CallOutcome::Value(value) => Ok(to_int32(&value) as u16),
            CallOutcome::Thrown(_) => Err(JsError::type_error("node filter threw")),
        }
    }

    // Visit the nearest visible sibling or child, descending through skipped
    // nodes but pruning rejected subtrees. No Rust recursion on DOM depth.
    fn visible(
        &mut self,
        parent: usize,
        after: Option<usize>,
        forward: bool,
    ) -> Result<Option<usize>, JsError> {
        let Some(siblings) = self.vm.dom_children.get(&parent) else {
            return Ok(None);
        };
        let siblings = if let Some(current) = after {
            let Some(at) = siblings.iter().position(|&id| id == current) else {
                return Ok(None);
            };
            if forward {
                &siblings[at + 1..]
            } else {
                &siblings[..at]
            }
        } else {
            siblings.as_slice()
        };
        if siblings.len() > 20_000 {
            return Err(JsError::execution_limit("walker child limit exceeded"));
        }
        let mut stack = siblings.to_vec();
        if forward {
            stack.reverse();
        }
        while let Some(node) = stack.pop() {
            match self.accept(node)? {
                1 => return Ok(Some(node)),
                2 => continue,
                _ => {
                    if let Some(children) = self.vm.dom_children.get(&node) {
                        if stack.len() + children.len() > 20_000 {
                            return Err(JsError::execution_limit("walker child limit exceeded"));
                        }
                        if forward {
                            stack.extend(children.iter().rev());
                        } else {
                            stack.extend(children);
                        }
                    }
                }
            }
        }
        Ok(None)
    }

    fn traverse(&mut self, mut current: usize, method: Method) -> Result<Option<usize>, JsError> {
        use Method::*;
        let forward = matches!(method, First | NextSibling | Next);
        if matches!(method, First | Last | Next) {
            let found = self.visible(current, None, forward)?;
            if found.is_some() || method != Next {
                return Ok(found);
            }
        }
        while current != self.root {
            self.tick()?;
            let Some(&parent) = self.vm.dom_pending_parents.get(&current) else {
                break;
            };
            if method != Parent
                && let Some(mut found) = self.visible(parent, Some(current), forward)?
            {
                if method == Previous {
                    while let Some(child) = self.visible(found, None, false)? {
                        found = child;
                    }
                }
                return Ok(Some(found));
            }
            current = parent;
            match method {
                Parent | Previous if self.accept(current)? == 1 => return Ok(Some(current)),
                NextSibling | PreviousSibling
                    if current == self.root || self.accept(current)? == 1 =>
                {
                    break;
                }
                _ => {}
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> JsRuntime {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
            var root=document.createDocumentFragment(), a=document.createElement('a'),
                b=document.createElement('b'), c=document.createElement('i'),
                t=new Text('x'), u=new Text('y');
            a.append(t,c);
            b.append(u);
            root.append(a,b);
        "#,
        )
        .unwrap();
        vm
    }

    #[test]
    fn tree_walker_honors_masks_current_node_and_live_mutations() {
        let mut vm = setup();
        for script in [
            "var w=document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT); w instanceof TreeWalker && w.currentNode===root && w.root===root",
            "w.firstChild()===a && w.nextSibling()===b && w.previousSibling()===a && w.firstChild()===c",
            "w.parentNode()===a && w.lastChild()===c && w.nextNode()===b && w.nextNode()===null && w.currentNode===b",
            "w.previousNode()===c && w.previousNode()===a && w.previousNode()===null",
            "w.currentNode=root; var extra=document.createElement('p'); root.appendChild(extra); w.lastChild()===extra",
            "var texts=document.createTreeWalker(root,NodeFilter.SHOW_TEXT); texts.firstChild()===t && texts.nextSibling()===u && texts.previousSibling()===t",
            "texts.parentNode()===null && texts.currentNode===t && texts.nextNode()===u && texts.previousNode()===t",
            "var all=document.createTreeWalker(root); all.whatToShow===NodeFilter.SHOW_ALL && all.firstChild()===a && all.parentNode()===root",
        ] {
            assert_eq!(
                vm.eval_script(script).unwrap(),
                JsValue::Boolean(true),
                "{script}"
            );
        }
        assert!(vm.eval_script("w.currentNode=null").is_err());
    }

    #[test]
    fn walker_filters_skip_and_reject_with_retained_dom_identity() {
        let mut vm = setup();
        vm.eval_script(
            r#"
            var filter={acceptNode:function(n){
                if(n===a)return NodeFilter.FILTER_SKIP;
                if(n===b)return NodeFilter.FILTER_REJECT;
                return NodeFilter.FILTER_ACCEPT;
            }};
            var w=document.createTreeWalker(root,NodeFilter.SHOW_ALL,filter);
            root=null;filter=null;
        "#,
        )
        .unwrap();
        vm.take_dom_operations();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert_eq!(vm.eval_script("w.nextNode()===t && w.nextNode()===c && w.nextNode()===null && w.parentNode()===w.root").unwrap(),JsValue::Boolean(true));
        assert_eq!(vm.eval_script("var v=document.createTreeWalker(w.root,1,function(n){return n===a?2:1;});v.nextNode()===b").unwrap(),JsValue::Boolean(true));
    }
}
