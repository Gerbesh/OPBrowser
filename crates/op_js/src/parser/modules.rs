//! Static module declarations are kept separate from executable statements.
//! The host resolves each specifier against the URL of the importing module.
use super::{Parser, Program, Statement, TokenKind, VariableDeclarator, VariableKind};
use crate::{CompiledScript, JsError, bytecode::compile_program, tokenize};
use std::collections::{HashMap, HashSet};

const MAX_IMPORTS: usize = 64;
const MAX_BINDINGS: usize = 1024;
const DEFAULT_LOCAL: &str = "*default*";

#[derive(Debug)]
pub struct CompiledModule {
    pub(crate) body: CompiledScript,
    pub(crate) imports: Vec<Import>,
    pub(crate) exports: HashMap<String, String>,
}

#[derive(Debug)]
pub(crate) struct Import {
    specifier: String,
    // (export name in dependency, local binding)
    pub(crate) names: Vec<(String, String)>,
}

impl CompiledModule {
    pub fn specifiers(&self) -> impl ExactSizeIterator<Item = &str> {
        self.imports
            .iter()
            .map(|request| request.specifier.as_str())
    }

    /// Check every named edge before running any code in a new graph.
    pub fn check_import(&self, index: usize, dependency: &Self) -> Result<(), JsError> {
        let request = self
            .imports
            .get(index)
            .ok_or_else(|| JsError::syntax(0, "missing module request"))?;
        if request
            .names
            .iter()
            .any(|(name, _)| !dependency.exports.contains_key(name))
        {
            return Err(JsError::syntax(0, "missing module export"));
        }
        Ok(())
    }
}

pub fn compile_module(source: &str) -> Result<CompiledModule, JsError> {
    let mut parser = Parser::new(tokenize(source)?);
    parser.module = true;
    let mut statements = Vec::new();
    let mut imports = Vec::new();
    let mut locals = HashSet::new();
    let mut exports = HashMap::new();
    while !parser.check(&TokenKind::Eof) {
        let offset = parser.current().start;
        if parser.take_word("import") {
            if imports.len() == MAX_IMPORTS {
                return Err(JsError::execution_limit("too many module imports"));
            }
            let request = parser.module_import()?;
            for (_, name) in &request.names {
                add_local(&mut locals, name, offset)?;
            }
            imports.push(request);
            continue;
        }
        let export = parser.take_word("export");
        if export && parser.check(&TokenKind::LeftBrace) {
            for (local, name) in parser.module_names(false)? {
                add_export(&mut exports, name, local, offset)?;
            }
            if parser.take_word("from") {
                return Err(JsError::syntax(offset, "module re-exports are unsupported"));
            }
            parser.optional_semicolon();
            continue;
        }
        let default = export && parser.take(&TokenKind::Default);
        let named_function = parser.check(&TokenKind::Function)
            && parser
                .tokens
                .get(parser.index + 1)
                .is_some_and(|t| matches!(t.kind, TokenKind::Identifier(_)));
        let statement = if default && !named_function {
            let value = parser.assignment()?;
            parser.optional_semicolon();
            Statement::Variable {
                kind: VariableKind::Const,
                declarations: vec![VariableDeclarator {
                    name: DEFAULT_LOCAL.into(),
                    array_binding: None,
                    initializer: Some(value),
                }],
            }
        } else {
            parser.statement()?
        };
        let mut names = Vec::new();
        match &statement {
            Statement::Variable { declarations, .. } => {
                for d in declarations {
                    if let Some(array) = &d.array_binding {
                        names.extend(array.iter().flatten());
                    } else {
                        names.push(&d.name);
                    }
                }
            }
            Statement::FunctionDeclaration { name, .. } => names.push(name),
            _ if export => return Err(JsError::syntax(offset, "expected export declaration")),
            _ => (),
        }
        for name in names {
            add_local(&mut locals, name, offset)?;
            if export {
                let exported = if default {
                    "default".to_owned()
                } else {
                    name.clone()
                };
                add_export(&mut exports, exported, name.clone(), offset)?;
            }
        }
        statements.push(statement);
    }
    if exports.values().any(|name| !locals.contains(name)) {
        return Err(JsError::syntax(0, "export refers to an undeclared name"));
    }
    Ok(CompiledModule {
        body: compile_program(&Program { statements }),
        imports,
        exports,
    })
}

