//! JSON callbacks execute in the caller's VM with the same step counter.
//! Accumulate one bounded output string, never a tree of partial strings.
use super::*;
use crate::json::{MAX_BYTES, MAX_DEPTH, MAX_ELEMENTS, quote};

const NESTED_CALL_DEPTH: usize = 8;

enum JsonError {
    Runtime(JsError),
    Thrown(JsValue),
}

impl From<JsError> for JsonError {
    fn from(error: JsError) -> Self {
        Self::Runtime(error)
    }
}

type JsonResult<T> = Result<T, JsonError>;

struct Walk<'a> {
    vm: &'a mut JsRuntime,
    steps: &'a mut usize,
    call_depth: usize,
    callback: Option<JsValue>,
    keys: Option<Arc<[String]>>,
    gap: String,
    output: String,
    ancestors: Vec<ObjectId>,
    remaining: usize,
}

impl JsRuntime {
    pub(super) fn call_json(
        &mut self,
        op: BuiltinFunction,
        args: Vec<JsValue>,
        steps: &mut usize,
        call_depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let parent_depth = self.active_json_depth;
        let depth = parent_depth
            + if parent_depth == 0 {
                1
            } else {
                NESTED_CALL_DEPTH
            };
        if depth > MAX_DEPTH {
            return Err(JsError::execution_limit(
                "nested JSON callback budget exceeded",
            ));
        }
        let mut walk = Walk {
            vm: self,
            steps,
            call_depth,
            callback: None,
            keys: None,
            gap: String::new(),
            output: String::new(),
            ancestors: Vec::new(),
            remaining: MAX_ELEMENTS,
        };
        let mut args = args.into_iter();
        let input = args.next().unwrap_or(JsValue::Undefined);
        let callback = args.next().unwrap_or(JsValue::Undefined);
        if walk.callable(&callback)? {
            walk.callback = Some(callback.clone());
        }
        // A hook can call JSON recursively even before the first container
        // (e.g. root toJSON). Reserve room for its VM call frames too.
        walk.vm.active_json_depth = depth;
        let result = if op == BuiltinFunction::JsonParse {
            walk.parse(input)
        } else {
            walk.stringify(input, callback, args.next().unwrap_or(JsValue::Undefined))
        };
        self.active_json_depth = parent_depth;
        match result {
            Ok(value) => Ok(CallOutcome::Value(value)),
            Err(JsonError::Thrown(value)) => Ok(CallOutcome::Thrown(value)),
            Err(JsonError::Runtime(error)) => Err(error),
        }
    }
}

fn outcome(result: Result<CallOutcome, JsError>) -> JsonResult<JsValue> {
    match result? {
        CallOutcome::Value(value) => Ok(value),
        CallOutcome::Thrown(value) => Err(JsonError::Thrown(value)),
    }
}

fn text(value: JsValue) -> JsonResult<String> {
    match value {
        JsValue::String(value) => Ok(value),
        JsValue::Number(0.0) => Ok("0".into()),
        JsValue::Symbol(_) => {
            Err(JsError::type_error("cannot convert a symbol to a string").into())
        }
        _ => Ok(value.to_js_string()),
    }
}

