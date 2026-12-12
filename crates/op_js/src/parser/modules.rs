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
    pub(crate) await_result: bool,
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

    pub fn imports_only_namespace(&self, index: usize) -> bool {
        self.imports.get(index).is_some_and(|request| {
            !request.names.is_empty() && request.names.iter().all(|(name, _)| name == "*")
        })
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
            .any(|(name, _)| name != "*" && !dependency.exports.contains_key(name))
        {
            return Err(JsError::syntax(0, "missing module export"));
        }
        Ok(())
    }
}

pub fn compile_module(source: &str) -> Result<CompiledModule, JsError> {
    Ok(read_module(source, false)?.expect("executing module parser"))
}

/// Validate a module without requiring the host to load its dependencies.
pub fn parse_module(source: &str) -> Result<(), JsError> {
    read_module(source, true).map(drop)
}

fn read_module(source: &str, syntax_only: bool) -> Result<Option<CompiledModule>, JsError> {
    let mut parser = Parser::new(tokenize(source)?, source);
    parser.syntax_only = syntax_only;
    parser.module = true;
    let mut statements = Vec::new();
    let mut await_result = false;
    let mut imports = Vec::new();
    let mut locals = HashSet::new();
    let mut exports = HashMap::new();
    while !parser.check(&TokenKind::Eof) {
        let offset = parser.current().start;
        if !parser.starts_using_declaration() && parser.take_word("await") {
            // A final await needs a completion checkpoint, no continuation.
            let result = parser.assignment()?;
            parser.optional_semicolon();
            if syntax_only {
                continue;
            }
            if !parser.check(&TokenKind::Eof) {
                return Err(JsError::syntax(
                    offset,
                    "only terminal top-level await is supported",
                ));
            }
            statements.push(Statement::Expression(result));
            await_result = true;
            break;
        }
        if !parser
            .tokens
            .get(parser.index + 1)
            .is_some_and(|token| matches!(token.kind, TokenKind::LeftParen | TokenKind::Dot))
            && parser.take_word("import")
        {
            if imports.len() == MAX_IMPORTS {
                return Err(JsError::execution_limit("too many module imports"));
            }
            let request = parser.module_import()?;
            for (_, name) in &request.names {
                if parser.invalid_binding_identifier(name) {
                    return Err(JsError::syntax(offset, "reserved import binding"));
                }
                add_local(&mut locals, name, offset)?;
            }
            imports.push(request);
            continue;
        }
        let export = parser.take_word("export");
        if export && parser.check(&TokenKind::LeftBrace) {
            let mut reexports = Vec::new();
            for (local, name) in parser.module_names(false)? {
                reexports.push(name.clone());
                add_export(&mut exports, name, local, offset)?;
            }
            if parser.take_word("from") {
                if imports.len() == MAX_IMPORTS {
                    return Err(JsError::execution_limit("too many module imports"));
                }
                let TokenKind::String(specifier) = parser.advance().kind.clone() else {
                    return Err(JsError::syntax(offset, "expected re-export specifier"));
                };
                let mut names = Vec::new();
                parser.import_attributes()?;
                for name in reexports {
                    let local = exports.get_mut(&name).expect("recorded export");
                    let alias = format!("*reexport{}-{}*", imports.len(), names.len());
                    names.push((std::mem::replace(local, alias.clone()), alias.clone()));
                    add_local(&mut locals, &alias, offset)?;
                }
                imports.push(Import { specifier, names });
            }
            parser.optional_semicolon();
            continue;
        }
        let default = export && parser.take(&TokenKind::Default);
        let function_index = parser.index + usize::from(parser.starts_async_function());
        let named_function = if matches!(parser.tokens[function_index].kind, TokenKind::Function) {
            let star = matches!(parser.tokens[function_index + 1].kind, TokenKind::Star);
            parser
                .tokens
                .get(function_index + 1 + usize::from(star))
                .is_some_and(|token| matches!(token.kind, TokenKind::Identifier(_)))
        } else {
            false
        };
        let named_class = matches!(&parser.current().kind, TokenKind::Identifier(s) if s == "class")
            && parser
                .tokens
                .get(parser.index + 1)
                .is_some_and(|t| matches!(&t.kind, TokenKind::Identifier(s) if s != "extends"));
        let statement = if default && !named_function && !named_class {
            let value = parser.assignment()?;
            parser.optional_semicolon();
            Statement::Variable {
                kind: VariableKind::Const,
                declarations: vec![VariableDeclarator {
                    name: DEFAULT_LOCAL.into(),
                    array_binding: None,
                    object_binding: None,
                    initializer: Some(value),
                }],
            }
        } else {
            parser.statement()?
        };
        let mut names = Vec::new();
        match &statement {
            Statement::Variable { declarations, .. } | Statement::Using { declarations, .. } => {
                if export && matches!(statement, Statement::Using { .. }) {
                    return Err(JsError::syntax(
                        offset,
                        "using cannot be an export declaration",
                    ));
                }
                for d in declarations {
                    d.gather_names(&mut names);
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
    if syntax_only {
        return Ok(None);
    }
    Ok(Some(CompiledModule {
        body: compile_program(&Program { statements }),
        await_result,
        imports,
        exports,
    }))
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
    pub(super) fn take_word(&mut self, word: &str) -> bool {
        if self.literal_word(self.current(), word) {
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
            let token = self.current().clone();
            let name = if importing {
                self.advance();
                super::identifier_name(&token.kind)
                    .ok_or_else(|| JsError::syntax(token.start, "expected imported name"))?
            } else {
                self.module_name(false)?
            };
            let alias = if self.take_word("as") {
                self.module_name(!importing)?
            } else if importing && !matches!(token.kind, TokenKind::Identifier(_)) {
                return Err(JsError::syntax(
                    self.previous().start,
                    "reserved imported name requires an alias",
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

    fn import_names(&mut self) -> Result<Vec<(String, String)>, JsError> {
        if self.take(&TokenKind::Star) {
            if !self.take_word("as") {
                return Err(JsError::syntax(
                    self.current().start,
                    "expected namespace alias",
                ));
            }
            return Ok(vec![("*".to_owned(), self.module_name(false)?)]);
        }
        self.module_names(true)
    }

    fn import_attributes(&mut self) -> Result<(), JsError> {
        if !self.take_word("with") {
            return Ok(());
        }
        if !self.take(&TokenKind::LeftBrace) {
            return Err(JsError::syntax(
                self.current().start,
                "expected import attributes",
            ));
        }
        let mut keys = HashSet::new();
        while !self.take(&TokenKind::RightBrace) {
            let t = self.advance();
            let key = match &t.kind {
                TokenKind::String(s) => s.clone(),
                kind => super::identifier_name(kind)
                    .ok_or_else(|| JsError::syntax(t.start, "expected attribute key"))?,
            };
            if !keys.insert(key) {
                return Err(JsError::syntax(t.start, "duplicate import attribute"));
            }
            if !self.take(&TokenKind::Colon) || !matches!(self.current().kind, TokenKind::String(_))
            {
                return Err(JsError::syntax(
                    self.current().start,
                    "expected string attribute value",
                ));
            }
            self.advance();
            if !self.take(&TokenKind::Comma) && !self.check(&TokenKind::RightBrace) {
                return Err(JsError::syntax(
                    self.current().start,
                    "missing attribute separator",
                ));
            }
        }
        if !keys.is_empty() && !self.syntax_only {
            return Err(JsError::execution_limit(
                "module attributes require a supporting loader",
            ));
        }
        Ok(())
    }

    fn module_import(&mut self) -> Result<Import, JsError> {
        let mut names = Vec::new();
        if !matches!(self.current().kind, TokenKind::String(_)) {
            // defer/source can also be the local name of an ordinary default import.
            let deferred = self.literal_word(self.current(), "defer")
                && self
                    .tokens
                    .get(self.index + 1)
                    .is_some_and(|t| matches!(t.kind, TokenKind::Star));
            let source = self.literal_word(self.current(), "source")
                && self
                    .tokens
                    .get(self.index + 1)
                    .is_some_and(|t| matches!(t.kind, TokenKind::Identifier(_)))
                && self
                    .tokens
                    .get(self.index + 2)
                    .is_some_and(|t| self.literal_word(t, "from"));
            if source || deferred {
                let pos = self.advance().start;
                if !self.syntax_only {
                    return Err(JsError::execution_limit(format!(
                        "host does not implement this import phase at {pos}"
                    )));
                }
            }
            if source {
                names.push(("source".into(), self.module_name(false)?));
            } else if matches!(self.current().kind, TokenKind::Identifier(_)) {
                names.push(("default".into(), self.module_name(false)?));
                if self.take(&TokenKind::Comma) {
                    names.extend(self.import_names()?);
                }
            } else {
                names = self.import_names()?;
            }
            if !self.take_word("from") {
                return Err(JsError::syntax(self.current().start, "expected 'from'"));
            }
        }
        let token = self.advance().clone();
        let TokenKind::String(specifier) = token.kind else {
            return Err(JsError::syntax(token.start, "expected module specifier"));
        };
        self.import_attributes()?;
        self.optional_semicolon();
        Ok(Import { specifier, names })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_generator_exports_preserve_the_local_name() {
        for prefix in ["", "async "] {
            let module = compile_module(&format!(
                "export default {prefix}function* stream() {{ yield 1; }}"
            ))
            .unwrap();
            assert_eq!(module.exports["default"], "stream");
            compile_module(&format!(
                "export default {prefix}function* () {{ yield 2; }}"
            ))
            .unwrap();
        }
    }
    #[test]
    fn static_module_syntax_is_separate_from_scripts_and_literals() {
        let m = compile_module("/* import 'no'; */ const text='export default'; import './a.js'; import base, {a as b,} from './b.js'; export {b as c}; export default base;").unwrap();
        assert_eq!(m.specifiers().collect::<Vec<_>>(), ["./a.js", "./b.js"]);
        assert!(crate::compile_script("export const n = 2").is_err());
        assert!(crate::compile_script("import {x} from './x.js'").is_err());
        for source in [
            "import()",
            "import.other",
            "await x; x()",
            "if (flag) {export const x=0}",
            "export {missing}",
            "export * from './a.js'",
            "import * ns from './a.js'",
            "import x from 'a'; const x=0",
            "export const x=2; export {x}",
            "export default 1;export default 2",
            "export {x} from 1",
        ] {
            assert!(compile_module(source).is_err(), "{source}");
        }
    }
}
