//! Object integrity and reflection use the same descriptors as ordinary access.
use super::*;

fn property_key(v: &JsValue) -> PropertyKey {
    if let JsValue::Symbol(s) = v {
        PropertyKey::Symbol(s.id)
    } else {
        PropertyKey::Name(v.to_js_string())
    }
}

impl JsRuntime {
    pub(in crate::runtime) fn is_custom_array_constructor(
        &self,
        v: &JsValue,
    ) -> Result<bool, JsError> {
        let mut current = v;
        for _ in 0..self.call_depth_budget {
            let JsValue::Object(id) = current else {
                return Ok(false);
            };
            match self
                .object(*id)?
                .function
                .as_ref()
                .map(|f| &f.implementation)
            {
                Some(FunctionImplementation::User { template, .. }) => {
                    return Ok(!template.is_async && !template.is_arrow && !template.is_method);
                }
                Some(FunctionImplementation::Class { .. }) => return Ok(true),
                Some(FunctionImplementation::Bound { target, .. }) => current = target,
                _ => return Ok(false),
            }
        }
        Err(JsError::execution_limit("bound constructor depth exceeded"))
    }

    pub(in crate::runtime) fn array_of_constructor(
        &mut self,
        ctor: JsValue,
        args: Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        check_length(args.len())?;
        let length = JsValue::Number(args.len() as f64);
        let target = match self.construct_value(ctor, vec![length.clone()], steps, depth + 1)? {
            CallOutcome::Value(JsValue::Object(id)) => id,
            CallOutcome::Thrown(e) => return Ok(CallOutcome::Thrown(e)),
            _ => return Err(JsError::type_error("invalid Array.of constructor result")),
        };
        for (i, item) in args.into_iter().enumerate() {
            let name = i.to_string();
            if matches!(self.object(target)?.kind, ObjectKind::Proxy(_)) {
                match self.proxy_create(target, name, item, steps, depth)? {
                    CallOutcome::Value(JsValue::Boolean(true)) => continue,
                    CallOutcome::Thrown(e) => return Ok(CallOutcome::Thrown(e)),
                    _ => return Err(JsError::type_error("proxy rejected array element")),
                }
            }
            let key = PropertyKey::Name(name.clone());
            let object = self.object(target)?;
            if if object.properties.contains_key(&name) {
                !self.own_property_attributes(target, &key)?.configurable
            } else {
                !object.extensible
            } {
                return Err(JsError::type_error("cannot set array item"));
            }
            self.set_property_attributes(target, key, PropertyAttributes::default())?;
            self.define_literal_property(
                target,
                PropertyKey::Name(name),
                item,
                ObjectPropertyKind::Data,
            )?;
        }
        let receiver = JsValue::Object(target);
        if matches!(self.object(target)?.kind, ObjectKind::Proxy(_)) {
            match self.proxy_op(
                target,
                "set",
                &[JsValue::String("length".into()), length, receiver.clone()],
                steps,
                depth,
            )? {
                CallOutcome::Value(JsValue::Boolean(true)) => (),
                CallOutcome::Thrown(e) => return Ok(CallOutcome::Thrown(e)),
                _ => return Err(JsError::type_error("proxy rejected length")),
            }
        } else if let Some(setter) = self.accessor_at(target, "length", "set")? {
            let setter = setter.ok_or_else(|| JsError::type_error("no length setter"))?;
            if let thrown @ CallOutcome::Thrown(_) =
                self.call_value(setter, receiver.clone(), vec![length], steps, depth + 1)?
            {
                return Ok(thrown);
            }
        } else {
            if !self.can_write(target, &JsValue::String("length".into()))? {
                return Err(JsError::type_error("read-only length"));
            }
            self.set_property(&receiver, "length", length)?;
        }
        Ok(CallOutcome::Value(receiver))
    }

    pub(in crate::runtime) fn symbol_keys(&self, id: ObjectId) -> Result<Vec<JsValue>, JsError> {
        let mut keys = Vec::new();
        if let Some(values) = &self.object(id)?.symbol_properties {
            for id in values.keys() {
                let symbol = JsSymbol {
                    id: *id,
                    description: None,
                };
                if !classes::private_symbol(&symbol) {
                    keys.push(JsValue::Symbol(symbol));
                }
            }
        }
        keys.sort_by_key(|s| match s {
            JsValue::Symbol(sym) => self
                .symbol_order
                .get(&(id, sym.id))
                .copied()
                .unwrap_or_default(),
            _ => 0,
        });
        Ok(keys)
    }

