//! Collect function-scoped names once for each validation or hoisting pass.
use super::*;
// Visit all branches, including the separately compiled try regions, but
// never descend into another function. Initializers stay in source order.
pub(crate) fn var_names(statements: &[Statement]) -> Vec<&String> {
    walk_vars(statements.iter().rev().collect())
}
fn walk_vars(mut pending: Vec<&Statement>) -> Vec<&String> {
    let mut names = Vec::new();
    while let Some(statement) = pending.pop() {
        match statement {
            Statement::Variable {
                kind: VariableKind::Var,
                declarations,
            } => {
                for declaration in declarations {
                    declaration.gather_names(&mut names);
                }
            }
            Statement::Block(body) => pending.extend(body.iter().rev()),
            Statement::If {
                consequent,
                alternate,
                ..
            } => {
                pending.extend(alternate.as_deref());
                pending.push(consequent);
            }
            Statement::While { body, .. }
            | Statement::DoWhile { body, .. }
            | Statement::With { body, .. }
            | Statement::Labeled { body, .. } => pending.push(body),
            Statement::For {
                initializer, body, ..
            } => {
                if let Some(ForInitializer::Variable {
                    kind: VariableKind::Var,
                    declarations,
                }) = initializer
                {
                    for declaration in declarations {
                        declaration.gather_names(&mut names);
                    }
                }
                pending.push(body);
            }
            Statement::ForOf {
                kind, name, body, ..
            }
            | Statement::ForIn {
                kind, name, body, ..
            } => {
                if *kind == Some(VariableKind::Var) {
                    names.push(name);
                }
                pending.push(body);
            }
            Statement::Switch { cases, .. } => {
                for case in cases.iter().rev() {
                    pending.extend(case.consequent.iter().rev());
                }
            }
            Statement::Try {
                block,
                handler,
                finalizer,
            } => {
                if let Some(body) = finalizer {
                    pending.extend(body.iter().rev());
                }
                if let Some(catch) = handler {
                    pending.extend(catch.body.iter().rev());
                }
                pending.extend(block.iter().rev());
            }
            _ => {}
        }
    }
    names
}

pub(super) fn check_block(body: &[Statement], offset: usize) -> Result<(), JsError> {
    check_declarations(body.iter(), offset)
}
pub(super) fn check_declarations<'a>(
    body: impl Iterator<Item = &'a Statement> + Clone,
    offset: usize,
) -> Result<(), JsError> {
    use std::collections::HashMap;
    // Block generator and async declarations cannot participate in the
    // legacy sloppy-mode duplicate ordinary function exception.
    if !body.clone().any(|s| {
        matches!(
            s,
            Statement::FunctionDeclaration { .. }
                | Statement::Using { .. }
                | Statement::Variable {
                    kind: VariableKind::Let | VariableKind::Const,
                    ..
                }
        )
    }) {
        return Ok(());
    }
    let mut lexical = HashMap::new();
    let mut bindings = Vec::new();
    for statement in body.clone() {
        bindings.clear();
        let ordinary = match statement {
            Statement::FunctionDeclaration {
                name,
                is_async,
                is_generator,
                ..
            } => {
                bindings.push(name);
                !is_async && !is_generator
            }
            Statement::Variable {
                declarations,
                kind: VariableKind::Const | VariableKind::Let,
            }
            | Statement::Using { declarations, .. } => {
                for decl in declarations {
                    decl.gather_names(&mut bindings);
                }
                false
            }
            _ => continue,
        };
        for name in &bindings {
            if let Some(previous) = lexical.insert(*name, ordinary)
                && !(ordinary && previous)
            {
                return Err(JsError::syntax(
                    offset,
                    "duplicate lexical block declaration",
                ));
            }
        }
    }
    if walk_vars(body.collect())
        .iter()
        .any(|n| lexical.contains_key(*n))
    {
        return Err(JsError::syntax(offset, "block binding conflicts with var"));
    }
    Ok(())
}
