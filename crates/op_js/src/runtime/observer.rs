//! Mutation observers retain callbacks and queued records through the existing
//! GC graph. The registration edge runs from the observed node to the observer,
//! so retaining a disconnected observer does not root a discarded subtree.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Method {
    Constructor,
    Observe,
    Disconnect,
    TakeRecords,
}

#[derive(Clone, Debug)]
struct Options {
    subtree: bool,
    children: bool,
    attributes: bool,
    text: bool,
    old_attribute: bool,
    old_text: bool,
    filter: Option<Vec<String>>,
}

#[derive(Clone, Debug)]
pub(super) struct Observer {
    id: ObjectId,
    callback: ObjectId,
    targets: Vec<(ObjectId, Options)>,
    records: Vec<JsValue>,
}

enum Change<'a> {
    Attribute(&'a str),
    Text,
    Children {
        added: &'a [usize],
        removed: &'a [usize],
        before: Option<usize>,
    },
}

impl JsRuntime {
    pub(super) fn install_observer(&mut self) -> Result<(), JsError> {
        let ctor = self.allocate_lifecycle_method(
            "MutationObserver",
            BuiltinFunction::Observer(Method::Constructor),
        )?;
        let proto = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::from([("constructor".into(), JsValue::Object(ctor))]),
        )?;
        self.object_mut(ctor)?.properties.extend([
            ("prototype".into(), JsValue::Object(proto)),
            ("length".into(), JsValue::Number(1.0)),
        ]);
        for (name, op, length) in [
            ("observe", Method::Observe, 1),
            ("disconnect", Method::Disconnect, 0),
            ("takeRecords", Method::TakeRecords, 0),
        ] {
            let method = self.allocate_lifecycle_method(name, BuiltinFunction::Observer(op))?;
            self.object_mut(method)?
                .properties
                .insert("length".into(), JsValue::Number(length.into()));
            self.object_mut(proto)?
                .properties
                .insert(name.into(), JsValue::Object(method));
        }
        self.install_global_binding(
            "MutationObserver",
            JsValue::Object(ctor),
            true,
            VariableKind::Var,
        );
        Ok(())
    }

    pub(super) fn new_observer(
        &mut self,
        ctor: ObjectId,
        method: Method,
        args: &[JsValue],
    ) -> Result<CallOutcome, JsError> {
        if method != Method::Constructor {
            return Err(JsError::type_error("observer method is not a constructor"));
        }
        let Some(JsValue::Object(callback)) = args.first() else {
            return Err(JsError::type_error("observer callback must be callable"));
        };
        if self.object(*callback)?.function.is_none() {
            return Err(JsError::type_error("observer callback must be callable"));
        }
        if self.observers.len() >= 64 {
            return Err(JsError::execution_limit("mutation observer limit exceeded"));
        }
        let JsValue::Object(proto) = self.get_object_property(ctor, "prototype")? else {
            return Err(JsError::type_error("invalid MutationObserver prototype"));
        };
        let id = self.allocate_object(ObjectKind::Ordinary, Some(proto), HashMap::new())?;
        self.observers.push(Observer {
            id,
            callback: *callback,
            targets: Vec::new(),
            records: Vec::new(),
        });
        Ok(CallOutcome::Value(JsValue::Object(id)))
    }

    fn observer_options(&mut self, options: &JsValue) -> Result<Options, JsError> {
        if !matches!(options, JsValue::Object(_)) {
            return Err(JsError::type_error("observe needs an options object"));
        }
        let filter = self.get_property(options, "attributeFilter")?;
        let filter = if matches!(filter, JsValue::Undefined) {
            None
        } else {
            let names = self.iterable_snapshot(&filter)?;
            if names.len() > 256 {
                return Err(JsError::execution_limit("observer filter limit exceeded"));
            }
            Some(names.iter().map(JsValue::to_js_string).collect())
        };
        let old_attribute = self.get_property(options, "attributeOldValue")?;
        let old_text = self.get_property(options, "characterDataOldValue")?;
        let attributes = match self.get_property(options, "attributes")? {
            JsValue::Undefined => filter.is_some() || !matches!(old_attribute, JsValue::Undefined),
            explicit => explicit.is_truthy(),
        };
        let text = match self.get_property(options, "characterData")? {
            JsValue::Undefined => !matches!(old_text, JsValue::Undefined),
            explicit => explicit.is_truthy(),
        };
        let children = self.get_property(options, "childList")?.is_truthy();
        let subtree = self.get_property(options, "subtree")?.is_truthy();
        let old_attribute = old_attribute.is_truthy();
        let old_text = old_text.is_truthy();
        if !(attributes || children || text)
            || (!attributes && (old_attribute || filter.is_some()))
            || (!text && old_text)
        {
            return Err(JsError::type_error("invalid observer options"));
        }
        Ok(Options {
            subtree,
            children,
            attributes,
            text,
            old_attribute,
            old_text,
            filter,
        })
    }

    pub(super) fn call_observer(
        &mut self,
        method: Method,
        receiver: JsValue,
        args: &[JsValue],
    ) -> Result<CallOutcome, JsError> {
        let Some(at) = self
            .observers
            .iter()
            .position(|observer| receiver == JsValue::Object(observer.id))
        else {
            return Err(JsError::type_error(
                "incompatible MutationObserver receiver",
            ));
        };
        match method {
            Method::Constructor => {
                return Err(JsError::type_error("MutationObserver requires new"));
            }
            Method::Observe => {
                let Some(JsValue::Object(target)) = args.first() else {
                    return Err(JsError::type_error("observe needs a DOM node"));
                };
                if Some(*target) != self.dom_document
                    && !matches!(
                        self.object(*target)?.kind,
                        ObjectKind::DomElement(_)
                            | ObjectKind::DomCharacterData(_)
                            | ObjectKind::DomFragment(_)
                    )
                {
                    return Err(JsError::type_error("observe needs a DOM node"));
                }
                let options = self.observer_options(args.get(1).unwrap_or(&JsValue::Undefined))?;
                let targets = &mut self.observers[at].targets;
                if let Some((_, previous)) = targets.iter_mut().find(|(id, _)| id == target) {
                    *previous = options;
                } else if targets.len() >= 256 {
                    return Err(JsError::execution_limit("observer target limit exceeded"));
                } else {
                    targets.push((*target, options));
                }
            }
            Method::Disconnect => {
                self.observers[at].records.clear();
                self.observers[at].targets.clear();
            }
            Method::TakeRecords => {
                let records = std::mem::take(&mut self.observers[at].records);
                return self.js_array_from_values(records).map(CallOutcome::Value);
            }
        }
        Ok(CallOutcome::Value(JsValue::Undefined))
    }

    pub(super) fn trace_observers(&self, edges: &mut HashMap<ObjectId, Vec<TraceWork>>) {
        for observer in &self.observers {
            for &(target, _) in &observer.targets {
                edges
                    .entry(target)
                    .or_default()
                    .push(TraceWork::Object(observer.id));
            }
            let retained = edges.entry(observer.id).or_default();
            retained.push(TraceWork::Object(observer.callback));
            for record in &observer.records {
                trace_js_value(retained, record);
            }
        }
    }

    pub(super) fn sweep_observers(
        observers: &mut Vec<Observer>,
        alive: impl Fn(&ObjectId) -> bool,
    ) {
        observers.retain_mut(|observer| {
            observer.targets.retain(|(target, _)| alive(target));
            alive(&observer.id)
        });
    }

    // Only the VM queues observer objects. Script-provided microtasks must be
    // callable, so the object itself is an unambiguous FIFO delivery token.
    pub(super) fn deliver_observer(&mut self, token: &JsValue) -> Option<bool> {
        let observer = self
            .observers
            .iter_mut()
            .find(|o| *token == JsValue::Object(o.id))?;
        if observer.records.is_empty() {
            return Some(true);
        }
        let callback = JsValue::Object(observer.callback);
        let batch = std::mem::take(&mut observer.records);
        let result = self.js_array_from_values(batch).and_then(|records| {
            self.call_value(
                callback,
                token.clone(),
                vec![records, token.clone()],
                &mut 0,
                0,
            )
        });
        Some(matches!(result, Ok(CallOutcome::Value(_))))
    }

    pub(super) fn observe_attribute(&mut self, node: usize, name: &str) -> Result<(), JsError> {
        self.queue_observers(node, Change::Attribute(name))
    }
    pub(super) fn observe_text(&mut self, node: usize) -> Result<(), JsError> {
        self.queue_observers(node, Change::Text)
    }
    pub(super) fn observe_children(
        &mut self,
        parent: usize,
        added: &[usize],
        removed: &[usize],
        before: Option<usize>,
    ) -> Result<(), JsError> {
        self.queue_observers(
            parent,
            Change::Children {
                added,
                removed,
                before,
            },
        )
    }
    pub(super) fn observe_move(
        &mut self,
        parent: usize,
        child: usize,
        reference: Option<usize>,
        removed: &[usize],
    ) -> Result<(), JsError> {
        if self.observers.is_empty() {
            return Ok(());
        }
        if let Some(&old) = self.dom_pending_parents.get(&child) {
            self.observe_children(old, &[], &[child], None)?;
        }
        self.observe_children(parent, &[child], removed, reference)
    }

    fn queue_observers(&mut self, node: usize, change: Change<'_>) -> Result<(), JsError> {
        if self.observers.is_empty() {
            return Ok(());
        }
        let mut path = Vec::new();
        let mut current = Some(node);
        for _ in 0..=256 {
            let Some(n) = current else { break };
            let object = if n == self.dom_document_root.unwrap_or(0) {
                self.dom_document
            } else {
                self.dom_node_objects.get(&n).copied()
            };
            if let Some(id) = object {
                path.push((id, n == node));
            }
            current = self.dom_pending_parents.get(&n).copied();
        }
        if current.is_some() {
            return Err(JsError::execution_limit(
                "observer ancestor budget exceeded",
            ));
        }
        let mut deliveries = Vec::new();
        for (index, observer) in self.observers.iter().enumerate() {
            let mut wants_old = None;
            for (target, options) in &observer.targets {
                if !path
                    .iter()
                    .any(|(id, direct)| id == target && (*direct || options.subtree))
                {
                    continue;
                }
                let old = match change {
                    Change::Attribute(name)
                        if options.attributes
                            && options
                                .filter
                                .as_ref()
                                .is_none_or(|filter| filter.iter().any(|key| key == name)) =>
                    {
                        options.old_attribute
                    }
                    Change::Text if options.text => options.old_text,
                    Change::Children { .. } if options.children => false,
                    _ => continue,
                };
                wants_old = Some(old || wants_old.unwrap_or(false));
            }
            if let Some(old) = wants_old {
                if observer.records.len() >= 256 {
                    return Err(JsError::execution_limit("mutation record budget exceeded"));
                }
                let token = JsValue::Object(observer.id);
                deliveries.push((
                    index,
                    old,
                    (!self.microtasks.contains(&token)).then_some(token),
                ));
            }
        }
        if deliveries.is_empty() {
            return Ok(());
        }
        let additional = deliveries
            .iter()
            .filter(|(_, _, token)| token.is_some())
            .count();
        let outstanding: usize = self.observers.iter().map(|o| o.records.len()).sum();
        if self.microtasks.len() + additional > MAX_PENDING_MICROTASKS
            || self.microtasks_scheduled + additional as u32 > MAX_TOTAL_MICROTASKS
            || outstanding + deliveries.len() > MAX_TOTAL_MICROTASKS as usize
        {
            return Err(JsError::execution_limit(
                "mutation delivery budget exceeded",
            ));
        }
        let target = if node == self.dom_document_root.unwrap_or(0)
            && let Some(document) = self.dom_document
        {
            document
        } else {
            self.dom_any_node_object(node)?
        };
        let (kind, attribute, old) = match change {
            Change::Attribute(name) => (
                "attributes",
                JsValue::String(name.into()),
                self.dom_attributes
                    .get(&node)
                    .and_then(|attrs| attrs.get(name))
                    .cloned(),
            ),
            Change::Text => (
                "characterData",
                JsValue::Null,
                self.dom_text.get(&node).cloned(),
            ),
            Change::Children { .. } => ("childList", JsValue::Null, None),
        };
        let (added, removed, previous, next) = if let Change::Children {
            added,
            removed,
            before,
        } = change
        {
            let siblings = self
                .dom_children
                .get(&node)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let at = removed
                .first()
                .copied()
                .or(before)
                .and_then(|id| siblings.iter().position(|n| *n == id))
                .unwrap_or(siblings.len());
            (
                added,
                removed,
                at.checked_sub(1).and_then(|i| siblings.get(i)).copied(),
                siblings.get(at + removed.len()).copied(),
            )
        } else {
            (&[][..], &[][..], None, None)
        };
        let mut sibling = |n: Option<usize>| {
            n.map(|id| self.dom_any_node_object(id).map(JsValue::Object))
                .transpose()
                .map(|value| value.unwrap_or(JsValue::Null))
        };
        let previous = sibling(previous)?;
        let next = sibling(next)?;
        for (index, wants_old, token) in deliveries {
            let old_value = if wants_old {
                old.clone().map(JsValue::String).unwrap_or(JsValue::Null)
            } else {
                JsValue::Null
            };
            let added = self.static_node_list(added.to_vec())?;
            let removed = self.static_node_list(removed.to_vec())?;
            let record = self.allocate_object(
                ObjectKind::Ordinary,
                Some(self.object_prototype),
                HashMap::from([
                    ("type".into(), JsValue::String(kind.into())),
                    ("target".into(), JsValue::Object(target)),
                    ("addedNodes".into(), JsValue::Object(added)),
                    ("removedNodes".into(), JsValue::Object(removed)),
                    ("previousSibling".into(), previous.clone()),
                    ("nextSibling".into(), next.clone()),
                    ("attributeName".into(), attribute.clone()),
                    ("attributeNamespace".into(), JsValue::Null),
                    ("oldValue".into(), old_value),
                ]),
            )?;
            self.observers[index].records.push(JsValue::Object(record));
            if let Some(token) = token {
                self.microtasks.push_back(token);
                self.microtasks_scheduled += 1;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn vm() -> JsRuntime {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm
    }

    #[test]
    fn observer_batches_child_and_filtered_attribute_records_in_fifo_order() {
        let mut vm = vm();
        vm.eval_script(r#"
            var root=document.createElement('main'), a=document.createElement('a'), f=new DocumentFragment();
            var log='', good=false, b=new Text('b');
            f.append(a,b);
            var observer=new MutationObserver(function(records,who){
                var r=records[0];
                log+='O';
                good=this===observer && who===observer && records.length===4 &&
                    r.type==='childList' && r.target===root && r.addedNodes.length===2 &&
                    r.addedNodes.item(0)===a && r.addedNodes[1]===b && r.removedNodes.length===0 &&
                    records[1].type==='attributes' && records[1].target===a &&
                    records[1].attributeName==='role' && records[1].oldValue===null &&
                    records[2].oldValue==='one' && records[3].removedNodes[0]===a &&
                    records[3].nextSibling===b;
            });
            observer.observe(root,{childList:true,subtree:true,attributeFilter:['role'],attributeOldValue:true});
            queueMicrotask(function(){log+='A';});
            root.appendChild(f);
            a.setAttribute('role','one');a.setAttribute('other','ignore');a.removeAttribute('role');
            root.removeChild(a);
            queueMicrotask(function(){log+='B';});
            log+='S';
        "#).unwrap();
        assert_eq!(vm.global("log"), Some(&JsValue::String("SAOB".into())));
        assert_eq!(vm.global("good"), Some(&JsValue::Boolean(true)));
    }

    #[test]
    fn observe_character_data_take_records_disconnect_and_reentry() {
        let mut vm = vm();
        vm.eval_script(r#"
            var target=document.createTextNode('first'),log='';
            var o=new MutationObserver(function(records){
                log+=records[0].oldValue;
                if(target.data==='third')target.data='fourth';
            });
            o.observe(target,{characterDataOldValue:true});
            target.data='second';
            var drained=o.takeRecords();
            var taken=drained.length===1 && drained[0].target===target &&
                drained[0].type==='characterData' && drained[0].oldValue==='first' && o.takeRecords().length===0;
            target.nodeValue='third';
        "#).unwrap();
        assert_eq!(vm.global("taken"), Some(&JsValue::Boolean(true)));
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String("secondthird".into()))
        );
        vm.eval_script("target.data='last'; o.disconnect(); target.data='ignored';")
            .unwrap();
        assert_eq!(
            vm.global("log"),
            Some(&JsValue::String("secondthird".into()))
        );
        for script in [
            "new MutationObserver(1)",
            "MutationObserver(function(){})",
            "o.observe({}, {childList:true})",
            "o.observe(target,{})",
            "o.observe(target,{attributes:false,attributeOldValue:true})",
        ] {
            assert_eq!(
                vm.eval_script(script).unwrap_err().kind,
                JsErrorKind::Type,
                "{script}"
            );
        }
    }

    #[test]
    fn registrations_are_weak_and_pending_records_keep_callbacks_and_targets_alive() {
        let mut vm = vm();
        vm.eval_script("var t=new Text('live'),seen='';(new MutationObserver(function(r){seen=r[0].target.data;})).observe(t,{characterData:true});").unwrap();
        vm.take_dom_operations();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert_eq!(vm.observers.len(), 1);
        let target = vm.global("t").unwrap().clone();
        vm.set_property(&target, "data", JsValue::String("changed".into()))
            .unwrap();
        vm.assign_binding(vm.global_env, "t", JsValue::Null)
            .unwrap();
        vm.take_dom_operations();
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert_eq!(vm.drain_microtasks(), 0);
        assert_eq!(vm.global("seen"), Some(&JsValue::String("changed".into())));
        vm.collect_garbage_with_roots(&[]).unwrap();
        assert!(vm.observers.is_empty());
    }
}
