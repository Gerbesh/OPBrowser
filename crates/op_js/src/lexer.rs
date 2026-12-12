use crate::JsError;
mod regexp;

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Number(f64),
    BigInt(i128),
    LargeBigInt(String),
    At,
    String(String),
    Utf16(Vec<u16>),
    RegExp(String, String),
    TemplateNoSub(String),
    TemplateHead(String),
    TemplateMiddle(String),
    TemplateTail(String),
    TemplateExprEnd,
    Identifier(String),
    /// Valid as a property name, never a keyword or ordinary binding.
    EscapedKeyword(String),
    PrivateIdentifier(String),
    Let,
    Const,
    Var,
    If,
    Else,
    While,
    For,
    Do,
    Switch,
    Case,
    Default,
    Break,
    Continue,
    Function,
    Return,
    This,
    New,
    Void,
    Delete,
    Typeof,
    InstanceOf,
    In,
    Throw,
    Try,
    Catch,
    Finally,
    True,
    False,
    Null,
    Undefined,
    Plus,
    PlusPlus,
    PlusEqual,
    Minus,
    MinusMinus,
    MinusEqual,
    Star,
    StarEqual,
    Power,
    PowerEqual,
    AmpEqual,
    PipeEqual,
    CaretEqual,
    OptionalChain,
    Slash,
    SlashEqual,
    Percent,
    PercentEqual,
    Bang,
    Equal,
    Arrow,
    EqualEqual,
    EqualEqualEqual,
    BangEqual,
    BangEqualEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    ShiftLeft,
    ShiftRight,
    UnsignedShiftRight,
    ShiftLeftEqual,
    ShiftRightEqual,
    UnsignedShiftRightEqual,
    AmpAmp,
    PipePipe,
    AmpAmpEqual,
    PipePipeEqual,
    Amp,
    Pipe,
    Caret,
    Tilde,
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Dot,
    Ellipsis,
    Question,
    QuestionQuestion,
    QuestionQuestionEqual,
    Colon,
    Semicolon,
    Comma,
    Eof,
}

pub fn tokenize(source: &str) -> Result<Vec<Token>, JsError> {
    Lexer::new(source).tokenize()
}

struct Lexer<'a> {
    source: &'a str,
    bytes: &'a [u8],
    index: usize,
    templates: Vec<TemplateFrame>,
}

struct TemplateFrame {
    brace_depth: usize,
    awaiting_chunk: bool,
}

