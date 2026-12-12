//! Opt-in Test262 host. Each realm has its own global record and intrinsics
//! in the same GC heap. Host resources and browser APIs are never installed
//! on the additional globals.
use super::*;

const MAX_ADDITIONAL_REALMS: usize = 8;

#[derive(Debug)]
struct Realm {
    env: EnvironmentId,
    global: ObjectId,
    object: ObjectId,
    function: ObjectId,
    array: ObjectId,
    error: ObjectId,
    type_error: ObjectId,
    reference_error: ObjectId,
    syntax_error: ObjectId,
    range_error: ObjectId,
}

#[derive(Debug)]
pub(super) struct Registry {
    realms: Vec<Realm>,
    active: usize,
    builtins: HashMap<ObjectId, usize>,
    pub(super) installing: bool,
}

impl Registry {
    pub(super) fn note_function(&mut self, id: ObjectId) {
        if self.installing {
            self.builtins.insert(id, self.active);
        }
    }

    pub(super) fn trace(&self, pending: &mut Vec<TraceWork>) {
        for r in &self.realms {
            pending.push(TraceWork::Environment(r.env));
            pending.extend(
                [
                    r.global,
                    r.object,
                    r.function,
                    r.array,
                    r.error,
                    r.type_error,
                    r.reference_error,
                    r.syntax_error,
                    r.range_error,
                ]
                .into_iter()
                .map(TraceWork::Object),
            );
        }
    }
}

