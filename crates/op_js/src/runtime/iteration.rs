//! Internal iterator records are null-prototype objects visible only to bytecode.
//! Keeping the source and next method on the heap lets suspended frames trace them.
use super::*;

fn object_id(value: &JsValue) -> Result<ObjectId, JsError> {
    match value {
        JsValue::Object(id) => Ok(*id),
        _ => Err(JsError::type_error("iterator must return an object")),
    }
}

fn absent(value: &JsValue) -> bool {
    matches!(value, JsValue::Undefined | JsValue::Null)
}

impl JsRuntime {
    fn iterator_start(
        &mut self,
        source: JsValue,
        asynchronous: bool,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let symbol = |id| JsSymbol {
            id,
            description: None,
        };
        let mut method = if asynchronous {
            self.get_symbol_property(&source, &symbol(8))?
        } else {
            JsValue::Undefined
        };
        let from_sync = asynchronous && absent(&method);
        if absent(&method) {
            method = self.get_symbol_property(&source, &symbol(1))?;
        }
        let (source, next, indexed) = if !absent(&method) {
            let iterator = match self.call_value(method, source, vec![], steps, depth + 1)? {
                CallOutcome::Value(v) => v,
                err => return Ok(err),
            };
            object_id(&iterator)?;
            let next = self.get_property(&iterator, "next")?;
            (iterator, next, false)
        } else {
            if let JsValue::Object(id) = source
                && self.has_symbol_property(id, &symbol(1))?
            {
                return Err(JsError::type_error("iterator method is missing"));
            }
            // Arrays stay live. The fallback covers strings (code points),
            // typed buffers and host collections with no installed iterator.
            let indexed = matches!(source, JsValue::Object(id) if matches!(self.object(id)?.kind, ObjectKind::Array | ObjectKind::Arguments));
            let array = if indexed {
                source
            } else {
                let values = self.iterable_snapshot(&source)?;
                self.js_array_from_values(values)?
            };
            (array, JsValue::Undefined, true)
        };
        let properties = HashMap::from([
            ("source".into(), source),
            ("next".into(), next),
            ("indexed".into(), JsValue::Boolean(indexed)),
            ("fromSync".into(), JsValue::Boolean(from_sync)),
            ("cursor".into(), JsValue::Number(0.0)),
            ("done".into(), JsValue::Boolean(false)),
        ]);
        let id = self.allocate_object(ObjectKind::Ordinary, None, properties)?;
        Ok(CallOutcome::Value(JsValue::Object(id)))
    }

    fn dispose_iteration(
        &mut self,
        id: ObjectId,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let props = &mut self.object_mut(id)?.properties;
        if let Some(dispose) = props.remove("dispose") {
            let resource = props.remove("resource").expect("iterator resource");
            return self.call_value(dispose, resource, Vec::new(), steps, depth + 1);
        }
        Ok(CallOutcome::Value(JsValue::Undefined))
    }

    fn iterator_next(
        &mut self,
        record: &JsValue,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let id = object_id(record)?;
        if let CallOutcome::Thrown(e) = self.dispose_iteration(id, steps, depth)? {
            return Ok(CallOutcome::Thrown(e));
        }
        let props = &self.object(id)?.properties;
        let source = props["source"].clone();
        let indexed = props["indexed"].is_truthy();
        let from_sync = props["fromSync"].is_truthy();
        let next = props["next"].clone();
        let index = props["cursor"].to_number() as usize;
        let done = props["done"].is_truthy();
        // An abrupt completion while stepping does not call IteratorClose.
        self.object_mut(id)?
            .properties
            .insert("done".into(), JsValue::Boolean(true));
        let result = if done || indexed {
            let done = done || index >= self.get_property(&source, "length")?.to_number() as usize;
            let value = if done {
                JsValue::Undefined
            } else {
                self.get_property(&source, &index.to_string())?
            };
            JsValue::Object(self.allocate_object(
                ObjectKind::Ordinary,
                None,
                HashMap::from([
                    ("done".into(), JsValue::Boolean(done)),
                    ("value".into(), value),
                ]),
            )?)
        } else {
            match self.call_value(next, source, vec![], steps, depth + 1)? {
                CallOutcome::Value(v) => v,
                err => return Ok(err),
            }
        };
        if from_sync {
            object_id(&result)?;
            return self.call_value(
                self.async_from_sync.clone(),
                JsValue::Undefined,
                vec![result],
                steps,
                depth + 1,
            );
        }
        Ok(CallOutcome::Value(result))
    }

