use crate::parser::BindingTarget;
use crate::{
    AssignmentTarget, BinaryOp, CatchClause, Expression, ForInitializer, JsError, JsValue,
    LogicalOp, ObjectPropertyKind, Program, Statement, SwitchCase, UnaryOp, UpdateOp,
    VariableDeclarator, VariableKind,
};
use std::sync::Arc;
pub(crate) mod classes;

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledScript {
    pub(crate) code: Vec<Instruction>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FunctionTemplate {
    pub(crate) name: Option<String>,
    pub(crate) params: Vec<String>,
    pub(crate) rest: Option<String>,
    pub(crate) code: Vec<Instruction>,
    pub(crate) is_arrow: bool,
    pub(crate) is_method: bool,
    pub(crate) is_async: bool,
    pub(crate) is_generator: bool,
    pub(crate) strict: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TryTemplate {
    pub(crate) try_code: Vec<Instruction>,
    pub(crate) catch_param: Option<String>,
    pub(crate) catch_code: Option<Vec<Instruction>>,
    pub(crate) finally_code: Option<Vec<Instruction>>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LabeledJump {
    pub(crate) name: String,
    pub(crate) target: usize,
    pub(crate) unwind: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Instruction {
    Push(JsValue),
    Yield,
    YieldStar,
    GeneratorAwait,
    Load(String),
    LoadCallee(String),
    TypeofBinding(String),
    DeleteBinding(String),
    DeleteProperty,
    Declare {
        name: String,
        kind: VariableKind,
        has_initializer: bool,
    },
    DupAt(usize),
    PatternKey(usize),
    InferBindingName(String),
    PrepareParameters(Vec<String>),
    CheckObjectBinding,
    ObjectRest {
        saved: usize,
        refs: usize,
    },
    Assign(String),
    UpdateBinding {
        name: String,
        op: UpdateOp,
        prefix: bool,
    },
    UpdateProperty {
        op: UpdateOp,
        prefix: bool,
    },
    CreateObject,
    DefineObjectProperty {
        prototype_setter: bool,
        kind: ObjectPropertyKind,
    },
    CreateArray(Vec<bool>),
    CreateSpreadArray(Vec<bool>, Vec<usize>),
    TemplateStrings(Arc<crate::TemplateStrings>),
    CreateRegExp {
        pattern: String,
        flags: String,
    },
    DynamicImport {
        phase: crate::ImportPhase,
        options: bool,
    },
    ImportMeta,
    ToForOfValues,
    IteratorStart(bool),
    IteratorUsing,
    IteratorNext,
    IteratorUnpack,
    IteratorValue,
    IteratorSkip,
    IteratorRest,
    IteratorClose(bool),
    ToForInKeys,
    CreateFunction(Arc<FunctionTemplate>),
    CreateClass(Arc<classes::ClassTemplate>),
    ConstructSuper(usize, Vec<usize>),
    GetSuper,
    SetSuper,
    UpdateSuper {
        op: UpdateOp,
        prefix: bool,
    },
    GetProperty,
    SetProperty,
    Call {
        argument_count: usize,
        spread: Vec<usize>,
        has_receiver: bool,
        direct_eval: bool,
    },
    Construct(usize, Vec<usize>),
    Unary(UnaryOp),
    Binary(BinaryOp),
    Dup,
    Dup2,
    DiscardPropertyReference,
    Pop,
    EnterScope,
    EnterWith,
    ExitScope,
    UnwindScopes(usize),
    Jump(usize),
    JumpIfFalse(usize),
    JumpIfTrue(usize),
    JumpIfNullish(usize),
    Try {
        template: Arc<TryTemplate>,
        break_target: Option<usize>,
        break_unwind: usize,
        continue_target: Option<usize>,
        continue_unwind: usize,
        labeled_breaks: Vec<LabeledJump>,
        labeled_continues: Vec<LabeledJump>,
    },
    Throw,
    BreakSignal(Option<String>),
    ContinueSignal(Option<String>),
    Return,
    SetCompletion,
    Halt,
}

impl Instruction {
    pub(crate) fn suspends_async(&self) -> bool {
        match self {
            Self::GeneratorAwait => true,
            Self::Try { template, .. } => template.try_code.iter().any(Self::suspends_async),
            _ => false,
        }
    }
}

pub fn compile_script(source: &str) -> Result<CompiledScript, JsError> {
    let program = crate::parser::parse_executable_script(source)?;
    Ok(compile_program(&program))
}

pub(crate) fn compile_program(program: &Program) -> CompiledScript {
    let mut compiler = Compiler::default();
    compiler.variable_scope(&program.statements);
    compiler.code.push(Instruction::Halt);
    CompiledScript {
        code: compiler.code,
    }
}

#[derive(Default)]
struct Compiler {
    code: Vec<Instruction>,
    controls: Vec<ControlContext>,
    scope_depth: usize,
    next_private_loop: usize,
    pending_loop_labels: Vec<String>,
    iterator_loops: Vec<(usize, String, bool)>,
}

struct ControlContext {
    scope_depth: usize,
    is_loop: bool,
    unlabeled_breakable: bool,
    labels: Vec<String>,
    break_jumps: Vec<usize>,
    continue_jumps: Vec<usize>,
    break_try_patches: Vec<usize>,
    continue_try_patches: Vec<usize>,
    labeled_break_try_patches: Vec<usize>,
    labeled_continue_try_patches: Vec<usize>,
}

impl Compiler {
    fn statement(&mut self, statement: &Statement) {
        // Empty branches and zero-iteration loops complete with undefined.
        // Declarations instead preserve a preceding expression's completion.
        if matches!(
            statement,
            Statement::If { .. }
                | Statement::While { .. }
                | Statement::DoWhile { .. }
                | Statement::For { .. }
                | Statement::Switch { .. }
        ) {
            self.code.push(Instruction::Push(JsValue::Undefined));
            self.code.push(Instruction::SetCompletion);
        }
        match statement {
            Statement::Using { .. } => unreachable!("using rejected by executable parser"),
            Statement::Variable { kind, declarations } => {
                self.declarations(*kind, declarations);
            }
            Statement::Block(statements) => {
                self.block(statements);
            }
            Statement::With { object, body } => {
                self.expression(object);
                self.code.push(Instruction::EnterWith);
                self.scope_depth += 1;
                self.statement(body);
                self.scope_depth -= 1;
                self.code.push(Instruction::ExitScope);
            }
            Statement::If {
                test,
                consequent,
                alternate,
            } => self.if_statement(test, consequent, alternate.as_deref()),
            Statement::While { test, body } => self.while_statement(test, body),
            Statement::DoWhile { body, test } => self.do_while_statement(body, test),
            Statement::For {
                initializer,
                test,
                update,
                body,
            } => self.for_statement(initializer.as_ref(), test.as_ref(), update.as_ref(), body),
            Statement::ForOf {
                kind,
                name,
                iterable,
                body,
                is_await,
                is_using,
            } => self.iterator_loop(*kind, name, iterable, body, *is_await, *is_using),
            Statement::ForIn {
                kind,
                name,
                object,
                body,
            } => self.for_of_statement(*kind, name, object, body, true),
            Statement::Switch {
                discriminant,
                cases,
            } => self.switch_statement(discriminant, cases),
            Statement::Try {
                block,
                handler,
                finalizer,
            } => self.try_statement(block, handler.as_ref(), finalizer.as_deref()),
            Statement::Throw(value) => {
                self.expression(value);
                self.code.push(Instruction::Throw);
            }
            Statement::FunctionDeclaration {
                name,
                params,
                body,
                is_async,
                is_generator,
            } => {
                self.function_declaration(name, params, body, *is_async, *is_generator);
            }
            Statement::Return(value) => {
                if let Some(value) = value {
                    self.expression(value);
                } else {
                    self.code.push(Instruction::Push(JsValue::Undefined));
                }
                self.close_exited_loops(0);
                self.code.push(Instruction::Return);
            }
            Statement::Labeled { label, body } => self.labeled_statement(label, body),
            Statement::Break(label) => self.break_statement(label.as_deref()),
            Statement::Continue(label) => self.continue_statement(label.as_deref()),
            Statement::Expression(expression) => {
                self.expression(expression);
                self.code.push(Instruction::SetCompletion);
            }
            Statement::Empty => {}
        }
    }

    fn variable_scope(&mut self, statements: &[Statement]) {
        let names = crate::parser::scope::var_names(statements);
        let mut seen = std::collections::HashSet::new();
        for name in names {
            if seen.insert(name) {
                self.code.push(Instruction::Push(JsValue::Undefined));
                self.code.push(Instruction::Declare {
                    name: name.clone(),
                    kind: VariableKind::Var,
                    has_initializer: false,
                });
            }
        }
        self.statement_list(statements);
    }

    fn statement_list(&mut self, statements: &[Statement]) {
        for statement in statements {
            if let Statement::FunctionDeclaration {
                name,
                params,
                body,
                is_async,
                is_generator,
            } = statement
            {
                self.function_declaration(name, params, body, *is_async, *is_generator);
            }
        }
        for statement in statements {
            if !matches!(statement, Statement::FunctionDeclaration { .. }) {
                self.statement(statement);
            }
        }
    }

    fn function_declaration(
        &mut self,
        name: &str,
        params: &[String],
        body: &[Statement],
        is_async: bool,
        is_generator: bool,
    ) {
        let template = compile_function_template(
            Some(name.to_owned()),
            params,
            body,
            false,
            is_async,
            is_generator,
        );
        self.code.push(Instruction::CreateFunction(template));
        self.code.push(Instruction::Declare {
            name: name.to_owned(),
            kind: if (is_async || is_generator) && self.scope_depth != 0 {
                VariableKind::Let
            } else {
                VariableKind::Var
            },
            has_initializer: true,
        });
    }

    fn block(&mut self, statements: &[Statement]) {
        self.code.push(Instruction::EnterScope);
        self.scope_depth += 1;
        self.statement_list(statements);
        self.scope_depth -= 1;
        self.code.push(Instruction::ExitScope);
    }

    fn binding_default(&mut self, default: &Option<Expression>, target: &BindingTarget) {
        let name = match target {
            BindingTarget::Reference(AssignmentTarget::Identifier(name)) => Some(name),
            _ => None,
        };
        self.default_value(default.as_ref(), name);
    }

    fn default_value(&mut self, default: Option<&Expression>, name: Option<&String>) {
        if let Some(default) = default {
            self.code.push(Instruction::Dup);
            self.code.push(Instruction::Push(JsValue::Undefined));
            self.code.push(Instruction::Binary(BinaryOp::StrictEqual));
            let keep = self.emit_jump_if_false();
            self.code.push(Instruction::Pop);
            self.code.push(Instruction::Pop);
            self.expression(default);
            if let Some(name) = name
                && (matches!(
                    default,
                    Expression::Arrow { .. } | Expression::Function { name: None, .. }
                ) || matches!(default, Expression::Class(class) if class.name.is_none()))
            {
                self.code.push(Instruction::InferBindingName(name.clone()));
            }
            let done = self.emit_jump();
            self.patch_jump(keep, self.code.len());
            self.code.push(Instruction::Pop);
            self.patch_jump(done, self.code.len());
        }
    }

    // In a destructuring assignment, evaluate the reference before fetching
    // the next value. The property key is converted only at PutValue.
    fn binding_reference(&mut self, target: &BindingTarget) -> usize {
        if let BindingTarget::Reference(AssignmentTarget::Member { object, property }) = target {
            self.expression(object);
            self.expression(property);
            2
        } else {
            0
        }
    }

    fn bind_target(&mut self, target: &BindingTarget, kind: Option<VariableKind>) {
        match target {
            BindingTarget::Array(items) => self.bind_array(items, kind),
            BindingTarget::Object(pattern) => self.bind_object(pattern, kind),
            BindingTarget::Reference(AssignmentTarget::Identifier(name)) => {
                if let Some(kind) = kind {
                    self.code.push(Instruction::Declare {
                        name: name.clone(),
                        kind,
                        has_initializer: true,
                    });
                } else {
                    self.code.push(Instruction::Assign(name.clone()));
                    self.code.push(Instruction::Pop);
                }
            }
            BindingTarget::Reference(AssignmentTarget::Member { object, .. }) => {
                self.code.push(Instruction::PatternKey(1));
                self.code.push(if classes::is_super(object) {
                    Instruction::SetSuper
                } else {
                    Instruction::SetProperty
                });
                self.code.push(Instruction::Pop);
            }
        }
    }

    fn bind_object(&mut self, pattern: &crate::ObjectBinding, kind: Option<VariableKind>) {
        self.code.push(Instruction::CheckObjectBinding);
        let mut saved = 0;
        for property in &pattern.properties {
            // Keep already-coerced keys only when a following rest needs them.
            // A member reference also requires keeping the source key under it.
            let keep = pattern.rest.is_some()
                || matches!(
                    property.target,
                    BindingTarget::Reference(AssignmentTarget::Member { .. })
                );
            if !keep {
                self.code.push(Instruction::Dup);
            }
            if let Some(computed) = &property.computed {
                self.expression(computed);
                self.code.push(Instruction::PatternKey(0));
            } else {
                self.code
                    .push(Instruction::Push(JsValue::String(property.key.clone())));
            }
            if keep {
                let refs = self.binding_reference(&property.target);
                self.code.push(Instruction::DupAt(saved + 1 + refs));
                self.code.push(Instruction::DupAt(1 + refs));
            }
            self.code.push(Instruction::GetProperty);
            self.binding_default(&property.default, &property.target);
            self.bind_target(&property.target, kind);
            if pattern.rest.is_some() {
                saved += 1;
            } else if keep {
                self.code.push(Instruction::Pop);
            }
        }
        if let Some(target) = &pattern.rest {
            let refs = self.binding_reference(target);
            self.code.push(Instruction::ObjectRest { saved, refs });
            self.bind_target(target, kind);
        } else {
            self.code.push(Instruction::Pop);
        }
    }

    fn bind_array(&mut self, names: &[Option<crate::ArrayBinding>], kind: Option<VariableKind>) {
        self.code.push(Instruction::IteratorStart(false));
        for item in names {
            let Some(item) = item else {
                self.code.push(Instruction::Dup);
                self.code.push(Instruction::IteratorSkip);
                continue;
            };
            let refs = self.binding_reference(&item.target);
            self.code.push(Instruction::DupAt(refs));
            if item.rest {
                self.code.push(Instruction::IteratorRest);
            } else {
                self.code.push(Instruction::IteratorValue);
                self.binding_default(&item.default, &item.target);
            }
            self.bind_target(&item.target, kind);
        }
        self.code.push(Instruction::IteratorClose(false));
    }

    fn parameter_list(&mut self, statements: &[Statement]) {
        let mut names = Vec::new();
        for statement in statements {
            if let Statement::Variable { declarations, .. } = statement {
                for d in declarations {
                    d.gather_names(&mut names);
                }
            }
        }
        self.code.push(Instruction::PrepareParameters(
            names.into_iter().cloned().collect(),
        ));
        for statement in statements {
            if let Statement::Variable { declarations, .. } = statement
                && let [d] = declarations.as_slice()
                && d.array_binding.is_none()
                && d.object_binding.is_none()
                && let Some(Expression::Conditional {
                    consequent,
                    alternate,
                    ..
                }) = &d.initializer
            {
                self.expression(alternate);
                self.default_value(Some(consequent), Some(&d.name));
                self.code.push(Instruction::Declare {
                    name: d.name.clone(),
                    kind: VariableKind::Var,
                    has_initializer: true,
                });
            } else {
                self.statement(statement);
            }
        }
    }

    fn declarations(&mut self, kind: VariableKind, declarations: &[VariableDeclarator]) {
        for declaration in declarations {
            let has_initializer = declaration.initializer.is_some();
            if let Some(initializer) = &declaration.initializer {
                self.expression(initializer);
            } else {
                self.code.push(Instruction::Push(JsValue::Undefined));
            }
            if let Some(names) = &declaration.array_binding {
                self.bind_array(names, Some(kind));
            } else if let Some(pattern) = &declaration.object_binding {
                self.bind_object(pattern, Some(kind));
            } else {
                self.code.push(Instruction::Declare {
                    name: declaration.name.clone(),
                    kind,
                    has_initializer,
                });
            }
        }
    }

    fn if_statement(
        &mut self,
        test: &Expression,
        consequent: &Statement,
        alternate: Option<&Statement>,
    ) {
        self.expression(test);
        let false_jump = self.emit_jump_if_false();
        self.code.push(Instruction::Pop);
        self.statement(consequent);
        let end_jump = self.emit_jump();

        let false_target = self.code.len();
        self.patch_jump(false_jump, false_target);
        self.code.push(Instruction::Pop);
        if let Some(alternate) = alternate {
            self.statement(alternate);
        }

        let end = self.code.len();
        self.patch_jump(end_jump, end);
    }

    fn push_control(&mut self, is_loop: bool) {
        self.controls.push(ControlContext {
            scope_depth: self.scope_depth,
            is_loop,
            unlabeled_breakable: true,
            labels: if is_loop {
                std::mem::take(&mut self.pending_loop_labels)
            } else {
                Vec::new()
            },
            break_jumps: Vec::new(),
            continue_jumps: Vec::new(),
            break_try_patches: Vec::new(),
            continue_try_patches: Vec::new(),
            labeled_break_try_patches: Vec::new(),
            labeled_continue_try_patches: Vec::new(),
        });
    }

    fn labeled_statement(&mut self, label: &str, body: &Statement) {
        fn labels_iteration(body: &Statement) -> bool {
            match body {
                Statement::Labeled { body, .. } => labels_iteration(body),
                Statement::While { .. }
                | Statement::DoWhile { .. }
                | Statement::For { .. }
                | Statement::ForIn { .. }
                | Statement::ForOf { .. } => true,
                _ => false,
            }
        }
        if labels_iteration(body) {
            let saved = self.pending_loop_labels.clone();
            self.pending_loop_labels.push(label.into());
            self.statement(body);
            self.pending_loop_labels = saved;
        } else {
            self.controls.push(ControlContext {
                scope_depth: self.scope_depth,
                is_loop: false,
                unlabeled_breakable: false,
                labels: vec![label.into()],
                break_jumps: Vec::new(),
                continue_jumps: Vec::new(),
                break_try_patches: Vec::new(),
                continue_try_patches: Vec::new(),
                labeled_break_try_patches: Vec::new(),
                labeled_continue_try_patches: Vec::new(),
            });
            self.statement(body);
            let context = self.pop_control();
            let end = self.code.len();
            for jump in context.break_jumps {
                self.patch_jump(jump, end);
            }
            for instruction in context.labeled_break_try_patches {
                self.patch_labeled_try(instruction, &context.labels, end, false);
            }
        }
    }

    fn pop_control(&mut self) -> ControlContext {
        self.controls.pop().expect("control context must exist")
    }

    fn while_statement(&mut self, test: &Expression, body: &Statement) {
        let loop_start = self.code.len();
        self.expression(test);
        let false_jump = self.emit_jump_if_false();
        self.code.push(Instruction::Pop);

        self.push_control(true);
        self.statement(body);
        let context = self.pop_control();
        for jump in context.continue_jumps {
            self.patch_jump(jump, loop_start);
        }
        for instruction in context.continue_try_patches {
            self.patch_try_continue(instruction, loop_start);
        }
        for instruction in context.labeled_continue_try_patches {
            self.patch_labeled_try(instruction, &context.labels, loop_start, true);
        }
        self.code.push(Instruction::Jump(loop_start));

        let false_cleanup = self.code.len();
        self.patch_jump(false_jump, false_cleanup);
        self.code.push(Instruction::Pop);
        let end = self.code.len();
        for jump in context.break_jumps {
            self.patch_jump(jump, end);
        }
        for instruction in context.break_try_patches {
            self.patch_try_break(instruction, end);
        }
        for instruction in context.labeled_break_try_patches {
            self.patch_labeled_try(instruction, &context.labels, end, false);
        }
    }

    fn do_while_statement(&mut self, body: &Statement, test: &Expression) {
        let loop_start = self.code.len();
        self.push_control(true);
        self.statement(body);
        let context = self.pop_control();

        let continue_target = self.code.len();
        for jump in context.continue_jumps {
            self.patch_jump(jump, continue_target);
        }
        for instruction in context.continue_try_patches {
            self.patch_try_continue(instruction, continue_target);
        }
        for instruction in context.labeled_continue_try_patches {
            self.patch_labeled_try(instruction, &context.labels, continue_target, true);
        }

        self.expression(test);
        let exit_jump = self.emit_jump_if_false();
        self.code.push(Instruction::Pop);
        self.code.push(Instruction::Jump(loop_start));
        let exit_cleanup = self.code.len();
        self.patch_jump(exit_jump, exit_cleanup);
        self.code.push(Instruction::Pop);

        let end = self.code.len();
        for jump in context.break_jumps {
            self.patch_jump(jump, end);
        }
        for instruction in context.break_try_patches {
            self.patch_try_break(instruction, end);
        }
        for instruction in context.labeled_break_try_patches {
            self.patch_labeled_try(instruction, &context.labels, end, false);
        }
    }

    /// Lower the supported synchronous for-of subset to the existing
    /// scoped for-loop bytecode. Private names cannot occur in source tokens.
    fn close_exited_loops(&mut self, keep_controls: usize) {
        for (control, name, asynchronous) in self.iterator_loops.iter().rev() {
            if *control < keep_controls {
                break;
            }
            self.code.push(Instruction::Load(name.clone()));
            self.code.push(Instruction::IteratorClose(*asynchronous));
            if *asynchronous {
                self.code.push(Instruction::GeneratorAwait);
                self.code.push(Instruction::Pop);
            }
        }
    }

    fn iterator_loop(
        &mut self,
        kind: Option<VariableKind>,
        name: &str,
        iterable: &Expression,
        body: &Statement,
        asynchronous: bool,
        using: bool,
    ) {
        let record = format!("\0iterator_{}", self.next_private_loop);
        self.next_private_loop += 1;
        self.code.push(Instruction::EnterScope);
        self.scope_depth += 1;
        self.expression(iterable);
        self.code.push(Instruction::IteratorStart(asynchronous));
        self.code.push(Instruction::Declare {
            name: record.clone(),
            kind: VariableKind::Const,
            has_initializer: true,
        });

        let loop_start = self.code.len();
        self.code.push(Instruction::Load(record.clone()));
        self.code.push(Instruction::Dup);
        self.code.push(Instruction::IteratorNext);
        if asynchronous {
            self.code.push(Instruction::GeneratorAwait);
        }
        self.code.push(Instruction::IteratorUnpack);
        let done = self.emit_jump_if_false();
        self.code.push(Instruction::Pop);
        if using {
            self.code.push(Instruction::IteratorUsing);
        }
        self.iterator_loops
            .push((self.controls.len(), record.clone(), asynchronous));
        self.push_control(true);
        self.code.push(Instruction::EnterScope);
        self.scope_depth += 1;
        if let Some(kind) = kind {
            self.code.push(Instruction::Declare {
                name: name.into(),
                kind,
                has_initializer: true,
            });
        } else {
            self.code.push(Instruction::Assign(name.into()));
            self.code.push(Instruction::Pop);
        }
        self.statement(body);
        self.scope_depth -= 1;
        self.code.push(Instruction::ExitScope);
        let context = self.pop_control();
        for jump in context.continue_jumps {
            self.patch_jump(jump, loop_start);
        }
        for index in context.continue_try_patches {
            self.patch_try_continue(index, loop_start);
        }
        for index in context.labeled_continue_try_patches {
            self.patch_labeled_try(index, &context.labels, loop_start, true);
        }
        self.code.push(Instruction::Jump(loop_start));
        self.patch_jump(done, self.code.len());
        self.code.push(Instruction::Pop);
        self.code.push(Instruction::Pop);
        self.code.push(Instruction::Load(record));
        // The iterator is exhausted. No return() or extra promise turn.
        self.code.push(Instruction::IteratorClose(false));
        let normal_exit = self.emit_jump();
        let break_target = self.code.len();
        for jump in context.break_jumps {
            self.patch_jump(jump, break_target);
        }
        for index in context.break_try_patches {
            self.patch_try_break(index, break_target);
        }
        for index in context.labeled_break_try_patches {
            self.patch_labeled_try(index, &context.labels, break_target, false);
        }
        self.close_exited_loops(self.controls.len());
        self.iterator_loops.pop();
        self.patch_jump(normal_exit, self.code.len());
        self.scope_depth -= 1;
        self.code.push(Instruction::ExitScope);
    }

    fn for_of_statement(
        &mut self,
        kind: Option<VariableKind>,
        name: &str,
        iterable: &Expression,
        body: &Statement,
        for_in: bool,
    ) {
        let suffix = self.next_private_loop;
        self.next_private_loop += 1;
        let values_name = format!("\\0for_of_values_{suffix}");
        let index_name = format!("\\0for_of_index_{suffix}");
        let item = Expression::Member {
            object: Box::new(Expression::Identifier(values_name.clone())),
            property: Box::new(Expression::Identifier(index_name.clone())),
        };
        let assign = match kind {
            Some(kind) => Statement::Variable {
                kind,
                declarations: vec![VariableDeclarator {
                    name: name.to_owned(),
                    array_binding: None,
                    object_binding: None,
                    initializer: Some(item),
                }],
            },
            None => Statement::Expression(Expression::Assignment {
                target: AssignmentTarget::Identifier(name.to_owned()),
                value: Box::new(item),
            }),
        };
        let lowered = Statement::For {
            initializer: Some(ForInitializer::Variable {
                kind: VariableKind::Let,
                declarations: vec![
                    VariableDeclarator {
                        name: values_name.clone(),
                        array_binding: None,
                        object_binding: None,
                        initializer: Some(if for_in {
                            Expression::ForInKeys(Box::new(iterable.clone()))
                        } else {
                            Expression::ForOfValues(Box::new(iterable.clone()))
                        }),
                    },
                    VariableDeclarator {
                        name: index_name.clone(),
                        array_binding: None,
                        object_binding: None,
                        initializer: Some(Expression::Literal(JsValue::Number(0.0))),
                    },
                ],
            }),
            test: Some(Expression::Binary {
                left: Box::new(Expression::Identifier(index_name.clone())),
                op: BinaryOp::Less,
                right: Box::new(Expression::Member {
                    object: Box::new(Expression::Identifier(values_name)),
                    property: Box::new(Expression::Literal(JsValue::String("length".into()))),
                }),
            }),
            update: Some(Expression::Update {
                target: AssignmentTarget::Identifier(index_name),
                op: UpdateOp::Increment,
                prefix: false,
            }),
            body: Box::new(Statement::Block(vec![assign, body.clone()])),
        };
        self.statement(&lowered);
    }

    fn for_statement(
        &mut self,
        initializer: Option<&ForInitializer>,
        test: Option<&Expression>,
        update: Option<&Expression>,
        body: &Statement,
    ) {
        self.code.push(Instruction::EnterScope);
        self.scope_depth += 1;

        if let Some(initializer) = initializer {
            match initializer {
                ForInitializer::Variable { kind, declarations } => {
                    self.declarations(*kind, declarations);
                }
                ForInitializer::Expression(expression) => {
                    self.expression(expression);
                    self.code.push(Instruction::Pop);
                }
            }
        }

        let loop_start = self.code.len();
        let false_jump = test.map(|test| {
            self.expression(test);
            let jump = self.emit_jump_if_false();
            self.code.push(Instruction::Pop);
            jump
        });

        self.push_control(true);
        self.statement(body);
        let context = self.pop_control();

        let continue_target = self.code.len();
        for jump in context.continue_jumps {
            self.patch_jump(jump, continue_target);
        }
        for instruction in context.continue_try_patches {
            self.patch_try_continue(instruction, continue_target);
        }
        for instruction in context.labeled_continue_try_patches {
            self.patch_labeled_try(instruction, &context.labels, continue_target, true);
        }
        if let Some(update) = update {
            self.expression(update);
            self.code.push(Instruction::Pop);
        }
        self.code.push(Instruction::Jump(loop_start));

        if let Some(false_jump) = false_jump {
            let false_cleanup = self.code.len();
            self.patch_jump(false_jump, false_cleanup);
            self.code.push(Instruction::Pop);
        }

        let exit_scope = self.code.len();
        for jump in context.break_jumps {
            self.patch_jump(jump, exit_scope);
        }
        for instruction in context.break_try_patches {
            self.patch_try_break(instruction, exit_scope);
        }
        for instruction in context.labeled_break_try_patches {
            self.patch_labeled_try(instruction, &context.labels, exit_scope, false);
        }
        self.scope_depth -= 1;
        self.code.push(Instruction::ExitScope);
    }

    fn switch_statement(&mut self, discriminant: &Expression, cases: &[SwitchCase]) {
        self.expression(discriminant);
        self.code.push(Instruction::EnterScope);
        self.scope_depth += 1;

        let mut match_jumps = Vec::new();
        for (case_index, case) in cases.iter().enumerate() {
            if let Some(test) = &case.test {
                self.code.push(Instruction::Dup);
                self.expression(test);
                self.code.push(Instruction::Binary(BinaryOp::StrictEqual));
                let jump = self.emit_jump_if_true();
                match_jumps.push((case_index, jump));
                self.code.push(Instruction::Pop);
            }
        }

        self.code.push(Instruction::Pop);
        let no_match_jump = self.emit_jump();

        let mut body_jumps = Vec::new();
        for (case_index, match_jump) in match_jumps {
            let stub = self.code.len();
            self.patch_jump(match_jump, stub);
            self.code.push(Instruction::Pop);
            self.code.push(Instruction::Pop);
            let body_jump = self.emit_jump();
            body_jumps.push((case_index, body_jump));
        }

        self.push_control(false);
        let mut body_targets = Vec::with_capacity(cases.len());
        for case in cases {
            body_targets.push(self.code.len());
            for statement in &case.consequent {
                self.statement(statement);
            }
        }
        let context = self.pop_control();

        for (case_index, jump) in body_jumps {
            self.patch_jump(jump, body_targets[case_index]);
        }

        let default_target = cases
            .iter()
            .position(|case| case.test.is_none())
            .map(|index| body_targets[index]);
        let exit_scope = self.code.len();
        self.patch_jump(no_match_jump, default_target.unwrap_or(exit_scope));
        for jump in context.break_jumps {
            self.patch_jump(jump, exit_scope);
        }
        for instruction in context.break_try_patches {
            self.patch_try_break(instruction, exit_scope);
        }
        for instruction in context.labeled_break_try_patches {
            self.patch_labeled_try(instruction, &context.labels, exit_scope, false);
        }

        self.scope_depth -= 1;
        self.code.push(Instruction::ExitScope);
    }

    fn try_statement(
        &mut self,
        block: &[Statement],
        handler: Option<&CatchClause>,
        finalizer: Option<&[Statement]>,
    ) {
        let try_code = compile_nested_block(block);
        let (catch_param, catch_code) = if let Some(handler) = handler {
            (
                handler.param.clone(),
                Some(compile_nested_block(&handler.body)),
            )
        } else {
            (None, None)
        };
        let finally_code = finalizer.map(compile_nested_block);

        let break_context = self
            .controls
            .iter()
            .rposition(|ctx| ctx.unlabeled_breakable);
        let continue_context = self.controls.iter().rposition(|context| context.is_loop);
        let break_unwind = break_context
            .map(|index| {
                self.scope_depth
                    .saturating_sub(self.controls[index].scope_depth)
            })
            .unwrap_or(0);
        let continue_unwind = continue_context
            .map(|index| {
                self.scope_depth
                    .saturating_sub(self.controls[index].scope_depth)
            })
            .unwrap_or(0);

        let labeled_breaks: Vec<_> = self
            .controls
            .iter()
            .flat_map(|context| {
                context.labels.iter().map(|name| LabeledJump {
                    name: name.clone(),
                    target: usize::MAX,
                    unwind: self.scope_depth.saturating_sub(context.scope_depth),
                })
            })
            .collect();
        let labeled_continues: Vec<_> = self
            .controls
            .iter()
            .filter(|context| context.is_loop)
            .flat_map(|context| {
                context.labels.iter().map(|name| LabeledJump {
                    name: name.clone(),
                    target: usize::MAX,
                    unwind: self.scope_depth.saturating_sub(context.scope_depth),
                })
            })
            .collect();

        let instruction = self.code.len();
        self.code.push(Instruction::Try {
            template: Arc::new(TryTemplate {
                try_code,
                catch_param,
                catch_code,
                finally_code,
            }),
            break_target: break_context.map(|_| usize::MAX),
            break_unwind,
            continue_target: continue_context.map(|_| usize::MAX),
            continue_unwind,
            labeled_breaks,
            labeled_continues,
        });

        for context in &mut self.controls {
            if !context.labels.is_empty() {
                context.labeled_break_try_patches.push(instruction);
                if context.is_loop {
                    context.labeled_continue_try_patches.push(instruction);
                }
            }
        }
        if let Some(index) = break_context {
            self.controls[index].break_try_patches.push(instruction);
        }
        if let Some(index) = continue_context {
            self.controls[index].continue_try_patches.push(instruction);
        }
    }

    fn break_statement(&mut self, label: Option<&str>) {
        let context_index = match label {
            Some(label) => self
                .controls
                .iter()
                .rposition(|ctx| ctx.labels.iter().any(|candidate| candidate == label)),
            None => self
                .controls
                .iter()
                .rposition(|ctx| ctx.unlabeled_breakable),
        };
        let Some(context_index) = context_index else {
            self.code
                .push(Instruction::BreakSignal(label.map(str::to_owned)));
            return;
        };
        self.close_exited_loops(context_index + 1);
        let scope_depth = self.controls[context_index].scope_depth;
        let unwind = self.scope_depth.saturating_sub(scope_depth);
        if unwind != 0 {
            self.code.push(Instruction::UnwindScopes(unwind));
        }
        let jump = self.emit_jump();
        self.controls[context_index].break_jumps.push(jump);
    }

    fn continue_statement(&mut self, label: Option<&str>) {
        let context_index = match label {
            Some(label) => self.controls.iter().rposition(|ctx| {
                ctx.is_loop && ctx.labels.iter().any(|candidate| candidate == label)
            }),
            None => self.controls.iter().rposition(|ctx| ctx.is_loop),
        };
        let Some(context_index) = context_index else {
            self.code
                .push(Instruction::ContinueSignal(label.map(str::to_owned)));
            return;
        };
        self.close_exited_loops(context_index + 1);
        let scope_depth = self.controls[context_index].scope_depth;
        let unwind = self.scope_depth.saturating_sub(scope_depth);
        if unwind != 0 {
            self.code.push(Instruction::UnwindScopes(unwind));
        }
        let jump = self.emit_jump();
        self.controls[context_index].continue_jumps.push(jump);
    }

    fn emit_arguments(&mut self, args: &[Expression]) -> Vec<usize> {
        let mut spread = Vec::new();
        for (index, argument) in args.iter().enumerate() {
            self.expression(argument);
            if matches!(argument, Expression::Spread(_)) {
                spread.push(index);
            }
        }
        spread
    }

    fn emit_call(&mut self, args: &[Expression], has_receiver: bool, direct_eval: bool) {
        let spread = self.emit_arguments(args);
        self.code.push(Instruction::Call {
            argument_count: args.len(),
            spread,
            has_receiver,
            direct_eval,
        });
    }

    fn emit_callee(&mut self, callee: &Expression) -> bool {
        match callee {
            Expression::Identifier(name) => {
                self.code.push(Instruction::LoadCallee(name.clone()));
                true
            }
            Expression::Member { object, property } => {
                self.expression(object);
                self.code.push(Instruction::Dup);
                self.expression(property);
                self.code.push(Instruction::GetProperty);
                true
            }
            Expression::Chain { base, steps }
                if matches!(steps.last(), Some(crate::ChainStep::Member { .. })) =>
            {
                self.emit_chain(base, steps, false, true);
                true
            }
            _ => {
                self.expression(callee);
                false
            }
        }
    }

    fn emit_chain(
        &mut self,
        base: &Expression,
        steps: &[crate::ChainStep],
        delete: bool,
        retain_receiver: bool,
    ) {
        use crate::ChainStep;
        let mut receiver = if matches!(steps.first(), Some(ChainStep::Call { .. })) {
            self.emit_callee(base)
        } else {
            self.expression(base);
            false
        };
        let mut exits = Vec::new();
        for (index, step) in steps.iter().enumerate() {
            let last = index + 1 == steps.len();
            if matches!(
                step,
                ChainStep::Member { optional: true, .. } | ChainStep::Call { optional: true, .. }
            ) {
                exits.push((self.code.len(), receiver));
                self.code.push(Instruction::JumpIfNullish(usize::MAX));
            }
            match step {
                ChainStep::Member { key, .. } => {
                    receiver = matches!(steps.get(index + 1), Some(ChainStep::Call { .. }))
                        || last && retain_receiver;
                    if receiver {
                        self.code.push(Instruction::Dup);
                    }
                    self.expression(key);
                    self.code.push(if delete && last {
                        Instruction::DeleteProperty
                    } else {
                        Instruction::GetProperty
                    });
                }
                ChainStep::Call { args, .. } => {
                    self.emit_call(args, receiver, false);
                    receiver = false;
                    if last && delete {
                        self.code.push(Instruction::Unary(UnaryOp::Delete));
                    }
                }
            }
        }
        // An optional call on a member has a saved receiver below the callee.
        let skip = self.emit_jump();
        let receiver_exit = self.code.len();
        self.code.push(Instruction::Pop);
        let value_exit = self.code.len();
        self.code.push(Instruction::Pop);
        if retain_receiver {
            self.code.push(Instruction::Push(JsValue::Undefined));
        }
        self.code.push(Instruction::Push(if delete {
            JsValue::Boolean(true)
        } else {
            JsValue::Undefined
        }));
        for (guard, receiver) in exits {
            self.patch_jump(guard, if receiver { receiver_exit } else { value_exit });
        }
        self.patch_jump(skip, self.code.len());
    }

    fn expression(&mut self, expression: &Expression) {
        match expression {
            Expression::Literal(value) => self.code.push(Instruction::Push(value.clone())),
            Expression::LargeBigInt(_) => {
                unreachable!("large literals rejected by executable parser")
            }
            Expression::RegExp { pattern, flags } => {
                self.code.push(Instruction::CreateRegExp {
                    pattern: pattern.clone(),
                    flags: flags.clone(),
                });
            }
            Expression::Sequence(expressions) => {
                for (index, expression) in expressions.iter().enumerate() {
                    self.expression(expression);
                    if index + 1 < expressions.len() {
                        self.code.push(Instruction::Pop);
                    }
                }
            }
            Expression::ForOfValues(iterable) => {
                self.expression(iterable);
                self.code.push(Instruction::ToForOfValues);
            }
            Expression::ForInKeys(object) => {
                self.expression(object);
                self.code.push(Instruction::ToForInKeys);
            }
            Expression::Template {
                quasis,
                expressions,
            } => {
                // A string seed forces JS string concatenation for every
                // substitution; evaluation remains left-to-right and ToPrimitive
                // is handled by the existing original VM Add instruction.
                self.code
                    .push(Instruction::Push(JsValue::String(quasis[0].clone())));
                for (expression, quasi) in expressions.iter().zip(quasis.iter().skip(1)) {
                    self.expression(expression);
                    self.code.push(Instruction::Binary(BinaryOp::Add));
                    self.code
                        .push(Instruction::Push(JsValue::String(quasi.clone())));
                    self.code.push(Instruction::Binary(BinaryOp::Add));
                }
            }
            Expression::Identifier(name) => self.code.push(Instruction::Load(name.clone())),
            // Only async generators retain awaits after parser lowering.
            Expression::Await(value) => {
                self.expression(value);
                self.code.push(Instruction::GeneratorAwait);
            }
            Expression::Yield { value, delegate } => {
                self.expression(value);
                self.code.push(if *delegate {
                    Instruction::YieldStar
                } else {
                    Instruction::Yield
                });
            }
            Expression::This => self.code.push(Instruction::Load("this".into())),
            Expression::ObjectLiteral(properties) => {
                self.code.push(Instruction::CreateObject);
                for property in properties {
                    if let Some(key) = &property.computed {
                        self.expression(key);
                    } else {
                        self.code
                            .push(Instruction::Push(JsValue::String(property.key.clone())));
                    }
                    self.expression(&property.value);
                    if property.method
                        && let Some(Instruction::CreateFunction(template)) = self.code.last_mut()
                    {
                        Arc::make_mut(template).is_method = true;
                    }
                    // Copy an object's spread properties before evaluating
                    // the next key or value, including any observable getters.
                    self.code.push(Instruction::DefineObjectProperty {
                        prototype_setter: property.prototype_setter,
                        kind: property.kind,
                    });
                }
            }
            Expression::ArrayLiteral(elements) => {
                let mut present = Vec::with_capacity(elements.len());
                for element in elements {
                    if let Some(element) = element {
                        self.expression(element);
                        present.push(true);
                    } else {
                        self.code.push(Instruction::Push(JsValue::Undefined));
                        present.push(false);
                    }
                }
                let spread = elements
                    .iter()
                    .enumerate()
                    .filter_map(|(i, element)| {
                        matches!(element, Some(Expression::Spread(_))).then_some(i)
                    })
                    .collect::<Vec<_>>();
                self.code.push(if spread.is_empty() {
                    Instruction::CreateArray(present)
                } else {
                    Instruction::CreateSpreadArray(present, spread)
                });
            }
            Expression::Class(definition) => self.class_expression(definition),
            Expression::Call { callee, arguments } if matches!(&**callee,Expression::Identifier(name) if name=="\0super-call") =>
            {
                let spread = self.emit_arguments(arguments);
                self.code
                    .push(Instruction::ConstructSuper(arguments.len(), spread));
            }
            Expression::Call { callee, arguments } if matches!(&**callee,Expression::Member{object,..} if classes::is_super(object)) =>
            {
                self.expression(&Expression::This);
                self.expression(callee);
                self.emit_call(arguments, true, false);
            }
            Expression::Member { object, property } => {
                self.expression(object);
                self.expression(property);
                self.code.push(if classes::is_super(object) {
                    Instruction::GetSuper
                } else {
                    Instruction::GetProperty
                });
            }
            Expression::TemplateStrings(site) => self
                .code
                .push(Instruction::TemplateStrings(Arc::new(site.clone()))),
            Expression::DynamicImport {
                phase,
                specifier,
                options,
            } => {
                self.expression(specifier);
                if let Some(item) = options {
                    self.expression(item);
                }
                self.code.push(Instruction::DynamicImport {
                    phase: *phase,
                    options: options.is_some(),
                });
            }
            Expression::ImportMeta => self.code.push(Instruction::ImportMeta),
            Expression::NewTarget => self.code.push(Instruction::Load("\0new-target".into())),
            Expression::Spread(item) => {
                self.expression(item);
                self.code.push(Instruction::ToForOfValues);
            }
            Expression::Chain { base, steps } => self.emit_chain(base, steps, false, false),
            Expression::Call { callee, arguments } => {
                let has_receiver = self.emit_callee(callee);
                let direct_eval =
                    matches!(&**callee, Expression::Identifier(name) if name == "eval");
                self.emit_call(arguments, has_receiver, direct_eval);
            }
            Expression::CallWithReceiver {
                receiver,
                callee,
                arguments,
            } => {
                self.expression(receiver);
                self.expression(callee);
                self.emit_call(arguments, true, false);
            }
            Expression::New { callee, arguments } => {
                self.expression(callee);
                let spread = self.emit_arguments(arguments);
                self.code
                    .push(Instruction::Construct(arguments.len(), spread));
            }
            Expression::Arrow {
                params,
                body,
                is_async,
            } => {
                let template =
                    compile_function_template(None, params, body, true, *is_async, false);
                self.code.push(Instruction::CreateFunction(template));
            }
            Expression::Function {
                name,
                params,
                body,
                is_async,
                is_generator,
            } => {
                let template = compile_function_template(
                    name.clone(),
                    params,
                    body,
                    false,
                    *is_async,
                    *is_generator,
                );
                self.code.push(Instruction::CreateFunction(template));
            }
            Expression::Update { target, op, prefix } => match target {
                AssignmentTarget::Identifier(name) => {
                    self.code.push(Instruction::UpdateBinding {
                        name: name.clone(),
                        op: *op,
                        prefix: *prefix,
                    });
                }
                AssignmentTarget::Member { object, property } => {
                    self.expression(object);
                    self.expression(property);
                    self.code.push(if classes::is_super(object) {
                        Instruction::UpdateSuper {
                            op: *op,
                            prefix: *prefix,
                        }
                    } else {
                        Instruction::UpdateProperty {
                            op: *op,
                            prefix: *prefix,
                        }
                    });
                }
            },
            Expression::Unary {
                op: UnaryOp::Typeof,
                argument,
            } => {
                // typeof aMissingName is defined as 'undefined' even
                // when an ordinary Load would throw ReferenceError.
                if let Expression::Identifier(name) = argument.as_ref() {
                    self.code.push(Instruction::TypeofBinding(name.clone()));
                } else {
                    self.expression(argument);
                    self.code.push(Instruction::Unary(UnaryOp::Typeof));
                }
            }
            Expression::Unary {
                op: UnaryOp::Delete,
                argument,
            } => match argument.as_ref() {
                Expression::Chain { base, steps } => self.emit_chain(base, steps, true, false),
                Expression::Identifier(name) => {
                    self.code.push(Instruction::DeleteBinding(name.clone()));
                }
                Expression::Member { object, property } => {
                    self.expression(object);
                    self.expression(property);
                    self.code.push(Instruction::DeleteProperty);
                }
                _ => {
                    // Non-references still evaluate side effects, then yield true.
                    self.expression(argument);
                    self.code.push(Instruction::Unary(UnaryOp::Delete));
                }
            },
            Expression::Unary { op, argument } => {
                self.expression(argument);
                self.code.push(Instruction::Unary(*op));
            }
            Expression::Conditional {
                test,
                consequent,
                alternate,
            } => {
                self.expression(test);
                let false_jump = self.emit_jump_if_false();
                self.code.push(Instruction::Pop);
                self.expression(consequent);
                let end_jump = self.emit_jump();
                self.patch_jump(false_jump, self.code.len());
                self.code.push(Instruction::Pop);
                self.expression(alternate);
                self.patch_jump(end_jump, self.code.len());
            }
            Expression::Binary { left, op, right } => {
                self.expression(left);
                self.expression(right);
                self.code.push(Instruction::Binary(*op));
            }
            Expression::Logical { left, op, right } => {
                self.expression(left);
                let skip = self.short_circuit(*op);
                self.expression(right);
                self.patch_jump(skip, self.code.len());
            }
            Expression::LogicalAssignment { target, op, value } => {
                let store = self.read_assignment_target(target);
                let skip = self.short_circuit(*op);
                self.expression(value);
                self.code.push(store);
                if matches!(target, AssignmentTarget::Member { .. }) {
                    // SetProperty consumes the saved receiver and key. On the
                    // other branch keep the original value without a write.
                    let done = self.emit_jump();
                    self.patch_jump(skip, self.code.len());
                    self.code.push(Instruction::DiscardPropertyReference);
                    self.patch_jump(done, self.code.len());
                } else {
                    self.patch_jump(skip, self.code.len());
                }
            }
            Expression::CompoundAssignment { target, op, value } => {
                let store = self.read_assignment_target(target);
                self.expression(value);
                self.code.push(Instruction::Binary(*op));
                self.code.push(store);
            }
            Expression::Destructure { pattern, value } => {
                self.expression(value);
                self.code.push(Instruction::Dup);
                if let Some(array) = &pattern.array_binding {
                    self.bind_array(array, None);
                } else if let Some(object) = &pattern.object_binding {
                    self.bind_object(object, None);
                }
            }
            Expression::Assignment { target, value } => match target {
                AssignmentTarget::Identifier(name) => {
                    self.expression(value);
                    self.code.push(Instruction::Assign(name.clone()));
                }
                AssignmentTarget::Member { object, property } => {
                    self.expression(object);
                    self.expression(property);
                    self.expression(value);
                    self.code.push(if classes::is_super(object) {
                        Instruction::SetSuper
                    } else {
                        Instruction::SetProperty
                    });
                }
            },
        }
    }

    /// Leave the old value on top of the stack and prepare its eventual store.
    fn read_assignment_target(&mut self, target: &AssignmentTarget) -> Instruction {
        match target {
            AssignmentTarget::Identifier(name) => {
                self.code.push(Instruction::Load(name.clone()));
                Instruction::Assign(name.clone())
            }
            AssignmentTarget::Member { object, property } => {
                self.expression(object);
                self.expression(property);
                self.code.push(Instruction::Dup2);
                if classes::is_super(object) {
                    self.code.push(Instruction::GetSuper);
                    return Instruction::SetSuper;
                }
                self.code.push(Instruction::GetProperty);
                Instruction::SetProperty
            }
        }
    }

    /// Return the jump that preserves the left value. Fall through to the RHS
    /// with just the left value removed, leaving any saved reference intact.
    fn short_circuit(&mut self, op: LogicalOp) -> usize {
        let skip = match op {
            LogicalOp::And => self.emit_jump_if_false(),
            LogicalOp::Or => self.emit_jump_if_true(),
            LogicalOp::Nullish => {
                let evaluate_right = self.code.len();
                self.code.push(Instruction::JumpIfNullish(usize::MAX));
                let skip = self.emit_jump();
                self.patch_jump(evaluate_right, self.code.len());
                skip
            }
        };
        self.code.push(Instruction::Pop);
        skip
    }

    fn emit_jump(&mut self) -> usize {
        let index = self.code.len();
        self.code.push(Instruction::Jump(usize::MAX));
        index
    }

    fn emit_jump_if_false(&mut self) -> usize {
        let index = self.code.len();
        self.code.push(Instruction::JumpIfFalse(usize::MAX));
        index
    }

    fn emit_jump_if_true(&mut self) -> usize {
        let index = self.code.len();
        self.code.push(Instruction::JumpIfTrue(usize::MAX));
        index
    }

    fn patch_jump(&mut self, index: usize, target: usize) {
        match self.code.get_mut(index) {
            Some(
                Instruction::Jump(current)
                | Instruction::JumpIfFalse(current)
                | Instruction::JumpIfTrue(current)
                | Instruction::JumpIfNullish(current),
            ) => *current = target,
            _ => unreachable!("compiler jump patch must reference a jump instruction"),
        }
    }

    fn patch_try_break(&mut self, index: usize, target: usize) {
        match self.code.get_mut(index) {
            Some(Instruction::Try {
                break_target: Some(current),
                ..
            }) => *current = target,
            _ => unreachable!("try break patch must reference a try instruction"),
        }
    }

    fn patch_labeled_try(
        &mut self,
        instruction: usize,
        labels: &[String],
        target: usize,
        is_continue: bool,
    ) {
        let Some(Instruction::Try {
            labeled_breaks,
            labeled_continues,
            ..
        }) = self.code.get_mut(instruction)
        else {
            unreachable!("labeled try patch must reference a try instruction");
        };
        let jumps = if is_continue {
            labeled_continues
        } else {
            labeled_breaks
        };
        for jump in jumps {
            if labels.contains(&jump.name) {
                jump.target = target;
            }
        }
    }

    fn patch_try_continue(&mut self, index: usize, target: usize) {
        match self.code.get_mut(index) {
            Some(Instruction::Try {
                continue_target: Some(current),
                ..
            }) => *current = target,
            _ => unreachable!("try continue patch must reference a try instruction"),
        }
    }
}

fn compile_nested_block(statements: &[Statement]) -> Vec<Instruction> {
    let mut compiler = Compiler::default();
    compiler.block(statements);
    compiler.code
}

pub(crate) fn has_strict_directive(body: &[Statement]) -> bool {
    body.iter()
        .map_while(|statement| match statement {
            Statement::Expression(Expression::Literal(JsValue::String(value))) => Some(value),
            _ => None,
        })
        .any(|value| value == "use strict")
}

pub(crate) fn compile_function_template(
    name: Option<String>,
    params: &[String],
    body: &[Statement],
    is_arrow: bool,
    is_async: bool,
    is_generator: bool,
) -> Arc<FunctionTemplate> {
    let mut compiler = Compiler::default();
    let deferred = params
        .iter()
        .filter(|name| {
            name.strip_prefix(crate::parser::REST_PARAMETER_PREFIX)
                .unwrap_or(name)
                .starts_with(crate::parser::RAW_PARAMETER_PREFIX)
        })
        .count();
    // The parser prepends one declaration per deferred argument. Evaluate
    // these before hoisting any declarations from the function body.
    let (initializers, statements) = body.split_at(deferred);
    if deferred != 0 {
        compiler.parameter_list(initializers);
    }
    compiler.variable_scope(statements);
    compiler.code.push(Instruction::Push(JsValue::Undefined));
    compiler.code.push(Instruction::Return);
    let rest = params
        .last()
        .and_then(|name| name.strip_prefix(crate::parser::REST_PARAMETER_PREFIX));
    Arc::new(FunctionTemplate {
        name,
        params: params[..params.len() - usize::from(rest.is_some())].to_vec(),
        rest: rest.map(str::to_owned),
        code: compiler.code,
        is_arrow,
        is_method: false,
        is_async,
        is_generator,
        strict: has_strict_directive(body),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_script_to_owned_bytecode() {
        let script = compile_script("let x = 2; x * 4").unwrap();
        assert!(matches!(script.code.last(), Some(Instruction::Halt)));
        assert!(
            script
                .code
                .iter()
                .any(|instruction| matches!(instruction, Instruction::Binary(BinaryOp::Multiply)))
        );
    }

    #[test]
    fn compiles_control_flow_to_patched_jumps() {
        let script = compile_script(
            "let x = 0; while (x < 3) { if (x === 1) { x = x + 1; continue; } x = x + 1; } x",
        )
        .unwrap();
        assert!(script.code.iter().any(
            |instruction| matches!(instruction, Instruction::JumpIfFalse(target) if *target != usize::MAX)
        ));
        assert!(script.code.iter().any(
            |instruction| matches!(instruction, Instruction::Jump(target) if *target != usize::MAX)
        ));
        assert!(
            script
                .code
                .iter()
                .any(|instruction| matches!(instruction, Instruction::EnterScope))
        );
    }

    #[test]
    fn compiles_for_do_switch_and_exception_regions() {
        let script = compile_script(
            "let x = 0; for (let i = 0; i < 3; i++) { x = x + i; } do { x = x - 1; } while (x > 2); switch (x) { case 2: x = 7; break; default: x = 9; } try { throw x; } catch (e) { x = e + 1; } finally { x = x + 1; } x",
        )
        .unwrap();
        assert!(
            script
                .code
                .iter()
                .any(|instruction| matches!(instruction, Instruction::Dup))
        );
        assert!(
            script
                .code
                .iter()
                .any(|instruction| matches!(instruction, Instruction::Try { .. }))
        );
    }

    #[test]
    fn compiles_object_array_and_member_operations() {
        let script =
            compile_script("let a = {x: 1}; let b = [a.x,, 3]; b[0] = b[2]; b.length").unwrap();
        assert!(script.code.iter().any(|instruction| matches!(
            instruction,
            Instruction::DefineObjectProperty {
                prototype_setter: false,
                kind: ObjectPropertyKind::Data,
            }
        )));
        assert!(script.code.iter().any(
            |instruction| matches!(instruction, Instruction::CreateArray(present) if present == &[true, false, true])
        ));
        assert!(
            script
                .code
                .iter()
                .any(|instruction| matches!(instruction, Instruction::GetProperty))
        );
        assert!(
            script
                .code
                .iter()
                .any(|instruction| matches!(instruction, Instruction::SetProperty))
        );
    }

    #[test]
    fn compiles_functions_calls_returns_and_scope_unwind() {
        let script = compile_script(
            "function outer(x) { while (x) { { if (x === 2) break; x = x - 1; continue; } } return function inner(y) { return x + y; }; } outer(3)(4)",
        )
        .unwrap();
        assert!(
            script
                .code
                .iter()
                .any(|instruction| matches!(instruction, Instruction::CreateFunction(_)))
        );
        assert!(script.code.iter().any(|instruction| matches!(
            instruction,
            Instruction::Call {
                argument_count: 1,
                ..
            }
        )));
        let function = script
            .code
            .iter()
            .find_map(|instruction| match instruction {
                Instruction::CreateFunction(template) => Some(template),
                _ => None,
            });
        let function = function.expect("function declaration should compile to a template");
        assert!(
            function
                .code
                .iter()
                .any(|instruction| matches!(instruction, Instruction::UnwindScopes(_)))
        );
        assert!(
            function
                .code
                .iter()
                .any(|instruction| matches!(instruction, Instruction::Return))
        );
    }
}