impl Walk<'_> {
    fn callable(&self, value: &JsValue) -> Result<bool, JsError> {
        Ok(matches!(value, JsValue::Object(id) if self.vm.object(*id)?.function.is_some()))
    }

    fn get(&mut self, holder: ObjectId, key: &str) -> JsonResult<JsValue> {
        let receiver = JsValue::Object(holder);
        if matches!(self.vm.object(holder)?.kind, ObjectKind::Proxy(_)) {
            return outcome(self.vm.proxy_op(
                holder,
                "get",
                &[JsValue::String(key.into()), receiver],
                self.steps,
                self.call_depth,
            ));
        }
        match self.vm.accessor_at(holder, key, "get")? {
            Some(Some(getter)) => outcome(self.vm.call_value(
                getter,
                receiver,
                Vec::new(),
                self.steps,
                self.call_depth + 1,
            )),
            Some(None) => Ok(JsValue::Undefined),
            None => Ok(self.vm.get_property(&receiver, key)?),
        }
    }

    fn list_length(&mut self, id: ObjectId) -> JsonResult<usize> {
        let len = if self.vm.object(id)?.kind == ObjectKind::Array {
            self.vm.array_length(id)?
        } else {
            let value = self.get(id, "length")?;
            let n = outcome(
                self.vm
                    .coerce_to_primitive(value, self.steps, self.call_depth),
            )?;
            if matches!(n, JsValue::Symbol(_)) {
                return Err(JsError::type_error("invalid JSON array length").into());
            }
            n.to_number() as usize
        };
        if len > MAX_ELEMENTS {
            return Err(JsError::execution_limit("JSON array length budget exceeded").into());
        }
        Ok(len)
    }
    fn named_keys(&mut self, id: ObjectId) -> JsonResult<Vec<String>> {
        if matches!(self.vm.object(id)?.kind, ObjectKind::Proxy(_)) {
            let names =
                outcome(
                    self.vm
                        .proxy_names(id, false, false, self.steps, self.call_depth),
                )?;
            Ok(self
                .vm
                .iterable_snapshot(&names)?
                .into_iter()
                .map(|n| n.to_js_string())
                .collect())
        } else {
            Ok(self.vm.own_names(&JsValue::Object(id), false)?)
        }
    }

    fn wrap(&mut self, value: JsValue) -> JsonResult<ObjectId> {
        Ok(self.vm.allocate_object(
            ObjectKind::Ordinary,
            Some(self.vm.object_prototype),
            HashMap::from([(String::new(), value)]),
        )?)
    }

    fn callback(&mut self, holder: ObjectId, key: &str, value: JsValue) -> JsonResult<JsValue> {
        let Some(callback) = &self.callback else {
            return Ok(value);
        };
        outcome(self.vm.call_value(
            callback.clone(),
            JsValue::Object(holder),
            vec![JsValue::String(key.into()), value],
            self.steps,
            self.call_depth + 1,
        ))
    }

    fn enter(&mut self, id: ObjectId) -> JsonResult<()> {
        if self.vm.active_json_depth > MAX_DEPTH {
            return Err(JsError::execution_limit("JSON nesting budget exceeded").into());
        }
        if self.ancestors.contains(&id) {
            return Err(JsError::type_error("Converting circular structure to JSON").into());
        }
        self.ancestors.push(id);
        self.vm.active_json_depth += 1;
        Ok(())
    }

    fn leave(&mut self) {
        self.ancestors.pop();
        self.vm.active_json_depth -= 1;
    }

    fn charge_steps(&mut self, count: usize) -> JsonResult<()> {
        *self.steps = self.steps.saturating_add(count);
        if *self.steps > self.vm.instruction_budget {
            return Err(JsError::execution_limit("JSON instruction budget exceeded").into());
        }
        Ok(())
    }

    fn charge(&mut self, count: usize) -> JsonResult<()> {
        self.charge_steps(count)?;
        if count > self.remaining {
            return Err(JsError::execution_limit("JSON traversal budget exceeded").into());
        }
        self.remaining -= count;
        Ok(())
    }

    fn parse(&mut self, input: JsValue) -> JsonResult<JsValue> {
        let source = text(outcome(self.vm.coerce_with_methods(
            input,
            ["toString", "valueOf"],
            self.steps,
            self.call_depth,
        ))?)?;
        self.charge_steps(source.len().min(MAX_BYTES).div_ceil(64))?;
        let json = match crate::json::parse(&source) {
            Ok(json) => json,
            Err(message) => {
                let error = self.vm.allocate_error_object(
                    "SyntaxError",
                    &message,
                    self.vm.syntax_error_prototype,
                )?;
                return Err(JsonError::Thrown(JsValue::Object(error)));
            }
        };
        let value = self.vm.json_to_value(json, 0)?;
        if self.callback.is_none() {
            return Ok(value);
        }
        let wrapper = self.wrap(value)?;
        self.revive(wrapper, "")
    }

    fn revive(&mut self, holder: ObjectId, key: &str) -> JsonResult<JsValue> {
        let value = self.get(holder, key)?;
        if let JsValue::Object(id) = value
            && matches!(
                self.vm.object(id)?.kind,
                ObjectKind::Array | ObjectKind::Ordinary | ObjectKind::Proxy(_)
            )
        {
            self.enter(id)?;
            let keys = if self.vm.array_target(id)?.is_some() {
                (0..self.list_length(id)?).map(|i| i.to_string()).collect()
            } else {
                self.named_keys(id)?
            };
            self.charge(keys.len())?;
            for name in keys {
                let child = self.revive(id, &name)?;
                if matches!(self.vm.object(id)?.kind, ObjectKind::Proxy(_)) {
                    if matches!(child, JsValue::Undefined) {
                        outcome(self.vm.proxy_op(
                            id,
                            "deleteProperty",
                            &[JsValue::String(name)],
                            self.steps,
                            self.call_depth,
                        ))?;
                    } else {
                        outcome(self.vm.proxy_create(
                            id,
                            name,
                            child,
                            self.steps,
                            self.call_depth,
                        ))?;
                    }
                    continue;
                }
                let property = PropertyKey::Name(name.clone());
                if !self.vm.own_property_attributes(id, &property)?.configurable {
                    continue;
                }
                self.vm
                    .set_property_attributes(id, property, PropertyAttributes::default())?;
                if matches!(child, JsValue::Undefined) {
                    if let Some(keys) = self.vm.key_order.get_mut(&id) {
                        keys.remove(&name);
                    }
                    self.vm.object_mut(id)?.properties.remove(&name);
                } else {
                    self.vm.note_key(id, &name);
                    self.vm.object_mut(id)?.properties.insert(name, child);
                }
            }
            self.leave();
        }
        self.callback(holder, key, value)
    }

    fn unbox(&mut self, value: JsValue) -> JsonResult<JsValue> {
        let JsValue::Object(id) = value else {
            return Ok(value);
        };
        match self.vm.boxed_values.get(&id) {
            Some(JsValue::BigInt(value)) => Ok(JsValue::BigInt(*value)),
            Some(JsValue::Boolean(flag)) => Ok(JsValue::Boolean(*flag)),
            Some(JsValue::String(_)) => Ok(JsValue::String(text(outcome(
                self.vm.coerce_with_methods(
                    value,
                    ["toString", "valueOf"],
                    self.steps,
                    self.call_depth,
                ),
            )?)?)),
            Some(JsValue::Number(_)) => {
                let number = outcome(self.vm.coerce_to_primitive(
                    value,
                    self.steps,
                    self.call_depth,
                ))?;
                Ok(JsValue::Number(number.to_number()))
            }
            _ => Ok(value),
        }
    }

    fn stringify(
        &mut self,
        value: JsValue,
        replacer: JsValue,
        space: JsValue,
    ) -> JsonResult<JsValue> {
        if let JsValue::Object(id) = replacer
            && self.vm.array_target(id)?.is_some()
        {
            let mut keys = Vec::new();
            let mut seen = std::collections::HashSet::new();
            let mut bytes = 0usize;
            let length = self.list_length(id)?;
            self.charge_steps(length)?;
            for index in 0..length {
                let item = self.get(id, &index.to_string())?;
                let item = self.unbox(item)?;
                if matches!(item, JsValue::Number(_) | JsValue::String(_)) {
                    let name = text(item)?;
                    bytes = bytes.saturating_add(name.len());
                    if bytes > MAX_BYTES {
                        return Err(
                            JsError::execution_limit("JSON replacer key budget exceeded").into(),
                        );
                    }
                    if seen.insert(name.clone()) {
                        keys.push(name);
                    }
                }
            }
            self.keys = Some(keys.into());
        }
        self.gap = match self.unbox(space)? {
            JsValue::Number(n) => " ".repeat((n as usize).min(10)),
            JsValue::String(s) => {
                String::from_utf16_lossy(&s.encode_utf16().take(10).collect::<Vec<_>>())
            }
            _ => String::new(),
        };
        let prepared = if self.callback.is_some() {
            let wrapper = self.wrap(value.clone())?;
            self.prepare(Some(wrapper), "", value)?
        } else {
            self.prepare(None, "", value)?
        };
        let Some(value) = prepared else {
            return Ok(JsValue::Undefined);
        };
        self.write(value)?;
        Ok(JsValue::String(std::mem::take(&mut self.output)))
    }

    fn prepare(
        &mut self,
        holder: Option<ObjectId>,
        key: &str,
        mut value: JsValue,
    ) -> JsonResult<Option<JsValue>> {
        if matches!(value, JsValue::Object(_) | JsValue::BigInt(_)) {
            let method = if let JsValue::Object(id) = value {
                self.get(id, "toJSON")?
            } else {
                self.vm.get_property(&value, "toJSON")?
            };
            if self.callable(&method)? {
                value = outcome(self.vm.call_value(
                    method,
                    value,
                    vec![JsValue::String(key.into())],
                    self.steps,
                    self.call_depth + 1,
                ))?;
            }
        }
        if let Some(holder) = holder {
            value = self.callback(holder, key, value)?;
        }
        let value = self.unbox(value)?;
        if matches!(value, JsValue::BigInt(_)) {
            return Err(JsError::type_error("cannot serialize a BigInt value").into());
        }
        if matches!(value, JsValue::Undefined | JsValue::Symbol(_)) || self.callable(&value)? {
            return Ok(None);
        }
        Ok(Some(value))
    }

    fn push(&mut self, text: &str) -> JsonResult<()> {
        if text.len() > MAX_BYTES - self.output.len() {
            return Err(JsError::type_error("JSON output exceeds 64 KiB").into());
        }
        self.output.push_str(text);
        Ok(())
    }

    fn quoted(&mut self, value: &str) -> JsonResult<()> {
        if value.len() > MAX_BYTES - self.output.len() {
            return Err(JsError::type_error("JSON output exceeds 64 KiB").into());
        }
        self.push(&quote(value))
    }

    fn line(&mut self) -> JsonResult<()> {
        if !self.gap.is_empty() {
            self.push("\n")?;
            self.push(&self.gap.repeat(self.ancestors.len()))?;
        }
        Ok(())
    }

    fn write(&mut self, value: JsValue) -> JsonResult<()> {
        match value {
            JsValue::Object(id) => {
                self.enter(id)?;
                let array = self.vm.array_target(id)?.is_some();
                let keys: Arc<[String]> = if array {
                    (0..self.list_length(id)?)
                        .map(|index| index.to_string())
                        .collect()
                } else if let Some(keys) = &self.keys {
                    Arc::clone(keys)
                } else {
                    self.named_keys(id)?.into()
                };
                self.charge(keys.len())?;
                self.push(if array { "[" } else { "{" })?;
                let mut first = true;
                for key in keys.iter() {
                    let child = self.get(id, key)?;
                    let prepared = self.prepare(Some(id), key, child)?;
                    if prepared.is_none() && !array {
                        continue;
                    }
                    if !first {
                        self.push(",")?;
                    }
                    first = false;
                    self.line()?;
                    if !array {
                        self.quoted(key)?;
                        self.push(if self.gap.is_empty() { ":" } else { ": " })?;
                    }
                    self.write(prepared.unwrap_or(JsValue::Null))?;
                }
                self.leave();
                if !first {
                    self.line()?;
                }
                self.push(if array { "]" } else { "}" })
            }
            JsValue::Number(n) if !n.is_finite() => self.push("null"),
            JsValue::String(value) => self.quoted(&value),
            JsValue::Utf16(units) => {
                self.push("\"")?;
                let mut chunk = String::new();
                for c in char::decode_utf16(units) {
                    match c {
                        Ok(ch) => chunk.push(ch),
                        Err(e) => {
                            let escaped = quote(&chunk);
                            self.push(&escaped[1..escaped.len() - 1])?;
                            chunk.clear();
                            self.push(&format!("\\u{:04x}", e.unpaired_surrogate()))?;
                        }
                    }
                }
                let escaped = quote(&chunk);
                self.push(&escaped[1..])
            }
            _ => self.push(&text(value)?),
        }
    }
}
