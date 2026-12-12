//! Dynamic source stays inside the page's compiler and interpreter. Neither
//! entry point starts another runtime, drains the event loop, or resets steps.
use super::*;
use crate::{Token, TokenKind, bytecode::has_strict_directive};

const MAX_SOURCE_BYTES: usize = 16 * 1024;
const MAX_TOKENS: usize = 512;
const MAX_NESTING: usize = 8;
const MAX_RECURSIVE_OPERATORS: usize = 24;
const MAX_DYNAMIC_FRAMES: usize = 16;

// Bound parse/compile recursion before entering the recursive-descent parser.
// Count operators separately because an assignment or unary chain needs no
// parentheses. Use tokens so quoted strings and comments do not count.
fn checked_tokens(source: &str) -> Result<Vec<Token>, JsError> {
    let tokens = crate::tokenize(source)?;
    if tokens.len() > MAX_TOKENS {
        return Err(JsError::execution_limit(
            "dynamic script token budget exceeded",
        ));
    }
    let mut nesting = 0usize;
    let mut recursive = 0;
    for token in &tokens {
        use TokenKind::*;
        match token.kind {
            LeftParen | LeftBracket | LeftBrace | TemplateHead(_) => nesting += 1,
            RightParen | RightBracket | RightBrace | TemplateTail(_) => {
                nesting = nesting.saturating_sub(1)
            }
            Bang
            | Tilde
            | Plus
            | Minus
            | PlusPlus
            | MinusMinus
            | New
            | Void
            | Typeof
            | Delete
            | Equal
            | PlusEqual
            | MinusEqual
            | StarEqual
            | SlashEqual
            | PercentEqual
            | Power
            | PowerEqual
            | AmpEqual
            | PipeEqual
            | CaretEqual
            | ShiftLeftEqual
            | ShiftRightEqual
            | UnsignedShiftRightEqual
            | AmpAmpEqual
            | PipePipeEqual
            | QuestionQuestionEqual
            | Arrow
            | Question
            | If
            | While
            | For
            | Do
            | Colon => recursive += 1,
            _ => {}
        }
        if nesting > MAX_NESTING || recursive > MAX_RECURSIVE_OPERATORS {
            return Err(JsError::execution_limit(
                "dynamic script nesting budget exceeded",
            ));
        }
    }
    Ok(tokens)
}

// Reject invalid formal names before the first instruction can mutate the
// caller. Nested function and try bodies are compiled into separate templates.
fn validate_function(template: &FunctionTemplate, inherited_strict: bool) -> Result<(), JsError> {
    let strict = inherited_strict || template.strict;
    if strict || template.rest.is_some() {
        let mut names = std::collections::HashSet::new();
        for name in template.params.iter().chain(&template.rest) {
            if !names.insert(name) || (strict && matches!(name.as_str(), "eval" | "arguments")) {
                return Err(JsError::syntax(0, "invalid function parameters"));
            }
        }
    }
    validate_nested_functions(&template.code, strict)
}

