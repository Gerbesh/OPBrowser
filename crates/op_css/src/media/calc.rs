//! Bounded, dimension-checked calc() expressions for media query lengths.
use crate::{Token, TokenKind};

const MAX_TOKENS: usize = 512;
const MAX_DEPTH: usize = 16;

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Number,
    Length,
}

pub(super) fn length_px(mut tokens: &[Token]) -> Option<f64> {
    if tokens.len() > MAX_TOKENS {
        return None;
    }
    let (value, unit) = expression(&mut tokens, 0, 0)?;
    (unit == Unit::Length && trim_start(tokens).is_empty()).then_some(value)
}

fn trim_start(mut tokens: &[Token]) -> &[Token] {
    while tokens
        .first()
        .is_some_and(|t| t.kind == TokenKind::Whitespace)
    {
        tokens = &tokens[1..];
    }
    tokens
}

fn expression(tokens: &mut &[Token], depth: usize, precedence: u8) -> Option<(f64, Unit)> {
    if depth > MAX_DEPTH {
        return None;
    }
    let (first, rest) = trim_start(tokens).split_first()?;
    *tokens = rest;
    let (mut value, mut unit) = match &first.kind {
        TokenKind::Number(n) => (n.parse::<f64>().ok()?, Unit::Number),
        TokenKind::Dimension { .. } => (super::length(&first.kind)?, Unit::Length),
        TokenKind::OpenParen | TokenKind::Function(_) => {
            if matches!(&first.kind, TokenKind::Function(name) if !name.eq_ignore_ascii_case("calc"))
            {
                return None;
            }
            let inner = expression(tokens, depth + 1, 0)?;
            let (close, rest) = trim_start(tokens).split_first()?;
            if close.kind != TokenKind::CloseParen {
                return None;
            }
            *tokens = rest;
            inner
        }
        _ => return None,
    };

    while value.is_finite() {
        let next = trim_start(tokens);
        let Some((token, rest)) = next.split_first() else {
            return Some((value, unit));
        };
        let (op, priority) = match token.kind {
            TokenKind::Delim(op @ ('+' | '-')) => (op, 1),
            TokenKind::Delim(op @ ('*' | '/')) => (op, 2),
            _ => return Some((value, unit)),
        };
        if priority < precedence {
            return Some((value, unit));
        }
        // CSS requires whitespace on both sides of binary + and -.
        if matches!(op, '+' | '-')
            && (next.len() == tokens.len() || rest.first()?.kind != TokenKind::Whitespace)
        {
            return None;
        }
        *tokens = rest;
        let (rhs, rhs_unit) = expression(tokens, depth, priority + 1)?;
        (value, unit) = match (op, unit, rhs_unit) {
            ('+', a, b) if a == b => (value + rhs, a),
            ('-', a, b) if a == b => (value - rhs, a),
            ('*', Unit::Number, other) | ('*', other, Unit::Number) => (value * rhs, other),
            ('/', a, Unit::Number) if rhs != 0.0 => (value / rhs, a),
            _ => return None,
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(source: &str) -> Option<f64> {
        length_px(&crate::tokenize(source).tokens)
    }

    #[test]
    fn media_calc_resolves_typed_lengths_and_grouping() {
        assert_eq!(px("1rem * 2 + 15rem + 2rem + 31rem"), Some(800.0));
        assert_eq!(px("1rem * 2 + (15rem + 2rem) * 2 + 31rem"), Some(1072.0));
        assert_eq!(px(" 2*calc(1em - 4px)/2/3 "), Some(4.0));
        assert_eq!(px("(1 + 2) * 10px - 2px * 3"), Some(24.0));
    }

    #[test]
    fn media_calc_rejects_bad_types_syntax_and_unbounded_input() {
        for source in [
            "",
            "2",
            "0 + 1px",
            "1em * 3px",
            "1px / 1px",
            "2px / 0",
            "100%",
            "1vw",
            "1px + 2",
            "1px+ 2px",
            "1px +(2px)",
            "1px 2px",
            "(1px",
            "1px)",
            "var(1px)",
            "1px +",
            "1e400px",
            "1e300px * 1e300",
        ] {
            assert_eq!(px(source), None, "{source}");
        }
        let nested = format!(
            "{}1px{}",
            "(".repeat(MAX_DEPTH + 1),
            ")".repeat(MAX_DEPTH + 1)
        );
        assert_eq!(px(&nested), None);
        assert_eq!(px(&format!("1px{}", "*1".repeat(MAX_TOKENS))), None);
    }
}
