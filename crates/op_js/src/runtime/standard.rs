//! Ordinary builtins that share the page VM's own objects and call budget.
use super::*;

mod arrays;
mod objects;
mod strings;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Standard {
    Object(&'static str),
    Reflect(&'static str),
    Array(&'static str),
    String(&'static str),
    Number(&'static str),
}
const MAX_ITEMS: usize = 4096;
const MAX_STRING: usize = 65536;

fn arg(args: &[JsValue], i: usize) -> JsValue {
    args.get(i).cloned().unwrap_or(JsValue::Undefined)
}
fn nullish(v: &JsValue) -> bool {
    matches!(v, JsValue::Null | JsValue::Undefined)
}
fn int(args: &[JsValue], i: usize, default: i64) -> i64 {
    match args.get(i) {
        None | Some(JsValue::Undefined) => default,
        Some(v) => v.to_number() as i64,
    }
}
fn relative(pos: i64, length: usize) -> usize {
    if pos < 0 {
        pos.saturating_add(length as i64).max(0) as usize
    } else {
        (pos as usize).min(length)
    }
}
fn check_length(len: usize) -> Result<(), JsError> {
    if len > MAX_ITEMS {
        return Err(JsError::execution_limit("collection length limit exceeded"));
    }
    Ok(())
}
fn check_text(len: usize) -> Result<(), JsError> {
    if len > MAX_STRING {
        return Err(JsError::execution_limit("string length limit exceeded"));
    }
    Ok(())
}
fn put(text: &mut String, item: &str) -> Result<(), JsError> {
    check_text(text.len().saturating_add(item.len()))?;
    text.push_str(item);
    Ok(())
}

impl JsRuntime {
    pub(super) fn install_library(&mut self) -> Result<(), JsError> {
        for (root, proto, methods) in [
            (
                "Object",
                false,
                &[
                    ("preventExtensions", 1),
                    ("isExtensible", 1),
                    ("freeze", 1),
                    ("isFrozen", 1),
                    ("seal", 1),
                    ("isSealed", 1),
                    ("getOwnPropertySymbols", 1),
                    ("keys", 1),
                    ("values", 1),
                    ("entries", 1),
                    ("fromEntries", 1),
                    ("assign", 2),
                    ("getPrototypeOf", 1),
                    ("setPrototypeOf", 2),
                    ("getOwnPropertyNames", 1),
                    ("defineProperties", 2),
                    ("getOwnPropertyDescriptors", 1),
                ][..],
            ),
            (
                "Object",
                true,
                &[("propertyIsEnumerable", 1), ("isPrototypeOf", 1)][..],
            ),
            ("Array", false, &[("from", 1)][..]),
            (
                "Array",
                true,
                &[
                    ("join", 1),
                    ("toString", 0),
                    ("at", 1),
                    ("some", 1),
                    ("every", 1),
                    ("find", 1),
                    ("findIndex", 1),
                    ("findLast", 1),
                    ("findLastIndex", 1),
                    ("reduce", 1),
                    ("reduceRight", 1),
                    ("reverse", 0),
                    ("fill", 1),
                    ("flat", 0),
                    ("flatMap", 1),
                    ("lastIndexOf", 1),
                    ("toReversed", 0),
                    ("with", 2),
                ][..],
            ),
            (
                "String",
                true,
                &[
                    ("at", 1),
                    ("charCodeAt", 1),
                    ("codePointAt", 1),
                    ("slice", 2),
                    ("substring", 2),
                    ("substr", 2),
                    ("toLowerCase", 0),
                    ("toUpperCase", 0),
                    ("trim", 0),
                    ("trimStart", 0),
                    ("trimEnd", 0),
                    ("startsWith", 1),
                    ("endsWith", 1),
                    ("lastIndexOf", 1),
                    ("repeat", 1),
                    ("padStart", 1),
                    ("padEnd", 1),
                    ("replaceAll", 2),
                    ("search", 1),
                ][..],
            ),
            (
                "String",
                false,
                &[("fromCharCode", 1), ("fromCodePoint", 1), ("raw", 1)][..],
            ),
            (
                "Number",
                false,
                &[
                    ("isInteger", 1),
                    ("isSafeInteger", 1),
                    ("parseInt", 2),
                    ("parseFloat", 1),
                ][..],
            ),
            (
                "Number",
                true,
                &[
                    ("toString", 1),
                    ("toFixed", 1),
                    ("toExponential", 1),
                    ("toPrecision", 1),
                ][..],
            ),
        ] {
            let Some(JsValue::Object(constructor)) = self.global(root).cloned() else {
                return Err(JsError::type_error("missing standard constructor"));
            };
            let owner = if proto {
                let JsValue::Object(id) = self.get_object_property(constructor, "prototype")?
                else {
                    return Err(JsError::type_error("missing standard prototype"));
                };
                id
            } else {
                constructor
            };
            if proto && matches!(root, "Object" | "Array") {
                self.object_mut(owner)?
                    .properties
                    .insert("constructor".into(), JsValue::Object(constructor));
                self.set_property_attributes(
                    owner,
                    PropertyKey::Name("constructor".into()),
                    PropertyAttributes {
                        enumerable: false,
                        ..Default::default()
                    },
                )?;
            }
            for &(name, arity) in methods {
                let op = match root {
                    "Array" => Standard::Array(name),
                    "Object" => Standard::Object(name),
                    "String" => Standard::String(name),
                    _ => Standard::Number(name),
                };
                let method = self.allocate_lifecycle_method(name, BuiltinFunction::Standard(op))?;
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
                if matches!(name, "parseInt" | "parseFloat") {
                    self.install_global_binding(
                        name,
                        JsValue::Object(method),
                        true,
                        VariableKind::Var,
                    );
                }
            }
        }
        self.install_reflect()?;
        let Some(JsValue::Object(number)) = self.global("Number").cloned() else {
            unreachable!()
        };
        for (name, value) in [
            ("EPSILON", f64::EPSILON),
            ("MAX_SAFE_INTEGER", 9007199254740991.),
            ("MIN_SAFE_INTEGER", -9007199254740991.),
            ("MAX_VALUE", f64::MAX),
            ("MIN_VALUE", f64::from_bits(1)),
            ("POSITIVE_INFINITY", f64::INFINITY),
            ("NEGATIVE_INFINITY", f64::NEG_INFINITY),
            ("NaN", f64::NAN),
        ] {
            self.object_mut(number)?
                .properties
                .insert(name.into(), JsValue::Number(value));
            self.set_property_attributes(
                number,
                PropertyKey::Name(name.into()),
                PropertyAttributes {
                    writable: false,
                    enumerable: false,
                    configurable: false,
                },
            )?;
        }
        Ok(())
    }

    pub(super) fn call_library(
        &mut self,
        which: Standard,
        receiver: JsValue,
        args: Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        if let Standard::Object(op @ ("keys" | "getOwnPropertyNames")) = which
            && let Some(JsValue::Object(id)) = args.first()
            && matches!(self.object(*id)?.kind, ObjectKind::Proxy(_))
        {
            return self.proxy_names(*id, op != "keys", false, steps, depth);
        }
        Ok(CallOutcome::Value(match which {
            Standard::Reflect(op) => return self.reflect(op, &args, steps, depth),
            Standard::Object("assign") => return self.assign_sources(&args, steps, depth),
            Standard::Object(
                op @ ("freeze" | "seal" | "preventExtensions" | "isExtensible" | "isSealed"
                | "isFrozen"),
            ) => self.integrity(op, arg(&args, 0))?,
            Standard::Object(op) => self.object_method(op, receiver, &args)?,
            Standard::Array(op) => return self.array_method(op, receiver, &args, steps, depth),
            Standard::String(op) => self.string_method(op, receiver, &args)?,
            Standard::Number(op) => self.number_method(op, receiver, &args)?,
        }))
    }

    // Ordinary named properties follow creation order. Array indices always
    // precede them. Host-created properties without creation data use a stable
    // fallback order independent of the Rust hash seed.
    pub(super) fn own_names(&self, value: &JsValue, all: bool) -> Result<Vec<String>, JsError> {
        match value {
            JsValue::Object(id) => {
                let object = self.object(*id)?;
                check_length(
                    object
                        .properties
                        .len()
                        .saturating_sub(usize::from(object.kind == ObjectKind::Array)),
                )?;
                let mut keys = Vec::new();
                for name in object.properties.keys() {
                    if all
                        || self
                            .own_property_attributes(*id, &PropertyKey::Name(name.clone()))?
                            .enumerable
                    {
                        keys.push(name.clone());
                    }
                }
                let order = self.key_order.get(id);
                keys.sort_by_cached_key(|k| {
                    if let Some(i) = array_index(k) {
                        (0, i as usize, String::new())
                    } else if let Some(index) = order.and_then(|m| m.get(k)) {
                        (1, *index, String::new())
                    } else {
                        (2, 0, k.clone())
                    }
                });
                Ok(keys)
            }
            JsValue::String(s) => {
                let n = s.encode_utf16().count();
                check_length(n)?;
                let mut keys = (0..n).map(|i| i.to_string()).collect::<Vec<_>>();
                if all {
                    keys.push("length".into());
                }
                Ok(keys)
            }
            v if nullish(v) => Err(JsError::type_error("cannot enumerate null or undefined")),
            _ => Ok(Vec::new()),
        }
    }

    pub(super) fn note_key(&mut self, id: ObjectId, name: &str) {
        if array_index(name).is_some() {
            return;
        }
        let keys = self.key_order.entry(id).or_default();
        if keys.len() < MAX_ITEMS && !keys.contains_key(name) {
            self.key_serial = self.key_serial.saturating_add(1);
            keys.insert(name.into(), self.key_serial);
        }
    }

    fn object_method(
        &mut self,
        op: &str,
        receiver: JsValue,
        args: &[JsValue],
    ) -> Result<JsValue, JsError> {
        let target = arg(args, 0);
        if op == "isPrototypeOf" {
            let (JsValue::Object(base), JsValue::Object(id)) = (receiver, target) else {
                return Ok(JsValue::Boolean(false));
            };
            return Ok(JsValue::Boolean(
                if let Some(p) = self.object(id)?.prototype {
                    self.prototype_chain_contains(p, base)?
                } else {
                    false
                },
            ));
        }
        if op == "propertyIsEnumerable" {
            if !self.has_own_property(&receiver, target.clone())? {
                return Ok(JsValue::Boolean(false));
            }
            let JsValue::Object(id) = receiver else {
                return Ok(JsValue::Boolean(target.to_js_string() != "length"));
            };
            let prop = match target {
                JsValue::Symbol(s) => PropertyKey::Symbol(s.id),
                _ => PropertyKey::Name(target.to_js_string()),
            };
            return Ok(JsValue::Boolean(
                self.own_property_attributes(id, &prop)?.enumerable,
            ));
        }
        if matches!(
            op,
            "keys" | "values" | "entries" | "getOwnPropertyNames" | "getOwnPropertyDescriptors"
        ) {
            let keys = self.own_names(&target, op.starts_with("getOwn"))?;
            if op == "getOwnPropertyDescriptors" {
                let out = self.allocate_object(
                    ObjectKind::Ordinary,
                    Some(self.object_prototype),
                    HashMap::new(),
                )?;
                for name in keys {
                    let CallOutcome::Value(value) = self.call_builtin(
                        BuiltinFunction::ObjectGetOwnPropertyDescriptor,
                        JsValue::Undefined,
                        vec![target.clone(), JsValue::String(name.clone())],
                    )?
                    else {
                        return Err(JsError::type_error("invalid descriptor"));
                    };
                    self.define_literal_property(
                        out,
                        PropertyKey::Name(name),
                        value,
                        ObjectPropertyKind::Data,
                    )?;
                }
                return Ok(JsValue::Object(out));
            }
            let mut list = Vec::new();
            for name in keys {
                let item = match op {
                    "keys" | "getOwnPropertyNames" => JsValue::String(name),
                    "values" => self.get_property(&target, &name)?,
                    _ => {
                        let value = self.get_property(&target, &name)?;
                        self.js_array_from_values(vec![JsValue::String(name), value])?
                    }
                };
                list.push(item);
            }
            return self.js_array_from_values(list);
        }
        if op == "fromEntries" {
            let entries = self.iterable_snapshot(&target)?;
            let out = self.allocate_object(
                ObjectKind::Ordinary,
                Some(self.object_prototype),
                HashMap::new(),
            )?;
            for pair in entries {
                if !matches!(pair, JsValue::Object(_)) {
                    return Err(JsError::type_error("expected entry object"));
                }
                let name = self.get_property(&pair, "0")?;
                let value = self.get_property(&pair, "1")?;
                let key = match name {
                    JsValue::Symbol(s) => PropertyKey::Symbol(s.id),
                    _ => PropertyKey::Name(name.to_js_string()),
                };
                self.define_literal_property(out, key, value, ObjectPropertyKind::Data)?;
            }
            return Ok(JsValue::Object(out));
        }
        let JsValue::Object(id) = target else {
            return Err(JsError::type_error("expected an object"));
        };
        match op {
            "getOwnPropertySymbols" => {
                let keys = self.symbol_keys(id)?;
                return self.js_array_from_values(keys);
            }
            "getPrototypeOf" => {
                return Ok(self
                    .object(id)?
                    .prototype
                    .map_or(JsValue::Null, JsValue::Object));
            }
            "setPrototypeOf" => {
                let proto = match arg(args, 1) {
                    JsValue::Null => None,
                    JsValue::Object(value) => Some(value),
                    _ => return Err(JsError::type_error("invalid prototype")),
                };
                if !self.object(id)?.extensible && self.object(id)?.prototype != proto {
                    return Err(JsError::type_error("cannot change prototype"));
                }
                if proto.is_some_and(|p| self.prototype_chain_contains(p, id).unwrap_or(true))
                    || matches!(self.object(id)?.kind, ObjectKind::ModuleNamespace(_))
                {
                    return Err(JsError::type_error("invalid prototype change"));
                }
                self.object_mut(id)?.prototype = proto;
            }
            "defineProperties" => {
                let descriptors = arg(args, 1);
                for name in self.own_names(&descriptors, false)? {
                    let desc = self.get_property(&descriptors, &name)?;
                    self.define_property_builtin(&[target.clone(), JsValue::String(name), desc])?;
                }
            }
            _ => unreachable!(),
        }
        Ok(target)
    }
}
