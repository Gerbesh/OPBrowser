//! DocumentFragment is an unconnected VM parent. Its children keep ordinary
//! page node identities. Only the children cross the host mutation boundary.
use super::*;

impl JsRuntime {
    pub(super) fn install_fragment_methods(
        &mut self,
        document: ObjectId,
        fragment: ObjectId,
    ) -> Result<(), JsError> {
        for (prototype, name, builtin, length) in [
            (
                document,
                "createDocumentFragment",
                BuiltinFunction::DomCreateFragment,
                0,
            ),
            (fragment, "append", BuiltinFunction::DomAppend, 0),
            (
                fragment,
                "getElementById",
                BuiltinFunction::DomGetElementById,
                1,
            ),
            (
                fragment,
                "querySelector",
                BuiltinFunction::DomQuerySelector,
                1,
            ),
            (
                fragment,
                "querySelectorAll",
                BuiltinFunction::DomQuerySelectorAll,
                1,
            ),
        ] {
            let method = self.allocate_lifecycle_method(name, builtin)?;
            self.object_mut(method)?
                .properties
                .insert("length".into(), JsValue::Number(length.into()));
            self.object_mut(prototype)?
                .properties
                .insert(name.into(), JsValue::Object(method));
        }
        Ok(())
    }

    pub(super) fn create_fragment(&mut self) -> Result<CallOutcome, JsError> {
        if self.dom_document.is_none() {
            return Err(JsError::type_error("DocumentFragment requires a document"));
        }
        let node = self.allocate_virtual_dom_node()?;
        let id = self.allocate_object(
            ObjectKind::DomFragment(node),
            Some(self.node_interface_prototype("DocumentFragment")?),
            HashMap::new(),
        )?;
        self.dom_node_objects.insert(node, id);
        Ok(CallOutcome::Value(JsValue::Object(id)))
    }

    pub(super) fn fragment_node(&self, receiver: &JsValue) -> Result<Option<usize>, JsError> {
        if let JsValue::Object(id) = receiver
            && let ObjectKind::DomFragment(node) = self.object(*id)?.kind
        {
            return Ok(Some(node));
        }
        Ok(None)
    }

    pub(super) fn is_fragment_parent(&self, parent: usize) -> bool {
        self.dom_node_objects.get(&parent).is_some_and(|id| {
            self.object(*id)
                .is_ok_and(|obj| matches!(obj.kind, ObjectKind::DomFragment(_)))
        })
    }

    fn child_node(&self, value: Option<&JsValue>) -> Result<usize, JsError> {
        if let Some(JsValue::Object(id)) = value
            && let ObjectKind::DomElement(n) | ObjectKind::DomCharacterData(n) =
                self.object(*id)?.kind
        {
            return Ok(n);
        }
        Err(JsError::type_error("expected a DOM child"))
    }

