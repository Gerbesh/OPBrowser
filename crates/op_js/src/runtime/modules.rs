//! Module environments live with the page VM. Imports are immutable local
//! names pointing to the exporting environment, never snapshots of its value.
use super::{
    CallOutcome, EnvironmentId, EnvironmentKind, HashMap, JsError, JsRuntime, JsValue, ObjectId,
    ObjectKind, PropertyAttributes, PropertyKey, TraceWork, VariableKind, trace_js_value,
};
use crate::CompiledModule;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleId(EnvironmentId);

type BindingTarget = (EnvironmentId, String);

#[derive(Debug, Default)]
pub(super) struct ModuleBindings {
    pub(super) imports: HashMap<String, BindingTarget>,
    exports: HashMap<String, BindingTarget>,
    namespace: Option<ObjectId>,
    meta: Option<ObjectId>,
    base: Option<String>,
}

#[derive(Debug)]
pub struct ModuleRequest {
    pub specifier: String,
    pub base: Option<String>,
    resolve: JsValue,
    reject: JsValue,
}

#[derive(Default, Debug)]
pub(super) struct ImportQueue {
    pub(super) factory: Option<JsValue>,
    requests: std::collections::VecDeque<ModuleRequest>,
    remaining: usize,
    open: bool,
}

impl JsRuntime {
    /// The host validates the entire graph, then evaluates dependencies first
    /// and supplies their handles in specifier order. It owns the final
    /// microtask checkpoint and the per-page deduplication by URL.
    pub fn evaluate_module(
        &mut self,
        module: &CompiledModule,
        dependencies: &[ModuleId],
    ) -> Result<ModuleId, JsError> {
        let links = dependencies.iter().copied().map(Some).collect::<Vec<_>>();
        self.evaluate_linked_module(module, &links, None)
    }

    /// A missing dependency handle denotes a namespace reference to this
    /// module itself. General cycles still require a separate linking phase.
    pub fn evaluate_linked_module(
        &mut self,
        module: &CompiledModule,
        dependencies: &[Option<ModuleId>],
        base: Option<String>,
    ) -> Result<ModuleId, JsError> {
        if module.imports.len() != dependencies.len() {
            return Err(JsError::syntax(0, "module dependencies do not match"));
        }
        let env = self.allocate_environment(Some(self.global_env), EnvironmentKind::Module)?;
        self.declare_binding(env, "this", VariableKind::Const, true, JsValue::Undefined)?;
        let mut links = ModuleBindings {
            base,
            ..Default::default()
        };
        let mut namespaces = Vec::new();
        for (request, id) in module.imports.iter().zip(dependencies) {
            for (name, alias) in &request.names {
                if name == "*" {
                    namespaces.push((alias.clone(), id.map_or(env, |i| i.0)));
                    continue;
                }
                let target = id
                    .and_then(|id| self.modules.get(&id.0))
                    .and_then(|m| m.exports.get(name))
                    .ok_or_else(|| JsError::syntax(0, "missing module export"))?;
                links.imports.insert(alias.clone(), target.clone());
            }
        }
        for alias in links.imports.keys() {
            self.declare_binding(env, alias, VariableKind::Const, true, JsValue::Undefined)?;
        }
        for (name, local) in &module.exports {
            let target = links
                .imports
                .get(local)
                .cloned()
                .unwrap_or_else(|| (env, local.clone()));
            links.exports.insert(name.clone(), target);
        }
        self.modules.insert(env, links);
        for (alias, owner) in namespaces {
            let namespace = self.module_namespace(owner)?;
            self.declare_binding(env, &alias, VariableKind::Const, true, namespace)?;
        }
        let result = self.execute_in(&module.body, env)?;
        if module.await_result {
            self.drain_microtasks();
            if let JsValue::Object(id) = result
                && self.get_object_property(id, "_promiseBrand")?.is_truthy()
            {
                match self.get_object_property(id, "_state")? {
                    JsValue::Number(1.0) => (),
                    JsValue::Number(2.0) => {
                        return Err(JsError::exception(
                            self.describe_thrown_value(&self.get_object_property(id, "_value")?),
                        ));
                    }
                    _ => return Err(JsError::type_error("top-level await remains pending")),
                }
            }
        }
        Ok(ModuleId(env))
    }

