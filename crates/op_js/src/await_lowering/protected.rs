//! A protected region converts a throw or rejected await into a catch
//! continuation. Explicit returns travel in a one-element completion, so
//! returning a rejected promise never implicitly awaits it inside the try.
use super::*;
use crate::CatchClause;

fn wrap_return(statement: &mut Statement) {
    match statement {
        Statement::Return(value) => {
            *value = Some(Expression::ArrayLiteral(vec![value.take()]));
        }
        Statement::Block(body) => body.iter_mut().for_each(wrap_return),
        Statement::If {
            consequent,
            alternate,
            ..
        } => {
            wrap_return(consequent);
            if let Some(other) = alternate {
                wrap_return(other);
            }
        }
        Statement::Try {
            block,
            handler,
            finalizer,
        } => {
            block.iter_mut().for_each(wrap_return);
            if let Some(handler) = handler {
                handler.body.iter_mut().for_each(wrap_return);
            }
            if let Some(finalizer) = finalizer {
                finalizer.iter_mut().for_each(wrap_return);
            }
        }
        Statement::While { body, .. }
        | Statement::DoWhile { body, .. }
        | Statement::For { body, .. }
        | Statement::ForOf { body, .. }
        | Statement::ForIn { body, .. }
        | Statement::Labeled { body, .. } => wrap_return(body),
        Statement::Switch { cases, .. } => {
            for case in cases {
                case.consequent.iter_mut().for_each(wrap_return);
            }
        }
        // Nested functions own their returns.
        _ => {}
    }
}

pub(super) fn supports(body: &[Statement]) -> bool {
    body.iter().all(|statement| {
        let count = statement_await_count(statement);
        if count == 0 {
            return true;
        }
        let mut statement = statement.clone();
        wrap_return(&mut statement);
        supports_awaits(&statement, count)
    })
}

fn region(
    mut body: Vec<Statement>,
    params: Vec<String>,
    serial: &mut usize,
    is_async: bool,
) -> Expression {
    body.iter_mut().for_each(wrap_return);
    Expression::Arrow {
        params,
        body: lower_sequence(body, serial),
        is_async,
    }
}

fn chain(receiver: Expression, method: &str, callback: Expression) -> Expression {
    Expression::Call {
        callee: Box::new(Expression::Member {
            object: Box::new(receiver),
            property: Box::new(Expression::Literal(JsValue::String(method.into()))),
        }),
        arguments: vec![callback],
    }
}

pub(super) fn lower(
    block: Vec<Statement>,
    handler: CatchClause,
    tail: Vec<Statement>,
    serial: &mut usize,
) -> Statement {
    let protected = Expression::Call {
        callee: Box::new(region(block, vec![], serial, true)),
        arguments: vec![],
    };
    let caught = chain(
        protected,
        "catch",
        region(
            handler.body,
            handler.param.into_iter().collect(),
            serial,
            false,
        ),
    );
    let name = fresh(serial, "completion");
    let completion = identifier(name.clone());
    let mut body = vec![Statement::If {
        test: completion.clone(),
        consequent: Box::new(Statement::Return(Some(Expression::Member {
            object: Box::new(completion),
            property: Box::new(Expression::Literal(JsValue::Number(0.0))),
        }))),
        alternate: None,
    }];
    body.extend(lower_sequence(tail, serial));
    Statement::Return(Some(chain(
        caught,
        "then",
        Expression::Arrow {
            params: vec![name],
            body,
            is_async: false,
        },
    )))
}