    // Keep thrown JS values intact, including a getter throwing while
    // evaluating IteratorValue. A throwing step is not closed a second time.
    fn iterator_field(
        &mut self,
        receiver: &JsValue,
        key: &str,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let id = object_id(receiver)?;
        if let Some(Some(getter)) = self.accessor_at(id, key, "get")? {
            return self.call_value(getter, receiver.clone(), Vec::new(), steps, depth + 1);
        }
        Ok(CallOutcome::Value(self.get_property(receiver, key)?))
    }

    fn iterator_unpack(
        &mut self,
        record: &JsValue,
        result: JsValue,
        skip: bool,
        steps: &mut usize,
        depth: usize,
    ) -> Result<Result<Option<JsValue>, JsValue>, JsError> {
        let id = object_id(record)?;
        match self.iterator_field(&result, "done", steps, depth)? {
            CallOutcome::Thrown(e) => return Ok(Err(e)),
            CallOutcome::Value(done) if done.is_truthy() => return Ok(Ok(None)),
            _ => {}
        }
        let index = self.object(id)?.properties["cursor"].to_number();
        if index >= 4096.0 {
            return Err(JsError::execution_limit("iterator step limit exceeded"));
        }
        let value = if skip {
            JsValue::Undefined
        } else {
            match self.iterator_field(&result, "value", steps, depth)? {
                CallOutcome::Thrown(e) => return Ok(Err(e)),
                CallOutcome::Value(value) => value,
            }
        };
        let props = &mut self.object_mut(id)?.properties;
        props.insert("cursor".into(), JsValue::Number(index + 1.0));
        props.insert("done".into(), JsValue::Boolean(false));
        Ok(Ok(Some(value)))
    }

    fn iterator_close(
        &mut self,
        record: &JsValue,
        asynchronous: bool,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let id = object_id(record)?;
        let disposed = self.dispose_iteration(id, steps, depth);
        let close = self.iterator_return(id, asynchronous, steps, depth);
        if let CallOutcome::Thrown(e) = disposed? {
            return Ok(CallOutcome::Thrown(e));
        }
        close
    }

