//! Class lexical environments hold private identities, the base and the class
//! itself. Instances use non-enumerable own slots traced by the regular GC.
use super::*;
use crate::bytecode::classes::{ClassTemplate, MemberTemplate};
use crate::parser::classes::MemberKind;

const PRIVATE: u64 = 1 << 63;
pub(super) const UNINITIALIZED_THIS: u64 = u64::MAX;

pub(super) fn private_symbol(symbol: &JsSymbol) -> bool {
    symbol.id & PRIVATE != 0
}

impl JsRuntime {
    pub(super) fn create_class(
        &mut self,
        template: &Arc<ClassTemplate>,
        outer: EnvironmentId,
        stack: &mut Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let scope = self.allocate_environment(Some(outer), EnvironmentKind::Block)?;
        let count = template.members.iter().filter(|m| m.computed).count();
        let mut computed = stack.split_off(stack.len() - count).into_iter();
        let (base, parent_proto) = if template.derived {
            let base = stack.pop().expect("class heritage");
            let parent_proto = match base {
                JsValue::Null => None,
                JsValue::Object(id) if self.object(id)?.function.is_some() => {
                    match self.get_property(&base, "prototype")? {
                        JsValue::Object(proto) => Some(proto),
                        JsValue::Null => None,
                        _ => return Err(JsError::type_error("invalid superclass prototype")),
                    }
                }
                _ => return Err(JsError::type_error("class extends a non-constructor")),
            };
            (base, parent_proto)
        } else {
            (
                JsValue::Object(self.function_prototype),
                Some(self.object_prototype),
            )
        };
        let length = template
            .members
            .iter()
            .find(|m| m.kind == MemberKind::Constructor)
            .map_or(0, |m| m.function.params.len());
        let id = self.allocate_object_with_function(
            ObjectKind::Function,
            Some(self.function_prototype),
            HashMap::from([
                (
                    "name".into(),
                    JsValue::String(template.name.clone().unwrap_or_default()),
                ),
                ("length".into(), JsValue::Number(length as f64)),
            ]),
            Some(FunctionObject {
                implementation: FunctionImplementation::Class {
                    template: template.clone(),
                    closure: scope,
                },
            }),
        )?;
        if let JsValue::Object(parent) = base {
            self.object_mut(id)?.prototype = Some(parent);
        }
        let class = JsValue::Object(id);
        let prototype = self.allocate_object(
            ObjectKind::Ordinary,
            parent_proto,
            HashMap::from([("constructor".into(), class.clone())]),
        )?;
        self.object_mut(id)?
            .properties
            .insert("prototype".into(), JsValue::Object(prototype));
        for (target, name, writable, configurable) in [
            (id, "prototype", false, false),
            (id, "name", false, true),
            (id, "length", false, true),
            (prototype, "constructor", true, true),
        ] {
            self.set_property_attributes(
                target,
                PropertyKey::Name(name.into()),
                PropertyAttributes {
                    writable,
                    enumerable: false,
                    configurable,
                },
            )?;
        }
        if let Some(name) = &template.name {
            self.class_binding(scope, name, class.clone())?;
        }
        self.class_binding(scope, "\0class", class.clone())?;
        self.class_binding(scope, "\0super-static", base)?;
        self.class_binding(
            scope,
            "\0super-instance",
            parent_proto.map_or(JsValue::Null, JsValue::Object),
        )?;

        // Allocate each private name once per evaluation, including names used
        // by earlier fields and getter/setter pairs sharing the same brand.
        for (index, member) in template.members.iter().enumerate() {
            if member.private {
                let name = format!("\0#{}", member.name);
                if !self.environments[scope.slot()].bindings.contains_key(&name) {
                    let JsValue::Symbol(mut symbol) = self.next_symbol(None)? else {
                        unreachable!()
                    };
                    symbol.id |= PRIVATE;
                    self.class_binding(scope, &name, JsValue::Symbol(symbol))?;
                }
            }
            if member.computed {
                let key = computed.next().expect("computed class key");
                self.class_binding(scope, &format!("\0key:{index}"), key)?;
            }
            if matches!(
                member.kind,
                MemberKind::Constructor | MemberKind::Field | MemberKind::StaticBlock
            ) {
                continue;
            }
            let function = JsValue::Object(self.allocate_function(member.function.clone(), scope)?);
            if member.private && !member.is_static {
                self.class_binding(scope, &format!("\0method:{index}"), function)?;
            } else {
                let target = if member.is_static { id } else { prototype };
                self.define_class_member(target, scope, index, member, function)?;
            }
        }
        self.initialize_class_elements(id, id, true, steps, depth)
    }