fn validate_nested_functions(code: &[Instruction], strict: bool) -> Result<(), JsError> {
    for instruction in code {
        match instruction {
            Instruction::CreateFunction(template) => validate_function(template, strict)?,
            Instruction::Try { template, .. } => {
                validate_nested_functions(&template.try_code, strict)?;
                for body in [&template.catch_code, &template.finally_code]
                    .into_iter()
                    .flatten()
                {
                    validate_nested_functions(body, strict)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

impl JsRuntime {
    pub(super) fn is_strict_function(&self, value: &JsValue) -> bool {
        if let JsValue::Object(id) = value
            && let Ok(object) = self.object(*id)
            && let Some(function) = &object.function
            && let FunctionImplementation::User { closure, template } = &function.implementation
        {
            return template.strict
                || template.is_method
                || self.environments[closure.slot()].strict;
        }
        false
    }

    pub(super) fn install_dynamic_builtins(&mut self) -> Result<(), JsError> {
        let prototype = self.function_prototype;
        let constructor =
            self.allocate_lifecycle_method("Function", BuiltinFunction::FunctionConstructor)?;
        let eval = self.allocate_lifecycle_method("eval", BuiltinFunction::Eval)?;
        // Keep the original Object.prototype parent and the shared identity
        // already used by every callable allocated during startup.
        let object = self.object_mut(prototype)?;
        object.kind = ObjectKind::Function;
        object.function = Some(FunctionObject {
            implementation: FunctionImplementation::Builtin(BuiltinFunction::FunctionPrototype),
        });
        object
            .properties
            .insert("name".into(), JsValue::String(String::new()));
        object
            .properties
            .insert("constructor".into(), JsValue::Object(constructor));
        self.object_mut(constructor)?
            .properties
            .insert("prototype".into(), JsValue::Object(prototype));
        for (id, length) in [(prototype, 0.0), (constructor, 1.0), (eval, 1.0)] {
            self.object_mut(id)?
                .properties
                .insert("length".into(), JsValue::Number(length));
            for name in ["name", "length"] {
                self.set_property_attributes(
                    id,
                    PropertyKey::Name(name.into()),
                    PropertyAttributes {
                        writable: false,
                        enumerable: false,
                        configurable: true,
                    },
                )?;
            }
        }
        self.set_property_attributes(
            constructor,
            PropertyKey::Name("prototype".into()),
            PropertyAttributes {
                writable: false,
                enumerable: false,
                configurable: false,
            },
        )?;
        for name in ["constructor", "call", "apply", "bind"] {
            self.set_property_attributes(
                prototype,
                PropertyKey::Name(name.into()),
                PropertyAttributes {
                    enumerable: false,
                    ..PropertyAttributes::default()
                },
            )?;
        }
        self.install_global_binding(
            "Function",
            JsValue::Object(constructor),
            true,
            VariableKind::Var,
        );
        self.install_global_binding("eval", JsValue::Object(eval), true, VariableKind::Var);
        Ok(())
    }

    pub(super) fn is_intrinsic_eval(&self, value: &JsValue) -> Result<bool, JsError> {
        if self.foreign_realm(value).is_some() {
            return Ok(false);
        }
        let JsValue::Object(id) = value else {
            return Ok(false);
        };
        Ok(matches!(
            &self.object(*id)?.function,
            Some(FunctionObject {
                implementation: FunctionImplementation::Builtin(BuiltinFunction::Eval)
            })
        ))
    }

    fn charge_dynamic_source(
        &self,
        bytes: usize,
        steps: &mut usize,
        call_depth: usize,
    ) -> Result<(), JsError> {
        if call_depth > self.call_depth_budget
            || self.active_execution_depth.load(Ordering::Relaxed) >= MAX_DYNAMIC_FRAMES
        {
            return Err(JsError::execution_limit(
                "dynamic script call depth exceeded",
            ));
        }
        if bytes > MAX_SOURCE_BYTES {
            return Err(JsError::execution_limit(
                "dynamic source byte budget exceeded",
            ));
        }
        *steps = steps.saturating_add(bytes);
        if *steps > self.instruction_budget {
            return Err(JsError::execution_limit(
                "dynamic compilation exceeded instruction budget",
            ));
        }
        Ok(())
    }

    fn dynamic_error(&mut self, error: JsError) -> Result<CallOutcome, JsError> {
        if error.kind != JsErrorKind::Syntax {
            return Err(error);
        }
        let id =
            self.allocate_error_object("SyntaxError", &error.message, self.syntax_error_prototype)?;
        Ok(CallOutcome::Thrown(JsValue::Object(id)))
    }

    pub(super) fn dynamic_eval(
        &mut self,
        arguments: Vec<JsValue>,
        parent: EnvironmentId,
        steps: &mut usize,
        call_depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let input = arguments.into_iter().next().unwrap_or(JsValue::Undefined);
        let JsValue::String(source) = input else {
            return Ok(CallOutcome::Value(input));
        };
        self.charge_dynamic_source(source.len(), steps, call_depth)?;
        let program = match checked_tokens(&source).and_then(|tokens| {
            crate::parser::parse_dynamic_program(
                &source,
                tokens,
                false,
                self.find_binding_environment(parent, "\0new-target")
                    .is_some(),
            )
        }) {
            Ok(program) => program,
            Err(error) => return self.dynamic_error(error),
        };
        let strict =
            self.environments[parent.slot()].strict || has_strict_directive(&program.statements);
        let script = crate::bytecode::compile_program(&program);
        if let Err(error) = validate_nested_functions(&script.code, strict) {
            return self.dynamic_error(error);
        }
        // let/const never escape eval. Sloppy var targets the nearest caller
        // variable environment. A strict eval keeps its own var declarations.
        let scope = if strict {
            EnvironmentKind::Function
        } else {
            EnvironmentKind::Block
        };
        let env = self.allocate_environment(Some(parent), scope)?;
        self.environments[env.slot()].strict = strict;
        match self.run_code(&script.code, env, steps, call_depth) {
            Ok(RunOutcome::Complete(value)) => Ok(CallOutcome::Value(value)),
            Ok(RunOutcome::Thrown(value)) => Ok(CallOutcome::Thrown(value)),
            Ok(_) => Err(JsError::type_error("invalid control flow out of eval")),
            Err(error) => self.dynamic_error(error),
        }
    }

    pub(super) fn dynamic_function(
        &mut self,
        arguments: Vec<JsValue>,
        steps: &mut usize,
        call_depth: usize,
    ) -> Result<CallOutcome, JsError> {
        self.charge_dynamic_source(0, steps, call_depth)?;
        let parameter_count = arguments.len().saturating_sub(1);
        let mut params = String::new();
        let mut body = String::new();
        for (index, value) in arguments.into_iter().enumerate() {
            let source = match self.coerce_with_methods(
                value,
                ["toString", "valueOf"],
                steps,
                call_depth,
            )? {
                CallOutcome::Thrown(value) => return Ok(CallOutcome::Thrown(value)),
                CallOutcome::Value(JsValue::Symbol(_)) => {
                    return Err(JsError::type_error(
                        "cannot convert a symbol to function source",
                    ));
                }
                CallOutcome::Value(JsValue::String(source)) => source,
                CallOutcome::Value(value) => value.to_js_string(),
            };
            if params.len().saturating_add(source.len()).saturating_add(1) > MAX_SOURCE_BYTES {
                return Err(JsError::execution_limit(
                    "dynamic source byte budget exceeded",
                ));
            }
            if index == parameter_count {
                body = source;
            } else {
                if index > 0 {
                    params.push(',');
                }
                params.push_str(&source);
            }
        }
        self.charge_dynamic_source(params.len() + body.len(), steps, call_depth)?;
        params.push_str("\n)");
        let (names, mut statements) = match checked_tokens(&params)
            .and_then(|tokens| crate::parser::parse_dynamic_parameters(&params, tokens))
        {
            Ok(parsed) => parsed,
            Err(error) => return self.dynamic_error(error),
        };
        let program = match checked_tokens(&body)
            .and_then(|tokens| crate::parser::parse_dynamic_program(&body, tokens, true, false))
        {
            Ok(program) => program,
            Err(error) => return self.dynamic_error(error),
        };
        if has_strict_directive(&program.statements)
            && (!statements.is_empty()
                || names
                    .iter()
                    .any(|name| name.starts_with(crate::parser::REST_PARAMETER_PREFIX)))
        {
            return self.dynamic_error(JsError::syntax(
                0,
                "strict directive with non-simple parameters",
            ));
        }
        statements.extend(program.statements);
        let template = crate::bytecode::compile_function_template(
            None,
            &names,
            &statements,
            false,
            false,
            false,
        );
        if let Err(error) = validate_function(&template, false) {
            return self.dynamic_error(error);
        }
        let function = self.allocate_function(template, self.global_env)?;
        self.object_mut(function)?
            .properties
            .insert("name".into(), JsValue::String("anonymous".into()));
        Ok(CallOutcome::Value(JsValue::Object(function)))
    }
}
