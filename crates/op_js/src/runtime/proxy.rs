//! Page-local proxy references. Revocation clears both GC edges, while a
//! callable proxy retains its callable brand even after losing its target.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Op {
    Construct,
    Revocable,
    Revoke,
    Invoke,
}

impl JsRuntime {
    pub(super) fn install_proxy(&mut self) -> Result<(), JsError> {
        let ctor =
            self.allocate_lifecycle_method("Proxy", BuiltinFunction::Proxy(Op::Construct))?;
        let revocable =
            self.allocate_lifecycle_method("revocable", BuiltinFunction::Proxy(Op::Revocable))?;
        self.object_mut(ctor)?
            .properties
            .insert("revocable".into(), JsValue::Object(revocable));
        self.install_global_binding("Proxy", JsValue::Object(ctor), true, VariableKind::Var);
        Ok(())
    }

    pub(super) fn make_proxy(
        &mut self,
        args: &[JsValue],
        revocable: bool,
    ) -> Result<CallOutcome, JsError> {
        let [JsValue::Object(target), JsValue::Object(handler), ..] = args else {
            return Err(JsError::type_error("Proxy needs a target and a handler"));
        };
        let proto = self.object(*target)?.prototype;
        let function = self
            .object(*target)?
            .function
            .as_ref()
            .map(|_| FunctionObject {
                implementation: FunctionImplementation::Builtin(BuiltinFunction::Proxy(Op::Invoke)),
            });
        let proxy = self.allocate_object_with_function(
            ObjectKind::Proxy(Some((*target, *handler))),
            proto,
            HashMap::new(),
            function,
        )?;
        let result = if revocable {
            let revoke = self.allocate_lifecycle_method("", BuiltinFunction::Proxy(Op::Revoke))?;
            self.object_mut(revoke)?.kind = ObjectKind::Revoker(Some(proxy));
            self.allocate_object(
                ObjectKind::Ordinary,
                Some(self.object_prototype),
                HashMap::from([
                    ("proxy".into(), JsValue::Object(proxy)),
                    ("revoke".into(), JsValue::Object(revoke)),
                ]),
            )?
        } else {
            proxy
        };
        Ok(CallOutcome::Value(JsValue::Object(result)))
    }

    pub(super) fn proxy_pair(&self, id: ObjectId) -> Result<(ObjectId, ObjectId), JsError> {
        if let ObjectKind::Proxy(Some(pair)) = self.object(id)?.kind {
            Ok(pair)
        } else {
            Err(JsError::type_error("proxy has been revoked"))
        }
    }

    pub(super) fn array_target(&self, mut id: ObjectId) -> Result<Option<ObjectId>, JsError> {
        for _ in 0..self.call_depth_budget {
            match self.object(id)?.kind {
                ObjectKind::Proxy(_) => id = self.proxy_pair(id)?.0,
                ObjectKind::Array => return Ok(Some(id)),
                _ => return Ok(None),
            }
        }
        Err(JsError::execution_limit("proxy nesting limit exceeded"))
    }

    pub(super) fn call_proxy(
        &mut self,
        id: ObjectId,
        op: Op,
        receiver: JsValue,
        args: Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        match op {
            Op::Construct => Err(JsError::type_error("Proxy requires new")),
            Op::Revocable => self.make_proxy(&args, true),
            Op::Revoke => {
                if let ObjectKind::Revoker(Some(proxy)) = self.object(id)?.kind {
                    self.object_mut(proxy)?.kind = ObjectKind::Proxy(None);
                    self.object_mut(id)?.kind = ObjectKind::Revoker(None);
                }
                Ok(CallOutcome::Value(JsValue::Undefined))
            }
            Op::Invoke => {
                let list = self.js_array_from_values(args)?;
                self.proxy_op(id, "apply", &[receiver, list], steps, depth)
            }
        }
    }

