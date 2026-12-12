//! Argument and array spread snapshot iterables at each operand, before
//! evaluating the next one. Tagged template objects are shared per code site.
use super::*;

impl JsRuntime {
    pub(super) fn expand_items(
        &mut self,
        values: Vec<JsValue>,
        spread: &[usize],
        mut emit: impl FnMut(usize, usize, JsValue),
    ) -> Result<usize, JsError> {
        let mut length: usize = 0;
        for (index, value) in values.into_iter().enumerate() {
            if spread.binary_search(&index).is_ok() {
                let JsValue::Object(snapshot) = value else {
                    return Err(JsError::type_error("missing spread snapshot"));
                };
                let count = self.array_length(snapshot)?;
                if length.saturating_add(count) > MAX_CALL_ARGUMENTS {
                    return Err(JsError::execution_limit("spread limit exceeded"));
                }
                for slot in 0..count {
                    let item = self.get_object_property(snapshot, &slot.to_string())?;
                    emit(length, index, item);
                    length += 1;
                }
            } else {
                if length >= MAX_CALL_ARGUMENTS {
                    return Err(JsError::execution_limit("spread limit exceeded"));
                }
                emit(length, index, value);
                length += 1;
            }
        }
        Ok(length)
    }

    pub(super) fn call_arguments(
        &mut self,
        stack: &mut Vec<JsValue>,
        count: usize,
        spread: &[usize],
    ) -> Result<Vec<JsValue>, JsError> {
        let values = stack.split_off(stack.len() - count);
        if spread.is_empty() {
            return Ok(values);
        }
        let mut args = Vec::new();
        self.expand_items(values, spread, |_, _, item| args.push(item))?;
        Ok(args)
    }

    pub(super) fn template_strings(
        &mut self,
        site: &Arc<crate::TemplateStrings>,
    ) -> Result<JsValue, JsError> {
        let key = Arc::as_ptr(site) as usize;
        if let Some((_, id)) = self.template_sites.get(&key) {
            return Ok(JsValue::Object(*id));
        }
        if self.template_sites.len() >= 1024 {
            return Err(JsError::execution_limit("template site budget exceeded"));
        }
        let mut array = |parts: &[String]| -> Result<ObjectId, JsError> {
            let JsValue::Object(id) =
                self.js_array_from_values(parts.iter().cloned().map(JsValue::String).collect())?
            else {
                unreachable!()
            };
            for name in (0..parts.len())
                .map(|i| i.to_string())
                .chain(std::iter::once("length".into()))
            {
                let enumerable = name != "length";
                self.set_property_attributes(
                    id,
                    PropertyKey::Name(name),
                    PropertyAttributes {
                        writable: false,
                        enumerable,
                        configurable: false,
                    },
                )?;
            }
            Ok(id)
        };
        let raw = array(&site.raw)?;
        let cooked = array(&site.cooked)?;
        self.object_mut(cooked)?
            .properties
            .insert("raw".into(), JsValue::Object(raw));
        self.set_property_attributes(
            cooked,
            PropertyKey::Name("raw".into()),
            PropertyAttributes {
                writable: false,
                enumerable: false,
                configurable: false,
            },
        )?;
        self.object_mut(cooked)?.extensible = false;
        self.object_mut(raw)?.extensible = false;
        self.template_sites.insert(key, (site.clone(), cooked));
        Ok(JsValue::Object(cooked))
    }
}