impl<'a> Lexer<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            bytes: source.as_bytes(),
            index: 0,
            templates: Vec::new(),
        }
    }

    fn tokenize(mut self) -> Result<Vec<Token>, JsError> {
        let mut tokens = Vec::new();
        let mut parens = Vec::new();
        let mut braces = Vec::new();
        let mut after_statement = false;
        while self.index < self.bytes.len() {
            if !self
                .templates
                .last()
                .is_some_and(|frame| frame.awaiting_chunk)
            {
                self.skip_space_and_comments()?;
            }
            if self.index >= self.bytes.len() {
                break;
            }
            let previous = tokens.last().map(|token: &Token| &token.kind);
            let token = self.next_token(if after_statement { None } else { previous })?;
            after_statement = match token.kind {
                TokenKind::LeftParen => {
                    parens.push(statement_header(&tokens));
                    false
                }
                TokenKind::RightParen => parens.pop().unwrap_or(false),
                TokenKind::LeftBrace => {
                    braces.push(
                        after_statement
                            || matches!(
                                previous,
                                None | Some(
                                    TokenKind::Semicolon
                                        | TokenKind::LeftBrace
                                        | TokenKind::Do
                                        | TokenKind::Else
                                        | TokenKind::Try
                                        | TokenKind::Finally
                                )
                            ),
                    );
                    false
                }
                TokenKind::RightBrace => braces.pop().unwrap_or(false),
                _ => false,
            };
            tokens.push(token);
        }
        if !self.templates.is_empty() {
            return Err(JsError::syntax(self.index, "unterminated template literal"));
        }
        tokens.push(Token {
            kind: TokenKind::Eof,
            start: self.bytes.len(),
            end: self.bytes.len(),
        });
        Ok(tokens)
    }

    fn skip_space_and_comments(&mut self) -> Result<(), JsError> {
        loop {
            while let Some(&byte) = self.bytes.get(self.index) {
                if byte.is_ascii_whitespace() || byte == 0x0b {
                    self.index += 1;
                } else if !byte.is_ascii() {
                    let ch = self.source[self.index..].chars().next().unwrap();
                    // ECMAScript includes BOM and excludes NEXT LINE.
                    if ch != '\u{feff}' && (!ch.is_whitespace() || ch == '\u{85}') {
                        break;
                    }
                    self.index += ch.len_utf8();
                } else {
                    break;
                }
            }

            if self.bytes.get(self.index..self.index + 2) == Some(b"//") {
                self.index += 2;
                for ch in self.source[self.index..].chars() {
                    if matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                        break;
                    }
                    self.index += ch.len_utf8();
                }
                continue;
            }

            if self.bytes.get(self.index..self.index + 2) == Some(b"/*") {
                let start = self.index;
                self.index += 2;
                while self.index + 1 < self.bytes.len()
                    && self.bytes.get(self.index..self.index + 2) != Some(b"*/")
                {
                    self.index += 1;
                }
                if self.index + 1 >= self.bytes.len() {
                    return Err(JsError::syntax(start, "unterminated block comment"));
                }
                self.index += 2;
                continue;
            }

            return Ok(());
        }
    }

    fn next_token(&mut self, previous: Option<&TokenKind>) -> Result<Token, JsError> {
        if self
            .templates
            .last()
            .is_some_and(|frame| frame.awaiting_chunk)
        {
            return self.template_chunk(false);
        }
        let start = self.index;
        let byte = self.bytes[start];
        if byte == b'#' {
            self.index += 1;
            return self.identifier(start, true);
        }
        if byte == b'`' {
            self.index += 1;
            return self.template_chunk(true);
        }
        if byte == b'}'
            && self
                .templates
                .last()
                .is_some_and(|frame| frame.brace_depth == 0)
        {
            self.index += 1;
            self.templates
                .last_mut()
                .expect("template frame exists")
                .awaiting_chunk = true;
            return Ok(Token {
                kind: TokenKind::TemplateExprEnd,
                start,
                end: self.index,
            });
        }
        if byte == b'{' {
            if let Some(frame) = self.templates.last_mut() {
                frame.brace_depth += 1;
            }
        } else if byte == b'}'
            && let Some(frame) = self.templates.last_mut()
        {
            frame.brace_depth -= 1;
        }

        if byte.is_ascii_digit()
            || (byte == b'.' && self.bytes.get(start + 1).is_some_and(u8::is_ascii_digit))
        {
            return self.number();
        }

        if is_identifier_start(byte) || byte == b'\\' || !byte.is_ascii() {
            return self.identifier(start, false);
        }

        if matches!(byte, b'\'' | b'"') {
            return self.string();
        }
        if byte == b'/' && can_start_regex(previous) {
            return self.regexp();
        }

        self.index += 1;
        let kind = match byte {
            b'+' if self.take(b'+') => TokenKind::PlusPlus,
            b'+' if self.take(b'=') => TokenKind::PlusEqual,
            b'+' => TokenKind::Plus,
            b'-' if self.take(b'-') => TokenKind::MinusMinus,
            b'-' if self.take(b'=') => TokenKind::MinusEqual,
            b'-' => TokenKind::Minus,
            b'*' if self.take(b'*') => {
                if self.take(b'=') {
                    TokenKind::PowerEqual
                } else {
                    TokenKind::Power
                }
            }
            b'*' if self.take(b'=') => TokenKind::StarEqual,
            b'*' => TokenKind::Star,
            b'/' if self.take(b'=') => TokenKind::SlashEqual,
            b'/' => TokenKind::Slash,
            b'%' if self.take(b'=') => TokenKind::PercentEqual,
            b'%' => TokenKind::Percent,
            b'(' => TokenKind::LeftParen,
            b')' => TokenKind::RightParen,
            b'{' => TokenKind::LeftBrace,
            b'}' => TokenKind::RightBrace,
            b'[' => TokenKind::LeftBracket,
            b']' => TokenKind::RightBracket,
            b'.' if self.bytes.get(self.index..self.index + 2) == Some(b"..") => {
                self.index += 2;
                TokenKind::Ellipsis
            }
            b'.' => TokenKind::Dot,
            b':' => TokenKind::Colon,
            b'?' if self.take(b'?') => {
                if self.take(b'=') {
                    TokenKind::QuestionQuestionEqual
                } else {
                    TokenKind::QuestionQuestion
                }
            }
            b'?' if self.bytes.get(self.index) == Some(&b'.')
                && !self
                    .bytes
                    .get(self.index + 1)
                    .is_some_and(u8::is_ascii_digit) =>
            {
                self.index += 1;
                TokenKind::OptionalChain
            }
            b'?' => TokenKind::Question,
            b';' => TokenKind::Semicolon,
            b',' => TokenKind::Comma,
            b'&' if self.take(b'&') => {
                if self.take(b'=') {
                    TokenKind::AmpAmpEqual
                } else {
                    TokenKind::AmpAmp
                }
            }
            b'&' if self.take(b'=') => TokenKind::AmpEqual,
            b'|' if self.take(b'=') => TokenKind::PipeEqual,
            b'^' if self.take(b'=') => TokenKind::CaretEqual,
            b'&' => TokenKind::Amp,
            b'|' if self.take(b'|') => {
                if self.take(b'=') {
                    TokenKind::PipePipeEqual
                } else {
                    TokenKind::PipePipe
                }
            }
            b'|' => TokenKind::Pipe,
            b'^' => TokenKind::Caret,
            b'~' => TokenKind::Tilde,
            b'@' => TokenKind::At,
            b'=' if self.take(b'>') => TokenKind::Arrow,
            b'=' if self.take(b'=') => {
                if self.take(b'=') {
                    TokenKind::EqualEqualEqual
                } else {
                    TokenKind::EqualEqual
                }
            }
            b'=' => TokenKind::Equal,
            b'!' if self.take(b'=') => {
                if self.take(b'=') {
                    TokenKind::BangEqualEqual
                } else {
                    TokenKind::BangEqual
                }
            }
            b'!' => TokenKind::Bang,
            b'<' if self.take(b'<') => {
                if self.take(b'=') {
                    TokenKind::ShiftLeftEqual
                } else {
                    TokenKind::ShiftLeft
                }
            }
            b'<' if self.take(b'=') => TokenKind::LessEqual,
            b'<' => TokenKind::Less,
            b'>' if self.take(b'>') => {
                if self.take(b'>') {
                    if self.take(b'=') {
                        TokenKind::UnsignedShiftRightEqual
                    } else {
                        TokenKind::UnsignedShiftRight
                    }
                } else if self.take(b'=') {
                    TokenKind::ShiftRightEqual
                } else {
                    TokenKind::ShiftRight
                }
            }
            b'>' if self.take(b'=') => TokenKind::GreaterEqual,
            b'>' => TokenKind::Greater,
            _ => {
                return Err(JsError::syntax(
                    start,
                    format!("unsupported character {:?}", byte as char),
                ));
            }
        };

        Ok(Token {
            kind,
            start,
            end: self.index,
        })
    }

    fn take(&mut self, expected: u8) -> bool {
        if self.bytes.get(self.index) == Some(&expected) {
            self.index += 1;
            true
        } else {
            false
        }
    }

    /// Slash disambiguation is lexical and intentionally conservative:
    /// a slash after an operator/open delimiter begins a regular expression,
    /// while a slash after a value remains division.
    fn regexp(&mut self) -> Result<Token, JsError> {
        let start = self.index;
        self.index += 1;
        let pattern_start = self.index;
        let mut class = false;
        let mut escaped = false;
        while let Some(&byte) = self.bytes.get(self.index) {
            if matches!(byte, b'\n' | b'\r')
                || (byte == 0xe2
                    && matches!(
                        self.bytes.get(self.index..self.index + 3),
                        Some([0xe2, 0x80, 0xa8 | 0xa9])
                    ))
            {
                return Err(JsError::syntax(start, "line break in regular expression"));
            }
            if escaped {
                escaped = false;
                self.index += 1;
                continue;
            }
            match byte {
                b'\\' => escaped = true,
                b'[' => class = true,
                b']' => class = false,
                b'/' if !class => {
                    let pattern = self.source[pattern_start..self.index].to_owned();
                    self.index += 1;
                    let flags_start = self.index;
                    while self
                        .bytes
                        .get(self.index)
                        .is_some_and(u8::is_ascii_alphabetic)
                    {
                        self.index += 1;
                    }
                    if self.has_identifier_suffix() {
                        return Err(JsError::syntax(
                            self.index,
                            "invalid regular expression flag",
                        ));
                    }
                    let flags = self.source[flags_start..self.index].to_owned();
                    let mut seen = std::collections::HashSet::new();
                    for flag in flags.chars() {
                        if !matches!(flag, 'd' | 'g' | 'i' | 'm' | 's' | 'u' | 'v' | 'y')
                            || !seen.insert(flag)
                            || (seen.contains(&'u') && seen.contains(&'v'))
                        {
                            return Err(JsError::syntax(start, "invalid regular expression flags"));
                        }
                    }
                    if pattern.len() > 8192 {
                        return Err(JsError::syntax(
                            start,
                            "regular expression source budget exceeded",
                        ));
                    }
                    regexp::validate(&pattern, &flags, pattern_start)?;
                    return Ok(Token {
                        kind: TokenKind::RegExp(pattern, flags),
                        start,
                        end: self.index,
                    });
                }
                _ => {}
            }
            self.index += 1;
        }
        Err(JsError::syntax(start, "unterminated regular expression"))
    }

    fn digits(&mut self, radix: u32) -> Result<usize, JsError> {
        let mut count = 0;
        while let Some(&b) = self.bytes.get(self.index) {
            if b == b'_' {
                if count == 0
                    || !self
                        .bytes
                        .get(self.index + 1)
                        .is_some_and(|&n| char::from(n).is_digit(radix))
                {
                    return Err(JsError::syntax(self.index, "invalid numeric separator"));
                }
            } else if char::from(b).is_digit(radix) {
                count += 1;
            } else {
                break;
            }
            self.index += 1;
        }
        Ok(count)
    }

    fn number(&mut self) -> Result<Token, JsError> {
        let start = self.index;
        let radix = if self.bytes[start] == b'0' {
            match self.bytes.get(start + 1) {
                Some(b'x' | b'X') => 16,
                Some(b'o' | b'O') => 8,
                Some(b'b' | b'B') => 2,
                Some(b'_') => return Err(JsError::syntax(start, "separator after initial zero")),
                _ => 10,
            }
        } else {
            10
        };
        if radix != 10 {
            self.index += 2;
        }
        let digits_start = self.index;
        let count = self.digits(radix)?;
        if self.take(b'n') {
            if count == 0
                || (radix == 10 && self.bytes[start] == b'0' && count != 1)
                || self.has_identifier_suffix()
            {
                return Err(JsError::syntax(start, "invalid BigInt literal"));
            }
            let digits = self.source[digits_start..self.index - 1].replace('_', "");
            // Syntactic validity is independent of the VM's integer range.
            // Preserve out-of-range literals verbatim, without a rounded value.
            let kind = match i128::from_str_radix(&digits, radix) {
                Ok(value) => TokenKind::BigInt(value),
                Err(_) => TokenKind::LargeBigInt(self.source[start..self.index].to_owned()),
            };
            return Ok(Token {
                kind,
                start,
                end: self.index,
            });
        }
        let value = if radix != 10 {
            if count == 0 {
                return Err(JsError::syntax(start, "missing radix digits"));
            }
            self.source[start + 2..self.index]
                .chars()
                .filter_map(|c| c.to_digit(radix))
                .fold(0.0, |acc, d| acc * f64::from(radix) + f64::from(d))
        } else {
            if self.take(b'.') {
                self.digits(10)?;
            }
            if self.take(b'e') || self.take(b'E') {
                if !self.take(b'+') {
                    self.take(b'-');
                }
                if self.digits(10)? == 0 {
                    return Err(JsError::syntax(start, "invalid numeric exponent"));
                }
            }
            self.source[start..self.index]
                .replace('_', "")
                .parse::<f64>()
                .map_err(|_| JsError::syntax(start, "invalid numeric literal"))?
        };
        if self.has_identifier_suffix() {
            return Err(JsError::syntax(start, "invalid numeric suffix"));
        }
        Ok(Token {
            kind: TokenKind::Number(value),
            start,
            end: self.index,
        })
    }

    fn has_identifier_suffix(&self) -> bool {
        self.source[self.index..]
            .chars()
            .next()
            .is_some_and(|ch| ch == '\\' || identifier_char(ch, false))
    }

    fn identifier(&mut self, start: usize, private: bool) -> Result<Token, JsError> {
        let first = self.index;
        let mut segment = first;
        let mut decoded = String::new();
        while let Some(&byte) = self.bytes.get(self.index) {
            let initial = self.index == first;
            if byte == b'\\' {
                let offset = self.index;
                decoded.push_str(&self.source[segment..offset]);
                self.index += 1;
                if !self.take(b'u') {
                    return Err(JsError::syntax(
                        offset,
                        "expected Unicode identifier escape",
                    ));
                }
                // Identifier escapes each denote one scalar. Unlike string
                // literals, two surrogate escapes cannot form a character.
                let ch = if self.bytes.get(self.index) == Some(&b'{') {
                    self.unicode_escape(offset)?
                } else {
                    char::from_u32(self.hex_digits(4, offset)?)
                        .ok_or_else(|| JsError::syntax(offset, "invalid identifier scalar"))?
                };
                if !identifier_char(ch, initial) {
                    return Err(JsError::syntax(
                        offset,
                        "invalid escaped identifier character",
                    ));
                }
                decoded.push(ch);
                segment = self.index;
            } else if byte.is_ascii() {
                if !(is_identifier_start(byte) || !initial && byte.is_ascii_digit()) {
                    break;
                }
                self.index += 1;
            } else {
                let ch = self.source[self.index..].chars().next().unwrap();
                if !identifier_char(ch, initial) {
                    break;
                }
                self.index += ch.len_utf8();
            }
        }
        if self.index == first {
            return Err(JsError::syntax(first, "invalid identifier start"));
        }
        let escaped = segment != first;
        decoded.push_str(&self.source[segment..self.index]);
        let kind = if private {
            TokenKind::PrivateIdentifier(decoded)
        } else {
            Self::identifier_kind(decoded, escaped)
        };
        Ok(Token {
            kind,
            start,
            end: self.index,
        })
    }

    fn identifier_kind(text: String, escaped: bool) -> TokenKind {
        let keyword = match text.as_str() {
            "let" => TokenKind::Let,
            "const" => TokenKind::Const,
            "var" => TokenKind::Var,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "while" => TokenKind::While,
            "for" => TokenKind::For,
            "do" => TokenKind::Do,
            "switch" => TokenKind::Switch,
            "case" => TokenKind::Case,
            "default" => TokenKind::Default,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "function" => TokenKind::Function,
            "return" => TokenKind::Return,
            "this" => TokenKind::This,
            "new" => TokenKind::New,
            "void" => TokenKind::Void,
            "delete" => TokenKind::Delete,
            "typeof" => TokenKind::Typeof,
            "instanceof" => TokenKind::InstanceOf,
            "in" => TokenKind::In,
            "throw" => TokenKind::Throw,
            "try" => TokenKind::Try,
            "catch" => TokenKind::Catch,
            "finally" => TokenKind::Finally,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "null" => TokenKind::Null,
            "undefined" => return TokenKind::Undefined,
            "class" | "extends" | "super" | "import" | "export" | "enum" | "with" | "debugger"
                if escaped =>
            {
                return TokenKind::EscapedKeyword(text);
            }
            _ => return TokenKind::Identifier(text),
        };
        if escaped {
            TokenKind::EscapedKeyword(text)
        } else {
            keyword
        }
    }

    /// Scan either the opening quasi or the raw continuation after an
    /// interpolation. A template frame stays active until its closing `.
    fn template_chunk(&mut self, opening: bool) -> Result<Token, JsError> {
        let start = if opening { self.index - 1 } else { self.index };
        let mut cooked = String::new();
        while let Some(&byte) = self.bytes.get(self.index) {
            if byte == b'`' {
                self.index += 1;
                if !opening {
                    self.templates.pop();
                }
                return Ok(Token {
                    kind: if opening {
                        TokenKind::TemplateNoSub(cooked)
                    } else {
                        TokenKind::TemplateTail(cooked)
                    },
                    start,
                    end: self.index,
                });
            }
            if byte == b'$' && self.bytes.get(self.index + 1) == Some(&b'{') {
                self.index += 2;
                if opening {
                    if self.templates.len() >= 32 {
                        return Err(JsError::syntax(start, "template nesting budget exceeded"));
                    }
                    self.templates.push(TemplateFrame {
                        brace_depth: 0,
                        awaiting_chunk: false,
                    });
                } else {
                    self.templates
                        .last_mut()
                        .expect("template continuation frame")
                        .awaiting_chunk = false;
                }
                return Ok(Token {
                    kind: if opening {
                        TokenKind::TemplateHead(cooked)
                    } else {
                        TokenKind::TemplateMiddle(cooked)
                    },
                    start,
                    end: self.index,
                });
            }
            if byte == b'\\' {
                self.index += 1;
                let Some(&escaped) = self.bytes.get(self.index) else {
                    return Err(JsError::syntax(start, "unterminated template escape"));
                };
                self.index += 1;
                match escaped {
                    b'\n' => continue,
                    b'\r' => {
                        if self.bytes.get(self.index) == Some(&b'\n') {
                            self.index += 1;
                        }
                        continue;
                    }
                    b'n' => cooked.push('\n'),
                    b'r' => cooked.push('\r'),
                    b't' => cooked.push('\t'),
                    b'b' => cooked.push('\u{0008}'),
                    b'f' => cooked.push('\u{000c}'),
                    b'v' => cooked.push('\u{000b}'),
                    b'0' => cooked.push('\0'),
                    b'\\' => cooked.push('\\'),
                    b'`' => cooked.push('`'),
                    b'$' => cooked.push('$'),
                    b'x' => cooked.push(self.hex_escape(2, start)?),
                    b'u' => cooked.push(self.unicode_escape(start)?),
                    b'1'..=b'9' => {
                        return Err(JsError::syntax(start, "invalid template escape"));
                    }
                    other if other.is_ascii() => cooked.push(other as char),
                    _ => return Err(JsError::syntax(start, "invalid template escape")),
                }
                continue;
            }
            if byte == b'\r' {
                self.index += 1;
                if self.bytes.get(self.index) == Some(&b'\n') {
                    self.index += 1;
                }
                cooked.push('\n');
                continue;
            }
            let ch = self.source[self.index..]
                .chars()
                .next()
                .expect("valid UTF-8");
            cooked.push(ch);
            self.index += ch.len_utf8();
        }
        Err(JsError::syntax(start, "unterminated template literal"))
    }

    fn unicode_escape(&mut self, start: usize) -> Result<char, JsError> {
        if self.bytes.get(self.index) != Some(&b'{') {
            return self.hex_escape(4, start);
        }
        char::from_u32(self.braced_code_point(start)?)
            .ok_or_else(|| JsError::syntax(start, "invalid unicode scalar"))
    }

    fn braced_code_point(&mut self, start: usize) -> Result<u32, JsError> {
        self.index += 1;
        let digits_start = self.index;
        let mut number = 0u32;
        while let Some(digit) = self
            .bytes
            .get(self.index)
            .and_then(|b| char::from(*b).to_digit(16))
        {
            number = number.saturating_mul(16).saturating_add(digit);
            self.index += 1;
        }
        if self.index == digits_start || self.bytes.get(self.index) != Some(&b'}') {
            return Err(JsError::syntax(start, "invalid unicode escape"));
        }
        self.index += 1;
        if number > 0x10ffff {
            return Err(JsError::syntax(start, "invalid unicode scalar"));
        }
        Ok(number)
    }

    fn hex_escape(&mut self, digits: usize, start: usize) -> Result<char, JsError> {
        let mut number = self.hex_digits(digits, start)?;
        if (0xd800..=0xdbff).contains(&number)
            && self.bytes.get(self.index..self.index + 2) == Some(b"\\u")
        {
            self.index += 2;
            let low = self.hex_digits(4, start)?;
            if !(0xdc00..=0xdfff).contains(&low) {
                return Err(JsError::syntax(start, "invalid unicode surrogate pair"));
            }
            number = 0x10000 + ((number - 0xd800) << 10) + low - 0xdc00;
        }
        char::from_u32(number).ok_or_else(|| JsError::syntax(start, "invalid unicode scalar"))
    }

    fn hex_digits(&mut self, digits: usize, start: usize) -> Result<u32, JsError> {
        let mut number = 0u32;
        for _ in 0..digits {
            let Some(&byte) = self.bytes.get(self.index) else {
                return Err(JsError::syntax(start, "unterminated hex escape"));
            };
            let digit = (byte as char)
                .to_digit(16)
                .ok_or_else(|| JsError::syntax(start, "invalid hex escape"))?;
            number = number * 16 + digit;
            self.index += 1;
        }
        Ok(number)
    }

    fn string(&mut self) -> Result<Token, JsError> {
        let start = self.index;
        let quote = self.bytes[self.index];
        self.index += 1;
        let mut value = String::new();
        let mut units = Vec::new();

        while let Some(&byte) = self.bytes.get(self.index) {
            if byte == quote {
                self.index += 1;
                return Ok(Token {
                    kind: if units.is_empty() {
                        TokenKind::String(value)
                    } else {
                        units.extend(value.encode_utf16());
                        match String::from_utf16(&units) {
                            Ok(s) => TokenKind::String(s),
                            Err(_) => TokenKind::Utf16(units),
                        }
                    },
                    start,
                    end: self.index,
                });
            }
            if matches!(byte, b'\n' | b'\r') {
                return Err(JsError::syntax(start, "unterminated string literal"));
            }
            if byte == b'\\' {
                self.index += 1;
                let Some(&escaped) = self.bytes.get(self.index) else {
                    return Err(JsError::syntax(start, "unterminated string escape"));
                };
                self.index += 1;
                let ch = match escaped {
                    b'\n' => continue,
                    b'\r' => {
                        if self.bytes.get(self.index) == Some(&b'\n') {
                            self.index += 1;
                        }
                        continue;
                    }
                    b'n' => '\n',
                    b'r' => '\r',
                    b't' => '\t',
                    b'b' => '\u{0008}',
                    b'f' => '\u{000c}',
                    b'v' => '\u{000b}',
                    b'\\' => '\\',
                    b'\'' => '\'',
                    b'"' => '"',
                    b'0'..=b'7' => {
                        // Sloppy script legacy octal escapes. The parser sees
                        // the full directive prologue and rejects them in
                        // strict contexts, including preceding directives.
                        let mut n = escaped - b'0';
                        for _ in 0..if n <= 3 { 2 } else { 1 } {
                            let Some(next @ b'0'..=b'7') = self.bytes.get(self.index).copied()
                            else {
                                break;
                            };
                            n = n * 8 + (next - b'0');
                            self.index += 1;
                        }
                        char::from(n)
                    }
                    b'x' => self.hex_escape(2, start)?,
                    b'u' => {
                        let point = if self.bytes.get(self.index) == Some(&b'{') {
                            self.braced_code_point(start)?
                        } else {
                            self.hex_digits(4, start)?
                        };
                        if let Some(c) = char::from_u32(point) {
                            c
                        } else {
                            units.extend(value.encode_utf16());
                            value.clear();
                            units.push(point as u16);
                            continue;
                        }
                    }
                    other if other.is_ascii() => other as char,
                    _ => {
                        let ch = self.source[self.index - 1..].chars().next().unwrap();
                        self.index += ch.len_utf8() - 1;
                        if matches!(ch, '\u{2028}' | '\u{2029}') {
                            continue;
                        }
                        ch
                    }
                };
                value.push(ch);
                continue;
            }

            if byte.is_ascii() {
                value.push(byte as char);
                self.index += 1;
            } else {
                let remainder = &self.source[self.index..];
                let ch = remainder
                    .chars()
                    .next()
                    .ok_or_else(|| JsError::syntax(self.index, "invalid UTF-8 in string"))?;
                value.push(ch);
                self.index += ch.len_utf8();
            }
        }

        Err(JsError::syntax(start, "unterminated string literal"))
    }
}