    /// The caller supplies arguments after the trap's target. A missing trap
    /// forwards to the same ordinary operation as Reflect.
    pub(super) fn proxy_op(
        &mut self,
        id: ObjectId,
        name: &'static str,
        tail: &[JsValue],
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        if depth >= self.call_depth_budget {
            return Err(JsError::execution_limit("proxy trap depth exceeded"));
        }
        let (target, handler) = self.proxy_pair(id)?;
        let handler = JsValue::Object(handler);
        let method = self.get_property(&handler, name)?;
        let mut args = vec![JsValue::Object(target)];
        args.extend_from_slice(tail);
        if matches!(
            name,
            "get"
                | "set"
                | "has"
                | "deleteProperty"
                | "defineProperty"
                | "getOwnPropertyDescriptor"
        ) && !matches!(args[1], JsValue::Symbol(_) | JsValue::String(_))
        {
            args[1] = JsValue::String(args[1].to_js_string());
        }
        if matches!(method, JsValue::Null | JsValue::Undefined) {
            if matches!(name, "set" | "construct") {
                args.pop();
            }
            return self.call_library(
                standard::Standard::Reflect(name),
                JsValue::Undefined,
                args,
                steps,
                depth + 1,
            );
        }
        let result = self.call_value(method, handler, args, steps, depth + 1)?;
        let CallOutcome::Value(value) = result else {
            return Ok(result);
        };
        if name == "construct" && !matches!(value, JsValue::Object(_)) {
            return Err(JsError::type_error("construct trap must return an object"));
        }
        if let Some(key) = tail
            .first()
            .filter(|_| matches!(name, "has" | "deleteProperty" | "set" | "get"))
        {
            let prop = match key {
                JsValue::Symbol(s) => PropertyKey::Symbol(s.id),
                _ => PropertyKey::Name(key.to_js_string()),
            };
            let flags = self.own_property_attributes(target, &prop)?;
            let target_obj = self.object(target)?;
            let stored = match &prop {
                PropertyKey::Name(key) => target_obj.properties.get(key),
                PropertyKey::Symbol(key) => target_obj
                    .symbol_properties
                    .as_ref()
                    .and_then(|m| m.get(key)),
            };
            if let Some(stored) = stored {
                if (name == "has" && !value.is_truthy()
                    || name == "deleteProperty" && value.is_truthy())
                    && (!flags.configurable || !target_obj.extensible)
                {
                    return Err(JsError::type_error(
                        "proxy cannot hide a protected property",
                    ));
                }
                if !flags.configurable
                    && !flags.writable
                    && !(matches!(stored,JsValue::Object(d) if self.object(*d)?.kind==ObjectKind::AccessorDescriptor))
                {
                    let v = if name == "get" {
                        Some(&value)
                    } else if name == "set" && value.is_truthy() {
                        tail.get(1)
                    } else {
                        None
                    };
                    if v.is_some_and(|v|!strict_equal(v,stored)&&!matches!((v,stored),(JsValue::Number(x),JsValue::Number(y)) if x.is_nan()&&y.is_nan())){
                        return Err(JsError::type_error("proxy cannot change an immutable value"));
                    }
                }
            }
        }
        Ok(CallOutcome::Value(
            if matches!(name, "has" | "set" | "deleteProperty" | "defineProperty") {
                JsValue::Boolean(value.is_truthy())
            } else {
                value
            },
        ))
    }

    pub(super) fn proxy_create(
        &mut self,
        target: ObjectId,
        name: String,
        item: JsValue,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let desc = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::from([
                ("value".into(), item),
                ("writable".into(), JsValue::Boolean(true)),
                ("enumerable".into(), JsValue::Boolean(true)),
                ("configurable".into(), JsValue::Boolean(true)),
            ]),
        )?;
        self.proxy_op(
            target,
            "defineProperty",
            &[JsValue::String(name), JsValue::Object(desc)],
            steps,
            depth,
        )
    }
    pub(super) fn proxy_names(
        &mut self,
        id: ObjectId,
        all: bool,
        include_symbols: bool,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let (target, _) = self.proxy_pair(id)?;
        let keys = match self.proxy_op(id, "ownKeys", &[], steps, depth)? {
            CallOutcome::Value(v) => self.iterable_snapshot(&v)?,
            other => return Ok(other),
        };
        let mut names = std::collections::HashSet::new();
        let mut symbols = std::collections::HashSet::new();
        for key in &keys {
            let new = match key {
                JsValue::String(s) => names.insert(s.as_str()),
                JsValue::Symbol(s) => symbols.insert(s.id),
                _ => false,
            };
            if !new {
                return Err(JsError::type_error("bad proxy keys"));
            }
        }
        let object = self.object(target)?;
        for key in object.properties.keys() {
            if !names.contains(key.as_str())
                && (!object.extensible
                    || !self
                        .own_property_attributes(target, &PropertyKey::Name(key.clone()))?
                        .configurable)
            {
                return Err(JsError::type_error("proxy omitted a protected key"));
            }
        }
        let own_symbols = self.symbol_keys(target)?;
        for symbol in &own_symbols {
            if let JsValue::Symbol(s) = symbol
                && !symbols.contains(&s.id)
                && (!object.extensible
                    || !self
                        .own_property_attributes(target, &PropertyKey::Symbol(s.id))?
                        .configurable)
            {
                return Err(JsError::type_error("proxy omitted a protected symbol"));
            }
        }
        if !object.extensible
            && (names.len() != object.properties.len() || symbols.len() != own_symbols.len())
        {
            return Err(JsError::type_error("proxy added a key"));
        }
        let mut out = Vec::new();
        for key in keys {
            if !include_symbols && !matches!(key, JsValue::String(_)) {
                continue;
            }
            if !all {
                match self.proxy_op(
                    id,
                    "getOwnPropertyDescriptor",
                    std::slice::from_ref(&key),
                    steps,
                    depth,
                )? {
                    CallOutcome::Value(JsValue::Undefined) => continue,
                    CallOutcome::Value(d) => {
                        if !self.get_property(&d, "enumerable")?.is_truthy() {
                            continue;
                        }
                    }
                    other => return Ok(other),
                }
            }
            out.push(key);
        }
        Ok(CallOutcome::Value(self.js_array_from_values(out)?))
    }
}