    fn descriptor_value(
        &self,
        id: ObjectId,
        key: &PropertyKey,
    ) -> Result<Option<JsValue>, JsError> {
        let object = self.object(id)?;
        Ok(match key {
            PropertyKey::Name(k) => object.properties.get(k),
            PropertyKey::Symbol(k) => object.symbol_properties.as_ref().and_then(|m| m.get(k)),
        }
        .cloned())
    }

    fn can_write(&self, id: ObjectId, key: &JsValue) -> Result<bool, JsError> {
        let key = property_key(key);
        let mut current = Some(id);
        while let Some(owner) = current {
            if let Some(value) = self.descriptor_value(owner, &key)? {
                if let JsValue::Object(d) = value
                    && self.object(d)?.kind == ObjectKind::AccessorDescriptor
                {
                    return Ok(self.object(d)?.properties.contains_key("set"));
                }
                return Ok((owner == id || self.object(id)?.extensible)
                    && self.own_property_attributes(owner, &key)?.writable);
            }
            current = self.object(owner)?.prototype;
        }
        Ok(self.object(id)?.extensible)
    }

    pub(super) fn integrity(&mut self, op: &str, target: JsValue) -> Result<JsValue, JsError> {
        let query = op.starts_with("is");
        let JsValue::Object(id) = target else {
            return Ok(if query {
                JsValue::Boolean(op != "isExtensible")
            } else {
                target
            });
        };
        if op == "isExtensible" {
            return Ok(JsValue::Boolean(self.object(id)?.extensible));
        }
        if query && self.object(id)?.extensible {
            return Ok(JsValue::Boolean(false));
        }
        if op != "preventExtensions" {
            let freeze = matches!(op, "freeze" | "isFrozen");
            let mut keys = self
                .own_names(&target, true)?
                .into_iter()
                .map(PropertyKey::Name)
                .collect::<Vec<_>>();
            keys.extend(self.symbol_keys(id)?.iter().map(property_key));
            for key in keys {
                let mut flags = self.own_property_attributes(id, &key)?;
                let accessor = matches!(self.descriptor_value(id,&key)?,Some(JsValue::Object(d)) if self.object(d)?.kind==ObjectKind::AccessorDescriptor);
                if query {
                    if flags.configurable || freeze && !accessor && flags.writable {
                        return Ok(JsValue::Boolean(false));
                    }
                } else {
                    flags.configurable = false;
                    if freeze && !accessor {
                        flags.writable = false;
                    }
                    self.set_property_attributes(id, key, flags)?;
                }
            }
        }
        if query {
            return Ok(JsValue::Boolean(true));
        }
        self.object_mut(id)?.extensible = false;
        Ok(target)
    }