    fn class_binding(
        &mut self,
        env: EnvironmentId,
        name: &str,
        value: JsValue,
    ) -> Result<(), JsError> {
        self.declare_binding(env, name, VariableKind::Const, true, value)
    }

    fn define_class_member(
        &mut self,
        target: ObjectId,
        scope: EnvironmentId,
        index: usize,
        member: &MemberTemplate,
        value: JsValue,
    ) -> Result<(), JsError> {
        let key = if member.private || member.computed {
            let name = if member.private {
                format!("\0#{}", member.name)
            } else {
                format!("\0key:{index}")
            };
            match self.load_binding(scope, &name)? {
                JsValue::Symbol(sym) => PropertyKey::Symbol(sym.id),
                value => PropertyKey::Name(to_property_key(value.clone())),
            }
        } else {
            PropertyKey::Name(member.name.clone())
        };
        if member.is_static && matches!(&key,PropertyKey::Name(n) if n=="prototype") {
            return Err(JsError::type_error("invalid static prototype"));
        }
        let kind = match member.kind {
            MemberKind::Getter => ObjectPropertyKind::Getter,
            MemberKind::Setter => ObjectPropertyKind::Setter,
            _ => ObjectPropertyKind::Data,
        };
        self.define_literal_property(target, key.clone(), value, kind)?;
        self.set_property_attributes(
            target,
            key,
            PropertyAttributes {
                writable: !member.private || member.kind == MemberKind::Field,
                enumerable: !member.private && member.kind == MemberKind::Field,
                configurable: !member.private,
            },
        )
    }

