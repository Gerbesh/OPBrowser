//! Module environments live with the page VM. Imports are immutable local
//! names pointing to the exporting environment, never snapshots of its value.
use super::{
    EnvironmentId, EnvironmentKind, FunctionImplementation, HashMap, JsError, JsRuntime, JsValue,
    VariableKind,
};
use crate::CompiledModule;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleId(EnvironmentId);

type BindingTarget = (EnvironmentId, String);

#[derive(Debug, Default)]
pub(super) struct ModuleBindings {
    pub(super) imports: HashMap<String, BindingTarget>,
    exports: HashMap<String, BindingTarget>,
}

impl JsRuntime {
    pub(super) fn is_module_function(&self, value: &JsValue) -> bool {
        if !self.modules.is_empty()
            && let JsValue::Object(id) = value
            && let Ok(object) = self.object(*id)
            && let Some(function) = &object.function
            && let FunctionImplementation::User { closure, .. } = function.implementation
        {
            return self.environments[closure.slot()].module_code;
        }
        false
    }

    /// The host validates the entire graph, then evaluates dependencies first
    /// and supplies their handles in specifier order. It owns the final
    /// microtask checkpoint and the per-page deduplication by URL.
    pub fn evaluate_module(
        &mut self,
        module: &CompiledModule,
        dependencies: &[ModuleId],
    ) -> Result<ModuleId, JsError> {
        if module.imports.len() != dependencies.len() {
            return Err(JsError::syntax(0, "module dependencies do not match"));
        }
        let mut links = ModuleBindings::default();
        for (request, id) in module.imports.iter().zip(dependencies) {
            let dependency = self
                .modules
                .get(&id.0)
                .ok_or_else(|| JsError::reference("unknown module dependency"))?;
            for (name, alias) in &request.names {
                let target = dependency
                    .exports
                    .get(name)
                    .ok_or_else(|| JsError::syntax(0, "missing module export"))?;
                links.imports.insert(alias.clone(), target.clone());
            }
        }
        let env = self.allocate_environment(Some(self.global_env), EnvironmentKind::Module)?;
        self.declare_binding(env, "this", VariableKind::Const, true, JsValue::Undefined)?;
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
        self.execute_in(&module.body, env)?;
        Ok(ModuleId(env))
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
