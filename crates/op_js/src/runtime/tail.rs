//! Reuse an unobservable activation for a named self call in tail position.
//! Branches can jump directly to a return. Cleanup and guarded calls cannot.
use super::*;

impl JsRuntime {
    pub(super) fn restart_tail(
        &mut self,
        code: &[Instruction],
        ip: usize,
        env: EnvironmentId,
        callee: &JsValue,
        args: &[JsValue],
    ) -> bool {
        let mut next = ip + 1;
        while let Some(Instruction::Jump(target)) = code.get(next) {
            if *target <= next {
                return false;
            }
            next = *target;
        }
        if !matches!(code.get(next), Some(Instruction::Return)) {
            return false;
        }
        let JsValue::Object(id) = callee else {
            return false;
        };
        let Ok(object) = self.object(*id) else {
            return false;
        };
        let Some(FunctionImplementation::User { template, .. }) =
            object.function.as_ref().map(|f| &f.implementation)
        else {
            return false;
        };
        if !std::ptr::eq(template.code.as_slice(), code)
            || template.is_async
            || template.is_method
            || template.is_generator
            || template.is_arrow
            || template.rest.is_some()
        {
            return false;
        }
        let Some(name) = &template.name else {
            return false;
        };
        let scope = &self.environments[env.slot()];
        if scope.kind != EnvironmentKind::Function
            || !scope.bindings.get(name).is_some_and(|b| b.value == *callee)
        {
            return false;
        }
        // No closure, eval or environment-local binding may escape or survive a restart.
        // Conservatively reject bodies with mutable local declarations or try scopes.
        if code.iter().any(|ins| match ins {
            Instruction::Load(n) | Instruction::LoadCallee(n) | Instruction::TypeofBinding(n) => {
                matches!(n.as_str(), "this" | "arguments" | "eval" | "\0new-target")
            }
            Instruction::EnterWith
            | Instruction::PrepareParameters(_)
            | Instruction::CreateFunction(_)
            | Instruction::CreateClass(_)
            | Instruction::Declare { .. }
            | Instruction::Try { .. }
            | Instruction::Call {
                direct_eval: true, ..
            } => true,
            _ => false,
        }) {
            return false;
        }
        let template = Arc::clone(template);
        let bindings = &mut self.environments[env.slot()].bindings;
        for (index, param) in template.params.iter().enumerate() {
            let binding = bindings.get_mut(param).expect("function parameter");
            binding.value = args.get(index).cloned().unwrap_or(JsValue::Undefined);
        }
        true
    }
}