    fn initialize_class_elements(
        &mut self,
        class: ObjectId,
        instance: ObjectId,
        is_static: bool,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let Some(FunctionImplementation::Class { template, closure }) = self
            .object(class)?
            .function
            .as_ref()
            .map(|f| f.implementation.clone())
        else {
            return Err(JsError::type_error("invalid class initializer"));
        };
        if !is_static {
            // Private methods are already installed when the first field runs.
            for (index, member) in template.members.iter().enumerate() {
                if member.private && !member.is_static && member.kind != MemberKind::Field {
                    let function = self
                        .load_binding(closure, &format!("\0method:{index}"))?
                        .clone();
                    self.define_class_member(instance, closure, index, member, function)?;
                }
            }
        }
        let receiver = JsValue::Object(instance);
        let mut field_scope = None;
        for (index, member) in template.members.iter().enumerate() {
            if member.is_static != is_static
                || !matches!(member.kind, MemberKind::Field | MemberKind::StaticBlock)
            {
                continue;
            }
            let env = if let (MemberKind::Field, Some(env)) = (member.kind, field_scope) {
                env
            } else {
                let env = self.allocate_environment(Some(closure), EnvironmentKind::Function)?;
                self.class_binding(env, "this", receiver.clone())?;
                self.class_binding(env, "\0new-target", JsValue::Undefined)?;
                if member.kind != MemberKind::StaticBlock {
                    field_scope = Some(env);
                }
                env
            };
            let value = match self.run_code(&member.function.code, env, steps, depth + 1)? {
                RunOutcome::Thrown(value) => return Ok(CallOutcome::Thrown(value)),
                RunOutcome::Returned(value) => value,
                _ => JsValue::Undefined,
            };
            if member.kind == MemberKind::Field {
                self.define_class_member(instance, closure, index, member, value)?;
            }
        }
        Ok(CallOutcome::Value(receiver))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn construct_class(
        &mut self,
        id: ObjectId,
        new_target: ObjectId,
        template: &ClassTemplate,
        scope: EnvironmentId,
        arguments: Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        if depth >= self.call_depth_budget {
            return Err(JsError::execution_limit("class constructor depth exceeded"));
        }
        let constructor = template
            .members
            .iter()
            .find(|m| m.kind == MemberKind::Constructor);
        let this_value = if template.derived {
            if constructor.is_none() {
                let base = self.load_binding(scope, "\0super-static")?.clone();
                return match self.construct_parent(base, new_target, arguments, steps, depth + 1)? {
                    CallOutcome::Thrown(value) => Ok(CallOutcome::Thrown(value)),
                    CallOutcome::Value(value) => self.initialize_derived(id, value, steps, depth),
                };
            }
            JsValue::Symbol(JsSymbol {
                id: UNINITIALIZED_THIS,
                description: None,
            })
        } else {
            let JsValue::Object(prototype) = self.get_object_property(new_target, "prototype")?
            else {
                return Err(JsError::type_error("invalid class prototype"));
            };
            let receiver =
                self.allocate_object(ObjectKind::Ordinary, Some(prototype), HashMap::new())?;
            match self.initialize_class_elements(id, receiver, false, steps, depth)? {
                CallOutcome::Thrown(value) => return Ok(CallOutcome::Thrown(value)),
                CallOutcome::Value(value) => value,
            }
        };
        match constructor {
            Some(member) => self.call_user_function(
                id,
                member.function.clone(),
                scope,
                this_value,
                arguments,
                steps,
                depth,
                Some(new_target),
            ),
            None => Ok(CallOutcome::Value(this_value)),
        }
    }

    fn initialize_derived(
        &mut self,
        id: ObjectId,
        value: JsValue,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let JsValue::Object(instance) = value else {
            return Err(JsError::type_error(
                "super constructor returned a non-object",
            ));
        };
        self.initialize_class_elements(id, instance, false, steps, depth)
    }

    // The base constructor must see the most derived prototype from the
    // start. An object explicitly returned by a base keeps its own prototype.
    fn construct_parent(
        &mut self,
        base: JsValue,
        new_target: ObjectId,
        arguments: Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        if let JsValue::Object(id) = base
            && let Some(function) = self.object(id)?.function.clone()
        {
            match function.implementation {
                FunctionImplementation::Class { template, closure } => {
                    return self.construct_class(
                        id, new_target, &template, closure, arguments, steps, depth,
                    );
                }
                FunctionImplementation::User { template, .. }
                    if !template.is_arrow && !template.is_method && !template.is_async =>
                {
                    let JsValue::Object(proto) =
                        self.get_object_property(new_target, "prototype")?
                    else {
                        return Err(JsError::type_error("invalid new target"));
                    };
                    let receiver = JsValue::Object(self.allocate_object(
                        ObjectKind::Ordinary,
                        Some(proto),
                        HashMap::new(),
                    )?);
                    return match self.call_with_new_target(
                        base,
                        receiver.clone(),
                        arguments,
                        steps,
                        depth,
                        Some(new_target),
                    )? {
                        CallOutcome::Value(JsValue::Object(id)) => {
                            Ok(CallOutcome::Value(JsValue::Object(id)))
                        }
                        CallOutcome::Value(_) => Ok(CallOutcome::Value(receiver)),
                        other => Ok(other),
                    };
                }
                _ => {}
            }
        }
        self.construct_value(base, arguments, steps, depth)
    }

    pub(super) fn call_super(
        &mut self,
        env: EnvironmentId,
        arguments: Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let Some(scope) = self.find_binding_environment(env, "this") else {
            return Err(JsError::reference("invalid super call"));
        };
        let JsValue::Object(id) = self.load_binding(env, "\0class")?.clone() else {
            return Err(JsError::reference("missing derived class"));
        };
        let JsValue::Object(target) = self.load_binding(env, "\0new-target")?.clone() else {
            return Err(JsError::type_error("missing new target"));
        };
        let base = self.load_binding(env, "\0super-static")?.clone();
        let receiver = match self.construct_parent(base, target, arguments, steps, depth + 1)? {
            CallOutcome::Value(value) => value,
            other => return Ok(other),
        };
        let binding = self.environments[scope.slot()]
            .bindings
            .get_mut("this")
            .unwrap();
        if !matches!(&binding.value,JsValue::Symbol(s) if s.id==UNINITIALIZED_THIS) {
            return Err(JsError::reference("super constructor already called"));
        }
        binding.value = receiver.clone();
        self.initialize_derived(id, receiver, steps, depth)
    }

    pub(super) fn super_property(
        &mut self,
        instruction: &Instruction,
        env: EnvironmentId,
        stack: &mut Vec<JsValue>,
    ) -> Result<(), JsError> {
        let assigned = matches!(instruction, Instruction::SetSuper)
            .then(|| stack.pop().expect("assigned value"));
        let key = stack.pop().expect("super key");
        let Some(JsValue::Object(base)) = stack.pop() else {
            return Err(JsError::type_error("invalid super base"));
        };
        let receiver = self.load_binding(env, "this")?.clone();
        let value = match &key {
            JsValue::Symbol(symbol) => {
                self.lookup_symbol_property(&JsValue::Object(base), symbol)?
            }
            _ => self.get_object_property(base, &to_property_key(key.clone()))?,
        };
        let descriptor = match &value {
            JsValue::Object(id) if self.object(*id)?.kind == ObjectKind::AccessorDescriptor => {
                Some(*id)
            }
            _ => None,
        };
        let result = if let Some(value) = assigned {
            value
        } else {
            let previous = if let Some(descriptor) = descriptor {
                match self.object(descriptor)?.properties.get("get").cloned() {
                    Some(get) => self.call_accessor(get, receiver.clone(), vec![])?,
                    None => JsValue::Undefined,
                }
            } else {
                value
            };
            let Instruction::UpdateSuper { op, prefix } = instruction else {
                stack.push(previous);
                return Ok(());
            };
            if matches!(previous, JsValue::Symbol(_)) {
                return Err(JsError::type_error("cannot convert Symbol to number"));
            }
            let updated = apply_update(*op, &previous)?;
            stack.push(if *prefix { updated.clone() } else { previous });
            updated
        };
        if matches!(instruction, Instruction::SetSuper) {
            stack.push(result.clone());
        }
        if let Some(descriptor) = descriptor {
            let setter = self
                .object(descriptor)?
                .properties
                .get("set")
                .cloned()
                .ok_or_else(|| JsError::type_error("super property lacks setter"))?;
            self.call_accessor(setter, receiver, vec![result])?;
        } else if let JsValue::Symbol(symbol) = key {
            self.set_symbol_property(&receiver, &symbol, result)?;
        } else {
            self.set_property(&receiver, &to_property_key(key), result)?;
        }
        Ok(())
    }

    pub(super) fn class_constructor_result(
        &self,
        outcome: RunOutcome,
        env: EnvironmentId,
        derived: bool,
    ) -> Result<CallOutcome, JsError> {
        match outcome {
            RunOutcome::Thrown(value) => Ok(CallOutcome::Thrown(value)),
            RunOutcome::Returned(value @ JsValue::Object(_)) => Ok(CallOutcome::Value(value)),
            RunOutcome::Returned(value) if derived && value != JsValue::Undefined => Err(
                JsError::type_error("derived constructor must return an object or undefined"),
            ),
            _ => Ok(CallOutcome::Value(self.load_binding(env, "this")?.clone())),
        }
    }
}