// A slash after the body of a declaration can start a statement. A slash
// after a function expression, object literal or ordinary call is division.
fn statement_header(tokens: &[Token]) -> bool {
    let mut before = tokens.iter().rev().map(|t| &t.kind).peekable();
    if matches!(
        before.peek(),
        Some(
            TokenKind::If
                | TokenKind::While
                | TokenKind::For
                | TokenKind::Catch
                | TokenKind::Switch
        )
    ) {
        return true;
    }
    if matches!(before.peek(), Some(TokenKind::Identifier(_))) {
        before.next();
    }
    if matches!(before.peek(), Some(TokenKind::Star)) {
        before.next();
    }
    if !matches!(before.next(), Some(TokenKind::Function)) {
        return false;
    }
    if matches!(before.peek(),Some(TokenKind::Identifier(word)) if word=="async") {
        before.next();
    }
    matches!(
        before.next(),
        None | Some(TokenKind::Semicolon | TokenKind::LeftBrace | TokenKind::RightBrace)
    )
}

fn can_start_regex(previous: Option<&TokenKind>) -> bool {
    matches!(
        previous,
        None | Some(
            TokenKind::Equal
                | TokenKind::Arrow
                | TokenKind::LeftParen
                | TokenKind::LeftBracket
                | TokenKind::LeftBrace
                | TokenKind::Ellipsis
                | TokenKind::Comma
                | TokenKind::Colon
                | TokenKind::Semicolon
                | TokenKind::Question
                | TokenKind::QuestionQuestion
                | TokenKind::QuestionQuestionEqual
                | TokenKind::Return
                | TokenKind::Throw
                | TokenKind::Case
                | TokenKind::Plus
                | TokenKind::Minus
                | TokenKind::Star
                | TokenKind::Power
                | TokenKind::PowerEqual
                | TokenKind::PipeEqual
                | TokenKind::AmpEqual
                | TokenKind::CaretEqual
                | TokenKind::StarEqual
                | TokenKind::Slash
                | TokenKind::SlashEqual
                | TokenKind::PercentEqual
                | TokenKind::ShiftLeftEqual
                | TokenKind::ShiftRightEqual
                | TokenKind::UnsignedShiftRightEqual
                | TokenKind::Bang
                | TokenKind::AmpAmp
                | TokenKind::PipePipe
                | TokenKind::AmpAmpEqual
                | TokenKind::PipePipeEqual
                | TokenKind::EqualEqual
                | TokenKind::EqualEqualEqual
        )
    )
}

