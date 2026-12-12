use super::*;

impl JsRuntime {
    fn flatten_items(
        &mut self,
        source: &JsValue,
        depth: usize,
        out: &mut Vec<JsValue>,
        steps: &mut usize,
    ) -> Result<(), JsError> {
        if depth > 0
            && let JsValue::Object(id) = source
            && self.object(*id)?.kind == ObjectKind::Array
        {
            let len = self.array_length(*id)?;
            *steps = steps.saturating_add(len + 1);
            if *steps > self.instruction_budget {
                return Err(JsError::execution_limit("array traversal limit exceeded"));
            }
            for index in 0..len {
                let key = index.to_string();
                if self.has_property(*id, &key)? {
                    let value = self.get_property(source, &key)?;
                    self.flatten_items(&value, depth - 1, out, steps)?;
                }
            }
        } else {
            check_length(out.len() + 1)?;
            out.push(source.clone());
        }
        Ok(())
    }

    pub(super) fn array_method(
        &mut self,
        op: &str,
        receiver: JsValue,
        args: &[JsValue],
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let from = op == "from";
        let target = if from { arg(args, 0) } else { receiver };
        if nullish(&target) {
            return Err(JsError::type_error("missing array receiver"));
        }
        let callback = arg(args, usize::from(from));
        let this_arg = arg(args, 1 + usize::from(from));
        let mapping = from && !matches!(callback, JsValue::Undefined);
        let reduce = matches!(op, "reduce" | "reduceRight");
        let requires_fn = matches!(
            op,
            "every" | "some" | "find" | "findIndex" | "findLast" | "findLastIndex" | "flatMap"
        );
        if (mapping || reduce || requires_fn)
            && !matches!(callback,JsValue::Object(id) if self.object(id)?.function.is_some())
        {
            return Err(JsError::type_error("array callback must be callable"));
        }
        let dense = match &target {
            JsValue::String(_) | JsValue::Utf16(_) if from => {
                Some(self.iterable_snapshot(&target)?)
            }
            JsValue::Object(id)
                if from
                    && matches!(
                        self.object(*id)?.kind,
                        ObjectKind::Generator | ObjectKind::TypedArray
                    ) =>
            {
                Some(match self.snapshot_or_generator(&target, steps, depth)? {
                    Ok(items) => items,
                    Err(e) => return Ok(CallOutcome::Thrown(e)),
                })
            }
            JsValue::Object(id) if from => self.collection_values(*id)?,
            _ => None,
        };
        let len = match &dense {
            Some(values) => values.len(),
            None => self.get_property(&target, "length")?.to_number() as usize,
        };
        check_length(len)?;
        let result = |item| Ok(CallOutcome::Value(item));
        let number = |n: usize| JsValue::Number(n as f64);
        let read = |vm: &mut Self, i: usize| -> Result<Option<JsValue>, JsError> {
            if let Some(items) = &dense {
                return Ok(Some(items[i].clone()));
            }
            let name = i.to_string();
            if let JsValue::Object(id) = target
                && !vm.has_property(id, &name)?
            {
                return Ok(None);
            }
            Ok(Some(vm.get_property(&target, &name)?))
        };
        if op == "at" || op == "with" {
            let mut index = int(args, 0, 0);
            if index < 0 {
                index += len as i64;
            }
            if index < 0 || index >= len as i64 {
                if op == "with" {
                    return Err(JsError::type_error("array index out of bounds"));
                }
                return result(JsValue::Undefined);
            }
            if op == "at" {
                return result(read(self, index as usize)?.unwrap_or(JsValue::Undefined));
            }
            let mut out = Vec::new();
            for i in 0..len {
                out.push(if i == index as usize {
                    arg(args, 1)
                } else {
                    read(self, i)?.unwrap_or(JsValue::Undefined)
                });
            }
            return result(self.js_array_from_values(out)?);
        }
        if op == "fill" {
            let start = relative(int(args, 1, 0), len);
            let stop = relative(int(args, 2, len as i64), len);
            for i in start..stop {
                self.set_property(&target, &i.to_string(), arg(args, 0))?;
            }
            return result(target);
        }
        if op == "reverse" {
            let JsValue::Object(id) = target else {
                return Err(JsError::type_error("reverse requires an array"));
            };
            for i in 0..len / 2 {
                let j = len - i - 1;
                let (x, y) = (read(self, i)?, read(self, j)?);
                self.write_splice_slot(id, i, y)?;
                self.write_splice_slot(id, j, x)?;
            }
            return result(target);
        }
        if matches!(op, "join" | "toString") {
            let sep = if op == "toString" || matches!(arg(args, 0), JsValue::Undefined) {
                ",".to_owned()
            } else {
                arg(args, 0).to_js_string()
            };
            let mut text = String::new();
            for i in 0..len {
                if i != 0 {
                    put(&mut text, &sep)?;
                }
                let Some(v) = read(self, i)? else { continue };
                if nullish(&v) || v == target {
                    continue;
                }
                let v = if matches!(v, JsValue::Object(_)) {
                    match self.coerce_to_primitive(v, steps, depth)? {
                        CallOutcome::Value(value) => value,
                        thrown => return Ok(thrown),
                    }
                } else {
                    v
                };
                put(&mut text, &v.to_js_string())?;
            }
            return result(JsValue::String(text));
        }
        let reversed = matches!(
            op,
            "reduceRight" | "findLast" | "findLastIndex" | "lastIndexOf" | "toReversed"
        );
        let mut last = if args.len() < 2 {
            len as i64 - 1
        } else {
            int(args, 1, 0)
        };
        if last < 0 {
            last += len as i64;
        }
        let mut acc = args.get(1).cloned();
        let mut out = Vec::new();
        for n in 0..len {
            let i = if reversed { len - 1 - n } else { n };
            if op == "lastIndexOf" && (i as i64) > last {
                continue;
            }
            let item = read(self, i)?;
            if item.is_none() && !from && !op.starts_with("find") && op != "toReversed" {
                continue;
            }
            let value = item.unwrap_or(JsValue::Undefined);
            if op == "lastIndexOf" {
                if value == callback {
                    return result(number(i));
                }
                continue;
            }
            if op == "flat" {
                let levels = int(args, 0, 1).clamp(0, 32) as usize;
                self.flatten_items(&value, levels, &mut out, steps)?;
                continue;
            }
            if op == "toReversed" || from && !mapping {
                out.push(value);
                continue;
            }
            let params = if reduce {
                let Some(prev) = acc.take() else {
                    acc = Some(value);
                    continue;
                };
                vec![prev, value.clone(), number(i), target.clone()]
            } else if from {
                vec![value.clone(), number(i)]
            } else {
                vec![value.clone(), number(i), target.clone()]
            };
            let this = if reduce {
                JsValue::Undefined
            } else {
                this_arg.clone()
            };
            let mapped = match self.call_value(callback.clone(), this, params, steps, depth + 1)? {
                CallOutcome::Value(v) => v,
                thrown => return Ok(thrown),
            };
            match op {
                "from" => out.push(mapped),
                "flatMap" => self.flatten_items(&mapped, 1, &mut out, steps)?,
                "reduce" | "reduceRight" => acc = Some(mapped),
                "some" if mapped.is_truthy() => return result(JsValue::Boolean(true)),
                "every" if !mapped.is_truthy() => return result(JsValue::Boolean(false)),
                "find" | "findLast" if mapped.is_truthy() => return result(value),
                "findIndex" | "findLastIndex" if mapped.is_truthy() => return result(number(i)),
                _ => (),
            }
        }
        result(match op {
            "from" | "toReversed" | "flat" | "flatMap" => self.js_array_from_values(out)?,
            "some" | "every" => JsValue::Boolean(op == "every"),
            "find" | "findLast" => JsValue::Undefined,
            "reduce" | "reduceRight" => acc.ok_or_else(|| {
                JsError::type_error("reduce of empty array without an initial value")
            })?,
            _ => JsValue::Number(-1.),
        })
    }
}
