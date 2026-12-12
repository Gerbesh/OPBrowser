//! Share a single continuation after an asynchronous branch. The unselected
//! path must not evaluate the awaited value or enqueue a Promise reaction.
use super::*;

// An assignment in statement position discards its result. Move its write
// into the selected branch so the unselected path never waits or destructures.
pub(super) fn conditional_write(statement: &Statement) -> Option<Statement> {
    let Statement::Expression(write) = statement else {
        return None;
    };
    let value = match write {
        Expression::Destructure { value, .. }
        | Expression::Assignment {
            target: AssignmentTarget::Identifier(_),
            value,
        } => value,
        _ => return None,
    };
    let Expression::Conditional {
        test,
        consequent,
        alternate,
    } = value.as_ref()
    else {
        return None;
    };
    if expression_await_count(test) != 0 || expression_await_count(value) == 0 {
        return None;
    }
    let branch = |result: &Expression| {
        let mut write = write.clone();
        match &mut write {
            Expression::Destructure { value, .. } | Expression::Assignment { value, .. } => {
                **value = result.clone()
            }
            _ => unreachable!(),
        }
        Box::new(Statement::Expression(write))
    };
    Some(Statement::If {
        test: *test.clone(),
        consequent: branch(consequent),
        alternate: Some(branch(alternate)),
    })
}

fn callback(body: Vec<Statement>) -> Expression {
    Expression::Arrow {
        params: Vec::new(),
        body,
        is_async: false,
    }
}

fn resume(name: &str) -> Statement {
    Statement::Return(Some(Expression::Call {
        callee: Box::new(identifier(name.to_owned())),
        arguments: Vec::new(),
    }))
}

fn statements(statement: Statement) -> Vec<Statement> {
    match statement {
        Statement::Block(body) => body,
        stmt => vec![stmt],
    }
}

pub(super) fn conditional(
    test: Expression,
    yes: Statement,
    no: Option<Statement>,
    tail: Vec<Statement>,
    serial: &mut usize,
) -> Vec<Statement> {
    let next = fresh(serial, "after-if");
    let mut result = vec![declaration(
        next.clone(),
        callback(lower_sequence(tail, serial)),
    )];
    let mut branch = |stmt: Statement| {
        let mut body = statements(stmt);
        body.push(resume(&next));
        Box::new(Statement::Block(lower_sequence(body, serial)))
    };
    result.push(Statement::If {
        test,
        consequent: branch(yes),
        alternate: Some(branch(no.unwrap_or(Statement::Empty))),
    });
    result
}

pub(super) fn loop_body_supported(body: &Statement) -> bool {
    fn no_jump(stmt: &Statement) -> bool {
        match stmt {
            Statement::Break(_) | Statement::Continue(_) | Statement::Labeled { .. } => false,
            Statement::If {
                consequent,
                alternate,
                ..
            } => no_jump(consequent) && alternate.as_deref().is_none_or(no_jump),
            Statement::Block(body) => body.iter().all(no_jump),
            Statement::Try {
                block,
                handler,
                finalizer,
            } => block
                .iter()
                .chain(handler.iter().flat_map(|h| &h.body))
                .chain(finalizer.iter().flatten())
                .all(no_jump),
            Statement::Switch { cases, .. } => {
                cases.iter().all(|case| case.consequent.iter().all(no_jump))
            }
            _ => true,
        }
    }
    no_jump(body) && guarded_loop_body(body.clone()).is_some()
}

// Convert a trailing guard into a synchronous continue, so skipped iterations
// consume neither a promise reaction nor a nested invocation of the step.
fn guarded_loop_body(body: Statement) -> Option<Vec<Statement>> {
    let mut prefix = Vec::new();
    let mut items = statements(body);
    loop {
        if items.iter().any(|stmt| match stmt {
            Statement::Variable { declarations, .. } => declarations
                .iter()
                .any(|d| matches!(d.initializer, Some(Expression::Await(_)))),
            Statement::Expression(Expression::Await(_)) => true,
            _ => false,
        }) {
            prefix.extend(items);
            return Some(prefix);
        }
        let Statement::If {
            test,
            consequent,
            alternate: None,
        } = items.pop()?
        else {
            return None;
        };
        if expression_await_count(&test) != 0
            || items.iter().any(|stmt| statement_await_count(stmt) > 0)
        {
            return None;
        }
        prefix.extend(items);
        prefix.push(Statement::If {
            test: Expression::Unary {
                op: crate::UnaryOp::Not,
                argument: Box::new(test),
            },
            consequent: Box::new(Statement::Continue(None)),
            alternate: None,
        });
        items = statements(*consequent);
    }
}

pub(super) fn for_of(
    kind: VariableKind,
    name: String,
    iterable: Expression,
    body: Statement,
    tail: Vec<Statement>,
    serial: &mut usize,
) -> Vec<Statement> {
    let list = fresh(serial, "list");
    let index = fresh(serial, "index");
    let step = fresh(serial, "step");
    let done = fresh(serial, "done");
    let mut counter = declaration(index.clone(), Expression::Literal(JsValue::Number(0.0)));
    if let Statement::Variable { kind, .. } = &mut counter {
        *kind = VariableKind::Let;
    }
    let test = Expression::Binary {
        left: Box::new(identifier(index.clone())),
        op: BinaryOp::Less,
        right: Box::new(Expression::Member {
            object: Box::new(identifier(list.clone())),
            property: Box::new(Expression::Literal(JsValue::String("length".into()))),
        }),
    };
    let mut item = declaration(
        name,
        Expression::Member {
            object: Box::new(identifier(list.clone())),
            property: Box::new(Expression::Update {
                target: AssignmentTarget::Identifier(index),
                op: crate::UpdateOp::Increment,
                prefix: false,
            }),
        },
    );
    if let Statement::Variable { kind: binding, .. } = &mut item {
        *binding = kind;
    }
    let mut pass = guarded_loop_body(body).expect("validated await loop");
    pass.push(resume(&step));
    let iteration = Statement::Block(vec![item, Statement::Block(lower_sequence(pass, serial))]);
    let run = Statement::While {
        test,
        body: Box::new(iteration),
    };
    vec![
        declaration(list, Expression::ForOfValues(Box::new(iterable))),
        counter,
        declaration(done.clone(), callback(lower_sequence(tail, serial))),
        declaration(step.clone(), callback(vec![run, resume(&done)])),
        resume(&step),
    ]
}
