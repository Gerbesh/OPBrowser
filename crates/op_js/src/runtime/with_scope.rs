//! Sloppy-mode object environment records. Lookup stays live so changes to
//! the prototype or Symbol.unscopables are visible to retained closures.
use super::*;

impl JsRuntime {
    pub(super) fn enter_with(
        &mut self,
        parent: EnvironmentId,
        value: JsValue,
    ) -> Result<EnvironmentId, JsError> {
        let ctor = match value {
            JsValue::Null | JsValue::Undefined => {
                return Err(JsError::type_error("with requires a non-null value"));
            }
            JsValue::Object(id) => {
                return self.allocate_environment(Some(parent), EnvironmentKind::With(id));
            }
            JsValue::Number(_) => "Number",
            JsValue::BigInt(_) => "BigInt",
            JsValue::Boolean(_) => "Boolean",
            JsValue::Symbol(_) => "Symbol",
            JsValue::String(_) | JsValue::Utf16(_) => "String",
        };
        let JsValue::Object(id) = self.box_primitive(value, ctor)? else {
            unreachable!()
        };
        self.allocate_environment(Some(parent), EnvironmentKind::With(id))
    }

    pub(super) fn with_property(
        &mut self,
        op: &'static str,
        args: Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        self.call_library(
            standard::Standard::Reflect(op),
            JsValue::Undefined,
            args,
            steps,
            depth,
        )
    }

    pub(super) fn with_receiver(
        &mut self,
        start: EnvironmentId,
        name: &str,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let none = CallOutcome::Value(JsValue::Undefined);
        if !self.environments[start.slot()].has_with || name == "this" || name.starts_with('\0') {
            return Ok(none);
        }
        let mut current = Some(start);
        while let Some(id) = current {
            let env = &self.environments[id.slot()];
            if !env.has_with || env.bindings.contains_key(name) {
                break;
            }
            current = env.parent;
            let EnvironmentKind::With(id) = env.kind else {
                continue;
            };
            let object = JsValue::Object(id);
            let key = JsValue::String(name.into());
            match self.with_property("has", vec![object.clone(), key.clone()], steps, depth)? {
                thrown @ CallOutcome::Thrown(_) => return Ok(thrown),
                CallOutcome::Value(v) if !v.is_truthy() => continue,
                _ => {}
            }
            let exclusions = JsValue::Symbol(JsSymbol {
                id: 11,
                description: Some("Symbol.unscopables".into()),
            });
            match self.with_property("get", vec![object.clone(), exclusions], steps, depth)? {
                thrown @ CallOutcome::Thrown(_) => return Ok(thrown),
                CallOutcome::Value(list @ JsValue::Object(_)) => {
                    match self.with_property("get", vec![list, key], steps, depth)? {
                        thrown @ CallOutcome::Thrown(_) => return Ok(thrown),
                        CallOutcome::Value(v) if v.is_truthy() => continue,
                        _ => {}
                    }
                }
                _ => {}
            }
            return Ok(CallOutcome::Value(object));
        }
        Ok(none)
    }
}
