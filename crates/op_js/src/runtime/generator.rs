//! Suspended bytecode keeps its lexical environment and operand stack. A
//! running generator has an empty state slot, a completed one has no entry.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Op {
    Next,
    Return,
    Throw,
    Identity,
}

pub(super) enum Step {
    Yield(JsValue),
    Await(JsValue),
    Return(JsValue),
    Throw(JsValue),
}

#[derive(Debug)]
pub(super) struct State {
    template: Arc<FunctionTemplate>,
    frame: Frame,
}

#[derive(Debug)]
pub(super) struct Frame {
    pub env: EnvironmentId,
    pub stack: Vec<JsValue>,
    pub ip: usize,
    pub completion: JsValue,
    pub delegated: Option<Delegate>,
    pub awaiting: bool,
    pub iterators: Vec<JsValue>,
    pub child: Option<Box<Frame>>,
    pub abrupt: Option<RunOutcome>,
}

#[derive(Debug)]
pub(super) enum Delegate {
    Iterator(ObjectId),
    Snapshot(VecDeque<JsValue>),
}

impl State {
    pub fn trace(&self, pending: &mut Vec<TraceWork>) {
        self.frame.trace(pending);
    }
}

impl Frame {
    pub fn new(env: EnvironmentId) -> Self {
        Self {
            env,
            stack: Vec::new(),
            ip: 0,
            completion: JsValue::Undefined,
            delegated: None,
            awaiting: false,
            iterators: Vec::new(),
            child: None,
            abrupt: None,
        }
    }

    fn trace(&self, pending: &mut Vec<TraceWork>) {
        if let Some(child) = &self.child {
            child.trace(pending);
        }
        pending.push(TraceWork::Environment(self.env));
        trace_js_value(pending, &self.completion);
        for value in self.stack.iter().chain(&self.iterators) {
            trace_js_value(pending, value);
        }
        match &self.delegated {
            Some(Delegate::Iterator(id)) => pending.push(TraceWork::Object(*id)),
            Some(Delegate::Snapshot(values)) => {
                for value in values {
                    trace_js_value(pending, value);
                }
            }
            None => (),
        }
    }
}

impl Delegate {
    pub fn advance(
        &mut self,
        vm: &mut JsRuntime,
        input: JsValue,
        steps: &mut usize,
        depth: usize,
    ) -> Result<Step, JsError> {
        match self {
            Delegate::Iterator(id) => vm.generator_step(*id, Op::Next, input, steps, depth + 1),
            Delegate::Snapshot(values) => Ok(values
                .pop_front()
                .map_or(Step::Return(JsValue::Undefined), Step::Yield)),
        }
    }
}

impl JsRuntime {
    pub(super) fn start_generator(
        &mut self,
        function_id: ObjectId,
        template: Arc<FunctionTemplate>,
        env: EnvironmentId,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let proto = match self.get_object_property(function_id, "prototype")? {
            JsValue::Object(id) => id,
            _ => self.object_prototype,
        };
        let is_async = template.is_async;
        let is_generator = template.is_generator;
        let id = self.allocate_object(
            ObjectKind::Generator,
            Some(if is_async {
                self.object_prototype
            } else {
                proto
            }),
            HashMap::new(),
        )?;
        for (name, op) in [
            ("next", Op::Next),
            ("return", Op::Return),
            ("throw", Op::Throw),
            ("[Symbol.iterator]", Op::Identity),
        ] {
            let method = self.allocate_lifecycle_method(name, BuiltinFunction::Generator(op))?;
            if op == Op::Identity {
                self.set_symbol_property(
                    &JsValue::Object(id),
                    &JsSymbol {
                        id: 1,
                        description: None,
                    },
                    JsValue::Object(method),
                )?;
            } else {
                self.object_mut(id)?
                    .properties
                    .insert(name.into(), JsValue::Object(method));
                self.set_property_attributes(
                    id,
                    PropertyKey::Name(name.into()),
                    PropertyAttributes {
                        enumerable: false,
                        ..Default::default()
                    },
                )?;
            }
        }
        let frame = Frame::new(env);
        self.generators.insert(id, Some(State { template, frame }));
        if is_async {
            let outer = if is_generator {
                JsValue::Object(self.allocate_object(
                    ObjectKind::Ordinary,
                    Some(proto),
                    HashMap::new(),
                )?)
            } else {
                JsValue::Undefined
            };
            return self.call_value(
                self.async_generator_factory.clone(),
                JsValue::Undefined,
                vec![JsValue::Object(id), outer],
                steps,
                depth + 1,
            );
        }
        Ok(CallOutcome::Value(JsValue::Object(id)))
    }