    pub(super) fn assign_sources(
        &mut self,
        args: &[JsValue],
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let arg0 = arg(args, 0);
        if nullish(&arg0) {
            return Err(JsError::type_error("Object.assign needs a target"));
        }
        let id = match arg0 {
            JsValue::Object(id) => id,
            other => {
                let name = match other {
                    JsValue::String(_) => "String",
                    JsValue::Boolean(_) => "Boolean",
                    JsValue::BigInt(_) => "BigInt",
                    JsValue::Symbol(_) => "Symbol",
                    _ => "Number",
                };
                let JsValue::Object(boxed) = self.box_primitive(other, name)? else {
                    unreachable!()
                };
                boxed
            }
        };
        let target = JsValue::Object(id);
        let mut total = 0;
        for source in args.iter().skip(1).filter(|v| !nullish(v)) {
            let proxy = match source {
                JsValue::Object(from)
                    if matches!(self.object(*from)?.kind, ObjectKind::Proxy(_)) =>
                {
                    Some(*from)
                }
                _ => None,
            };
            let keys = if let Some(from) = proxy {
                match self.proxy_names(from, false, true, steps, depth)? {
                    CallOutcome::Value(v) => self.iterable_snapshot(&v)?,
                    other => return Ok(other),
                }
            } else {
                let mut keys = self
                    .own_names(source, true)?
                    .into_iter()
                    .map(JsValue::String)
                    .collect::<Vec<_>>();
                if let JsValue::Object(from) = source {
                    keys.extend(self.symbol_keys(*from)?);
                }
                keys
            };
            total += keys.len();
            check_length(total)?;
            for name in keys {
                if proxy.is_none() && !self.has_own_property(source, name.clone())? {
                    continue;
                }
                let getter = if let JsValue::Object(from) = source {
                    let prop = property_key(&name);
                    if !self.own_property_attributes(*from, &prop)?.enumerable {
                        continue;
                    }
                    if let Some(JsValue::Object(d)) = self.descriptor_value(*from, &prop)?
                        && self.object(d)?.kind == ObjectKind::AccessorDescriptor
                    {
                        self.object(d)?.properties.get("get").cloned()
                    } else {
                        None
                    }
                } else if matches!(&name,JsValue::String(s) if s=="length") {
                    continue;
                } else {
                    None
                };
                let item = if let Some(from) = proxy {
                    match self.proxy_op(
                        from,
                        "get",
                        &[name.clone(), source.clone()],
                        steps,
                        depth,
                    )? {
                        CallOutcome::Value(v) => v,
                        thrown => return Ok(thrown),
                    }
                } else if let Some(getter) = getter {
                    match self.call_value(getter, source.clone(), vec![], steps, depth + 1)? {
                        CallOutcome::Value(v) => v,
                        thrown => return Ok(thrown),
                    }
                } else if let JsValue::Symbol(symbol) = &name {
                    self.get_symbol_property(source, symbol)?
                } else {
                    self.get_property(source, &name.to_js_string())?
                };
                if matches!(self.object(id)?.kind, ObjectKind::Proxy(_)) {
                    match self.proxy_op(id, "set", &[name, item, target.clone()], steps, depth)? {
                        CallOutcome::Value(JsValue::Boolean(true)) => continue,
                        CallOutcome::Thrown(e) => return Ok(CallOutcome::Thrown(e)),
                        _ => return Err(JsError::type_error("proxy rejected assignment")),
                    }
                }
                if !self.can_write(id, &name)? {
                    return Err(JsError::type_error("Object.assign cannot write property"));
                }
                if let JsValue::Symbol(symbol) = name {
                    self.set_symbol_property(&target, &symbol, item)?;
                } else {
                    let key = name.to_js_string();
                    if let Some(Some(setter)) = self.accessor_at(id, &key, "set")? {
                        if let thrown @ CallOutcome::Thrown(_) =
                            self.call_value(setter, target.clone(), vec![item], steps, depth + 1)?
                        {
                            return Ok(thrown);
                        }
                    } else {
                        self.set_property(&target, &key, item)?;
                    }
                }
            }
        }
        Ok(CallOutcome::Value(target))
    }