fn add_local(locals: &mut HashSet<String>, name: &str, offset: usize) -> Result<(), JsError> {
    if locals.len() >= MAX_BINDINGS {
        return Err(JsError::execution_limit("too many module bindings"));
    }
    if matches!(name, "import" | "export" | "await" | "arguments" | "eval")
        || !locals.insert(name.to_owned())
    {
        return Err(JsError::syntax(
            offset,
            "invalid or duplicate module binding",
        ));
    }
    Ok(())
}

fn add_export(
    exports: &mut HashMap<String, String>,
    name: String,
    local: String,
    offset: usize,
) -> Result<(), JsError> {
    if exports.len() >= MAX_BINDINGS {
        return Err(JsError::execution_limit("too many module exports"));
    }
    if exports.insert(name, local).is_some() {
        return Err(JsError::syntax(offset, "duplicate module export"));
    }
    Ok(())
}

impl Parser {
    fn take_word(&mut self, word: &str) -> bool {
        if matches!(&self.current().kind, TokenKind::Identifier(name) if name==word) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn module_name(&mut self, allow_default: bool) -> Result<String, JsError> {
        let token = self.advance();
        match &token.kind {
            TokenKind::Identifier(name) => Ok(name.clone()),
            TokenKind::Default if allow_default => Ok("default".into()),
            _ => Err(JsError::syntax(token.start, "expected module binding name")),
        }
    }

    fn module_names(&mut self, importing: bool) -> Result<Vec<(String, String)>, JsError> {
        if !self.take(&TokenKind::LeftBrace) {
            return Err(JsError::syntax(
                self.current().start,
                "expected named bindings",
            ));
        }
        let mut names = Vec::new();
        while !self.take(&TokenKind::RightBrace) {
            let name = self.module_name(importing)?;
            let alias = if self.take_word("as") {
                self.module_name(!importing)?
            } else if name == "default" {
                return Err(JsError::syntax(
                    self.previous().start,
                    "expected default import alias",
                ));
            } else {
                name.clone()
            };
            names.push((name, alias));
            if !self.take(&TokenKind::Comma) && !self.check(&TokenKind::RightBrace) {
                return Err(JsError::syntax(self.current().start, "expected ',' or '}'"));
            }
        }
        Ok(names)
    }

    fn module_import(&mut self) -> Result<Import, JsError> {
        let mut names = Vec::new();
        if !matches!(self.current().kind, TokenKind::String(_)) {
            if matches!(self.current().kind, TokenKind::Identifier(_)) {
                names.push(("default".into(), self.module_name(false)?));
                if self.take(&TokenKind::Comma) {
                    names.extend(self.module_names(true)?);
                }
            } else {
                names = self.module_names(true)?;
            }
            if !self.take_word("from") {
                return Err(JsError::syntax(self.current().start, "expected 'from'"));
            }
        }
        let token = self.advance().clone();
        let TokenKind::String(specifier) = token.kind else {
            return Err(JsError::syntax(token.start, "expected module specifier"));
        };
        if self.take_word("with") || self.take_word("assert") {
            return Err(JsError::syntax(
                token.end,
                "import attributes are unsupported",
            ));
        }
        self.optional_semicolon();
        Ok(Import { specifier, names })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn static_module_syntax_is_separate_from_scripts_and_literals() {
        let m = compile_module("/* import 'no'; */ const text='export default'; import './a.js'; import base, {a as b,} from './b.js'; export {b as c}; export default base;").unwrap();
        assert_eq!(m.specifiers().collect::<Vec<_>>(), ["./a.js", "./b.js"]);
        assert!(crate::compile_script("export const n = 2").is_err());
        assert!(crate::compile_script("import {x} from './x.js'").is_err());
        for source in [
            "import('x')",
            "import.meta",
            "await x",
            "if (flag) {export const x=0}",
            "export {missing}",
            "export * from './a.js'",
            "import * as ns from './a.js'",
            "import x from 'a'; const x=0",
            "export const x=2; export {x}",
            "export default 1;export default 2",
            "export {x} from 'a'",
        ] {
            assert!(compile_module(source).is_err(), "{source}");
        }
    }
}