impl JsRuntime {
    /// Only the offline Test262 harness opts into this host object.
    #[doc(hidden)]
    pub fn install_test262_host(&mut self) -> Result<(), JsError> {
        let create =
            self.allocate_lifecycle_method("createRealm", BuiltinFunction::Test262CreateRealm)?;
        self.object_mut(create)?
            .properties
            .insert("length".into(), JsValue::Number(0.));
        let host = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::from([
                ("global".into(), JsValue::Object(self.global_object)),
                ("createRealm".into(), JsValue::Object(create)),
            ]),
        )?;
        self.install_global_binding("$262", JsValue::Object(host), true, VariableKind::Var);
        Ok(())
    }

    fn primary_realm(&self) -> Realm {
        Realm {
            env: self.global_env,
            global: self.global_object,
            object: self.object_prototype,
            function: self.function_prototype,
            array: self.array_prototype,
            error: self.error_prototype,
            type_error: self.type_error_prototype,
            reference_error: self.reference_error_prototype,
            syntax_error: self.syntax_error_prototype,
            range_error: self.range_error_prototype,
        }
    }

    fn new_realm(&mut self) -> Result<Realm, JsError> {
        let env = self.allocate_environment(None, EnvironmentKind::Global)?;
        let object = self.allocate_object(ObjectKind::Ordinary, None, HashMap::new())?;
        let global = self.allocate_object(ObjectKind::Ordinary, Some(object), HashMap::new())?;
        let function = self.allocate_object(ObjectKind::Ordinary, Some(object), HashMap::new())?;
        let array = self.allocate_object(ObjectKind::Ordinary, Some(object), HashMap::new())?;
        let mut error_proto = |name: &str, parent| {
            self.allocate_object(
                ObjectKind::Ordinary,
                Some(parent),
                HashMap::from([
                    ("name".into(), JsValue::String(name.into())),
                    ("message".into(), JsValue::String(String::new())),
                ]),
            )
        };
        let error = error_proto("Error", object)?;
        Ok(Realm {
            env,
            global,
            object,
            function,
            array,
            error,
            type_error: error_proto("TypeError", error)?,
            reference_error: error_proto("ReferenceError", error)?,
            syntax_error: error_proto("SyntaxError", error)?,
            range_error: error_proto("RangeError", error)?,
        })
    }

    fn initialize_realm(&mut self) -> Result<CallOutcome, JsError> {
        self.install_global_binding(
            "this",
            JsValue::Object(self.global_object),
            false,
            VariableKind::Const,
        );
        self.install_global_binding(
            "globalThis",
            JsValue::Object(self.global_object),
            true,
            VariableKind::Var,
        );
        for (name, method, arity) in [
            ("call", BuiltinFunction::FunctionCall, 1.),
            ("apply", BuiltinFunction::FunctionApply, 2.),
            ("bind", BuiltinFunction::FunctionBind, 1.),
        ] {
            let id = self.allocate_lifecycle_method(name, method)?;
            self.object_mut(id)?
                .properties
                .insert("length".into(), JsValue::Number(arity));
            self.object_mut(self.function_prototype)?
                .properties
                .insert(name.into(), JsValue::Object(id));
        }
        for (name, method, prototype) in [
            ("Error", BuiltinFunction::Error, self.error_prototype),
            (
                "TypeError",
                BuiltinFunction::TypeError,
                self.type_error_prototype,
            ),
            (
                "ReferenceError",
                BuiltinFunction::ReferenceError,
                self.reference_error_prototype,
            ),
            (
                "SyntaxError",
                BuiltinFunction::SyntaxError,
                self.syntax_error_prototype,
            ),
            (
                "RangeError",
                BuiltinFunction::RangeError,
                self.range_error_prototype,
            ),
        ] {
            self.install_error_constructor(name, method, prototype)?;
        }
        self.install_dynamic_builtins()?;
        self.install_standard_primitives()?;
        self.install_library()?;
        self.install_test262_host()?;
        Ok(CallOutcome::Value(
            self.global("$262").expect("installed host").clone(),
        ))
    }

    pub(super) fn create_test_realm(&mut self) -> Result<CallOutcome, JsError> {
        if self.test_realms.is_none() {
            self.test_realms = Some(Box::new(Registry {
                realms: vec![self.primary_realm()],
                active: 0,
                builtins: HashMap::new(),
                installing: false,
            }));
        }
        let index = self.test_realms.as_ref().unwrap().realms.len();
        if index > MAX_ADDITIONAL_REALMS {
            return Err(JsError::execution_limit("test realm budget exceeded"));
        }
        let fresh = self.new_realm()?;
        let registry = self.test_realms.as_mut().unwrap();
        registry.builtins.insert(fresh.function, index);
        registry.realms.push(fresh);
        registry.installing = true;
        let prior = self.select_realm(index);
        let result = self.initialize_realm();
        self.select_realm(prior);
        self.test_realms.as_mut().unwrap().installing = false;
        result
    }

    fn select_realm(&mut self, index: usize) -> usize {
        let registry = self.test_realms.as_mut().unwrap();
        let r = &registry.realms[index];
        self.global_env = r.env;
        self.global_object = r.global;
        self.object_prototype = r.object;
        self.function_prototype = r.function;
        self.array_prototype = r.array;
        self.error_prototype = r.error;
        self.type_error_prototype = r.type_error;
        self.reference_error_prototype = r.reference_error;
        self.syntax_error_prototype = r.syntax_error;
        self.range_error_prototype = r.range_error;
        std::mem::replace(&mut registry.active, index)
    }

    // Builtin realm identity survives prototype mutation. User functions
    // inherit the global record captured in their lexical environment.
    pub(super) fn foreign_realm(&self, callee: &JsValue) -> Option<usize> {
        let registry = self.test_realms.as_ref()?;
        let JsValue::Object(id) = callee else {
            return None;
        };
        let function = self.object(*id).ok()?.function.as_ref()?;
        let index = match &function.implementation {
            FunctionImplementation::User { closure, .. }
            | FunctionImplementation::Class { closure, .. } => {
                let mut env = *closure;
                while let Some(parent) = self.environments[env.slot()].parent {
                    env = parent;
                }
                registry.realms.iter().position(|r| r.env == env)?
            }
            FunctionImplementation::Builtin(_) => *registry.builtins.get(id).unwrap_or(&0),
            FunctionImplementation::Bound { .. } => return None,
        };
        (index != registry.active).then_some(index)
    }

    pub(super) fn call_in_test_realm(
        &mut self,
        callee: JsValue,
        receiver: JsValue,
        arguments: Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let previous = self
            .foreign_realm(&callee)
            .map(|realm| self.select_realm(realm));
        let result = self.call_with_new_target(callee, receiver, arguments, steps, depth, None);
        if let Some(index) = previous {
            self.select_realm(index);
        }
        result
    }

    pub(super) fn in_realm<T>(
        &mut self,
        index: usize,
        run: impl FnOnce(&mut Self) -> Result<T, JsError>,
    ) -> Result<T, JsError> {
        let prior = self.select_realm(index);
        let result = run(self);
        self.select_realm(prior);
        result
    }
}
