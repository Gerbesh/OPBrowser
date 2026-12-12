use crate::{JsError, JsValue, Token, TokenKind, tokenize};

// Cannot collide with a JS identifier. The bytecode compiler separates the
// final rest binding from ordinary parameters before constructing a function.
pub(crate) const REST_PARAMETER_PREFIX: &str = "\0op-rest-";
pub(crate) const RAW_PARAMETER_PREFIX: &str = "\0op-param-";

pub(crate) mod classes;
pub(crate) mod modules;

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub statements: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Using {
        is_await: bool,
        declarations: Vec<VariableDeclarator>,
    },
    Variable {
        kind: VariableKind,
        declarations: Vec<VariableDeclarator>,
    },
    Block(Vec<Statement>),
    With {
        object: Expression,
        body: Box<Statement>,
    },
    If {
        test: Expression,
        consequent: Box<Statement>,
        alternate: Option<Box<Statement>>,
    },
    While {
        test: Expression,
        body: Box<Statement>,
    },
    DoWhile {
        body: Box<Statement>,
        test: Expression,
    },
    For {
        initializer: Option<ForInitializer>,
        test: Option<Expression>,
        update: Option<Expression>,
        body: Box<Statement>,
    },
    ForOf {
        is_await: bool,
        is_using: bool,
        kind: Option<VariableKind>,
        name: String,
        iterable: Expression,
        body: Box<Statement>,
    },
    ForIn {
        kind: Option<VariableKind>,
        name: String,
        object: Expression,
        body: Box<Statement>,
    },
    Switch {
        discriminant: Expression,
        cases: Vec<SwitchCase>,
    },
    Try {
        block: Vec<Statement>,
        handler: Option<CatchClause>,
        finalizer: Option<Vec<Statement>>,
    },
    Throw(Expression),
    FunctionDeclaration {
        name: String,
        params: Vec<String>,
        body: Vec<Statement>,
        is_async: bool,
        is_generator: bool,
    },
    Return(Option<Expression>),
    Labeled {
        label: String,
        body: Box<Statement>,
    },
    Break(Option<String>),
    Continue(Option<String>),
    Expression(Expression),
    Empty,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariableDeclarator {
    pub name: String,
    pub array_binding: Option<Vec<Option<ArrayBinding>>>,
    pub object_binding: Option<ObjectBinding>,
    pub initializer: Option<Expression>,
}

impl VariableDeclarator {
    pub(crate) fn gather_names<'a>(&'a self, names: &mut Vec<&'a String>) {
        if let Some(array) = &self.array_binding {
            gather_array_names(array, names);
        } else if let Some(object) = &self.object_binding {
            object.gather_names(names);
        } else {
            names.push(&self.name);
        }
    }
}

fn gather_array_names<'a>(array: &'a [Option<ArrayBinding>], names: &mut Vec<&'a String>) {
    for item in array.iter().flatten() {
        item.target.gather_names(names);
    }
}

// Patterns use the same structure for bindings and assignments. Only the
// latter can contain member references; declarations introduce identifiers.
#[derive(Debug, Clone, PartialEq)]
pub enum BindingTarget {
    Reference(AssignmentTarget),
    Array(Vec<Option<ArrayBinding>>),
    Object(Box<ObjectBinding>),
}