    pub(super) fn call_generator(
        &mut self,
        op: Op,
        receiver: JsValue,
        args: Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        if op == Op::Identity {
            return Ok(CallOutcome::Value(receiver));
        }
        let JsValue::Object(id) = receiver else {
            return Err(JsError::type_error("expected generator"));
        };
        let input = args.into_iter().next().unwrap_or(JsValue::Undefined);
        let step = self.generator_step(id, op, input, steps, depth)?;
        let (value, done, awaiting) = match step {
            Step::Throw(e) => return Ok(CallOutcome::Thrown(e)),
            Step::Yield(v) => (v, false, false),
            Step::Await(v) => (v, false, true),
            Step::Return(v) => (v, true, false),
        };
        let mut properties = HashMap::from([
            ("value".into(), value),
            ("done".into(), JsValue::Boolean(done)),
        ]);
        if awaiting {
            properties.insert("awaiting".into(), JsValue::Boolean(true));
        }
        let result = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            properties,
        )?;
        self.note_key(result, "value");
        self.note_key(result, "done");
        Ok(CallOutcome::Value(JsValue::Object(result)))
    }

    fn generator_step(
        &mut self,
        id: ObjectId,
        op: Op,
        input: JsValue,
        steps: &mut usize,
        depth: usize,
    ) -> Result<Step, JsError> {
        if depth >= self.call_depth_budget {
            return Err(JsError::execution_limit("generator nesting limit exceeded"));
        }
        if self.object(id)?.kind != ObjectKind::Generator {
            return Err(JsError::type_error("expected generator"));
        }
        let Some(slot) = self.generators.get_mut(&id) else {
            return Ok(match op {
                Op::Throw => Step::Throw(input),
                Op::Return => Step::Return(input),
                _ => Step::Return(JsValue::Undefined),
            });
        };
        let Some(State {
            template,
            mut frame,
        }) = slot.take()
        else {
            return Err(JsError::type_error("generator is already running"));
        };
        // Always remove the running flag, including on an instruction limit.
        let mut parked = None;
        let result = (|| {
            let mut active = &mut frame;
            while let Some(ref mut child) = active.child {
                active = child;
            }
            if op == Op::Throw || op == Op::Return {
                if let Some(Delegate::Iterator(nested)) = active.delegated {
                    self.generator_step(nested, op, input.clone(), steps, depth + 1)?;
                }
                active.abrupt = Some(if op == Op::Throw {
                    RunOutcome::Thrown(input)
                } else {
                    RunOutcome::Returned(input)
                });
            } else if active.ip != 0 {
                if let Some(delegate) = &mut active.delegated {
                    match delegate.advance(self, input, steps, depth)? {
                        Step::Return(done) => {
                            active.delegated = None;
                            active.stack.push(done);
                        }
                        Step::Throw(err) => active.abrupt = Some(RunOutcome::Thrown(err)),
                        yielded => {
                            parked = Some(frame);
                            return Ok(yielded);
                        }
                    }
                } else {
                    active.stack.push(input);
                }
            }
            let start = frame.env;
            let mut slot = Some(frame);
            let result = self.run_frame(&template.code, start, steps, depth, &mut slot)?;
            match result {
                RunOutcome::Complete(v) => {
                    if let Some(frame) = slot {
                        let awaiting = frame.awaiting;
                        parked = Some(frame);
                        Ok(if awaiting {
                            Step::Await(v)
                        } else {
                            Step::Yield(v)
                        })
                    } else {
                        Ok(Step::Return(JsValue::Undefined))
                    }
                }
                RunOutcome::Returned(v) => Ok(Step::Return(v)),
                RunOutcome::Thrown(e) => Ok(Step::Throw(e)),
                _ => Err(JsError::type_error("jump escaped generator body")),
            }
        })();
        if let Some(frame) = parked {
            self.generators.insert(id, Some(State { template, frame }));
        } else {
            self.generators.remove(&id);
        }
        result
    }

    pub(super) fn snapshot_or_generator(
        &mut self,
        value: &JsValue,
        steps: &mut usize,
        depth: usize,
    ) -> Result<Result<Vec<JsValue>, JsValue>, JsError> {
        if let JsValue::Object(id) = value
            && self.object(*id)?.kind == ObjectKind::Generator
        {
            let mut values = Vec::new();
            loop {
                match self.generator_step(*id, Op::Next, JsValue::Undefined, steps, depth + 1)? {
                    Step::Yield(value) if values.len() < 4096 => values.push(value),
                    Step::Throw(error) => return Ok(Err(error)),
                    Step::Return(_) => return Ok(Ok(values)),
                    _ => {
                        return Err(JsError::execution_limit(
                            "generator iteration limit exceeded",
                        ));
                    }
                }
            }
        }
        self.consume_iterable(value, steps, depth)
    }
}