    fn iterator_return(
        &mut self,
        id: ObjectId,
        asynchronous: bool,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let props = &self.object(id)?.properties;
        let source = props["source"].clone();
        let from_sync = props["fromSync"].is_truthy();
        if props["done"].is_truthy() || props["indexed"].is_truthy() {
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        self.object_mut(id)?
            .properties
            .insert("done".into(), JsValue::Boolean(true));
        let method = self.get_property(&source, "return")?;
        if absent(&method) {
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        let result = self.call_value(method, source, vec![], steps, depth + 1)?;
        if let CallOutcome::Value(value) = &result {
            if !asynchronous || from_sync {
                object_id(value)?;
            }
            if asynchronous && from_sync {
                return self.call_value(
                    self.async_from_sync.clone(),
                    JsValue::Undefined,
                    vec![value.clone()],
                    steps,
                    depth + 1,
                );
            }
        }
        Ok(result)
    }

    pub(super) fn finish_iterators(
        &mut self,
        records: &mut Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let mut outcome = Ok(CallOutcome::Value(JsValue::Undefined));
        while let Some(record) = records.pop() {
            let next = self.iterator_close(&record, false, steps, depth);
            if matches!(outcome, Ok(CallOutcome::Value(_))) {
                outcome = next;
            }
        }
        outcome
    }

    pub(super) fn consume_iterable(
        &mut self,
        value: &JsValue,
        steps: &mut usize,
        depth: usize,
    ) -> Result<Result<Vec<JsValue>, JsValue>, JsError> {
        if !matches!(value, JsValue::Object(id) if self.has_symbol_property(*id,&JsSymbol{id:1,description:None})?)
        {
            return Ok(Ok(self.iterable_snapshot(value)?));
        }
        match self.iterator_start(value.clone(), false, steps, depth)? {
            CallOutcome::Thrown(e) => Ok(Err(e)),
            CallOutcome::Value(record) => self.iterator_rest(&record, steps, depth),
        }
    }

    fn iterator_rest(
        &mut self,
        record: &JsValue,
        steps: &mut usize,
        depth: usize,
    ) -> Result<Result<Vec<JsValue>, JsValue>, JsError> {
        let mut values = Vec::new();
        loop {
            let result = match self.iterator_next(record, steps, depth)? {
                CallOutcome::Value(v) => v,
                CallOutcome::Thrown(e) => return Ok(Err(e)),
            };
            match self.iterator_unpack(record, result, false, steps, depth)? {
                Ok(Some(v)) => values.push(v),
                Ok(None) => return Ok(Ok(values)),
                Err(e) => return Ok(Err(e)),
            }
        }
    }

    pub(super) fn run_iterator_op(
        &mut self,
        instruction: &Instruction,
        stack: &mut Vec<JsValue>,
        records: &mut Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<Option<JsValue>, JsError> {
        macro_rules! invoke {
            ($call:expr) => {
                match $call? {
                    CallOutcome::Value(v) => v,
                    CallOutcome::Thrown(e) => return Ok(Some(e)),
                }
            };
        }
        let top = stack.pop().expect("compiler pushes iterator operand");
        match instruction {
            Instruction::IteratorUsing => {
                if !absent(&top) {
                    let method = self.get_symbol_property(
                        &top,
                        &JsSymbol {
                            id: 9,
                            description: None,
                        },
                    )?;
                    if !matches!(method, JsValue::Object(f) if self.object(f)?.function.is_some()) {
                        return Err(JsError::type_error("missing callable Symbol.dispose"));
                    }
                    let id = object_id(records.last().expect("active iterator"))?;
                    let props = &mut self.object_mut(id)?.properties;
                    props.insert("dispose".into(), method);
                    props.insert("resource".into(), top.clone());
                }
                stack.push(top);
            }
            Instruction::IteratorStart(asynchronous) => {
                let record = invoke!(self.iterator_start(top, *asynchronous, steps, depth));
                records.push(record.clone());
                stack.push(record);
            }
            Instruction::IteratorNext => {
                stack.push(invoke!(self.iterator_next(&top, steps, depth)))
            }
            Instruction::IteratorUnpack => {
                let record = stack.pop().expect("compiler pushes iterator before result");
                let value = match self.iterator_unpack(&record, top, false, steps, depth)? {
                    Ok(value) => value,
                    Err(e) => return Ok(Some(e)),
                };
                let more = value.is_some();
                stack.push(value.unwrap_or(JsValue::Undefined));
                stack.push(JsValue::Boolean(more));
            }
            Instruction::IteratorSkip | Instruction::IteratorValue => {
                let result = invoke!(self.iterator_next(&top, steps, depth));
                let skip = matches!(instruction, Instruction::IteratorSkip);
                let value = match self.iterator_unpack(&top, result, skip, steps, depth)? {
                    Ok(value) => value,
                    Err(e) => return Ok(Some(e)),
                };
                if !skip {
                    stack.push(value.unwrap_or(JsValue::Undefined));
                }
            }
            Instruction::IteratorRest => {
                let values = match self.iterator_rest(&top, steps, depth)? {
                    Ok(v) => v,
                    Err(e) => return Ok(Some(e)),
                };
                stack.push(self.js_array_from_values(values)?);
            }
            Instruction::IteratorClose(asynchronous) => {
                if records.last() == Some(&top) {
                    records.pop();
                }
                let result = invoke!(self.iterator_close(&top, *asynchronous, steps, depth));
                if *asynchronous {
                    stack.push(result);
                }
            }
            _ => unreachable!(),
        }
        Ok(None)
    }
}