impl BindingTarget {
    fn gather_names<'a>(&'a self, names: &mut Vec<&'a String>) {
        match self {
            Self::Reference(AssignmentTarget::Identifier(name)) => names.push(name),
            Self::Reference(AssignmentTarget::Member { .. }) => {}
            Self::Array(array) => gather_array_names(array, names),
            Self::Object(object) => object.gather_names(names),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArrayBinding {
    pub target: BindingTarget,
    pub default: Option<Expression>,
    pub rest: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjectBinding {
    pub properties: Vec<BindingProperty>,
    pub rest: Option<BindingTarget>,
}

impl ObjectBinding {
    fn gather_names<'a>(&'a self, names: &mut Vec<&'a String>) {
        for property in &self.properties {
            property.target.gather_names(names);
        }
        if let Some(rest) = &self.rest {
            rest.gather_names(names);
        }
    }
}

fn unique_lexical_names(declarations: &[VariableDeclarator], offset: usize) -> Result<(), JsError> {
    let mut names = Vec::new();
    for declaration in declarations {
        declaration.gather_names(&mut names);
    }
    let mut seen = std::collections::HashSet::new();
    if names.into_iter().any(|name| !seen.insert(name)) {
        return Err(JsError::syntax(offset, "duplicate lexical binding"));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct BindingProperty {
    pub key: String,
    pub computed: Option<Box<Expression>>,
    pub target: BindingTarget,
    pub default: Option<Expression>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjectProperty {
    pub method: bool,
    pub key: String,
    pub computed: Option<Box<Expression>>,
    pub value: Expression,
    pub prototype_setter: bool,
    pub kind: ObjectPropertyKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectPropertyKind {
    Data,
    Spread,
    Getter,
    Setter,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ForInitializer {
    Variable {
        kind: VariableKind,
        declarations: Vec<VariableDeclarator>,
    },
    Expression(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SwitchCase {
    pub test: Option<Expression>,
    pub consequent: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CatchClause {
    pub param: Option<String>,
    pub body: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AssignmentTarget {
    Identifier(String),
    Member {
        object: Box<Expression>,
        property: Box<Expression>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariableKind {
    Let,
    Const,
    Var,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChainStep {
    Member {
        optional: bool,
        key: Expression,
    },
    Call {
        optional: bool,
        args: Vec<Expression>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateStrings {
    pub raw: Vec<String>,
    pub cooked: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportPhase {
    Evaluation,
    Source,
    Defer,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expression {
    TemplateStrings(TemplateStrings),
    Destructure {
        pattern: Box<VariableDeclarator>,
        value: Box<Expression>,
    },
    DynamicImport {
        phase: ImportPhase,
        specifier: Box<Expression>,
        options: Option<Box<Expression>>,
    },
    ImportMeta,
    NewTarget,
    Spread(Box<Expression>),
    Chain {
        base: Box<Expression>,
        steps: Vec<ChainStep>,
    },
    Literal(JsValue),
    /// Valid literal retained by the syntax parser outside the VM's i128 range.
    LargeBigInt(String),
    Class(Box<classes::ClassDefinition>),
    RegExp {
        pattern: String,
        flags: String,
    },
    ForOfValues(Box<Expression>),
    ForInKeys(Box<Expression>),
    /// Untagged template: cooked quasis and ordered substitution expressions.
    Template {
        quasis: Vec<String>,
        expressions: Vec<Expression>,
    },
    Arrow {
        params: Vec<String>,
        body: Vec<Statement>,
        is_async: bool,
    },
    Identifier(String),
    Await(Box<Expression>),
    Yield {
        value: Box<Expression>,
        delegate: bool,
    },
    This,
    ObjectLiteral(Vec<ObjectProperty>),
    ArrayLiteral(Vec<Option<Expression>>),
    Member {
        object: Box<Expression>,
        property: Box<Expression>,
    },
    Call {
        callee: Box<Expression>,
        arguments: Vec<Expression>,
    },
    /// Compiler-only invocation with an already evaluated receiver and callee.
    CallWithReceiver {
        receiver: Box<Expression>,
        callee: Box<Expression>,
        arguments: Vec<Expression>,
    },
    New {
        callee: Box<Expression>,
        arguments: Vec<Expression>,
    },
    Function {
        name: Option<String>,
        params: Vec<String>,
        body: Vec<Statement>,
        is_async: bool,
        is_generator: bool,
    },
    Update {
        target: AssignmentTarget,
        op: UpdateOp,
        prefix: bool,
    },
    Unary {
        op: UnaryOp,
        argument: Box<Expression>,
    },
    Binary {
        left: Box<Expression>,
        op: BinaryOp,
        right: Box<Expression>,
    },
    Conditional {
        test: Box<Expression>,
        consequent: Box<Expression>,
        alternate: Box<Expression>,
    },
    Logical {
        left: Box<Expression>,
        op: LogicalOp,
        right: Box<Expression>,
    },
    Assignment {
        target: AssignmentTarget,
        value: Box<Expression>,
    },
    Sequence(Vec<Expression>),
    CompoundAssignment {
        target: AssignmentTarget,
        op: BinaryOp,
        value: Box<Expression>,
    },
    LogicalAssignment {
        target: AssignmentTarget,
        op: LogicalOp,
        value: Box<Expression>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateOp {
    Increment,
    Decrement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Plus,
    Minus,
    Not,
    BitwiseNot,
    Void,
    Delete,
    Typeof,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicalOp {
    And,
    Or,
    Nullish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Power,
    Divide,
    Remainder,
    ShiftLeft,
    ShiftRight,
    UnsignedShiftRight,
    BitwiseAnd,
    BitwiseXor,
    BitwiseOr,
    Equal,
    NotEqual,
    StrictEqual,
    StrictNotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    InstanceOf,
    In,
}

pub(crate) mod scope;

pub fn parse_script(source: &str) -> Result<Program, JsError> {
    let mut parser = Parser::new(tokenize(source)?, source);
    parser.syntax_only = true;
    parser.parse_program()
}

pub(crate) fn parse_executable_script(source: &str) -> Result<Program, JsError> {
    Parser::new(tokenize(source)?, source).parse_program()
}

pub(crate) fn parse_dynamic_program(
    source: &str,
    tokens: Vec<Token>,
    function_body: bool,
    caller_has_new_target: bool,
) -> Result<Program, JsError> {
    let mut parser = Parser::new(tokens, source);
    parser.function_depth = usize::from(function_body);
    parser.allow_new_target = function_body || caller_has_new_target;
    parser.parse_program()
}

// The dynamic constructor supplies a synthetic closing parenthesis. Parsing
// the body separately prevents parameters from consuming body tokens or vice versa.
pub(crate) fn parse_dynamic_parameters(
    source: &str,
    tokens: Vec<Token>,
) -> Result<(Vec<String>, Vec<Statement>), JsError> {
    let mut parser = Parser::new(tokens, source);
    parser.allow_new_target = true;
    let params = parser.parameters(false)?;
    if !parser.check(&TokenKind::Eof) {
        return Err(JsError::syntax(
            parser.current().start,
            "invalid function parameters",
        ));
    }
    Ok(params)
}

fn unsupported_await_location(statement: &Statement) -> &'static str {
    match statement {
        Statement::Try { .. } => "try/catch/finally",
        Statement::While { .. }
        | Statement::DoWhile { .. }
        | Statement::For { .. }
        | Statement::ForOf { .. }
        | Statement::ForIn { .. } => "loop",
        Statement::If { .. } => "if branch or test",
        Statement::Block(_) => "nested block",
        Statement::Switch { .. } => "switch",
        Statement::Labeled { .. } => "labeled statement",
        Statement::Variable { .. } => "variable initializer",
        Statement::Return(_) => "return expression",
        Statement::Throw(_) => "throw expression",
        Statement::Expression(_) => "expression",
        _ => "statement",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GeneratorContext {
    None,
    Body,
    Restricted,
}

struct Parser {
    source: String,
    syntax_only: bool,
    module: bool,
    strict: bool,
    tokens: Vec<Token>,
    index: usize,
    loop_depth: usize,
    breakable_depth: usize,
    function_depth: usize,
    allow_new_target: bool,
    in_async_function: bool,
    generator: GeneratorContext,
    await_count: usize,
    await_offsets: Vec<usize>,
    labels: Vec<(String, bool)>,
    class_scopes: Vec<classes::ClassScope>,
    object_methods: Vec<(usize, usize)>,
    in_class_initializer: bool,
    in_static_block: bool,
}

impl Parser {
    fn new(tokens: Vec<Token>, source: &str) -> Self {
        Self {
            source: source.to_owned(),
            syntax_only: false,
            module: false,
            strict: false,
            tokens,
            index: 0,
            loop_depth: 0,
            breakable_depth: 0,
            function_depth: 0,
            allow_new_target: false,
            in_async_function: false,
            generator: GeneratorContext::None,
            await_count: 0,
            await_offsets: Vec::new(),
            labels: Vec::new(),
            class_scopes: Vec::new(),
            object_methods: vec![],
            in_class_initializer: false,
            in_static_block: false,
        }
    }

    fn parse_program(mut self) -> Result<Program, JsError> {
        self.strict = self.has_strict_directive();
        let mut statements = Vec::new();
        while !self.check(&TokenKind::Eof) {
            if self.function_depth == 0 && !self.module && self.starts_using_declaration() {
                return Err(JsError::syntax(
                    self.current().start,
                    "using at script top level",
                ));
            }
            statements.push(self.statement()?);
        }
        Ok(Program { statements })
    }

    fn starts_using_declaration(&self) -> bool {
        let is_await = self.literal_word(self.current(), "await");
        let i = self.index + usize::from(is_await);
        let (Some(using), Some(binding)) = (self.tokens.get(i), self.tokens.get(i + 1)) else {
            return false;
        };
        self.literal_word(using, "using")
            && (!is_await || !self.line_break_after(self.current(), using))
            && matches!(binding.kind, TokenKind::Identifier(_) | TokenKind::Let)
            && !self.line_break_after(using, binding)
    }

    fn using_declaration(&mut self) -> Result<Statement, JsError> {
        let start = self.current().start;
        let is_await = self.literal_word(self.current(), "await");
        if is_await
            && !(self.in_async_function
                || self.module && self.function_depth == 0 && !self.in_static_block)
        {
            return Err(JsError::syntax(
                start,
                "await using outside an async context",
            ));
        }
        self.advance();
        if is_await {
            self.advance();
        }
        let declarations = self.variable_declarations(VariableKind::Const)?;
        if declarations
            .iter()
            .any(|d| d.array_binding.is_some() || d.object_binding.is_some())
        {
            return Err(JsError::syntax(
                start,
                "using requires simple binding names",
            ));
        }
        if !self.take(&TokenKind::Semicolon)
            && !self.check(&TokenKind::RightBrace)
            && !self.check(&TokenKind::Eof)
            && !self.line_break_after(self.previous(), self.current())
        {
            return Err(JsError::syntax(
                self.current().start,
                "expected end of using declaration",
            ));
        }
        if !self.syntax_only {
            return Err(JsError::execution_limit(
                "using outside for-of requires block disposal support",
            ));
        }
        Ok(Statement::Using {
            is_await,
            declarations,
        })
    }

    fn statement(&mut self) -> Result<Statement, JsError> {
        if self.check(&TokenKind::At) {
            return self.class_declaration();
        }
        if self.starts_using_declaration() {
            return self.using_declaration();
        }
        if matches!(&self.current().kind, TokenKind::Identifier(name) if name == "class") {
            self.advance();
            return self.class_declaration();
        }
        if self.take(&TokenKind::Semicolon) {
            return Ok(Statement::Empty);
        }
        if self.take(&TokenKind::LeftBrace) {
            return self.block_statement();
        }
        if matches!(self.current().kind, TokenKind::Identifier(_))
            && self
                .tokens
                .get(self.index + 1)
                .is_some_and(|token| matches!(token.kind, TokenKind::Colon))
        {
            return self.labeled_statement();
        }
        if self.take(&TokenKind::If) {
            return self.if_statement();
        }
        if self.literal_word(self.current(), "with") {
            if self.strict_code() {
                return Err(JsError::syntax(
                    self.current().start,
                    "with is forbidden in strict code",
                ));
            }
            self.advance();
            let object = self.parenthesized_expression("with")?;
            let body = Box::new(self.single_statement()?);
            return Ok(Statement::With { object, body });
        }
        if self.take(&TokenKind::While) {
            return self.while_statement();
        }
        if self.take(&TokenKind::Do) {
            return self.do_while_statement();
        }
        if self.take(&TokenKind::For) {
            return self.for_statement();
        }
        if self.take(&TokenKind::Switch) {
            return self.switch_statement();
        }
        if self.take(&TokenKind::Try) {
            return self.try_statement();
        }
        if self.take(&TokenKind::Throw) {
            let value = self.sequence()?;
            self.optional_semicolon();
            return Ok(Statement::Throw(value));
        }
        if self.take(&TokenKind::Function) {
            return self.function_declaration(false);
        }
        if self.starts_async_function() {
            self.advance(); // contextual async
            self.advance(); // function
            return self.function_declaration(true);
        }
        if self.take(&TokenKind::Return) {
            if self.function_depth == 0 {
                return Err(JsError::syntax(
                    self.previous().start,
                    "return is only valid inside a function",
                ));
            }
            let value = if self.check(&TokenKind::Semicolon) || self.check(&TokenKind::RightBrace) {
                None
            } else {
                Some(self.sequence()?)
            };
            self.optional_semicolon();
            return Ok(Statement::Return(value));
        }
        if self.take(&TokenKind::Break) {
            let offset = self.previous().start;
            let label = self.optional_jump_label();
            if let Some(name) = &label {
                self.validate_jump_label(name, false, offset)?;
            } else if self.breakable_depth == 0 {
                return Err(JsError::syntax(
                    offset,
                    "break is only valid inside a loop, switch or labeled statement",
                ));
            }
            self.optional_semicolon();
            return Ok(Statement::Break(label));
        }
        if self.take(&TokenKind::Continue) {
            let offset = self.previous().start;
            let label = self.optional_jump_label();
            if let Some(name) = &label {
                self.validate_jump_label(name, true, offset)?;
            } else if self.loop_depth == 0 {
                return Err(JsError::syntax(
                    offset,
                    "continue is only valid inside a loop",
                ));
            }
            self.optional_semicolon();
            return Ok(Statement::Continue(label));
        }

        let variable_kind = if self.take(&TokenKind::Let) {
            Some(VariableKind::Let)
        } else if self.take(&TokenKind::Const) {
            Some(VariableKind::Const)
        } else if self.take(&TokenKind::Var) {
            Some(VariableKind::Var)
        } else {
            None
        };

        if let Some(kind) = variable_kind {
            return self.variable_statement(kind);
        }

        let expression = self.sequence()?;
        self.optional_semicolon();
        Ok(Statement::Expression(expression))
    }

    fn has_strict_directive(&self) -> bool {
        let mut i = self.index;
        while let Some(
            token @ Token {
                kind: TokenKind::String(_),
                ..
            },
        ) = self.tokens.get(i)
        {
            let Some(next) = self.tokens.get(i + 1) else {
                break;
            };
            let terminated = matches!(
                next.kind,
                TokenKind::Semicolon | TokenKind::RightBrace | TokenKind::Eof
            ) || self.line_break_after(token, next)
                && !matches!(
                    next.kind,
                    TokenKind::LeftParen
                        | TokenKind::LeftBracket
                        | TokenKind::Dot
                        | TokenKind::OptionalChain
                        | TokenKind::Plus
                        | TokenKind::Minus
                        | TokenKind::Star
                        | TokenKind::Slash
                        | TokenKind::TemplateHead(_)
                        | TokenKind::TemplateNoSub(_)
                );
            if !terminated {
                break;
            }
            // Escaped text with the same cooked value is not a strict directive.
            if matches!(
                self.source.get(token.start..token.end),
                Some("'use strict'" | "\"use strict\"")
            ) {
                return true;
            }
            i += 1 + usize::from(next.kind == TokenKind::Semicolon);
        }
        false
    }

    fn strict_reserved(name: &str) -> bool {
        matches!(
            name,
            "implements"
                | "interface"
                | "let"
                | "package"
                | "private"
                | "protected"
                | "public"
                | "static"
                | "yield"
        )
    }

    fn strict_code(&self) -> bool {
        self.strict || self.module || !self.class_scopes.is_empty()
    }

    fn check_string_escapes(&self, token: &Token) -> Result<(), JsError> {
        if self.strict_code() && matches!(token.kind, TokenKind::String(_) | TokenKind::Utf16(_)) {
            let raw = &self.source.as_bytes()[token.start..token.end];
            let mut i = 0;
            while i < raw.len() {
                if raw[i] == b'\\' {
                    if matches!(raw.get(i + 1), Some(b'1'..=b'9'))
                        || raw.get(i + 1) == Some(&b'0')
                            && raw.get(i + 2).is_some_and(u8::is_ascii_digit)
                    {
                        return Err(JsError::syntax(
                            token.start + i,
                            "legacy escape in strict code",
                        ));
                    }
                    i += 1;
                }
                i += 1;
            }
        }
        Ok(())
    }

    fn invalid_binding_identifier(&self, name: &str) -> bool {
        self.reserved_identifier(name)
            || matches!(name, "import" | "export")
            || (self.strict_code() && matches!(name, "eval" | "arguments"))
    }

    fn reserved_identifier(&self, name: &str) -> bool {
        if self.strict_code() && Self::strict_reserved(name) {
            return true;
        }
        match name {
            "class" | "enum" | "extends" | "super" | "with" | "debugger" => true,
            "yield" => self.generator != GeneratorContext::None,
            "await" => self.in_async_function || self.in_static_block || self.module,
            _ => false,
        }
    }

    fn single_statement(&mut self) -> Result<Statement, JsError> {
        self.statement_position(false)
    }

    fn statement_position(&mut self, allow_sloppy_function: bool) -> Result<Statement, JsError> {
        // In sloppy mode a standalone "let" may end an expression statement
        // via ASI. The lookahead restriction forbids "let [" even across a line.
        if !self.strict_code()
            && self.check(&TokenKind::Let)
            && self.tokens.get(self.index + 1).is_some_and(|next| {
                matches!(
                    next.kind,
                    TokenKind::Semicolon | TokenKind::RightBrace | TokenKind::Eof
                ) || self.line_break_after(self.current(), next)
                    && matches!(next.kind, TokenKind::Identifier(_) | TokenKind::LeftBrace)
            })
        {
            self.advance();
            self.optional_semicolon();
            return Ok(Statement::Expression(Expression::Identifier("let".into())));
        }
        if self.starts_async_function()
            || self.starts_using_declaration()
            || self.check(&TokenKind::At)
            || matches!(self.current().kind, TokenKind::Let | TokenKind::Const)
            || self.literal_word(self.current(), "class")
            || (self.check(&TokenKind::Function)
                && (!allow_sloppy_function
                    || self.strict_code()
                    || self
                        .tokens
                        .get(self.index + 1)
                        .is_some_and(|t| t.kind == TokenKind::Star)))
        {
            return Err(JsError::syntax(
                self.current().start,
                "declaration requires a block in this statement position",
            ));
        }
        let statement = self.statement()?;
        // A sloppy labelled function may occur in a statement list, but
        // cannot be the nested body of a loop or conditional.
        if let Statement::Labeled { body, .. } = &statement {
            let mut item = body.as_ref();
            while let Statement::Labeled { body, .. } = item {
                item = body;
            }
            if matches!(item, Statement::FunctionDeclaration { .. }) {
                return Err(JsError::syntax(
                    self.previous().start,
                    "labelled function requires a block",
                ));
            }
        }
        Ok(statement)
    }

    fn labeled_statement(&mut self) -> Result<Statement, JsError> {
        let token = self.advance().clone();
        let TokenKind::Identifier(label) = token.kind else {
            unreachable!("label lookahead requires identifier")
        };
        self.advance(); // colon, validated by lookahead
        if self.reserved_identifier(&label) {
            return Err(JsError::syntax(token.start, "reserved statement label"));
        }
        if self.labels.iter().any(|(active, _)| active == &label) {
            return Err(JsError::syntax(token.start, "duplicate statement label"));
        }
        if self.labels.len() >= 64 {
            return Err(JsError::execution_limit("statement label nesting exceeded"));
        }
        let mut lookahead = self.index;
        while let (Some(first), Some(second)) =
            (self.tokens.get(lookahead), self.tokens.get(lookahead + 1))
        {
            if matches!(first.kind, TokenKind::Identifier(_))
                && matches!(second.kind, TokenKind::Colon)
            {
                lookahead += 2;
            } else {
                break;
            }
        }
        let iteration = self.tokens.get(lookahead).is_some_and(|token| {
            matches!(
                token.kind,
                TokenKind::For | TokenKind::While | TokenKind::Do
            )
        });
        self.labels.push((label.clone(), iteration));
        let body = self.statement_position(true);
        self.labels.pop();
        Ok(Statement::Labeled {
            label,
            body: Box::new(body?),
        })
    }

    fn optional_jump_label(&mut self) -> Option<String> {
        let TokenKind::Identifier(name) = &self.current().kind else {
            return None;
        };
        let name = name.clone();
        self.advance();
        Some(name)
    }

    fn validate_jump_label(
        &self,
        name: &str,
        is_continue: bool,
        offset: usize,
    ) -> Result<(), JsError> {
        let Some((_, iteration)) = self.labels.iter().rev().find(|(label, _)| label == name) else {
            return Err(JsError::syntax(offset, "undefined statement label"));
        };
        if is_continue && !iteration {
            return Err(JsError::syntax(
                offset,
                "continue label must name an iteration statement",
            ));
        }
        Ok(())
    }

    fn block_statement(&mut self) -> Result<Statement, JsError> {
        let mut statements = Vec::new();
        while !self.check(&TokenKind::RightBrace) {
            if self.check(&TokenKind::Eof) {
                return Err(JsError::syntax(
                    self.current().start,
                    "expected '}' after block",
                ));
            }
            statements.push(self.statement()?);
        }
        scope::check_block(&statements, self.current().start)?;
        self.advance();
        Ok(Statement::Block(statements))
    }

    fn if_statement(&mut self) -> Result<Statement, JsError> {
        let test = self.parenthesized_expression("if")?;
        let consequent = Box::new(self.statement_position(true)?);
        let alternate = if self.take(&TokenKind::Else) {
            Some(Box::new(self.statement_position(true)?))
        } else {
            None
        };
        Ok(Statement::If {
            test,
            consequent,
            alternate,
        })
    }

    fn while_statement(&mut self) -> Result<Statement, JsError> {
        let test = self.parenthesized_expression("while")?;
        self.loop_depth += 1;
        self.breakable_depth += 1;
        let body = self.single_statement();
        self.breakable_depth -= 1;
        self.loop_depth -= 1;
        Ok(Statement::While {
            test,
            body: Box::new(body?),
        })
    }

    fn do_while_statement(&mut self) -> Result<Statement, JsError> {
        self.loop_depth += 1;
        self.breakable_depth += 1;
        let body = self.single_statement();
        self.breakable_depth -= 1;
        self.loop_depth -= 1;
        let body = body?;

        if !self.take(&TokenKind::While) {
            return Err(JsError::syntax(
                self.current().start,
                "expected 'while' after do-while body",
            ));
        }
        let test = self.parenthesized_expression("while")?;
        self.optional_semicolon();
        Ok(Statement::DoWhile {
            body: Box::new(body),
            test,
        })
    }

    // Choose the assignment-pattern grammar only for an iteration head.
    // Ordinary for initializers may start with array or object literals.
    fn iteration_target_ahead(&self) -> bool {
        let mut depth = 0usize;
        for token in &self.tokens[self.index..] {
            match &token.kind {
                TokenKind::LeftBracket | TokenKind::LeftBrace | TokenKind::LeftParen => depth += 1,
                TokenKind::RightBracket | TokenKind::RightBrace | TokenKind::RightParen => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                TokenKind::Semicolon | TokenKind::Equal | TokenKind::Comma if depth == 0 => {
                    return false;
                }
                TokenKind::Identifier(s) if depth == 0 && s == "of" => return true,
                TokenKind::In if depth == 0 => return true,
                _ => {}
            }
        }
        false
    }

    fn for_statement(&mut self) -> Result<Statement, JsError> {
        let is_await =
            matches!(&self.current().kind, TokenKind::Identifier(word) if word == "await");
        if is_await {
            let offset = self.advance().start;
            if !self.in_async_function || self.generator == GeneratorContext::Restricted {
                return Err(JsError::syntax(
                    offset,
                    "for await requires an async function body",
                ));
            }
            self.await_count += 1;
            self.await_offsets.push(offset);
            if self.await_count > 32 {
                return Err(JsError::syntax(offset, "await chain budget exceeded"));
            }
        }
        if !self.take(&TokenKind::LeftParen) {
            return Err(JsError::syntax(
                self.current().start,
                "expected '(' after for",
            ));
        }

        // The contextual "of" token is not a reserved word. Detect the
        // single-binding for-of grammar before the classic for initializer.
        let is_using = self.literal_word(self.current(), "using")
            && self.tokens.get(self.index + 1).is_some_and(|t| {
                matches!(t.kind, TokenKind::Identifier(_))
                    && !self.line_break_after(self.current(), t)
            })
            && self
                .tokens
                .get(self.index + 2)
                .is_some_and(|t| self.literal_word(t, "of"));
        let (kind, binding_index) = match self.current().kind {
            _ if is_using => (Some(VariableKind::Const), self.index + 1),
            TokenKind::Let => (Some(VariableKind::Let), self.index + 1),
            TokenKind::Const => (Some(VariableKind::Const), self.index + 1),
            TokenKind::Var => (Some(VariableKind::Var), self.index + 1),
            _ => (None, self.index),
        };
        let mut pattern = None;
        let mut assignment = None;
        let (binding_name, after_binding) = match self.tokens.get(binding_index).map(|t| &t.kind) {
            Some(TokenKind::LeftBracket | TokenKind::LeftBrace)
                if kind.is_none() && self.iteration_target_ahead() =>
            {
                let target = self.assignment_pattern()?;
                let name = format!("\0op-iteration-{binding_index}");
                assignment = Some(Expression::Destructure {
                    pattern: Box::new(target),
                    value: Box::new(Expression::Identifier(name.clone())),
                });
                (Some(name), self.index)
            }
            Some(TokenKind::Identifier(_) | TokenKind::This | TokenKind::LeftParen)
                if kind.is_none()
                    && self.iteration_target_ahead()
                    && !self.tokens.get(binding_index + 1).is_some_and(|t| {
                        matches!(&t.kind, TokenKind::In)
                            || matches!(&t.kind, TokenKind::Identifier(s) if s == "of")
                    }) =>
            {
                let offset = self.current().start;
                let lhs = self.member()?;
                let target = self.assignment_target(lhs, offset)?;
                let name = format!("\0op-iteration-{binding_index}");
                assignment = Some(Expression::Assignment {
                    target,
                    value: Box::new(Expression::Identifier(name.clone())),
                });
                (Some(name), self.index)
            }
            Some(TokenKind::Identifier(name)) => (Some(name.clone()), binding_index + 1),
            Some(TokenKind::LeftBracket | TokenKind::LeftBrace) if kind.is_some() => {
                let saved = self.index;
                self.index = binding_index;
                pattern = Some(self.binding()?);
                let after = self.index;
                self.index = saved;
                (Some(format!("\0op-iteration-{binding_index}")), after)
            }
            _ => (None, binding_index),
        };
        let for_in = self
            .tokens
            .get(after_binding)
            .and_then(|token| match &token.kind {
                TokenKind::Identifier(word) if word == "of" => Some(false),
                TokenKind::In => Some(true),
                _ => None,
            });
        if let (Some(name), Some(for_in)) = (binding_name, for_in) {
            if is_await && for_in {
                return Err(JsError::syntax(
                    self.current().start,
                    "for await requires of",
                ));
            }
            if !for_in && !is_await && kind.is_none() && name == "async" {
                return Err(JsError::syntax(
                    self.current().start,
                    "invalid async iteration target",
                ));
            }
            if matches!(kind, Some(VariableKind::Let | VariableKind::Const))
                && let Some(binding) = &pattern
            {
                unique_lexical_names(std::slice::from_ref(binding), self.current().start)?;
            }
            if self.invalid_binding_identifier(&name) {
                return Err(JsError::syntax(
                    self.tokens[binding_index].start,
                    "reserved iteration binding",
                ));
            }
            self.index = after_binding + 1;
            // In a for-in head, the RHS is an Expression (including comma).
            // In for-of, it is only an AssignmentExpression. YouTube uses
            // "for (x in style[key] = value, other)" in shipped JS.
            let iterable = if for_in {
                self.sequence()?
            } else {
                self.assignment()?
            };
            if !self.take(&TokenKind::RightParen) {
                return Err(JsError::syntax(
                    self.current().start,
                    "expected ')' after for-of iterable",
                ));
            }
            self.loop_depth += 1;
            self.breakable_depth += 1;
            let body = self.single_statement();
            self.breakable_depth -= 1;
            self.loop_depth -= 1;
            let mut body = body?;
            let mut kind = kind;
            if let Some(assignment) = assignment {
                body = Statement::Block(vec![Statement::Expression(assignment), body]);
                kind = Some(VariableKind::Const);
            }
            if let (Some(mut declaration), Some(binding_kind)) = (pattern, kind) {
                // Keep the iteration value private and initialize the user
                // bindings in a fresh lexical block on each turn.
                declaration.initializer = Some(Expression::Identifier(name.clone()));
                body = Statement::Block(vec![
                    Statement::Variable {
                        kind: binding_kind,
                        declarations: vec![declaration],
                    },
                    body,
                ]);
                kind = Some(VariableKind::Const);
            }
            return Ok(if for_in {
                Statement::ForIn {
                    kind,
                    name,
                    object: iterable,
                    body: Box::new(body),
                }
            } else {
                Statement::ForOf {
                    is_await,
                    is_using,
                    kind,
                    name,
                    iterable,
                    body: Box::new(body),
                }
            });
        }

        if is_await {
            return Err(JsError::syntax(
                self.current().start,
                "for await requires of",
            ));
        }
        let initializer = if self.take(&TokenKind::Semicolon) {
            None
        } else {
            let variable_kind = if self.take(&TokenKind::Let) {
                Some(VariableKind::Let)
            } else if self.take(&TokenKind::Const) {
                Some(VariableKind::Const)
            } else if self.take(&TokenKind::Var) {
                Some(VariableKind::Var)
            } else {
                None
            };

            let expression_start = self.index;
            let initializer = if let Some(kind) = variable_kind {
                Some(ForInitializer::Variable {
                    kind,
                    declarations: self.variable_declarations(kind)?,
                })
            } else {
                Some(ForInitializer::Expression(self.sequence()?))
            };

            self.check_for_initializer(expression_start)?;
            if !self.take(&TokenKind::Semicolon) {
                let message = match &self.current().kind {
                    TokenKind::In => "for-in enumeration is not supported",
                    TokenKind::Identifier(word) if word == "of" => {
                        "for-of requires a single identifier binding"
                    }
                    _ => "expected ';' after for initializer",
                };
                return Err(JsError::syntax(self.current().start, message));
            }
            initializer
        };

        let test = if self.take(&TokenKind::Semicolon) {
            None
        } else {
            let test = self.sequence()?;
            if !self.take(&TokenKind::Semicolon) {
                return Err(JsError::syntax(
                    self.current().start,
                    "expected ';' after for condition",
                ));
            }
            Some(test)
        };

        let update = if self.take(&TokenKind::RightParen) {
            None
        } else {
            let update = self.sequence()?;
            if !self.take(&TokenKind::RightParen) {
                return Err(JsError::syntax(
                    self.current().start,
                    "expected ')' after for update",
                ));
            }
            Some(update)
        };

        self.loop_depth += 1;
        self.breakable_depth += 1;
        let body = self.single_statement();
        self.breakable_depth -= 1;
        self.loop_depth -= 1;

        Ok(Statement::For {
            initializer,
            test,
            update,
            body: Box::new(body?),
        })
    }

    fn switch_statement(&mut self) -> Result<Statement, JsError> {
        let discriminant = self.parenthesized_expression("switch")?;
        if !self.take(&TokenKind::LeftBrace) {
            return Err(JsError::syntax(
                self.current().start,
                "expected '{' after switch condition",
            ));
        }

        self.breakable_depth += 1;
        let result = (|| {
            let mut cases = Vec::new();
            let mut saw_default = false;

            while !self.check(&TokenKind::RightBrace) {
                if self.check(&TokenKind::Eof) {
                    return Err(JsError::syntax(
                        self.current().start,
                        "expected '}' after switch body",
                    ));
                }

                let test = if self.take(&TokenKind::Case) {
                    let test = self.assignment()?;
                    if !self.take(&TokenKind::Colon) {
                        return Err(JsError::syntax(
                            self.current().start,
                            "expected ':' after switch case",
                        ));
                    }
                    Some(test)
                } else if self.take(&TokenKind::Default) {
                    if saw_default {
                        return Err(JsError::syntax(
                            self.previous().start,
                            "switch may only contain one default clause",
                        ));
                    }
                    saw_default = true;
                    if !self.take(&TokenKind::Colon) {
                        return Err(JsError::syntax(
                            self.current().start,
                            "expected ':' after switch default",
                        ));
                    }
                    None
                } else {
                    return Err(JsError::syntax(
                        self.current().start,
                        "expected case/default in switch body",
                    ));
                };

                let mut consequent = Vec::new();
                while !self.check(&TokenKind::Case)
                    && !self.check(&TokenKind::Default)
                    && !self.check(&TokenKind::RightBrace)
                {
                    if self.starts_using_declaration() {
                        return Err(JsError::syntax(
                            self.current().start,
                            "using requires a block in switch",
                        ));
                    }
                    consequent.push(self.statement()?);
                }
                cases.push(SwitchCase { test, consequent });
            }
            self.advance();
            scope::check_declarations(
                cases.iter().flat_map(|case| case.consequent.iter()),
                self.previous().start,
            )?;
            Ok(Statement::Switch {
                discriminant,
                cases,
            })
        })();
        self.breakable_depth -= 1;
        result
    }

    fn without_generator_suspension<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> Result<T, JsError>,
    ) -> Result<T, JsError> {
        let saved = self.generator;
        if saved == GeneratorContext::Body {
            self.generator = GeneratorContext::Restricted;
        }
        let result = parse(self);
        self.generator = saved;
        result
    }

    fn try_statement(&mut self) -> Result<Statement, JsError> {
        let block = self.required_block("try")?;
        // The protected body can suspend. Catch and finally still execute
        // synchronously after the protected frame has completed.
        let saved_generator = self.generator;
        if saved_generator == GeneratorContext::Body {
            self.generator = GeneratorContext::Restricted;
        }

        let handler = if self.take(&TokenKind::Catch) {
            let mut pattern = None;
            let param = if self.take(&TokenKind::LeftParen) {
                let offset = self.current().start;
                let mut binding = self.binding()?;
                let name = if binding.object_binding.is_some() || binding.array_binding.is_some() {
                    unique_lexical_names(std::slice::from_ref(&binding), offset)?;
                    let hidden = format!("\0op-catch-{offset}");
                    binding.initializer = Some(Expression::Identifier(hidden.clone()));
                    pattern = Some(binding);
                    hidden
                } else {
                    binding.name
                };
                if !self.take(&TokenKind::RightParen) {
                    return Err(JsError::syntax(
                        self.current().start,
                        "expected ')' after catch binding",
                    ));
                }
                Some(name)
            } else {
                None
            };
            let mut body = self.required_block("catch")?;
            if let Some(binding) = pattern {
                body.insert(
                    0,
                    Statement::Variable {
                        kind: VariableKind::Let,
                        declarations: vec![binding],
                    },
                );
            }
            Some(CatchClause { param, body })
        } else {
            None
        };

        let finalizer = if self.take(&TokenKind::Finally) {
            Some(self.required_block("finally")?)
        } else {
            None
        };

        self.generator = saved_generator;
        if handler.is_none() && finalizer.is_none() {
            return Err(JsError::syntax(
                self.current().start,
                "try requires catch or finally",
            ));
        }

        Ok(Statement::Try {
            block,
            handler,
            finalizer,
        })
    }

    fn required_block(&mut self, owner: &str) -> Result<Vec<Statement>, JsError> {
        if !self.take(&TokenKind::LeftBrace) {
            return Err(JsError::syntax(
                self.current().start,
                format!("expected '{{' after {owner}"),
            ));
        }
        let Statement::Block(statements) = self.block_statement()? else {
            unreachable!("block_statement always returns a block")
        };
        Ok(statements)
    }

    fn starts_async_function(&self) -> bool {
        self.literal_word(self.current(), "async")
            && self.tokens.get(self.index + 1).is_some_and(|next| {
                matches!(next.kind, TokenKind::Function)
                    && !self.line_break_after(self.current(), next)
            })
    }

    // Contextual grammar terminals must occur literally, while an escaped
    // spelling remains valid as an identifier or property name.
    fn literal_word(&self, token: &Token, word: &str) -> bool {
        matches!(&token.kind, TokenKind::Identifier(_))
            && self.source.get(token.start..token.end) == Some(word)
    }

    fn function_declaration(&mut self, is_async: bool) -> Result<Statement, JsError> {
        let is_generator = self.take(&TokenKind::Star);
        let token = self.advance().clone();
        let TokenKind::Identifier(name) = token.kind else {
            return Err(JsError::syntax(
                token.start,
                "expected function name after 'function'",
            ));
        };
        if self.invalid_binding_identifier(&name) {
            return Err(JsError::syntax(token.start, "reserved function name"));
        }
        let (params, body) = self.named_function_tail(is_async, is_generator, Some(&name))?;
        Ok(Statement::FunctionDeclaration {
            name,
            params,
            body,
            is_async,
            is_generator,
        })
    }

    fn function_tail(
        &mut self,
        is_async: bool,
        is_generator: bool,
    ) -> Result<(Vec<String>, Vec<Statement>), JsError> {
        self.named_function_tail(is_async, is_generator, None)
    }

    // The consequent of a conditional and nested, delimited expressions
    // permit "in". Its alternate inherits the for-initializer restriction.
    fn check_for_initializer(&self, start: usize) -> Result<(), JsError> {
        let mut depth = 0usize;
        let mut consequents = 0usize;
        for i in start..self.index {
            let token = &self.tokens[i];
            match token.kind {
                TokenKind::LeftParen
                | TokenKind::LeftBracket
                | TokenKind::LeftBrace
                | TokenKind::TemplateHead(_) => depth += 1,
                TokenKind::RightParen
                | TokenKind::RightBracket
                | TokenKind::RightBrace
                | TokenKind::TemplateTail(_) => depth = depth.saturating_sub(1),
                TokenKind::Question if depth == 0 => consequents += 1,
                TokenKind::Colon if depth == 0 => consequents = consequents.saturating_sub(1),
                TokenKind::In
                    if depth == 0
                        && consequents == 0
                        && !matches!(
                            self.tokens[i - 1].kind,
                            TokenKind::Dot | TokenKind::OptionalChain
                        ) =>
                {
                    return Err(JsError::syntax(
                        token.start,
                        "parenthesize 'in' inside a for initializer",
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn named_function_tail(
        &mut self,
        is_async: bool,
        is_generator: bool,
        name: Option<&str>,
    ) -> Result<(Vec<String>, Vec<Statement>), JsError> {
        if !self.take(&TokenKind::LeftParen) {
            return Err(JsError::syntax(
                self.current().start,
                "expected '(' before function parameters",
            ));
        }

        let saved_initializer = std::mem::take(&mut self.in_class_initializer);
        let saved_new_target = std::mem::replace(&mut self.allow_new_target, true);
        let saved_static = std::mem::take(&mut self.in_static_block);
        let saved_generator = self.generator;
        self.generator = if is_generator {
            GeneratorContext::Restricted
        } else {
            GeneratorContext::None
        };
        let saved_async = self.in_async_function;
        self.in_async_function = is_async;
        let (params, mut initializers) = self.parameters(is_async)?;
        if is_generator {
            self.generator = GeneratorContext::Body;
        }
        if !self.take(&TokenKind::LeftBrace) {
            return Err(JsError::syntax(
                self.current().start,
                "expected '{' before function body",
            ));
        }

        let saved_strict = self.strict;
        if self.has_strict_directive() {
            self.check_parameters(&params, &initializers, true, true)?;
            self.strict = true;
        }
        if name.is_some_and(|name| {
            matches!(
                name,
                "class" | "extends" | "import" | "export" | "super" | "enum" | "with" | "debugger"
            ) || self.strict_code()
                && (Self::strict_reserved(name) || matches!(name, "eval" | "arguments"))
        }) {
            return Err(JsError::syntax(
                self.current().start,
                "invalid function binding name",
            ));
        }
        let saved_loop_depth = self.loop_depth;
        let saved_breakable_depth = self.breakable_depth;
        let saved_labels = std::mem::take(&mut self.labels);
        let saved_await_count = self.await_count;
        let saved_await_offsets = std::mem::take(&mut self.await_offsets);
        self.await_count = 0;
        self.loop_depth = 0;
        self.breakable_depth = 0;
        self.function_depth += 1;
        let mut body = Vec::new();
        let result = (|| {
            while !self.check(&TokenKind::RightBrace) {
                if self.check(&TokenKind::Eof) {
                    return Err(JsError::syntax(
                        self.current().start,
                        "expected '}' after function body",
                    ));
                }
                let before_await = self.await_count;
                let statement = self.statement()?;
                if !is_generator
                    && !self.syntax_only
                    && self.await_count != before_await
                    && !crate::await_lowering::supports_awaits(
                        &statement,
                        self.await_count - before_await,
                    )
                {
                    return Err(JsError::syntax(
                        self.await_offsets
                            .get(before_await)
                            .copied()
                            .unwrap_or(self.current().start),
                        format!(
                            "unsupported await placement in {}",
                            unsupported_await_location(&statement)
                        ),
                    ));
                }
                body.push(statement);
            }
            self.advance();
            Ok(())
        })();
        self.function_depth -= 1;
        self.strict = saved_strict;
        self.loop_depth = saved_loop_depth;
        self.breakable_depth = saved_breakable_depth;
        self.labels = saved_labels;
        self.in_async_function = saved_async;
        self.generator = saved_generator;
        self.in_class_initializer = saved_initializer;
        self.allow_new_target = saved_new_target;
        self.in_static_block = saved_static;
        self.await_count = saved_await_count;
        self.await_offsets = saved_await_offsets;
        result?;
        let body = if is_async && !is_generator && !self.syntax_only {
            crate::await_lowering::lower_async_await(body)
        } else {
            body
        };
        initializers.extend(body);
        Ok((params, initializers))
    }

    // The parser lowers parameters into private names and initializer
    // statements. Check the original bindings, including aliases and rest.
    fn check_parameters(
        &self,
        params: &[String],
        initializers: &[Statement],
        strict_body: bool,
        unique: bool,
    ) -> Result<(), JsError> {
        let simple = initializers.is_empty()
            && !params
                .last()
                .is_some_and(|p| p.starts_with(REST_PARAMETER_PREFIX));
        if strict_body && !simple {
            return Err(JsError::syntax(
                self.current().start,
                "strict directive with non-simple parameters",
            ));
        }
        if simple && !strict_body && !unique {
            return Ok(());
        }
        let mut names = Vec::new();
        for statement in initializers {
            if let Statement::Variable { declarations, .. } = statement {
                for declaration in declarations {
                    declaration.gather_names(&mut names);
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        for name in params.iter().chain(names) {
            let name = name.strip_prefix(REST_PARAMETER_PREFIX).unwrap_or(name);
            if (strict_body || self.strict || self.module || !self.class_scopes.is_empty())
                && (Self::strict_reserved(name) || matches!(name, "arguments" | "eval"))
            {
                return Err(JsError::syntax(
                    self.current().start,
                    "invalid strict parameter",
                ));
            }
            if !seen.insert(name) {
                return Err(JsError::syntax(
                    self.current().start,
                    "duplicate parameter name",
                ));
            }
        }
        Ok(())
    }

    /// The caller has consumed '('. Keep destructuring/default initialization
    /// in source order so a later default can read an earlier binding.
    fn parameters(&mut self, is_async: bool) -> Result<(Vec<String>, Vec<Statement>), JsError> {
        let mut params = Vec::new();
        let mut initializers = Vec::new();
        while !self.take(&TokenKind::RightParen) {
            let offset = self.current().start;
            if params.len() >= 128 {
                return Err(JsError::syntax(offset, "too many function parameters"));
            }
            let rest = self.take(&TokenKind::Ellipsis);
            let mut binding = self.binding()?;
            if rest && !self.check(&TokenKind::RightParen) {
                return Err(JsError::syntax(offset, "rest parameter must be last"));
            }
            if is_async {
                let mut bound = Vec::new();
                binding.gather_names(&mut bound);
                if bound.iter().any(|name| name.as_str() == "await") {
                    return Err(JsError::syntax(
                        offset,
                        "await cannot be an async parameter",
                    ));
                }
            }
            let destructure = binding.array_binding.is_some() || binding.object_binding.is_some();
            // From the first pattern or default onward, keep raw arguments
            // separate from the bindings exposed to parameter initializers.
            let deferred = destructure || self.check(&TokenKind::Equal) || !initializers.is_empty();
            let name = if deferred {
                format!("{RAW_PARAMETER_PREFIX}{}", params.len())
            } else {
                binding.name.clone()
            };
            if self.take(&TokenKind::Equal) {
                let before = self.await_count;
                let default = self.assignment()?;
                if self.await_count != before {
                    return Err(JsError::syntax(
                        offset,
                        "await is not allowed in a parameter default",
                    ));
                }
                binding.initializer = Some(Expression::Conditional {
                    test: Box::new(Expression::Binary {
                        left: Box::new(Expression::Identifier(name.clone())),
                        op: BinaryOp::StrictEqual,
                        right: Box::new(Expression::Literal(JsValue::Undefined)),
                    }),
                    consequent: Box::new(default),
                    alternate: Box::new(Expression::Identifier(name.clone())),
                });
            } else if deferred {
                binding.initializer = Some(Expression::Identifier(name.clone()));
            }
            if deferred {
                initializers.push(Statement::Variable {
                    kind: VariableKind::Var,
                    declarations: vec![binding],
                });
            }
            params.push(if rest {
                format!("{REST_PARAMETER_PREFIX}{name}")
            } else {
                name
            });
            if self.take(&TokenKind::RightParen) {
                break;
            }
            if !self.take(&TokenKind::Comma) {
                return Err(JsError::syntax(
                    self.current().start,
                    "expected ',' or ')' after parameter",
                ));
            }
        }
        self.check_parameters(
            &params,
            &initializers,
            false,
            self.strict
                || self.module
                || !self.class_scopes.is_empty()
                || self.check(&TokenKind::Arrow),
        )?;
        Ok((params, initializers))
    }
    fn parenthesized_expression(&mut self, owner: &str) -> Result<Expression, JsError> {
        if !self.take(&TokenKind::LeftParen) {
            return Err(JsError::syntax(
                self.current().start,
                format!("expected '(' after {owner}"),
            ));
        }
        let expression = self.sequence()?;
        if !self.take(&TokenKind::RightParen) {
            return Err(JsError::syntax(
                self.current().start,
                format!("expected ')' after {owner} condition"),
            ));
        }
        Ok(expression)
    }

    fn variable_statement(&mut self, kind: VariableKind) -> Result<Statement, JsError> {
        let declarations = self.variable_declarations(kind)?;
        self.optional_semicolon();
        Ok(Statement::Variable { kind, declarations })
    }

    fn binding_identifier(&mut self) -> Result<String, JsError> {
        let token = self.advance().clone();
        match token.kind {
            TokenKind::Identifier(name) if self.invalid_binding_identifier(&name) => {
                Err(JsError::syntax(token.start, "reserved binding identifier"))
            }
            TokenKind::Identifier(name) => Ok(name),
            _ => Err(JsError::syntax(token.start, "expected binding identifier")),
        }
    }

    // Look past a balanced literal before deciding whether it is an
    // assignment pattern. A following member access still denotes a reference.
    fn after_pattern(&self) -> Option<&TokenKind> {
        let open = &self.current().kind;
        let close = match open {
            TokenKind::LeftBracket => TokenKind::RightBracket,
            TokenKind::LeftBrace => TokenKind::RightBrace,
            _ => return None,
        };
        let mut depth = 1usize;
        for (index, token) in self.tokens.iter().enumerate().skip(self.index + 1) {
            if &token.kind == open {
                depth += 1;
            } else if token.kind == close {
                depth -= 1;
                if depth == 0 {
                    return self.tokens.get(index + 1).map(|token| &token.kind);
                }
            }
        }
        None
    }

    fn pattern_reference(&mut self, assignment: bool) -> Result<BindingTarget, JsError> {
        let target = if assignment {
            let offset = self.current().start;
            let reference = self.member()?;
            self.assignment_target(reference, offset)?
        } else {
            AssignmentTarget::Identifier(self.binding_identifier()?)
        };
        Ok(BindingTarget::Reference(target))
    }

    fn pattern_target(&mut self, depth: usize, assignment: bool) -> Result<BindingTarget, JsError> {
        if assignment
            && matches!(
                self.after_pattern(),
                Some(TokenKind::Dot | TokenKind::LeftBracket | TokenKind::LeftParen)
            )
        {
            return self.pattern_reference(true);
        }
        if self.take(&TokenKind::LeftBrace) {
            Ok(BindingTarget::Object(Box::new(
                self.object_pattern(depth, assignment)?,
            )))
        } else if self.take(&TokenKind::LeftBracket) {
            Ok(BindingTarget::Array(self.array_pattern(depth, assignment)?))
        } else {
            self.pattern_reference(assignment)
        }
    }

    fn pattern_default(&mut self) -> Result<Option<Expression>, JsError> {
        if self.take(&TokenKind::Equal) {
            Ok(Some(self.assignment()?))
        } else {
            Ok(None)
        }
    }

    fn object_pattern(&mut self, depth: usize, assignment: bool) -> Result<ObjectBinding, JsError> {
        if depth >= 24 {
            return Err(JsError::syntax(
                self.current().start,
                "object binding depth exceeded",
            ));
        }
        let mut properties = Vec::new();
        let mut rest = None;
        while !self.take(&TokenKind::RightBrace) {
            let offset = self.current().start;
            if properties.len() >= 128 {
                return Err(JsError::syntax(offset, "object binding pattern too long"));
            }
            if self.take(&TokenKind::Ellipsis) {
                rest = Some(self.pattern_reference(assignment)?);
                if !self.take(&TokenKind::RightBrace) {
                    return Err(JsError::syntax(offset, "object rest binding must be last"));
                }
                break;
            }
            let shorthand = matches!(self.current().kind, TokenKind::Identifier(_));
            let (key, computed) = self.object_property_name()?;
            let target = if self.take(&TokenKind::Colon) {
                self.pattern_target(depth + 1, assignment)?
            } else if shorthand && !self.invalid_binding_identifier(&key) {
                BindingTarget::Reference(AssignmentTarget::Identifier(key.clone()))
            } else {
                return Err(JsError::syntax(
                    offset,
                    "expected an alias after the property name",
                ));
            };
            let default = self.pattern_default()?;
            properties.push(BindingProperty {
                key,
                computed,
                target,
                default,
            });
            if self.take(&TokenKind::RightBrace) {
                break;
            }
            if !self.take(&TokenKind::Comma) {
                return Err(JsError::syntax(
                    self.current().start,
                    "expected ',' or '}' after object binding",
                ));
            }
        }
        Ok(ObjectBinding { properties, rest })
    }

    fn array_pattern(
        &mut self,
        depth: usize,
        assignment: bool,
    ) -> Result<Vec<Option<ArrayBinding>>, JsError> {
        if depth >= 24 {
            return Err(JsError::syntax(
                self.current().start,
                "array binding depth exceeded",
            ));
        }
        let mut elements = Vec::new();
        while !self.take(&TokenKind::RightBracket) {
            if elements.len() >= 128 {
                return Err(JsError::syntax(
                    self.current().start,
                    "array binding pattern too long",
                ));
            }
            if self.take(&TokenKind::Comma) {
                elements.push(None);
                continue;
            }
            let rest = self.take(&TokenKind::Ellipsis);
            let target = self.pattern_target(depth + 1, assignment)?;
            let default = if rest { None } else { self.pattern_default()? };
            elements.push(Some(ArrayBinding {
                target,
                default,
                rest,
            }));
            if self.take(&TokenKind::RightBracket) {
                break;
            }
            if rest || !self.take(&TokenKind::Comma) {
                return Err(JsError::syntax(
                    self.current().start,
                    "expected end of array binding",
                ));
            }
        }
        Ok(elements)
    }

    fn binding(&mut self) -> Result<VariableDeclarator, JsError> {
        self.pattern(false)
    }

    fn assignment_pattern(&mut self) -> Result<VariableDeclarator, JsError> {
        self.pattern(true)
    }

    fn pattern(&mut self, assignment: bool) -> Result<VariableDeclarator, JsError> {
        let start = self.current().start;
        let before = self.await_count;
        let mut binding = VariableDeclarator {
            name: String::new(),
            array_binding: None,
            object_binding: None,
            initializer: None,
        };
        if self.take(&TokenKind::LeftBrace) {
            binding.object_binding = Some(self.object_pattern(0, assignment)?);
        } else if self.take(&TokenKind::LeftBracket) {
            binding.array_binding = Some(self.array_pattern(0, assignment)?);
        } else if assignment {
            return Err(JsError::syntax(start, "expected assignment pattern"));
        } else {
            binding.name = self.binding_identifier()?;
        }
        if self.await_count != before {
            return Err(JsError::syntax(
                start,
                "await inside a binding pattern is unsupported",
            ));
        }
        Ok(binding)
    }

    fn variable_declarations(
        &mut self,
        kind: VariableKind,
    ) -> Result<Vec<VariableDeclarator>, JsError> {
        let mut declarations = Vec::new();
        loop {
            let offset = self.current().start;
            let mut declaration = self.binding()?;
            if self.take(&TokenKind::Equal) {
                declaration.initializer = Some(self.assignment()?);
            } else if kind == VariableKind::Const {
                return Err(JsError::syntax(
                    offset,
                    "const declaration requires an initializer",
                ));
            } else if declaration.array_binding.is_some() || declaration.object_binding.is_some() {
                return Err(JsError::syntax(
                    offset,
                    "binding pattern requires an initializer",
                ));
            }
            declarations.push(declaration);
            if !self.take(&TokenKind::Comma) {
                break;
            }
        }
        if kind != VariableKind::Var {
            unique_lexical_names(&declarations, self.previous().start)?;
        }
        Ok(declarations)
    }
    /// Look past balanced parameter parentheses without evaluating defaults.
    fn arrow_head_at(&self, start: usize) -> bool {
        let Some(token) = self.tokens.get(start) else {
            return false;
        };
        let mut end = start + 1;
        if matches!(token.kind, TokenKind::LeftParen) {
            let mut depth = 1;
            while depth > 0 {
                let Some(next) = self.tokens.get(end) else {
                    return false;
                };
                match next.kind {
                    TokenKind::LeftParen => depth += 1,
                    TokenKind::RightParen => depth -= 1,
                    _ => {}
                }
                end += 1;
            }
        } else if !matches!(token.kind, TokenKind::Identifier(_)) {
            return false;
        }
        self.tokens
            .get(end)
            .is_some_and(|t| matches!(t.kind, TokenKind::Arrow))
    }

    fn arrow_function(&mut self, is_async: bool) -> Result<Expression, JsError> {
        let saved_async = self.in_async_function;
        self.in_async_function |= is_async;
        let saved_generator = self.generator;
        if saved_generator != GeneratorContext::None {
            self.generator = GeneratorContext::Restricted;
        }
        let (params, mut initializers) = if self.take(&TokenKind::LeftParen) {
            self.parameters(is_async)?
        } else {
            let name = self.binding_identifier()?;
            if is_async && name == "await" {
                return Err(JsError::syntax(
                    self.previous().start,
                    "await cannot be an async parameter",
                ));
            }
            (vec![name], Vec::new())
        };
        if !self.take(&TokenKind::Arrow) {
            return Err(JsError::syntax(
                self.current().start,
                "expected '=>' after arrow parameters",
            ));
        }
        let saved_static = std::mem::take(&mut self.in_static_block);
        let saved_count = self.await_count;
        self.generator = GeneratorContext::None;
        let saved_await_offsets = std::mem::take(&mut self.await_offsets);
        self.in_async_function = is_async;
        self.await_count = 0;
        let parsed = if self.take(&TokenKind::LeftBrace) {
            let saved_strict = self.strict;
            if self.has_strict_directive() {
                self.check_parameters(&params, &initializers, true, true)?;
                self.strict = true;
            }
            let saved_loop = self.loop_depth;
            let saved_breakable = self.breakable_depth;
            let saved_labels = std::mem::take(&mut self.labels);
            self.loop_depth = 0;
            self.breakable_depth = 0;
            self.function_depth += 1;
            let result = (|| {
                let mut body = Vec::new();
                while !self.check(&TokenKind::RightBrace) {
                    if self.check(&TokenKind::Eof) {
                        return Err(JsError::syntax(
                            self.current().start,
                            "expected '}' after arrow body",
                        ));
                    }
                    let before = self.await_count;
                    let statement = self.statement()?;
                    if !self.syntax_only
                        && self.await_count != before
                        && !crate::await_lowering::supports_awaits(
                            &statement,
                            self.await_count - before,
                        )
                    {
                        return Err(JsError::syntax(
                            self.await_offsets
                                .get(before)
                                .copied()
                                .unwrap_or(self.current().start),
                            format!(
                                "unsupported await placement in {}",
                                unsupported_await_location(&statement)
                            ),
                        ));
                    }
                    body.push(statement);
                }
                self.advance();
                Ok(body)
            })();
            self.function_depth -= 1;
            self.strict = saved_strict;
            self.loop_depth = saved_loop;
            self.breakable_depth = saved_breakable;
            self.labels = saved_labels;
            result
        } else {
            let before = self.await_count;
            self.assignment().and_then(|value| {
                if !self.syntax_only
                    && self.await_count != before
                    && !crate::await_lowering::supports_awaits(
                        &Statement::Return(Some(value.clone())),
                        self.await_count - before,
                    )
                {
                    return Err(JsError::syntax(
                        self.await_offsets
                            .get(before)
                            .copied()
                            .unwrap_or(self.current().start),
                        "await is only supported in a direct initializer, statement or return",
                    ));
                }
                Ok(vec![Statement::Return(Some(value))])
            })
        };
        self.in_async_function = saved_async;
        self.generator = saved_generator;
        self.in_static_block = saved_static;
        self.await_count = saved_count;
        self.await_offsets = saved_await_offsets;
        let body = parsed?;
        initializers.extend(if is_async && !self.syntax_only {
            crate::await_lowering::lower_async_await(body)
        } else {
            body
        });
        Ok(Expression::Arrow {
            params,
            body: initializers,
            is_async,
        })
    }
    fn sequence(&mut self) -> Result<Expression, JsError> {
        let first = self.assignment()?;
        if !self.take(&TokenKind::Comma) {
            return Ok(first);
        }
        let mut expressions = vec![first, self.assignment()?];
        while self.take(&TokenKind::Comma) {
            expressions.push(self.assignment()?);
        }
        Ok(Expression::Sequence(expressions))
    }

    fn line_break_after(&self, token: &Token, next: &Token) -> bool {
        self.source[token.end..next.start].contains(['\r', '\n', '\u{2028}', '\u{2029}'])
    }

    fn yield_expression(&mut self) -> Result<Expression, JsError> {
        let offset = self.advance().start;
        if self.generator != GeneratorContext::Body {
            return Err(JsError::syntax(
                offset,
                "yield in parameters, class initializers, catch or finally is unsupported",
            ));
        }
        let bare = self.line_break_after(self.previous(), self.current())
            || matches!(
                self.current().kind,
                TokenKind::Semicolon
                    | TokenKind::RightBrace
                    | TokenKind::RightParen
                    | TokenKind::RightBracket
                    | TokenKind::Comma
                    | TokenKind::Colon
                    | TokenKind::Eof
            );
        let delegate = !bare && self.take(&TokenKind::Star);
        let value = if bare {
            Expression::Literal(JsValue::Undefined)
        } else {
            self.assignment()?
        };
        Ok(Expression::Yield {
            value: Box::new(value),
            delegate,
        })
    }

    fn assignment(&mut self) -> Result<Expression, JsError> {
        if self.generator != GeneratorContext::None
            && matches!(&self.current().kind, TokenKind::Identifier(name) if name == "yield")
        {
            return self.yield_expression();
        }
        if matches!(&self.current().kind, TokenKind::Identifier(name) if name == "async")
            && self.arrow_head_at(self.index + 1)
        {
            if !self.literal_word(self.current(), "async") {
                return Err(JsError::syntax(
                    self.current().start,
                    "escaped async modifier",
                ));
            }
            self.advance();
            return self.arrow_function(true);
        }
        if self.arrow_head_at(self.index) {
            return self.arrow_function(false);
        }
        if matches!(self.after_pattern(), Some(TokenKind::Equal)) {
            let pattern = self.assignment_pattern()?;
            if !self.take(&TokenKind::Equal) {
                return Err(JsError::syntax(
                    self.current().start,
                    "missing pattern assignment",
                ));
            }
            return Ok(Expression::Destructure {
                pattern: Box::new(pattern),
                value: Box::new(self.assignment()?),
            });
        }
        let left = self.conditional()?;
        let logical = match self.current().kind {
            TokenKind::AmpAmpEqual => Some(LogicalOp::And),
            TokenKind::PipePipeEqual => Some(LogicalOp::Or),
            TokenKind::QuestionQuestionEqual => Some(LogicalOp::Nullish),
            _ => None,
        };
        if let Some(op) = logical {
            let offset = self.advance().start;
            let target = self.assignment_target(left, offset)?;
            return Ok(Expression::LogicalAssignment {
                target,
                op,
                value: Box::new(self.assignment()?),
            });
        }
        let compound = if self.take(&TokenKind::Equal) {
            None
        } else if self.take(&TokenKind::PlusEqual) {
            Some(BinaryOp::Add)
        } else if self.take(&TokenKind::MinusEqual) {
            Some(BinaryOp::Subtract)
        } else if self.take(&TokenKind::PowerEqual) {
            Some(BinaryOp::Power)
        } else if self.take(&TokenKind::PipeEqual) {
            Some(BinaryOp::BitwiseOr)
        } else if self.take(&TokenKind::AmpEqual) {
            Some(BinaryOp::BitwiseAnd)
        } else if self.take(&TokenKind::CaretEqual) {
            Some(BinaryOp::BitwiseXor)
        } else if self.take(&TokenKind::StarEqual) {
            Some(BinaryOp::Multiply)
        } else if self.take(&TokenKind::SlashEqual) {
            Some(BinaryOp::Divide)
        } else if self.take(&TokenKind::PercentEqual) {
            Some(BinaryOp::Remainder)
        } else if self.take(&TokenKind::ShiftLeftEqual) {
            Some(BinaryOp::ShiftLeft)
        } else if self.take(&TokenKind::ShiftRightEqual) {
            Some(BinaryOp::ShiftRight)
        } else if self.take(&TokenKind::UnsignedShiftRightEqual) {
            Some(BinaryOp::UnsignedShiftRight)
        } else {
            return Ok(left);
        };

        let target = self.assignment_target(left, self.previous().start)?;
        let value = self.assignment()?;
        if let Some(op) = compound {
            Ok(Expression::CompoundAssignment {
                target,
                op,
                value: Box::new(value),
            })
        } else {
            Ok(Expression::Assignment {
                target,
                value: Box::new(value),
            })
        }
    }

    fn conditional(&mut self) -> Result<Expression, JsError> {
        let test = self.nullish()?;
        if !self.take(&TokenKind::Question) {
            return Ok(test);
        }
        // The two arms are assignment expressions. Recursive descent
        // preserves nested conditional right associativity and laziness.
        let consequent = self.assignment()?;
        if !self.take(&TokenKind::Colon) {
            return Err(JsError::syntax(
                self.current().start,
                "expected ':' in conditional expression",
            ));
        }
        let alternate = self.assignment()?;
        Ok(Expression::Conditional {
            test: Box::new(test),
            consequent: Box::new(consequent),
            alternate: Box::new(alternate),
        })
    }

    fn nullish(&mut self) -> Result<Expression, JsError> {
        let start = self.index;
        let mut expression = self.logical_or()?;
        let left_has_logic = self.has_unparenthesized_logic(start, self.index);
        while self.take(&TokenKind::QuestionQuestion) {
            if left_has_logic {
                return Err(JsError::syntax(
                    self.previous().start,
                    "parentheses required when mixing ?? with && or ||",
                ));
            }
            let right_start = self.index;
            let right = self.logical_or()?;
            if self.has_unparenthesized_logic(right_start, self.index) {
                return Err(JsError::syntax(
                    self.current().start,
                    "parentheses required when mixing ?? with && or ||",
                ));
            }
            expression = Expression::Logical {
                left: Box::new(expression),
                op: LogicalOp::Nullish,
                right: Box::new(right),
            };
        }
        Ok(expression)
    }

    fn has_unparenthesized_logic(&self, start: usize, end: usize) -> bool {
        let (mut parens, mut brackets, mut braces, mut templates) =
            (0usize, 0usize, 0usize, 0usize);
        for token in &self.tokens[start..end] {
            match token.kind {
                TokenKind::TemplateHead(_) => templates += 1,
                TokenKind::TemplateTail(_) => templates = templates.saturating_sub(1),
                TokenKind::LeftParen => parens += 1,
                TokenKind::RightParen => parens = parens.saturating_sub(1),
                TokenKind::LeftBracket => brackets += 1,
                TokenKind::RightBracket => brackets = brackets.saturating_sub(1),
                TokenKind::LeftBrace => braces += 1,
                TokenKind::RightBrace => braces = braces.saturating_sub(1),
                TokenKind::AmpAmp | TokenKind::PipePipe
                    if parens == 0 && brackets == 0 && braces == 0 && templates == 0 =>
                {
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    fn logical_or(&mut self) -> Result<Expression, JsError> {
        let mut expression = self.logical_and()?;
        while self.take(&TokenKind::PipePipe) {
            let right = self.logical_and()?;
            expression = Expression::Logical {
                left: Box::new(expression),
                op: LogicalOp::Or,
                right: Box::new(right),
            };
        }
        Ok(expression)
    }

    fn logical_and(&mut self) -> Result<Expression, JsError> {
        let mut expression = self.bitwise_or()?;
        while self.take(&TokenKind::AmpAmp) {
            let right = self.bitwise_or()?;
            expression = Expression::Logical {
                left: Box::new(expression),
                op: LogicalOp::And,
                right: Box::new(right),
            };
        }
        Ok(expression)
    }

    fn bitwise_or(&mut self) -> Result<Expression, JsError> {
        let mut expression = self.bitwise_xor()?;
        while self.take(&TokenKind::Pipe) {
            let right = self.bitwise_xor()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                op: BinaryOp::BitwiseOr,
                right: Box::new(right),
            };
        }
        Ok(expression)
    }

    fn bitwise_xor(&mut self) -> Result<Expression, JsError> {
        let mut expression = self.bitwise_and()?;
        while self.take(&TokenKind::Caret) {
            let right = self.bitwise_and()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                op: BinaryOp::BitwiseXor,
                right: Box::new(right),
            };
        }
        Ok(expression)
    }

    fn bitwise_and(&mut self) -> Result<Expression, JsError> {
        let mut expression = self.equality()?;
        while self.take(&TokenKind::Amp) {
            let right = self.equality()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                op: BinaryOp::BitwiseAnd,
                right: Box::new(right),
            };
        }
        Ok(expression)
    }

    fn equality(&mut self) -> Result<Expression, JsError> {
        let mut expression = self.comparison()?;
        loop {
            let op = if self.take(&TokenKind::EqualEqual) {
                Some(BinaryOp::Equal)
            } else if self.take(&TokenKind::BangEqual) {
                Some(BinaryOp::NotEqual)
            } else if self.take(&TokenKind::EqualEqualEqual) {
                Some(BinaryOp::StrictEqual)
            } else if self.take(&TokenKind::BangEqualEqual) {
                Some(BinaryOp::StrictNotEqual)
            } else {
                None
            };
            let Some(op) = op else {
                return Ok(expression);
            };
            let right = self.comparison()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                op,
                right: Box::new(right),
            };
        }
    }

    fn comparison(&mut self) -> Result<Expression, JsError> {
        let mut expression = self.shift()?;
        loop {
            let op = if self.take(&TokenKind::Less) {
                Some(BinaryOp::Less)
            } else if self.take(&TokenKind::LessEqual) {
                Some(BinaryOp::LessEqual)
            } else if self.take(&TokenKind::Greater) {
                Some(BinaryOp::Greater)
            } else if self.take(&TokenKind::GreaterEqual) {
                Some(BinaryOp::GreaterEqual)
            } else if self.take(&TokenKind::InstanceOf) {
                Some(BinaryOp::InstanceOf)
            } else if self.take(&TokenKind::In) {
                Some(BinaryOp::In)
            } else {
                None
            };
            let Some(op) = op else {
                return Ok(expression);
            };
            let right = self.shift()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                op,
                right: Box::new(right),
            };
        }
    }

    fn shift(&mut self) -> Result<Expression, JsError> {
        let mut expression = self.additive()?;
        loop {
            let op = if self.take(&TokenKind::ShiftLeft) {
                BinaryOp::ShiftLeft
            } else if self.take(&TokenKind::ShiftRight) {
                BinaryOp::ShiftRight
            } else if self.take(&TokenKind::UnsignedShiftRight) {
                BinaryOp::UnsignedShiftRight
            } else {
                return Ok(expression);
            };
            let right = self.additive()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                op,
                right: Box::new(right),
            };
        }
    }

    fn additive(&mut self) -> Result<Expression, JsError> {
        let mut expression = self.multiplicative()?;
        loop {
            let op = if self.take(&TokenKind::Plus) {
                Some(BinaryOp::Add)
            } else if self.take(&TokenKind::Minus) {
                Some(BinaryOp::Subtract)
            } else {
                None
            };
            let Some(op) = op else {
                return Ok(expression);
            };
            let right = self.multiplicative()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                op,
                right: Box::new(right),
            };
        }
    }

    fn power(&mut self) -> Result<Expression, JsError> {
        let unary = matches!(
            self.current().kind,
            TokenKind::Bang
                | TokenKind::Tilde
                | TokenKind::Plus
                | TokenKind::Minus
                | TokenKind::Typeof
                | TokenKind::Void
                | TokenKind::Delete
        ) || self.in_async_function
            && matches!(&self.current().kind,TokenKind::Identifier(name) if name=="await");
        let left = self.unary()?;
        if !self.take(&TokenKind::Power) {
            return Ok(left);
        }
        if unary {
            return Err(JsError::syntax(
                self.previous().start,
                "parenthesize unary base of exponentiation",
            ));
        }
        Ok(Expression::Binary {
            left: Box::new(left),
            op: BinaryOp::Power,
            right: Box::new(self.power()?),
        })
    }

    fn multiplicative(&mut self) -> Result<Expression, JsError> {
        let mut expression = self.power()?;
        loop {
            let op = if self.take(&TokenKind::Star) {
                Some(BinaryOp::Multiply)
            } else if self.take(&TokenKind::Slash) {
                Some(BinaryOp::Divide)
            } else if self.take(&TokenKind::Percent) {
                Some(BinaryOp::Remainder)
            } else {
                None
            };
            let Some(op) = op else {
                return Ok(expression);
            };
            let right = self.power()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                op,
                right: Box::new(right),
            };
        }
    }

    fn unary(&mut self) -> Result<Expression, JsError> {
        if self.in_async_function
            && matches!(&self.current().kind, TokenKind::Identifier(name) if name == "await")
        {
            let offset = self.advance().start;
            if self.generator == GeneratorContext::Restricted {
                return Err(JsError::syntax(
                    offset,
                    "generator await in parameters, class initializers, catch or finally is unsupported",
                ));
            }
            self.await_count += 1;
            self.await_offsets.push(offset);
            if self.await_count > 32 {
                return Err(JsError::syntax(offset, "await chain budget exceeded"));
            }
            return Ok(Expression::Await(Box::new(self.unary()?)));
        }
        let update = if self.take(&TokenKind::PlusPlus) {
            Some(UpdateOp::Increment)
        } else if self.take(&TokenKind::MinusMinus) {
            Some(UpdateOp::Decrement)
        } else {
            None
        };
        if let Some(op) = update {
            let offset = self.previous().start;
            let argument = self.member()?;
            return Ok(Expression::Update {
                target: self.assignment_target(argument, offset)?,
                op,
                prefix: true,
            });
        }

        let op = if self.take(&TokenKind::Plus) {
            Some(UnaryOp::Plus)
        } else if self.take(&TokenKind::Minus) {
            Some(UnaryOp::Minus)
        } else if self.take(&TokenKind::Bang) {
            Some(UnaryOp::Not)
        } else if self.take(&TokenKind::Tilde) {
            Some(UnaryOp::BitwiseNot)
        } else if self.take(&TokenKind::Void) {
            Some(UnaryOp::Void)
        } else if self.take(&TokenKind::Delete) {
            Some(UnaryOp::Delete)
        } else if self.take(&TokenKind::Typeof) {
            Some(UnaryOp::Typeof)
        } else {
            None
        };
        if let Some(op) = op {
            let argument = self.unary()?;
            if op == UnaryOp::Delete
                && self.strict_code()
                && matches!(argument, Expression::Identifier(_))
            {
                return Err(JsError::syntax(
                    self.previous().start,
                    "cannot delete a binding in strict code",
                ));
            }
            if op == UnaryOp::Delete
                && matches!(&argument,Expression::Member{property,..}
                    if matches!(&**property,Expression::Identifier(name) if name.starts_with("\0#")))
            {
                return Err(JsError::syntax(
                    self.previous().start,
                    "cannot delete a private member",
                ));
            }
            return Ok(Expression::Unary {
                op,
                argument: Box::new(argument),
            });
        }
        self.member()
    }

    // Parentheses end the region guarded by a nullish check. Ordinary
    // suffixes after the first ?. remain in the same short-circuit region.
    fn optional_chain(&mut self, base: Expression) -> Result<Expression, JsError> {
        let mut steps = Vec::new();
        loop {
            let optional = self.take(&TokenKind::OptionalChain);
            let step = if self.take(&TokenKind::LeftParen) {
                ChainStep::Call {
                    optional,
                    args: self.arguments_after_left_paren()?,
                }
            } else if self.take(&TokenKind::LeftBracket) {
                let key = self.sequence()?;
                if !self.take(&TokenKind::RightBracket) {
                    return Err(JsError::syntax(
                        self.current().start,
                        "expected ']' after optional property",
                    ));
                }
                ChainStep::Member { optional, key }
            } else if optional || self.take(&TokenKind::Dot) {
                let token = self.advance().clone();
                let key = if let TokenKind::PrivateIdentifier(name) = token.kind {
                    self.private_key(name, token.start)?
                } else {
                    let name = identifier_name(&token.kind).ok_or_else(|| {
                        JsError::syntax(token.start, "expected property in optional chain")
                    })?;
                    Expression::Literal(JsValue::String(name))
                };
                ChainStep::Member { optional, key }
            } else {
                if matches!(
                    self.current().kind,
                    TokenKind::PlusPlus
                        | TokenKind::MinusMinus
                        | TokenKind::TemplateHead(_)
                        | TokenKind::TemplateNoSub(_)
                ) {
                    return Err(JsError::syntax(
                        self.current().start,
                        "invalid optional chain suffix",
                    ));
                }
                break;
            };
            steps.push(step);
        }
        Ok(Expression::Chain {
            base: Box::new(base),
            steps,
        })
    }

    fn tagged_template(&mut self, callee: Expression) -> Result<Expression, JsError> {
        let mut raw = Vec::new();
        let mut cooked = Vec::new();
        let mut expressions = Vec::new();
        loop {
            let token = self.advance().clone();
            let first = raw.is_empty();
            let last = matches!(
                token.kind,
                TokenKind::TemplateNoSub(_) | TokenKind::TemplateTail(_)
            );
            let (TokenKind::TemplateNoSub(value)
            | TokenKind::TemplateTail(value)
            | TokenKind::TemplateHead(value)
            | TokenKind::TemplateMiddle(value)) = token.kind
            else {
                return Err(JsError::syntax(
                    token.start,
                    "expected tagged template continuation",
                ));
            };
            let start = token.start + usize::from(first);
            let end = token.end - if last { 1 } else { 2 };
            raw.push(
                self.source[start..end]
                    .replace("\r\n", "\n")
                    .replace('\r', "\n"),
            );
            cooked.push(value);
            if last {
                break;
            }
            if expressions.len() >= 128 {
                return Err(JsError::syntax(
                    token.start,
                    "template interpolation budget exceeded",
                ));
            }
            expressions.push(self.sequence()?);
            if !self.take(&TokenKind::TemplateExprEnd) {
                return Err(JsError::syntax(
                    self.current().start,
                    "expected '}' after template substitution",
                ));
            }
        }
        expressions.insert(
            0,
            Expression::TemplateStrings(TemplateStrings { raw, cooked }),
        );
        Ok(Expression::Call {
            callee: Box::new(callee),
            arguments: expressions,
        })
    }

    fn member(&mut self) -> Result<Expression, JsError> {
        let mut expression = self.primary()?;
        loop {
            if self.check(&TokenKind::OptionalChain) {
                return self.optional_chain(expression);
            }
            if self.take(&TokenKind::LeftParen) {
                let arguments = self.arguments_after_left_paren()?;
                expression = Expression::Call {
                    callee: Box::new(expression),
                    arguments,
                };
                continue;
            }
            if self.take(&TokenKind::Dot) {
                let token = self.advance().clone();
                if let TokenKind::PrivateIdentifier(name) = token.kind {
                    expression = self.private_member(expression, name, token.start)?;
                    continue;
                }
                let Some(name) = identifier_name(&token.kind) else {
                    return Err(JsError::syntax(
                        token.start,
                        "expected property name after '.'",
                    ));
                };
                expression = Expression::Member {
                    object: Box::new(expression),
                    property: Box::new(Expression::Literal(JsValue::String(name))),
                };
                continue;
            }

            if self.take(&TokenKind::LeftBracket) {
                let property = self.assignment()?;
                if !self.take(&TokenKind::RightBracket) {
                    return Err(JsError::syntax(
                        self.current().start,
                        "expected ']' after computed property",
                    ));
                }
                expression = Expression::Member {
                    object: Box::new(expression),
                    property: Box::new(property),
                };
                continue;
            }

            if self.check(&TokenKind::TemplateNoSub(String::new()))
                || self.check(&TokenKind::TemplateHead(String::new()))
            {
                expression = self.tagged_template(expression)?;
                continue;
            }

            let update = if self.take(&TokenKind::PlusPlus) {
                Some(UpdateOp::Increment)
            } else if self.take(&TokenKind::MinusMinus) {
                Some(UpdateOp::Decrement)
            } else {
                None
            };
            if let Some(op) = update {
                let offset = self.previous().start;
                return Ok(Expression::Update {
                    target: self.assignment_target(expression, offset)?,
                    op,
                    prefix: false,
                });
            }

            return Ok(expression);
        }
    }

    fn primary(&mut self) -> Result<Expression, JsError> {
        let token = self.advance().clone();
        self.check_string_escapes(&token)?;
        match token.kind {
            TokenKind::Number(value) => Ok(Expression::Literal(JsValue::Number(value))),
            TokenKind::BigInt(value) => Ok(Expression::Literal(JsValue::BigInt(value))),
            TokenKind::LargeBigInt(raw) if self.syntax_only => Ok(Expression::LargeBigInt(raw)),
            TokenKind::LargeBigInt(_) => Err(JsError::execution_limit(
                "BigInt literal exceeds signed 128-bit range",
            )),
            TokenKind::At => {
                self.index -= 1;
                self.decorated_class(false)
            }
            TokenKind::RegExp(pattern, flags) => Ok(Expression::RegExp { pattern, flags }),
            TokenKind::Utf16(v) => Ok(Expression::Literal(JsValue::Utf16(v))),
            TokenKind::String(value) | TokenKind::TemplateNoSub(value) => {
                Ok(Expression::Literal(JsValue::String(value)))
            }
            TokenKind::TemplateHead(first) => {
                let mut quasis = vec![first];
                let mut expressions = Vec::new();
                loop {
                    if expressions.len() >= 128 {
                        return Err(JsError::syntax(
                            token.start,
                            "template interpolation budget exceeded",
                        ));
                    }
                    expressions.push(self.assignment()?);
                    if !self.take(&TokenKind::TemplateExprEnd) {
                        return Err(JsError::syntax(
                            self.current().start,
                            "expected '}' after template substitution",
                        ));
                    }
                    match self.advance().kind.clone() {
                        TokenKind::TemplateMiddle(value) => quasis.push(value),
                        TokenKind::TemplateTail(value) => {
                            quasis.push(value);
                            return Ok(Expression::Template {
                                quasis,
                                expressions,
                            });
                        }
                        _ => {
                            return Err(JsError::syntax(
                                self.previous().start,
                                "expected template continuation",
                            ));
                        }
                    }
                }
            }
            TokenKind::True => Ok(Expression::Literal(JsValue::Boolean(true))),
            TokenKind::False => Ok(Expression::Literal(JsValue::Boolean(false))),
            TokenKind::Null => Ok(Expression::Literal(JsValue::Null)),
            TokenKind::Undefined => Ok(Expression::Literal(JsValue::Undefined)),
            TokenKind::Identifier(name) if name == "class" => self.class_expression(false),
            TokenKind::Identifier(name) if name == "super" => self.class_super(token.start),
            TokenKind::PrivateIdentifier(name) if self.check(&TokenKind::In) => {
                self.private_key(name, token.start)
            }
            TokenKind::Identifier(name)
                if self.reserved_identifier(&name)
                    || (name == "arguments" && self.in_class_initializer) =>
            {
                Err(JsError::syntax(
                    token.start,
                    "reserved identifier reference",
                ))
            }
            TokenKind::Identifier(name)
                if name == "async"
                    && self.literal_word(self.previous(), "async")
                    && !self.line_break_after(self.previous(), self.current())
                    && self.take(&TokenKind::Function) =>
            {
                let is_generator = self.take(&TokenKind::Star);
                let name = if let TokenKind::Identifier(name) = &self.current().kind {
                    if name == "await"
                        || ((is_generator || self.module || !self.class_scopes.is_empty())
                            && name == "yield")
                    {
                        return Err(JsError::syntax(
                            self.current().start,
                            "invalid generator name",
                        ));
                    }
                    let name = name.clone();
                    self.advance();
                    Some(name)
                } else {
                    None
                };
                let (params, body) =
                    self.named_function_tail(true, is_generator, name.as_deref())?;
                Ok(Expression::Function {
                    name,
                    params,
                    body,
                    is_async: true,
                    is_generator,
                })
            }
            TokenKind::Identifier(name)
                if name == "import"
                    && self.source.get(token.start..token.end) == Some("import") =>
            {
                let phase = if self.take(&TokenKind::Dot) {
                    if self.module && self.take_word("meta") {
                        return Ok(Expression::ImportMeta);
                    }
                    if self.take_word("defer") {
                        ImportPhase::Defer
                    } else if self.take_word("source") {
                        ImportPhase::Source
                    } else {
                        return Err(JsError::syntax(token.start, "invalid import phase"));
                    }
                } else {
                    ImportPhase::Evaluation
                };
                if !self.take(&TokenKind::LeftParen) {
                    return Err(JsError::syntax(token.start, "expected import call"));
                }
                let specifier = Box::new(self.assignment()?);
                let options = if self.take(&TokenKind::Comma) && !self.check(&TokenKind::RightParen)
                {
                    let argument = self.assignment()?;
                    self.take(&TokenKind::Comma);
                    Some(Box::new(argument))
                } else {
                    None
                };
                if !self.take(&TokenKind::RightParen) {
                    return Err(JsError::syntax(token.start, "expected end of import call"));
                }
                Ok(Expression::DynamicImport {
                    phase,
                    specifier,
                    options,
                })
            }
            TokenKind::Identifier(name)
                if matches!(name.as_str(), "import" | "export")
                    || (self.module && name == "await") =>
            {
                Err(JsError::syntax(
                    token.start,
                    "unsupported module expression",
                ))
            }
            TokenKind::Identifier(name) => Ok(Expression::Identifier(name)),
            TokenKind::This => Ok(Expression::This),
            TokenKind::New => self.new_expression(token.start),
            TokenKind::Function => {
                let is_generator = self.take(&TokenKind::Star);
                let name = if let TokenKind::Identifier(name) = &self.current().kind {
                    if (is_generator || self.module || !self.class_scopes.is_empty())
                        && name == "yield"
                    {
                        return Err(JsError::syntax(
                            self.current().start,
                            "invalid generator name",
                        ));
                    }
                    let name = name.clone();
                    self.advance();
                    Some(name)
                } else {
                    None
                };
                let (params, body) =
                    self.named_function_tail(false, is_generator, name.as_deref())?;
                Ok(Expression::Function {
                    name,
                    params,
                    body,
                    is_async: false,
                    is_generator,
                })
            }
            TokenKind::LeftBrace => self.object_literal(),
            TokenKind::LeftBracket => self.array_literal(),
            TokenKind::LeftParen => {
                let expression = self.sequence()?;
                if !self.take(&TokenKind::RightParen) {
                    return Err(JsError::syntax(
                        self.current().start,
                        "expected ')' after expression",
                    ));
                }
                Ok(expression)
            }
            TokenKind::Eof => Err(JsError::syntax(token.start, "unexpected end of script")),
            _ => Err(JsError::syntax(token.start, "expected expression")),
        }
    }

    fn new_expression(&mut self, offset: usize) -> Result<Expression, JsError> {
        if self.take(&TokenKind::Dot) {
            let token = self.current();
            if !(self.allow_new_target || self.in_class_initializer)
                || !matches!(&token.kind, TokenKind::Identifier(name) if name == "target")
                || self.source.get(token.start..token.end) != Some("target")
            {
                return Err(JsError::syntax(offset, "invalid new.target"));
            }
            self.advance();
            return Ok(Expression::NewTarget);
        }
        if matches!(&self.current().kind,TokenKind::Identifier(n) if n=="import")
            && self.tokens.get(self.index + 1).is_some_and(|t| {
                t.kind == TokenKind::LeftParen
                    || (t.kind == TokenKind::Dot
                        && self.tokens.get(self.index + 2).is_some_and(|t| {
                            self.literal_word(t, "source") || self.literal_word(t, "defer")
                        }))
            })
        {
            return Err(JsError::syntax(
                offset,
                "dynamic import cannot be used with new",
            ));
        }
        if self.check(&TokenKind::Eof) {
            return Err(JsError::syntax(offset, "expected constructor after 'new'"));
        }

        let mut callee = self.primary()?;
        loop {
            if self.take(&TokenKind::Dot) {
                let token = self.advance().clone();
                if let TokenKind::PrivateIdentifier(name) = token.kind {
                    callee = self.private_member(callee, name, token.start)?;
                    continue;
                }
                let Some(name) = identifier_name(&token.kind) else {
                    return Err(JsError::syntax(
                        token.start,
                        "expected property name after '.'",
                    ));
                };
                callee = Expression::Member {
                    object: Box::new(callee),
                    property: Box::new(Expression::Literal(JsValue::String(name))),
                };
                continue;
            }

            if self.take(&TokenKind::LeftBracket) {
                let property = self.assignment()?;
                if !self.take(&TokenKind::RightBracket) {
                    return Err(JsError::syntax(
                        self.current().start,
                        "expected ']' after computed constructor property",
                    ));
                }
                callee = Expression::Member {
                    object: Box::new(callee),
                    property: Box::new(property),
                };
                continue;
            }
            break;
        }

        let arguments = if self.take(&TokenKind::LeftParen) {
            self.arguments_after_left_paren()?
        } else {
            Vec::new()
        };

        Ok(Expression::New {
            callee: Box::new(callee),
            arguments,
        })
    }

    fn arguments_after_left_paren(&mut self) -> Result<Vec<Expression>, JsError> {
        let mut arguments = Vec::new();
        if self.take(&TokenKind::RightParen) {
            return Ok(arguments);
        }

        loop {
            let spread = self.take(&TokenKind::Ellipsis);
            let expression = self.assignment()?;
            arguments.push(if spread {
                Expression::Spread(Box::new(expression))
            } else {
                expression
            });
            if self.take(&TokenKind::RightParen) {
                return Ok(arguments);
            }
            if !self.take(&TokenKind::Comma) {
                return Err(JsError::syntax(
                    self.current().start,
                    "expected ',' or ')' after argument",
                ));
            }
            if self.take(&TokenKind::RightParen) {
                return Ok(arguments);
            }
        }
    }

    fn object_property_name(&mut self) -> Result<(String, Option<Box<Expression>>), JsError> {
        let token = self.advance().clone();
        self.check_string_escapes(&token)?;
        let key = match token.kind {
            TokenKind::LeftBracket => {
                let key = self.assignment()?;
                if !self.take(&TokenKind::RightBracket) {
                    return Err(JsError::syntax(
                        self.current().start,
                        "expected ']' after computed property name",
                    ));
                }
                return Ok((String::new(), Some(Box::new(key))));
            }
            TokenKind::Identifier(name) | TokenKind::String(name) => name,
            TokenKind::Number(number) => JsValue::Number(number).to_js_string(),
            TokenKind::BigInt(number) => number.to_string(),
            other => identifier_name(&other)
                .ok_or_else(|| JsError::syntax(token.start, "expected object property name"))?,
        };
        Ok((key, None))
    }

    fn object_literal(&mut self) -> Result<Expression, JsError> {
        let mut properties = Vec::new();
        let mut saw_prototype_setter = false;
        if self.take(&TokenKind::RightBrace) {
            return Ok(Expression::ObjectLiteral(properties));
        }

        loop {
            if self.take(&TokenKind::Ellipsis) {
                properties.push(ObjectProperty {
                    key: String::new(),
                    computed: None,
                    value: self.assignment()?,
                    prototype_setter: false,
                    method: false,
                    kind: ObjectPropertyKind::Spread,
                });
            } else {
                let offset = self.current().start;
                // A method named get() is distinct from an accessor get [key]().
                let prefix = match &self.current().kind {
                    TokenKind::Identifier(name)
                        if matches!(name.as_str(), "get" | "set" | "async")
                            && self.literal_word(self.current(), name)
                            && self.tokens.get(self.index + 1).is_some_and(|next| {
                                if name == "async" && self.line_break_after(self.current(), next) {
                                    return false;
                                }
                                if matches!(next.kind, TokenKind::Star) {
                                    return name == "async";
                                }
                                matches!(next.kind, TokenKind::LeftBracket)
                                    || (!matches!(
                                        next.kind,
                                        TokenKind::Colon | TokenKind::LeftParen
                                    ) && self
                                        .tokens
                                        .get(self.index + 2)
                                        .is_some_and(|t| matches!(t.kind, TokenKind::LeftParen)))
                            }) =>
                    {
                        Some(name.clone())
                    }
                    _ => None,
                };
                if prefix.is_some() {
                    self.advance();
                }
                let is_generator = self.take(&TokenKind::Star);
                let shorthand = matches!(self.current().kind, TokenKind::Identifier(_));
                let (key, computed) = self.object_property_name()?;
                let method = prefix.is_some() || is_generator || self.check(&TokenKind::LeftParen);
                let (kind, value, prototype_setter) = if method {
                    let is_async = prefix.as_deref() == Some("async");
                    self.object_methods
                        .push((self.class_scopes.len(), self.function_depth + 1));
                    let parsed = self.function_tail(is_async, is_generator);
                    self.object_methods.pop();
                    let (params, body) = parsed?;
                    let kind = match prefix.as_deref() {
                        Some("get") => ObjectPropertyKind::Getter,
                        Some("set") => ObjectPropertyKind::Setter,
                        _ => ObjectPropertyKind::Data,
                    };
                    if (kind == ObjectPropertyKind::Getter && !params.is_empty())
                        || (kind == ObjectPropertyKind::Setter && params.len() != 1)
                    {
                        return Err(JsError::syntax(offset, "invalid accessor parameter count"));
                    }
                    (
                        kind,
                        Expression::Function {
                            name: (computed.is_none() && kind == ObjectPropertyKind::Data)
                                .then(|| key.clone()),
                            params,
                            body,
                            is_async,
                            is_generator,
                        },
                        false,
                    )
                } else {
                    let has_colon = self.take(&TokenKind::Colon);
                    let value = if has_colon {
                        self.assignment()?
                    } else if shorthand {
                        if self.reserved_identifier(&key)
                            || (key == "arguments" && self.in_class_initializer)
                        {
                            return Err(JsError::syntax(offset, "reserved shorthand reference"));
                        }
                        Expression::Identifier(key.clone())
                    } else {
                        return Err(JsError::syntax(
                            self.current().start,
                            "expected ':' after object property name",
                        ));
                    };
                    let prototype_setter = has_colon && computed.is_none() && key == "__proto__";
                    (ObjectPropertyKind::Data, value, prototype_setter)
                };
                if prototype_setter {
                    if saw_prototype_setter {
                        return Err(JsError::syntax(
                            offset,
                            "duplicate __proto__ fields are not allowed in object literals",
                        ));
                    }
                    saw_prototype_setter = true;
                }
                properties.push(ObjectProperty {
                    method,
                    key,
                    computed,
                    value,
                    prototype_setter,
                    kind,
                });
            }

            if self.take(&TokenKind::RightBrace) {
                break;
            }
            if !self.take(&TokenKind::Comma) {
                return Err(JsError::syntax(
                    self.current().start,
                    "expected ',' or '}' after object property",
                ));
            }
            if self.take(&TokenKind::RightBrace) {
                break;
            }
        }

        Ok(Expression::ObjectLiteral(properties))
    }

    fn array_literal(&mut self) -> Result<Expression, JsError> {
        let mut elements = Vec::new();
        loop {
            if self.take(&TokenKind::RightBracket) {
                break;
            }
            if self.take(&TokenKind::Comma) {
                elements.push(None);
                continue;
            }

            let spread = self.take(&TokenKind::Ellipsis);
            let expression = self.assignment()?;
            elements.push(Some(if spread {
                Expression::Spread(Box::new(expression))
            } else {
                expression
            }));
            if self.take(&TokenKind::RightBracket) {
                break;
            }
            if !self.take(&TokenKind::Comma) {
                return Err(JsError::syntax(
                    self.current().start,
                    "expected ',' or ']' after array element",
                ));
            }
        }
        Ok(Expression::ArrayLiteral(elements))
    }

    fn optional_semicolon(&mut self) {
        self.take(&TokenKind::Semicolon);
    }

    fn check(&self, kind: &TokenKind) -> bool {
        same_variant(&self.current().kind, kind)
    }

    fn take(&mut self, kind: &TokenKind) -> bool {
        if self.check(kind) {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn advance(&mut self) -> &Token {
        let current = self.index;
        if !self.check(&TokenKind::Eof) {
            self.index += 1;
        }
        &self.tokens[current]
    }

    fn current(&self) -> &Token {
        &self.tokens[self.index]
    }

    fn previous(&self) -> &Token {
        &self.tokens[self.index.saturating_sub(1)]
    }
}

impl Parser {
    fn assignment_target(
        &self,
        expression: Expression,
        offset: usize,
    ) -> Result<AssignmentTarget, JsError> {
        match expression {
            Expression::Identifier(name) if !self.invalid_binding_identifier(&name) => {
                Ok(AssignmentTarget::Identifier(name))
            }
            Expression::Member { object, property } => {
                Ok(AssignmentTarget::Member { object, property })
            }
            _ => Err(JsError::syntax(offset, "invalid assignment target")),
        }
    }
}

fn same_variant(left: &TokenKind, right: &TokenKind) -> bool {
    std::mem::discriminant(left) == std::mem::discriminant(right)
}

fn identifier_name(kind: &TokenKind) -> Option<String> {
    let name = match kind {
        TokenKind::Identifier(name) | TokenKind::EscapedKeyword(name) => return Some(name.clone()),
        TokenKind::Let => "let",
        TokenKind::Const => "const",
        TokenKind::Var => "var",
        TokenKind::If => "if",
        TokenKind::Else => "else",
        TokenKind::While => "while",
        TokenKind::For => "for",
        TokenKind::Do => "do",
        TokenKind::Switch => "switch",
        TokenKind::Case => "case",
        TokenKind::Default => "default",
        TokenKind::Break => "break",
        TokenKind::Continue => "continue",
        TokenKind::Function => "function",
        TokenKind::Return => "return",
        TokenKind::This => "this",
        TokenKind::New => "new",
        TokenKind::Void => "void",
        TokenKind::Typeof => "typeof",
        TokenKind::InstanceOf => "instanceof",
        TokenKind::In => "in",
        TokenKind::Delete => "delete",
        TokenKind::Throw => "throw",
        TokenKind::Try => "try",
        TokenKind::Catch => "catch",
        TokenKind::Finally => "finally",
        TokenKind::True => "true",
        TokenKind::False => "false",
        TokenKind::Null => "null",
        TokenKind::Undefined => "undefined",
        _ => return None,
    };
    Some(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_parameter_lists_and_bound_name_duplicates_are_early_errors() {
        for source in [
            "function f([x]) { 'use strict'; }",
            "function f(x = 1) { 'directive'; 'use strict'; }",
            "(...xs) => { 'use strict'; }",
            "async (...xs) => { 'use strict'; }",
            "({ *g(...xs) { 'use strict'; } })",
            "(async function* f({x}) { 'use strict'; })",
            "function f(x, x) { 'use strict'; }",
            "({x}, ...x) => 1",
            "({x: [a], y: a}) => 1",
            "for (let [x, x] of []) {}",
            "const {a: [b], b} = {}",
        ] {
            assert!(parse_script(source).is_err(), "{source}");
        }
        for source in [
            "function f(x, x) {}",
            "function f(x = 0) { 'use strict' + x; }",
            "'use strict'; function f(...xs) { return xs; }",
            "class C { static async *method({x: [y],}) { return y; } }",
            "let C = class { async *method({x: [y],}) { return y; } };",
            "for (var [x,x] of []) {}",
        ] {
            assert!(parse_script(source).is_ok(), "{source}");
        }
    }

    #[test]
    fn nested_array_binding_uses_iteration_defaults_and_rest() {
        let value = crate::JsRuntime::new()
            .eval_script(
                "function f({x: [a, b=2, ...rest],}) { return a+b+rest[0]; }
             f({x: [1, undefined, 4]}) + f({x: new Set([1, 3, 5])})",
            )
            .unwrap();
        assert_eq!(value, JsValue::Number(16.0));
    }

    #[test]
    fn generator_and_async_reserved_names_follow_the_function_context() {
        for source in [
            "async function* f(){ await: 1; }",
            r"({ *g(){ y\u0069eld: 1; } })",
            r"class C { static async *#gen(){ var \u0061wait; } }",
            "class C { *g(){ (function yield(){}) } }",
            "class C { *g(){ (function(){ var yield; })() } }",
            "async(a = (...await) => {}) => {}",
            "class C { static { ((x = await) => 0) } }",
            "if (true) async function* f(){}",
            "do function* g(){} while(false)",
            "for (;;) function* g(){}",
        ] {
            assert!(parse_script(source).is_err(), "{source}");
        }
        parse_script("if(true){ function* f(){ function g(){ var yield; } } }").unwrap();
        parse_script("async function f(){ function g(await){ return await; } }").unwrap();
        parse_script("({ *yield(){ yield 1; }, async await(){ await 1; } })").unwrap();
    }

    #[test]
    fn class_initializer_arguments_and_private_super_are_early_errors() {
        for source in [
            "class C { x = false ? 0 : arguments; }",
            "class C { static #x = () => arguments; }",
            "class C { static { const x = { arguments }; } }",
            "class C { #p; m(){ return super.#p; } }",
        ] {
            assert!(parse_script(source).is_err(), "{source}");
        }
        parse_script("class C { x = function(){ return arguments; }; y = obj.arguments; }")
            .unwrap();
        parse_script("class C { #p; m(obj){ return obj.#p; } }").unwrap();
    }

    #[test]
    fn generator_context_respects_function_boundaries_and_newlines() {
        let script = parse_script(
            "function* f(){ yield /*\n*/ 1; yield* (function*(){yield 2})(); \
             try { function* g(){ yield 3; } } finally {} }",
        )
        .unwrap();
        let Statement::FunctionDeclaration {
            is_generator: true,
            body,
            ..
        } = &script.statements[0]
        else {
            panic!("expected generator");
        };
        assert!(
            matches!(&body[0], Statement::Expression(Expression::Yield {value, delegate: false}) if **value == Expression::Literal(JsValue::Undefined))
        );
        assert!(matches!(
            &body[2],
            Statement::Expression(Expression::Yield { delegate: true, .. })
        ));
        parse_script("({ *a(){ yield 1; }, async *[x]() { yield await x; } }); class C { static async *b(){yield* a()} *c(){} }").unwrap();
        for source in [
            "function* f(x = yield 1){}",
            "function* f({yield}){}",
            "function* f(){try {} finally { yield 1; }}",
            "async function* f(){try {} catch { await 1; }}",
            "function* f(){class C { x = yield 1; }}",
            "function* f(){class C { static { yield 1; } }}",
            "class C { *constructor(){} }",
            "({ *name: 1 })",
        ] {
            assert!(parse_script(source).is_err(), "{source}");
        }
    }

    #[test]
    fn parses_precedence_and_assignment() {
        let program = parse_script("let x = 1 + 2 * 3; x = x - 4; x").unwrap();
        assert_eq!(program.statements.len(), 3);
        let Statement::Variable { declarations, .. } = &program.statements[0] else {
            panic!("unexpected AST");
        };
        let Some(Expression::Binary { op, right, .. }) = &declarations[0].initializer else {
            panic!("unexpected initializer");
        };
        assert_eq!(*op, BinaryOp::Add);
        assert!(matches!(
            **right,
            Expression::Binary {
                op: BinaryOp::Multiply,
                ..
            }
        ));
        assert!(matches!(
            program.statements[1],
            Statement::Expression(Expression::Assignment { .. })
        ));
    }

    #[test]
    fn parses_control_flow_logical_ops_and_multiple_declarators() {
        let program = parse_script(
            "let x = 0, y = 1; while (x < 4 && y) { if (x === 2 || false) { break; } x = x + 1; continue; }",
        )
        .unwrap();
        let Statement::Variable { declarations, .. } = &program.statements[0] else {
            panic!("expected variable statement");
        };
        assert_eq!(declarations.len(), 2);
        assert!(matches!(program.statements[1], Statement::While { .. }));
    }

    #[test]
    fn parses_objects_arrays_members_and_member_assignment() {
        let program = parse_script(
            "let key = 'x'; let object = {x: 1, key, 3: 'three'}; let array = [object.x,, object[key]]; object[key] = array[0]; object.x",
        )
        .unwrap();
        assert!(matches!(program.statements[1], Statement::Variable { .. }));
        let Statement::Variable { declarations, .. } = &program.statements[2] else {
            panic!("expected array declaration");
        };
        assert!(matches!(
            declarations[0].initializer,
            Some(Expression::ArrayLiteral(_))
        ));
        assert!(matches!(
            program.statements[3],
            Statement::Expression(Expression::Assignment {
                target: AssignmentTarget::Member { .. },
                ..
            })
        ));
        assert!(matches!(
            program.statements[4],
            Statement::Expression(Expression::Member { .. })
        ));
    }

    #[test]
    fn async_function_parser_validates_bounded_await_subset() {
        let program = parse_script(
            "async function work(x) { return x; } let callback=async function(x){return x+1;};",
        )
        .unwrap();
        assert!(matches!(
            program.statements[0],
            Statement::FunctionDeclaration { is_async: true, .. }
        ));
        let Statement::Variable { declarations, .. } = &program.statements[1] else {
            panic!("expected async function expression");
        };
        assert!(matches!(
            declarations[0].initializer,
            Some(Expression::Function { is_async: true, .. })
        ));
        assert!(parse_script("async function f() { return await Promise.resolve(3); }").is_ok());
        assert!(
            parse_script("async function f() { const x=await Promise.resolve(3); return x+1; }")
                .is_ok()
        );
        assert!(
            parse_script("async function f() { if (true) { await Promise.resolve(3); } }").is_ok()
        );
        assert!(parse_script("async function f() { const x=await Promise.resolve(3)+1; }").is_ok());
        assert!(parse_script("async function f() { const a=await 1, b=2; }").is_ok());
        assert!(
            crate::compile_script(
                "async function f() { try { const a=await 1, b=2; } finally {} }"
            )
            .is_err()
        );
        assert!(parse_script("async function f() { return await await 1; }").is_ok());
        assert!(
            parse_script(
                "async function f() { async function nested(){ return await 2; } return nested(); }"
            )
            .is_ok()
        );
        assert!(parse_script("async function f(await) {return 1;}").is_err());
        assert!(
            parse_script("async function f() { function inner() { return 5; } return inner(); }")
                .is_ok()
        );
        assert!(parse_script("var async=3; async+2;").is_ok());
    }

    #[test]
    fn unsupported_await_diagnostics_point_at_the_actual_operator() {
        let source = "async function f(){try{let x=1;await Promise.resolve(2);}finally{}}";
        parse_script(source).unwrap();
        let error = crate::compile_script(source).unwrap_err();
        assert_eq!(error.offset, source.find("await").unwrap());
        assert!(error.message.contains("try/catch/finally"));
        let nested = "async function g(){const a=0,b=await 1;return b;}";
        assert!(parse_script(nested).is_ok());
    }

    #[test]
    fn async_arrow_syntax_is_contextual_and_rejects_unsupported_await_positions() {
        assert!(
            parse_script("var f=async x=>x*2; var g=async (x,y)=>{const z=await x;return z+y;};")
                .is_ok()
        );
        assert!(parse_script("var g=async()=>await Promise.resolve(9);").is_ok());
        assert!(parse_script("var result=(async e=>e+e)('abc');").is_ok());
        assert!(parse_script("var async=7; var f=async=>async+1;").is_ok());
        assert!(parse_script("var g=async(await)=>1;").is_err());
        assert!(parse_script("var g=async()=>{if(true){await 1;}};").is_ok());
        assert!(parse_script("var g=async()=>await Promise.resolve(1)+2;").is_ok());
    }

    #[test]
    fn parses_function_declarations_expressions_calls_and_returns() {
        let program = parse_script(
            "function add(a, b) { return a + b; } let fn1 = function inner(x) { return x; }; add(1, fn1(2));",
        )
        .unwrap();
        assert!(matches!(
            program.statements[0],
            Statement::FunctionDeclaration { .. }
        ));
        let Statement::Variable { declarations, .. } = &program.statements[1] else {
            panic!("expected function expression declaration");
        };
        assert!(matches!(
            declarations[0].initializer,
            Some(Expression::Function { .. })
        ));
        assert!(matches!(
            program.statements[2],
            Statement::Expression(Expression::Call { .. })
        ));
        assert!(parse_script("return 1;").is_err());
    }

    #[test]
    fn parses_this_and_new_constructor_expressions() {
        let program =
            parse_script("function Point(x) { this.x = x; } let point = new Point(7); point.x;")
                .unwrap();
        let Statement::FunctionDeclaration { body, .. } = &program.statements[0] else {
            panic!("expected constructor declaration");
        };
        assert!(matches!(
            body[0],
            Statement::Expression(Expression::Assignment {
                target: AssignmentTarget::Member { .. },
                ..
            })
        ));
        let Statement::Variable { declarations, .. } = &program.statements[1] else {
            panic!("expected constructed value declaration");
        };
        assert!(matches!(
            declarations[0].initializer,
            Some(Expression::New { .. })
        ));
        assert!(parse_script("new").is_err());
    }

    #[test]
    fn parses_statement_labels_and_validates_nested_break_and_continue() {
        let script = parse_script("outer: inner: for(let i=0;i<2;i++){continue outer;}").unwrap();
        let Statement::Labeled { label, body } = &script.statements[0] else {
            panic!("outer label missing");
        };
        assert_eq!(label, "outer");
        let Statement::Labeled { label, body: inner } = body.as_ref() else {
            panic!("inner label missing");
        };
        assert_eq!(label, "inner");
        assert!(matches!(inner.as_ref(), Statement::For { .. }));
        let block = parse_script("label: {break label;}").unwrap();
        assert!(matches!(block.statements[0], Statement::Labeled { .. }));
    }

    #[test]
    fn parse_web_shift_and_compound_assignments() {
        assert!(parse_script("this.playbackRate *= -1;").is_ok());
        assert!(parse_script("var i=Math.random()*1E9>>>0; d[f]=(d[f]||0)|1<<e%32;").is_ok());
        assert!(parse_script("x<<=2;y>>=2;z>>>=0;v/=2;v%=2;").is_ok());
        assert!(parse_script("1<<;").is_err());
        assert!(parse_script("var x=3; x>>>;").is_err());
    }

    #[test]
    fn parses_for_in_sequence_but_does_not_loosen_for_of_grammar() {
        let program = parse_script("for(x in a[b]=c, keys){x;}").unwrap();
        let Statement::ForIn { object, .. } = &program.statements[0] else {
            panic!("expected for-in statement")
        };
        assert!(matches!(object, Expression::Sequence(items) if items.len()==2));
        assert!(parse_script("for(const x in ({a:1},{b:2})){}").is_ok());
        assert!(parse_script("for(const x of [1,2],[3,4]){}").is_err());
    }

    #[test]
    fn parses_for_do_switch_try_catch_finally_and_throw() {
        let program = parse_script(
            "for (let i = 0; i < 3; i++) { if (i === 1) continue; }              do { break; } while (true);              switch (2) { case 1: break; case 2: throw 7; default: break; }              try { throw 1; } catch (e) { e; } finally { 2; }              try { 1; } catch { 2; }",
        )
        .unwrap();
        assert!(matches!(program.statements[0], Statement::For { .. }));
        assert!(matches!(program.statements[1], Statement::DoWhile { .. }));
        assert!(matches!(program.statements[2], Statement::Switch { .. }));
        assert!(matches!(program.statements[3], Statement::Try { .. }));
        assert!(matches!(program.statements[4], Statement::Try { .. }));
        assert!(parse_script("switch (1) { default: 1; default: 2; }").is_err());
        assert!(parse_script("try { 1; }").is_err());
    }

    #[test]
    fn duplicate_proto_setters_are_rejected_but_shorthand_is_ordinary() {
        assert!(parse_script("let o = {__proto__: null, '__proto__': null};").is_err());
        assert!(parse_script("let __proto__ = 1; let o = {__proto__};").is_ok());
    }

    #[test]
    fn break_and_continue_require_a_loop() {
        assert!(parse_script("break;").is_err());
        assert!(parse_script("continue;").is_err());
        assert!(parse_script("while (true) { break; }").is_ok());
    }

    #[test]
    fn const_requires_initializer() {
        let error = parse_script("const answer;").unwrap_err();
        assert!(error.message.contains("initializer"));
        let error = parse_script("const a = 1, b;").unwrap_err();
        assert!(error.message.contains("initializer"));
    }
}