    pub(super) fn module_property(
        &self,
        owner: EnvironmentId,
        name: &str,
    ) -> Result<JsValue, JsError> {
        let Some((env, local)) = self.modules.get(&owner).and_then(|m| m.exports.get(name)) else {
            return Ok(JsValue::Undefined);
        };
        self.environments[env.slot()]
            .bindings
            .get(local)
            .map(|v| v.value.clone())
            .ok_or_else(|| JsError::reference("uninitialized module export"))
    }

    fn module_namespace(&mut self, owner: EnvironmentId) -> Result<JsValue, JsError> {
        let links = self
            .modules
            .get(&owner)
            .ok_or_else(|| JsError::reference("unknown module"))?;
        if let Some(id) = links.namespace {
            return Ok(JsValue::Object(id));
        }
        let props = links
            .exports
            .keys()
            .cloned()
            .map(|name| (name, JsValue::Undefined))
            .collect();
        let id = self.allocate_object(ObjectKind::ModuleNamespace(owner), None, props)?;
        let names = self
            .object(id)?
            .properties
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        for name in names {
            self.set_property_attributes(
                id,
                PropertyKey::Name(name),
                PropertyAttributes {
                    enumerable: true,
                    writable: false,
                    configurable: false,
                },
            )?;
        }
        self.modules.get_mut(&owner).unwrap().namespace = Some(id);
        Ok(JsValue::Object(id))
    }

    fn enclosing_module(&self, mut env: EnvironmentId) -> Option<EnvironmentId> {
        loop {
            if self.modules.contains_key(&env) {
                return Some(env);
            }
            env = self.environments[env.slot()].parent?;
        }
    }

    pub(super) fn import_meta(&mut self, env: EnvironmentId) -> Result<JsValue, JsError> {
        let owner = self
            .enclosing_module(env)
            .ok_or_else(|| JsError::syntax(0, "import.meta outside module"))?;
        let links = &self.modules[&owner];
        if let Some(id) = links.meta {
            return Ok(JsValue::Object(id));
        }
        let mut props = HashMap::new();
        if let Some(base) = &links.base {
            props.insert("url".into(), JsValue::String(base.clone()));
        }
        let id = self.allocate_object(ObjectKind::Ordinary, None, props)?;
        self.modules.get_mut(&owner).unwrap().meta = Some(id);
        Ok(JsValue::Object(id))
    }

    pub(super) fn trace_module_objects(&self, pending: &mut Vec<TraceWork>) {
        for m in self.modules.values() {
            pending.extend(m.namespace.into_iter().chain(m.meta).map(TraceWork::Object));
        }
        if let Some(value) = &self.imports.factory {
            trace_js_value(pending, value);
        }
        for item in &self.imports.requests {
            trace_js_value(pending, &item.resolve);
            trace_js_value(pending, &item.reject);
        }
    }

    pub fn enable_module_requests(&mut self, limit: usize) {
        self.imports.open = true;
        self.imports.remaining = limit.min(16);
    }

    pub fn take_module_request(&mut self) -> Option<ModuleRequest> {
        self.imports.requests.pop_front()
    }

    pub fn close_module_requests(&mut self) {
        self.imports.open = false;
    }