    pub(super) fn mutate_fragment(
        &mut self,
        method: BuiltinFunction,
        receiver: &JsValue,
        args: &[JsValue],
    ) -> Result<CallOutcome, JsError> {
        use BuiltinFunction::{DomInsertBefore, DomRemoveChild, DomReplaceChild};
        let destination = self.fragment_node(receiver)?;
        let parent = match destination {
            Some(node) => node,
            None => {
                let JsValue::Object(id) = receiver else {
                    return Err(JsError::type_error("expected a DOM parent"));
                };
                let ObjectKind::DomElement(node) = self.object(*id)?.kind else {
                    return Err(JsError::type_error("expected a DOM parent"));
                };
                node
            }
        };
        let first = args
            .first()
            .ok_or_else(|| JsError::type_error("missing child"))?;
        let reference = match method {
            DomRemoveChild => Some(self.child_node(Some(first))?),
            DomInsertBefore if matches!(args.get(1), Some(JsValue::Null)) => None,
            DomInsertBefore | DomReplaceChild => Some(self.child_node(args.get(1))?),
            _ => None,
        };
        if reference.is_some_and(|node| self.dom_pending_parents.get(&node) != Some(&parent)) {
            return Err(JsError::type_error("reference is not a direct child"));
        }
        let source = self.fragment_node(first)?;
        if source == Some(parent) {
            return Err(JsError::type_error("cannot insert a fragment into itself"));
        }
        let children = if method == DomRemoveChild {
            Vec::new()
        } else if let Some(node) = source {
            self.dom_children.get(&node).cloned().unwrap_or_default()
        } else {
            let child = self.child_node(Some(first))?;
            if reference == Some(child) {
                return Ok(CallOutcome::Value(first.clone()));
            }
            vec![child]
        };
        let remove = matches!(method, DomRemoveChild | DomReplaceChild);
        // Preflight hierarchy and capacity before moving even the first child.
        let mut ancestor = Some(parent);
        for _ in 0..=256 {
            let Some(current) = ancestor else { break };
            if Some(current) == source || children.contains(&current) {
                return Err(JsError::type_error("cyclic fragment insertion"));
            }
            ancestor = self.dom_pending_parents.get(&current).copied();
        }
        let old_parent = children
            .first()
            .and_then(|child| self.dom_pending_parents.get(child).copied());
        let unlink = if destination.is_some() && source.is_none() {
            old_parent.filter(|old| !self.is_fragment_parent(*old))
        } else {
            None
        };
        let operations = if destination.is_none() {
            children.len() + usize::from(remove)
        } else {
            usize::from(unlink.is_some())
        };
        let current_len = self.dom_children.get(&parent).map_or(0, Vec::len);
        if ancestor.is_some()
            || self.dom_operations.len() + operations > 256
            || (destination.is_some()
                && current_len + children.len()
                    > 256 + usize::from(remove) + usize::from(old_parent == Some(parent)))
        {
            return Err(JsError::execution_limit(
                "fragment mutation budget exceeded",
            ));
        }
        if !children.is_empty() || remove {
            if let Some(old) = old_parent {
                self.observe_children(old, &[], &children, None)?;
            }
            let removed = reference.filter(|_| remove);
            self.observe_children(parent, &children, removed.as_slice(), reference)?;
        }
        for child in children {
            if let Some(old) = unlink {
                self.detach_dom_subtree(child)?;
                self.dom_operations
                    .push(DomOperation::RemoveChild { parent: old, child });
            }
            self.stage_dom_move(parent, child, reference);
            if destination.is_none() {
                self.dom_operations.push(if reference.is_some() {
                    DomOperation::InsertBefore {
                        parent,
                        child,
                        reference,
                    }
                } else {
                    DomOperation::AppendChild { parent, child }
                });
                if self.dom_attached.contains(&parent) {
                    self.attach_dom_subtree(child);
                }
            }
        }
        if remove && let Some(child) = reference {
            self.sync_dom_detached_node(child)?;
            if destination.is_none() {
                self.dom_operations
                    .push(DomOperation::RemoveChild { parent, child });
            }
        }
        let returned = if method == DomReplaceChild {
            &args[1]
        } else {
            first
        };
        Ok(CallOutcome::Value(returned.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragments_are_detached_and_move_only_their_children() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        let result=vm.eval_script(r#"
            var f=new DocumentFragment(), g=document.createDocumentFragment(), host=document.createElement('main');
            var a=document.createElement('span'), b=new Text('b');
            a.id='child';
            var list=f.childNodes;
            f.append(a,b);
            var created=f instanceof Node && f instanceof DocumentFragment && !(f instanceof Element)
                && f.nodeType===11 && f.nodeName==='#document-fragment' && f.ownerDocument===document
                && f.firstElementChild===a && f.children.length===1 && f.childElementCount===1
                && list.length===2 && f.hasOwnProperty('appendChild')===false
                && f.contains(a) && f.contains(f) && !document.contains(f)
                && f.getElementById('child')===a && f.querySelector('span')===a
                && document.getElementById('child')===null && a.getRootNode()===f
                && a.parentNode===f && a.parentElement===null;
            var cycle=false;
            try {a.appendChild(f);} catch(e){cycle=true;}
            g.appendChild(f);
            var moved=cycle && g.childNodes.length===2 && list.length===0 && a.parentNode===g;
            host.appendChild(g);
            var inserted=g.firstChild===null && host.firstChild===a && host.lastChild===b;
            f.appendChild(new Text('x'));
            var replaced=host.replaceChild(f,a)===a && host.firstChild.data==='x' && f.firstChild===null;
            created && moved && inserted && replaced && a.parentNode===null && host.childNodes.length===2
        "#).unwrap();
        assert_eq!(result, JsValue::Boolean(true));
        for operation in vm.take_dom_operations() {
            match operation {
                DomOperation::AppendChild { parent, .. }
                | DomOperation::InsertBefore { parent, .. }
                | DomOperation::RemoveChild { parent, .. } => {
                    assert!(!vm.is_fragment_parent(parent))
                }
                _ => {}
            }
        }
    }

    #[test]
    fn detached_fragments_survive_gc_through_a_reachable_child_and_release_together() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            "var f=new DocumentFragment(), a=document.createElement('i');f.append(a,'tail');f=null",
        )
        .unwrap();
        vm.take_dom_operations();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert_eq!(
            vm.eval_script(
                "a.parentNode instanceof DocumentFragment && a.parentNode.lastChild.data==='tail'"
            )
            .unwrap(),
            JsValue::Boolean(true)
        );
        vm.eval_script("a=null").unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.dom_node_objects.is_empty());
    }
}
