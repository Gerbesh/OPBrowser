//! Synthetic mouse events use the VM's existing Event and EventTarget machinery.

use super::*;

impl JsRuntime {
    pub(super) fn install_mouse_event_constructor(
        &mut self,
        event_prototype: ObjectId,
    ) -> Result<(), JsError> {
        let constructor = self
            .allocate_lifecycle_method("MouseEvent", BuiltinFunction::DomMouseEventConstructor)?;
        let prototype = self.allocate_object(
            ObjectKind::Ordinary,
            Some(event_prototype),
            HashMap::from([("constructor".into(), JsValue::Object(constructor))]),
        )?;
        self.object_mut(constructor)?.properties.extend([
            ("length".into(), JsValue::Number(1.0)),
            ("prototype".into(), JsValue::Object(prototype)),
        ]);
        self.install_global_binding(
            "MouseEvent",
            JsValue::Object(constructor),
            true,
            VariableKind::Var,
        );
        Ok(())
    }

    pub(super) fn construct_mouse_event(
        &mut self,
        constructor: ObjectId,
        arguments: Vec<JsValue>,
    ) -> Result<CallOutcome, JsError> {
        if arguments.is_empty() {
            return Err(JsError::type_error("MouseEvent requires an event type"));
        }
        let options = match arguments.get(1) {
            Some(value @ JsValue::Object(_)) => Some(value.clone()),
            Some(JsValue::Null | JsValue::Undefined) | None => None,
            _ => return Err(JsError::type_error("MouseEvent options must be an object")),
        };
        let outcome = self.call_builtin(
            BuiltinFunction::DomEventConstructor,
            JsValue::Undefined,
            arguments,
        )?;
        let CallOutcome::Value(JsValue::Object(event)) = outcome else {
            return Ok(outcome);
        };
        if let JsValue::Object(prototype) = self.get_object_property(constructor, "prototype")? {
            self.object_mut(event)?.prototype = Some(prototype);
        }
        for name in [
            "detail",
            "view",
            "screenX",
            "screenY",
            "clientX",
            "clientY",
            "button",
            "buttons",
            "ctrlKey",
            "shiftKey",
            "altKey",
            "metaKey",
            "relatedTarget",
        ] {
            let option = if let Some(options) = &options {
                self.get_property(options, name)?
            } else {
                JsValue::Undefined
            };
            let value = match name {
                "view" | "relatedTarget" => match option {
                    JsValue::Undefined | JsValue::Null => JsValue::Null,
                    JsValue::Object(_) => option,
                    _ => return Err(JsError::type_error("invalid MouseEvent target")),
                },
                "button" => JsValue::Number(f64::from(to_int32(&option) as i16)),
                "buttons" => JsValue::Number(f64::from(to_int32(&option) as u16)),
                "ctrlKey" | "shiftKey" | "altKey" | "metaKey" => {
                    JsValue::Boolean(option.is_truthy())
                }
                _ => JsValue::Number(f64::from(to_int32(&option))),
            };
            self.set_mouse_field(event, name, value.clone())?;
            if name == "clientX" || name == "clientY" {
                self.set_mouse_field(event, if name == "clientX" { "x" } else { "y" }, value)?;
            }
        }
        Ok(CallOutcome::Value(JsValue::Object(event)))
    }

    fn set_mouse_field(
        &mut self,
        event: ObjectId,
        name: &str,
        value: JsValue,
    ) -> Result<(), JsError> {
        self.object_mut(event)?
            .properties
            .insert(name.into(), value);
        self.set_property_attributes(
            event,
            PropertyKey::Name(name.into()),
            PropertyAttributes {
                writable: false,
                ..Default::default()
            },
        )
    }
}