fn is_identifier_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$')
}

// The ASCII path never initializes a regex. The existing regex-syntax
// Unicode data is 16.0. Add the 17.0 identifier ranges separately so an
// upgrade can remove them without changing the ECMAScript exceptions.
fn identifier_char(ch: char, initial: bool) -> bool {
    if ch.is_ascii() {
        return is_identifier_start(ch as u8) || (!initial && ch.is_ascii_digit());
    }
    match ch as u32 {
        0x88f
        | 0xc5c
        | 0xcdc
        | 0xa7ce..=0xa7cf
        | 0xa7d2
        | 0xa7d4
        | 0xa7f1
        | 0x10940..=0x10959
        | 0x10ec5..=0x10ec7
        | 0x11db0..=0x11ddb
        | 0x16ea0..=0x16eb8
        | 0x16ebb..=0x16ed3
        | 0x16ff2..=0x16ff6
        | 0x187f8..=0x187ff
        | 0x18d09..=0x18d1e
        | 0x18d80..=0x18df2
        | 0x1e6c0..=0x1e6de
        | 0x1e6e0..=0x1e6e2
        | 0x1e6e4..=0x1e6e5
        | 0x1e6e7..=0x1e6ed
        | 0x1e6f0..=0x1e6f4
        | 0x1e6fe..=0x1e6ff
        | 0x2b73a..=0x2b73f
        | 0x2cea2..=0x2cead
        | 0x323b0..=0x33479 => return true,
        0x200c
        | 0x200d
        | 0x1acf..=0x1add
        | 0x1ae0..=0x1aeb
        | 0x10efa..=0x10efb
        | 0x11b60..=0x11b67
        | 0x11de0..=0x11de9
        | 0x1e6e3
        | 0x1e6e6
        | 0x1e6ee..=0x1e6ef
        | 0x1e6f5 => return !initial,
        _ => {}
    }
    use std::sync::LazyLock;
    static START: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\p{ID_Start}").expect("Unicode ID_Start"));
    static CONTINUE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\p{ID_Continue}").expect("Unicode ID_Continue"));
    let property = if initial { &START } else { &CONTINUE };
    property.is_match(ch.encode_utf8(&mut [0; 4]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_lexer_preserves_interpolation_braces_and_nested_templates() {
        let tokens =
            tokenize(r#"const x = `outer ${({a: [1, 2]}).a[0]} and ${`inner ${3}`}`;"#).unwrap();
        assert!(
            tokens
                .iter()
                .any(|t| matches!(&t.kind, TokenKind::TemplateHead(s) if s == "outer "))
        );
        assert!(
            tokens
                .iter()
                .any(|t| matches!(&t.kind, TokenKind::TemplateMiddle(s) if s == " and "))
        );
        assert!(
            tokens
                .iter()
                .any(|t| matches!(&t.kind, TokenKind::TemplateHead(s) if s == "inner "))
        );
        assert_eq!(
            tokens
                .iter()
                .filter(|t| matches!(t.kind, TokenKind::TemplateExprEnd))
                .count(),
            3
        );
        assert_eq!(
            tokens
                .iter()
                .filter(|t| matches!(t.kind, TokenKind::TemplateTail(_)))
                .count(),
            2
        );
    }

    #[test]
    fn template_lexer_distinguishes_cooked_literal_text_from_js() {
        let tokens = tokenize(
            r#"`literal // text ${2}`
            `one\n\r\t\``
            `escaped \${notAnExpression}`"#,
        )
        .unwrap();
        assert!(matches!(&tokens[0].kind, TokenKind::TemplateHead(s) if s == "literal // text "));
        assert!(matches!(&tokens[2].kind, TokenKind::TemplateExprEnd));
        assert!(matches!(&tokens[3].kind, TokenKind::TemplateTail(s) if s.is_empty()));
        assert!(
            tokens
                .iter()
                .any(|t| matches!(&t.kind, TokenKind::TemplateNoSub(s) if s == "one\n\r\t`"))
        );
        assert!(tokens.iter().any(
            |t| matches!(&t.kind, TokenKind::TemplateNoSub(s) if s == "escaped ${notAnExpression}")
        ));
    }

    #[test]
    fn rejects_unterminated_template_and_bad_cooked_escapes() {
        for source in [
            r"`unclosed",
            r"`${1",
            r"`x \xQ1`",
            r"`x \uD800`",
            r"`x \u{}`",
            r"`x \8`",
        ] {
            assert!(tokenize(source).is_err(), "{source}");
        }
    }

    #[test]
    fn tokenizes_comments_literals_and_operators() {
        let tokens = tokenize(
            "let answer = 4.2e1 + 'x'; // tail\n if (answer !== 0 && true) { answer = 1 || 2 }",
        )
        .unwrap();
        assert!(matches!(tokens[0].kind, TokenKind::Let));
        assert!(matches!(tokens[3].kind, TokenKind::Number(value) if value == 42.0));
        assert!(matches!(tokens[5].kind, TokenKind::String(ref value) if value == "x"));
        assert!(
            tokens
                .iter()
                .any(|token| matches!(token.kind, TokenKind::BangEqualEqual))
        );
        assert!(
            tokens
                .iter()
                .any(|token| matches!(token.kind, TokenKind::If))
        );
        let function_tokens = tokenize("function add(a) { return this; } new add()").unwrap();
        assert!(matches!(function_tokens[0].kind, TokenKind::Function));
        assert!(
            function_tokens
                .iter()
                .any(|token| matches!(token.kind, TokenKind::This))
        );
        assert!(
            function_tokens
                .iter()
                .any(|token| matches!(token.kind, TokenKind::New))
        );
        assert!(
            function_tokens
                .iter()
                .any(|token| matches!(token.kind, TokenKind::Return))
        );
        assert!(
            tokens
                .iter()
                .any(|token| matches!(token.kind, TokenKind::AmpAmp))
        );
        assert!(
            tokens
                .iter()
                .any(|token| matches!(token.kind, TokenKind::PipePipe))
        );
        assert!(
            tokens
                .iter()
                .any(|token| matches!(token.kind, TokenKind::LeftBrace))
        );
    }

    #[test]
    fn rejects_unterminated_comment_and_string() {
        assert!(tokenize("/* nope").is_err());
        assert!(tokenize("'nope").is_err());
    }
}
