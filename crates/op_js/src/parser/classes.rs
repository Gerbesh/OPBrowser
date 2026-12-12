use super::*;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct ClassDefinition {
    pub decorators: Vec<Expression>,
    pub name: Option<String>,
    pub parent: Option<Expression>,
    pub members: Vec<ClassMember>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberKind {
    Constructor,
    Field,
    Method,
    Getter,
    Setter,
    StaticBlock,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClassMember {
    pub decorators: Vec<Expression>,
    pub name: String,
    pub computed: Option<Expression>,
    pub private: bool,
    pub is_static: bool,
    pub kind: MemberKind,
    pub params: Vec<String>,
    pub body: Vec<Statement>,
    pub is_async: bool,
    pub is_generator: bool,
}

#[derive(Default)]
pub(super) struct ClassScope {
    declared: HashMap<String, (bool, MemberKind)>,
    references: Vec<(String, usize)>,
    is_static: bool,
    can_call_super: bool,
}

impl Parser {
    pub(super) fn class_declaration(&mut self) -> Result<Statement, JsError> {
        let value = if self.check(&TokenKind::At) {
            self.decorated_class(true)?
        } else {
            self.class_expression(true)?
        };
        let Expression::Class(definition) = &value else {
            unreachable!()
        };
        Ok(Statement::Variable {
            kind: VariableKind::Let,
            declarations: vec![VariableDeclarator {
                name: definition.name.clone().expect("required class name"),
                array_binding: None,
                object_binding: None,
                initializer: Some(value),
            }],
        })
    }

    pub(super) fn decorated_class(&mut self, require_name: bool) -> Result<Expression, JsError> {
        let decorators = self.decorators()?;
        if !self.literal_word(self.current(), "class") {
            return Err(JsError::syntax(
                self.current().start,
                "expected class after decorators",
            ));
        }
        self.advance();
        let mut class = self.class_expression(require_name)?;
        let Expression::Class(definition) = &mut class else {
            unreachable!()
        };
        definition.decorators = decorators;
        Ok(class)
    }

    // DecoratorMemberExpression is a restricted chain of dotted properties.
    // An arbitrary expression must be parenthesized. Retain the expressions
    // for syntax consumers; no decorator is silently discarded by compilation.
    fn decorators(&mut self) -> Result<Vec<Expression>, JsError> {
        let mut decorators = Vec::new();
        while self.take(&TokenKind::At) {
            if !self.syntax_only {
                return Err(JsError::execution_limit(
                    "class decorator execution is unsupported",
                ));
            }
            if decorators.len() >= 128 {
                return Err(JsError::execution_limit("too many decorators"));
            }
            if self.check(&TokenKind::LeftParen) {
                decorators.push(self.parenthesized_expression("decorator")?);
                continue;
            }
            let token = self.advance().clone();
            let TokenKind::Identifier(name) = token.kind else {
                return Err(JsError::syntax(
                    token.start,
                    "expected decorator identifier",
                ));
            };
            if self.reserved_identifier(&name) || matches!(name.as_str(), "import" | "export") {
                return Err(JsError::syntax(token.start, "invalid decorator identifier"));
            }
            let mut expr = Expression::Identifier(name);
            while self.take(&TokenKind::Dot) {
                let key = self.advance().clone();
                expr = if let TokenKind::PrivateIdentifier(name) = key.kind {
                    self.private_member(expr, name, key.start)?
                } else {
                    let name = identifier_name(&key.kind)
                        .ok_or_else(|| JsError::syntax(key.start, "expected decorator property"))?;
                    Expression::Member {
                        object: Box::new(expr),
                        property: Box::new(Expression::Literal(JsValue::String(name))),
                    }
                };
            }
            if self.take(&TokenKind::LeftParen) {
                expr = Expression::Call {
                    callee: Box::new(expr),
                    arguments: self.arguments_after_left_paren()?,
                };
            }
            decorators.push(expr);
        }
        Ok(decorators)
    }

    pub(super) fn class_expression(&mut self, require_name: bool) -> Result<Expression, JsError> {
        if self.class_scopes.len() >= 32 {
            return Err(JsError::syntax(
                self.current().start,
                "class nesting limit exceeded",
            ));
        }
        let name = match &self.current().kind {
            TokenKind::Identifier(name) if name != "extends" => {
                if self.invalid_binding_identifier(name)
                    || Self::strict_reserved(name)
                    || matches!(name.as_str(), "arguments" | "eval")
                {
                    return Err(JsError::syntax(self.current().start, "invalid class name"));
                }
                let name = name.clone();
                self.advance();
                Some(name)
            }
            _ if require_name => {
                return Err(JsError::syntax(self.current().start, "expected class name"));
            }
            _ => None,
        };
        let parent = if matches!(&self.current().kind,TokenKind::Identifier(s) if s=="extends") {
            self.advance();
            Some(self.member()?)
        } else {
            None
        };
        if !self.take(&TokenKind::LeftBrace) {
            return Err(JsError::syntax(self.current().start, "expected class body"));
        }
        self.class_scopes.push(ClassScope::default());
        let mut members = Vec::new();
        let mut has_constructor = false;
        while !self.take(&TokenKind::RightBrace) {
            if self.take(&TokenKind::Semicolon) {
                continue;
            }
            let offset = self.current().start;
            if members.len() >= 4096 {
                return Err(JsError::syntax(offset, "class member limit exceeded"));
            }
            let decorators = self.decorators()?;
            let mut member = self.class_member(parent.is_some())?;
            if !decorators.is_empty()
                && matches!(
                    member.kind,
                    MemberKind::Constructor | MemberKind::StaticBlock
                )
            {
                return Err(JsError::syntax(
                    offset,
                    "cannot decorate a constructor or static block",
                ));
            }
            member.decorators = decorators;
            if member.kind == MemberKind::Constructor {
                if has_constructor {
                    return Err(JsError::syntax(offset, "duplicate constructor"));
                }
                has_constructor = true;
            }
            if member.private {
                let scope = self.class_scopes.last_mut().unwrap();
                if let Some((is_static, previous)) = scope
                    .declared
                    .insert(member.name.clone(), (member.is_static, member.kind))
                {
                    if is_static != member.is_static
                        || !matches!(
                            (previous, member.kind),
                            (MemberKind::Getter, MemberKind::Setter)
                                | (MemberKind::Setter, MemberKind::Getter)
                        )
                    {
                        return Err(JsError::syntax(offset, "duplicate private member"));
                    }
                    scope
                        .declared
                        .insert(member.name.clone(), (is_static, MemberKind::Method));
                }
            }
            members.push(member);
        }
        let scope = self.class_scopes.pop().unwrap();
        for (reference, offset) in scope.references {
            if !scope.declared.contains_key(&reference) {
                if let Some(outer) = self.class_scopes.last_mut() {
                    outer.references.push((reference, offset));
                } else {
                    return Err(JsError::syntax(offset, "undeclared private name"));
                }
            }
        }
        Ok(Expression::Class(Box::new(ClassDefinition {
            decorators: Vec::new(),
            name,
            parent,
            members,
        })))
    }

    fn class_modifier(&mut self, word: &str) -> bool {
        if self.literal_word(self.current(), word)
            && self.tokens.get(self.index + 1).is_some_and(|t| {
                (word != "async" || !self.line_break_after(self.current(), t))
                    && !matches!(
                        t.kind,
                        TokenKind::LeftParen
                            | TokenKind::Semicolon
                            | TokenKind::RightBrace
                            | TokenKind::Equal
                    )
            })
        {
            self.advance();
            return true;
        }
        false
    }

    fn class_initializer<T>(
        &mut self,
        static_block: bool,
        parse: impl FnOnce(&mut Self) -> Result<T, JsError>,
    ) -> Result<T, JsError> {
        let initializer = std::mem::replace(&mut self.in_class_initializer, true);
        let block = std::mem::replace(&mut self.in_static_block, static_block);
        let outer_async = std::mem::take(&mut self.in_async_function);
        let result = self.without_generator_suspension(parse);
        self.in_class_initializer = initializer;
        self.in_static_block = block;
        self.in_async_function = outer_async;
        result
    }

    fn class_member(&mut self, derived: bool) -> Result<ClassMember, JsError> {
        let is_static = self.class_modifier("static");
        let scope = self.class_scopes.last_mut().unwrap();
        scope.is_static = is_static;
        scope.can_call_super = false;
        if is_static && self.take(&TokenKind::LeftBrace) {
            let Statement::Block(body) = self.class_initializer(true, Self::block_statement)?
            else {
                unreachable!()
            };
            return Ok(ClassMember {
                decorators: Vec::new(),
                name: String::new(),
                computed: None,
                private: false,
                is_static,
                kind: MemberKind::StaticBlock,
                params: Vec::new(),
                body,
                is_async: false,
                is_generator: false,
            });
        }
        let is_async = self.class_modifier("async");
        let is_generator = self.take(&TokenKind::Star);
        let mut kind = if !is_generator && !is_async && self.class_modifier("get") {
            MemberKind::Getter
        } else if !is_generator && !is_async && self.class_modifier("set") {
            MemberKind::Setter
        } else {
            MemberKind::Method
        };
        let token = self.advance().clone();
        let offset = token.start;
        let mut private = false;
        let mut computed = None;
        let name = match token.kind {
            TokenKind::PrivateIdentifier(name) => {
                private = true;
                name
            }
            TokenKind::Number(n) => n.to_string(),
            TokenKind::BigInt(n) => n.to_string(),
            TokenKind::String(s) => s,
            TokenKind::LeftBracket => {
                computed = Some(self.assignment()?);
                if !self.take(&TokenKind::RightBracket) {
                    return Err(JsError::syntax(offset, "expected ']' after class key"));
                }
                String::new()
            }
            other => identifier_name(&other)
                .ok_or_else(|| JsError::syntax(offset, "expected class member name"))?,
        };
        if (private && name == "constructor") || (is_static && !private && name == "prototype") {
            return Err(JsError::syntax(offset, "invalid class member name"));
        }
        let (params, body) = if self.check(&TokenKind::LeftParen) {
            if !is_static && name == "constructor" {
                if kind != MemberKind::Method || is_async || is_generator {
                    return Err(JsError::syntax(offset, "invalid constructor"));
                }
                kind = MemberKind::Constructor;
                self.class_scopes.last_mut().unwrap().can_call_super = derived;
            }
            let (params, body) = self.function_tail(is_async, is_generator)?;
            if kind == MemberKind::Getter && !params.is_empty()
                || kind == MemberKind::Setter && params.len() != 1
            {
                return Err(JsError::syntax(offset, "invalid accessor parameters"));
            }
            (params, body)
        } else {
            if name == "constructor" || kind != MemberKind::Method || is_async || is_generator {
                return Err(JsError::syntax(offset, "invalid class field"));
            }
            kind = MemberKind::Field;
            let body = if self.take(&TokenKind::Equal) {
                let value = self.class_initializer(false, Self::assignment)?;
                vec![Statement::Return(Some(value))]
            } else {
                Vec::new()
            };
            if !self.take(&TokenKind::Semicolon)
                && !self.check(&TokenKind::RightBrace)
                && !self.line_break_after(self.previous(), self.current())
            {
                return Err(JsError::syntax(
                    self.current().start,
                    "missing class field separator",
                ));
            }
            (Vec::new(), body)
        };
        Ok(ClassMember {
            decorators: Vec::new(),
            name,
            computed,
            private,
            is_static,
            kind,
            params,
            body,
            is_async,
            is_generator,
        })
    }

    pub(super) fn private_key(
        &mut self,
        name: String,
        offset: usize,
    ) -> Result<Expression, JsError> {
        let scope = self
            .class_scopes
            .last_mut()
            .ok_or_else(|| JsError::syntax(offset, "private name outside class"))?;
        let key = format!("\0#{name}");
        scope.references.push((name, offset));
        Ok(Expression::Identifier(key))
    }

    pub(super) fn private_member(
        &mut self,
        object: Expression,
        name: String,
        offset: usize,
    ) -> Result<Expression, JsError> {
        Ok(Expression::Member {
            object: Box::new(object),
            property: Box::new(self.private_key(name, offset)?),
        })
    }

    pub(super) fn class_super(&self, offset: usize) -> Result<Expression, JsError> {
        if self.object_methods.last() == Some(&(self.class_scopes.len(), self.function_depth)) {
            return if matches!(self.current().kind, TokenKind::Dot | TokenKind::LeftBracket)
                && !self
                    .tokens
                    .get(self.index + 1)
                    .is_some_and(|t| matches!(t.kind, TokenKind::PrivateIdentifier(_)))
            {
                Ok(Expression::Identifier("\0super-object".into()))
            } else {
                Err(JsError::syntax(offset, "invalid object method super"))
            };
        }
        if self.check(&TokenKind::Dot)
            && self
                .tokens
                .get(self.index + 1)
                .is_some_and(|t| matches!(t.kind, TokenKind::PrivateIdentifier(_)))
        {
            return Err(JsError::syntax(
                offset,
                "super cannot access a private name",
            ));
        }
        let scope = self
            .class_scopes
            .last()
            .ok_or_else(|| JsError::syntax(offset, "super outside class"))?;
        let key = match self.current().kind {
            TokenKind::LeftParen if scope.can_call_super => "\0super-call",
            TokenKind::Dot | TokenKind::LeftBracket if scope.is_static => "\0super-static",
            TokenKind::Dot | TokenKind::LeftBracket => "\0super-instance",
            _ => return Err(JsError::syntax(offset, "invalid super expression")),
        };
        Ok(Expression::Identifier(key.into()))
    }
}