    pub(super) fn queue_import(
        &mut self,
        env: EnvironmentId,
        specifier: JsValue,
        mode: (crate::ImportPhase, JsValue),
        steps: &mut usize,
        depth: usize,
    ) -> Result<JsValue, JsError> {
        let factory = self
            .imports
            .factory
            .clone()
            .ok_or_else(|| JsError::type_error("module promise capability unavailable"))?;
        let CallOutcome::Value(pair) =
            self.call_value(factory, JsValue::Undefined, vec![], steps, depth + 1)?
        else {
            return Err(JsError::type_error("module promise capability failed"));
        };
        let promise = self.get_property(&pair, "promise")?;
        let base = self
            .enclosing_module(env)
            .and_then(|e| self.modules[&e].base.clone());
        let request = ModuleRequest {
            specifier: specifier.to_js_string(),
            base,
            resolve: self.get_property(&pair, "resolve")?,
            reject: self.get_property(&pair, "reject")?,
        };
        // Never fetch a phase or an attributed request as an ordinary JS module.
        let supported = mode.0 == crate::ImportPhase::Evaluation
            && match &mode.1 {
                JsValue::Undefined => true,
                JsValue::Object(_) => {
                    matches!(self.get_property(&mode.1, "with"), Ok(JsValue::Undefined))
                }
                _ => false,
            };
        if !supported
            || !self.imports.open
            || self.imports.remaining == 0
            || request.specifier.len() > 8192
        {
            self.complete_module_request(request, None)?;
        } else {
            self.imports.remaining -= 1;
            self.imports.requests.push_back(request);
        }
        Ok(promise)
    }

    pub fn complete_module_request(
        &mut self,
        request: ModuleRequest,
        result: Option<ModuleId>,
    ) -> Result<(), JsError> {
        let (callback, value) = if let Some(id) = result {
            (request.resolve, self.module_namespace(id.0)?)
        } else {
            let error = self.allocate_error_object(
                "TypeError",
                "module import failed",
                self.type_error_prototype,
            )?;
            (request.reject, JsValue::Object(error))
        };
        match self.call_value(callback, JsValue::Undefined, vec![value], &mut 0, 1)? {
            CallOutcome::Value(_) => Ok(()),
            CallOutcome::Thrown(e) => Err(JsError::exception(self.describe_thrown_value(&e))),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{JsErrorKind, JsRuntime, JsValue, compile_module};

    #[test]
    fn module_closures_and_aliased_imports_stay_live_across_idle_gc() {
        let mut vm = JsRuntime::new();
        vm.eval_script("var result = ''; var count = 100;").unwrap();
        let counter = compile_module(
            "export let count=0; export function bump(){ count++; } export default 'ok';",
        )
        .unwrap();
        let bridge=compile_module("import tag,{count as n, bump} from './counter.js'; export { n as current, bump, tag };").unwrap();
        bridge.check_import(0, &counter).unwrap();
        let handle = vm.evaluate_module(&counter, &[]).unwrap();
        let bridge = vm.evaluate_module(&bridge, &[handle]).unwrap();
        vm.collect_garbage_with_roots(&[]).unwrap();
        let entry = compile_module(
            "import {current,bump,tag} from './bridge.js'; bump(); result=tag+current;",
        )
        .unwrap();
        vm.evaluate_module(&entry, &[bridge]).unwrap();
        assert_eq!(
            vm.eval_script("result+':'+count").unwrap(),
            JsValue::String("ok1:100".into())
        );
        let write = compile_module("import {current} from './bridge.js';current=9;").unwrap();
        assert_eq!(
            vm.evaluate_module(&write, &[bridge]).unwrap_err().kind,
            JsErrorKind::Type
        );
    }

    #[test]
    fn module_scope_and_this_are_isolated_from_classic_code() {
        let mut vm = JsRuntime::new();
        vm.eval_script("var result=false;").unwrap();
        let module=compile_module("var hidden=4; function read(){return this;} result=this===undefined && read()===undefined;").unwrap();
        vm.evaluate_module(&module, &[]).unwrap();
        assert_eq!(
            vm.eval_script("result && typeof hidden==='undefined' && typeof read==='undefined'")
                .unwrap(),
            JsValue::Boolean(true)
        );
        let bad = compile_module("function f(){leaked=3;}f();").unwrap();
        assert_eq!(
            vm.evaluate_module(&bad, &[]).unwrap_err().kind,
            JsErrorKind::Reference
        );
        assert_eq!(
            vm.eval_script("typeof leaked").unwrap(),
            JsValue::String("undefined".into())
        );
    }
}