    pub(super) fn install_reflect(&mut self) -> Result<(), JsError> {
        let owner = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::new(),
        )?;
        for (name, arity) in [
            ("get", 2),
            ("set", 3),
            ("has", 2),
            ("ownKeys", 1),
            ("getPrototypeOf", 1),
            ("setPrototypeOf", 2),
            ("getOwnPropertyDescriptor", 2),
            ("defineProperty", 3),
            ("isExtensible", 1),
            ("preventExtensions", 1),
            ("apply", 3),
            ("construct", 2),
            ("deleteProperty", 2),
        ] {
            let method = self.allocate_lifecycle_method(
                name,
                BuiltinFunction::Standard(Standard::Reflect(name)),
            )?;
            self.object_mut(method)?
                .properties
                .insert("length".into(), JsValue::Number(f64::from(arity)));
            self.object_mut(owner)?
                .properties
                .insert(name.into(), JsValue::Object(method));
            self.set_property_attributes(
                owner,
                PropertyKey::Name(name.into()),
                PropertyAttributes {
                    enumerable: false,
                    ..Default::default()
                },
            )?;
        }
        self.install_global_binding("Reflect", JsValue::Object(owner), true, VariableKind::Var);
        Ok(())
    }

    pub(super) fn reflect(
        &mut self,
        op: &'static str,
        args: &[JsValue],
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let target = arg(args, 0);
        let JsValue::Object(id) = target else {
            return Err(JsError::type_error("Reflect target must be an object"));
        };
        let key = arg(args, 1);
        if matches!(self.object(id)?.kind, ObjectKind::Proxy(_)) {
            return match op {
                "get" => self.proxy_op(
                    id,
                    op,
                    &[key, args.get(2).cloned().unwrap_or(target)],
                    steps,
                    depth,
                ),
                "set" => self.proxy_op(
                    id,
                    op,
                    &[key, arg(args, 2), args.get(3).cloned().unwrap_or(target)],
                    steps,
                    depth,
                ),
                "has" | "getOwnPropertyDescriptor" | "deleteProperty" => {
                    self.proxy_op(id, op, &[key], steps, depth)
                }
                "defineProperty" | "apply" => {
                    self.proxy_op(id, op, &[key, arg(args, 2)], steps, depth)
                }
                "construct" => self.proxy_op(
                    id,
                    op,
                    &[key, args.get(2).cloned().unwrap_or(target)],
                    steps,
                    depth,
                ),
                "ownKeys" => self.proxy_names(id, true, true, steps, depth),
                _ => Err(JsError::type_error("unsupported proxy trap")),
            };
        }
        let result = match op {
            "get" => {
                let receiver = args.get(2).cloned().unwrap_or(target.clone());
                if let JsValue::Symbol(s) = key {
                    self.get_symbol_property(&target, &s)?
                } else if let Some(Some(getter)) =
                    self.accessor_at(id, &key.to_js_string(), "get")?
                {
                    return self.call_value(getter, receiver, vec![], steps, depth + 1);
                } else {
                    self.get_property(&target, &key.to_js_string())?
                }
            }
            "has" => JsValue::Boolean(if let JsValue::Symbol(s) = key {
                self.has_symbol_property(id, &s)?
            } else {
                self.has_property(id, &key.to_js_string())?
            }),
            "set" => {
                if !self.can_write(id, &key)? {
                    JsValue::Boolean(false)
                } else {
                    let receiver = args.get(3).cloned().unwrap_or(target.clone());
                    let value = arg(args, 2);
                    if let JsValue::Symbol(s) = key {
                        self.set_symbol_property(&receiver, &s, value)?;
                    } else if let Some(Some(setter)) =
                        self.accessor_at(id, &key.to_js_string(), "set")?
                    {
                        if let thrown @ CallOutcome::Thrown(_) =
                            self.call_value(setter, receiver, vec![value], steps, depth + 1)?
                        {
                            return Ok(thrown);
                        }
                    } else {
                        self.set_property(&receiver, &key.to_js_string(), value)?;
                    }
                    JsValue::Boolean(true)
                }
            }
            "deleteProperty" => {
                let prop = property_key(&key);
                if !self.own_property_attributes(id, &prop)?.configurable {
                    JsValue::Boolean(false)
                } else if !matches!(
                    self.object(id)?.kind,
                    ObjectKind::Array
                        | ObjectKind::Ordinary
                        | ObjectKind::Function
                        | ObjectKind::Arguments
                ) {
                    return Err(JsError::type_error("unsupported host property deletion"));
                } else {
                    match &prop {
                        PropertyKey::Name(k) => {
                            self.object_mut(id)?.properties.remove(k);
                            if let Some(order) = self.key_order.get_mut(&id) {
                                order.remove(k);
                            }
                        }
                        PropertyKey::Symbol(k) => {
                            if let Some(m) = &mut self.object_mut(id)?.symbol_properties {
                                m.remove(k);
                            }
                        }
                    }
                    self.set_property_attributes(id, prop, PropertyAttributes::default())?;
                    JsValue::Boolean(true)
                }
            }
            "ownKeys" => {
                let mut keys = self
                    .own_names(&target, true)?
                    .into_iter()
                    .map(JsValue::String)
                    .collect::<Vec<_>>();
                keys.extend(self.symbol_keys(id)?);
                self.js_array_from_values(keys)?
            }
            "getOwnPropertyDescriptor" => {
                return self.call_builtin(
                    BuiltinFunction::ObjectGetOwnPropertyDescriptor,
                    JsValue::Undefined,
                    args.to_vec(),
                );
            }
            "getPrototypeOf" => self.object_method(op, JsValue::Undefined, args)?,
            "setPrototypeOf" | "defineProperty" => {
                let out = if op == "defineProperty" {
                    self.define_property_builtin(args)
                } else {
                    self.object_method(op, JsValue::Undefined, args)
                };
                match out {
                    Ok(_) => JsValue::Boolean(true),
                    Err(e) if e.kind == JsErrorKind::Type => JsValue::Boolean(false),
                    Err(e) => return Err(e),
                }
            }
            "isExtensible" => self.integrity(op, target)?,
            "preventExtensions" => {
                self.integrity(op, target)?;
                JsValue::Boolean(true)
            }
            "apply" | "construct" => {
                let list = arg(args, if op == "apply" { 2 } else { 1 });
                if !matches!(list, JsValue::Object(_)) {
                    return Err(JsError::type_error("expected argument list"));
                }
                let len = self.get_property(&list, "length")?.to_number() as usize;
                check_length(len)?;
                let mut params = Vec::new();
                for i in 0..len {
                    params.push(self.get_property(&list, &i.to_string())?);
                }
                if op == "apply" {
                    return self.call_value(target, key, params, steps, depth + 1);
                }
                if args.get(2).is_some_and(|new| new != &target) {
                    return Err(JsError::type_error("alternate newTarget is unsupported"));
                }
                return self.construct_value(target, params, steps, depth + 1);
            }
            _ => unreachable!(),
        };
        Ok(CallOutcome::Value(result))
    }
}
