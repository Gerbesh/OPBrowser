//! Bounded, dimension-checked calc() expressions for screen media and computed lengths.
use crate::{
    Token, TokenKind,
    computed::{INITIAL_FONT_SIZE_PX, LengthPercentage},
};

const MAX_TOKENS: usize = 512;
const MAX_DEPTH: usize = 16;

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Number,
    // None means no percentage appeared. Even 0% still needs a definite basis.
    Length(Option<f64>),
}

impl Unit {
    fn scaled(self, k: f64) -> Self {
        match self {
            Self::Number => Self::Number,
            Self::Length(ratio) => Self::Length(ratio.map(|r| r * k)),
        }
    }

    fn add(self, rhs: Self, sign: f64) -> Option<Self> {
        match (self, rhs) {
            (Self::Number, Self::Number) => Some(Self::Number),
            (Self::Length(None), Self::Length(None)) => Some(Self::Length(None)),
            (Self::Length(a), Self::Length(b)) => Some(Self::Length(Some(
                a.unwrap_or(0.0) + sign * b.unwrap_or(0.0),
            ))),
            _ => None,
        }
    }
}

/// Media queries use initial font metrics, independent of the page cascade.
/// The caller has already located the matching close parenthesis.
pub(crate) fn media_length(tokens: &[Token]) -> Option<f64> {
    length_px(tokens, INITIAL_FONT_SIZE_PX)
}

/// Parse a complete calc() value after custom property substitution.
pub(crate) fn computed_length(tokens: &[TokenKind], font_px: f32) -> Option<LengthPercentage> {
    if tokens.len() > MAX_TOKENS + 2 {
        return None;
    }
    let tokens = trim_start(tokens);
    let end = tokens.iter().rposition(|t| *t != TokenKind::Whitespace)?;
    let [TokenKind::Function(name), inner @ .., TokenKind::CloseParen] = &tokens[..=end] else {
        return None;
    };
    if !name.eq_ignore_ascii_case("calc") {
        return None;
    }
    let mut remaining = inner;
    let (constant, Unit::Length(ratio)) = expression(&mut remaining, font_px, 0, 0)? else {
        return None;
    };
    let px = constant as f32;
    if !trim_start(remaining).is_empty() || !px.is_finite() {
        return None;
    }
    match ratio.map(|r| r as f32) {
        None => Some(LengthPercentage::Px(px)),
        Some(percent) if percent.is_finite() => Some(LengthPercentage::Calc { px, percent }),
        _ => None,
    }
}

pub(crate) fn dimension_px(number: &str, unit: &str, font_px: f32) -> Option<f64> {
    let scale = if unit.eq_ignore_ascii_case("px") {
        1.0
    } else if unit.eq_ignore_ascii_case("em") {
        font_px
    } else if unit.eq_ignore_ascii_case("rem") {
        INITIAL_FONT_SIZE_PX
    } else {
        return None;
    };
    let px = number.parse::<f64>().ok()? * f64::from(scale);
    px.is_finite().then_some(px)
}

// Keep both token streams borrowed, including strings in substituted CSS values.
trait CalcToken {
    fn kind(&self) -> &TokenKind;
}

impl CalcToken for Token {
    fn kind(&self) -> &TokenKind {
        &self.kind
    }
}

impl CalcToken for TokenKind {
    fn kind(&self) -> &TokenKind {
        self
    }
}

fn length_px<T: CalcToken>(mut tokens: &[T], font_px: f32) -> Option<f64> {
    if tokens.len() > MAX_TOKENS {
        return None;
    }
    let (value, unit) = expression(&mut tokens, font_px, 0, 0)?;
    (unit == Unit::Length(None) && trim_start(tokens).is_empty()).then_some(value)
}

fn trim_start<T: CalcToken>(mut tokens: &[T]) -> &[T] {
    while tokens
        .first()
        .is_some_and(|t| *t.kind() == TokenKind::Whitespace)
    {
        tokens = &tokens[1..];
    }
    tokens
}

fn expression<T: CalcToken>(
    tokens: &mut &[T],
    font_px: f32,
    depth: usize,
    precedence: u8,
) -> Option<(f64, Unit)> {
    if depth > MAX_DEPTH {
        return None;
    }
    let (first, rest) = trim_start(tokens).split_first()?;
    *tokens = rest;
    let (mut value, mut unit) = match first.kind() {
        TokenKind::Number(n) => (n.parse::<f64>().ok()?, Unit::Number),
        TokenKind::Dimension { number, unit } => {
            (dimension_px(number, unit, font_px)?, Unit::Length(None))
        }
        TokenKind::Percentage(number) => {
            (0.0, Unit::Length(Some(number.parse::<f64>().ok()? / 100.0)))
        }
        TokenKind::OpenParen | TokenKind::Function(_) => {
            if matches!(first.kind(), TokenKind::Function(name) if !name.eq_ignore_ascii_case("calc"))
            {
                return None;
            }
            let inner = expression(tokens, font_px, depth + 1, 0)?;
            let (close, rest) = trim_start(tokens).split_first()?;
            if *close.kind() != TokenKind::CloseParen {
                return None;
            }
            *tokens = rest;
            inner
        }
        _ => return None,
    };

    while value.is_finite() && !matches!(unit,Unit::Length(Some(r)) if !r.is_finite()) {
        let next = trim_start(tokens);
        let Some((token, rest)) = next.split_first() else {
            return Some((value, unit));
        };
        let (op, priority) = match *token.kind() {
            TokenKind::Delim(op @ ('+' | '-')) => (op, 1),
            TokenKind::Delim(op @ ('*' | '/')) => (op, 2),
            _ => return Some((value, unit)),
        };
        if priority < precedence {
            return Some((value, unit));
        }
        // CSS requires whitespace on both sides of binary + and -.
        if matches!(op, '+' | '-')
            && (next.len() == tokens.len() || *rest.first()?.kind() != TokenKind::Whitespace)
        {
            return None;
        }
        *tokens = rest;
        let (rhs, rhs_unit) = expression(tokens, font_px, depth, priority + 1)?;
        (value, unit) = match (op, unit, rhs_unit) {
            ('+', a, b) => (value + rhs, a.add(b, 1.0)?),
            ('-', a, b) => (value - rhs, a.add(b, -1.0)?),
            ('*', Unit::Number, other) => (value * rhs, other.scaled(value)),
            ('*', other, Unit::Number) => (value * rhs, other.scaled(rhs)),
            ('/', a, Unit::Number) if rhs != 0.0 => (value / rhs, a.scaled(1.0 / rhs)),
            _ => return None,
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(source: &str) -> Option<f64> {
        media_length(&crate::tokenize(source).tokens)
    }

    #[test]
    fn media_calc_resolves_typed_lengths_and_grouping() {
        assert_eq!(px("1rem * 2 + 15rem + 2rem + 31rem"), Some(800.0));
        assert_eq!(px("1rem * 2 + (15rem + 2rem) * 2 + 31rem"), Some(1072.0));
        assert_eq!(px(" 2*calc(1em - 4px)/2/3 "), Some(4.0));
        assert_eq!(px("(1 + 2) * 10px - 2px * 3"), Some(24.0));
    }

    #[test]
    fn computed_calc_uses_local_em_and_initial_rem_after_substitution() {
        assert_eq!(computed("calc(20em*-1)", 18.0), Some(-360.0));
        assert_eq!(computed("  CALC( 1Em + 2rEm - 4px ) ", 20.0), Some(48.0));
        assert_eq!(computed("calc(2 * calc(1em - 4px) / 4)", 21.0), Some(8.5));
        assert_eq!(px("1em + 2rem - 4px"), Some(44.0));
    }

    fn computed(source: &str, font_px: f32) -> Option<f32> {
        let tokens: Vec<_> = crate::tokenize(source)
            .tokens
            .into_iter()
            .map(|t| t.kind)
            .collect();
        match computed_length(&tokens, font_px)? {
            LengthPercentage::Px(px) => Some(px),
            _ => None,
        }
    }

    #[test]
    fn percentages_are_preserved_until_layout_but_disallowed_in_media() {
        let dim = |source: &str| {
            let tokens: Vec<_> = crate::tokenize(source)
                .tokens
                .into_iter()
                .map(|t| t.kind)
                .collect();
            computed_length(&tokens, 20.0)
        };
        assert_eq!(
            dim("calc((100% - 1em)*2/4 + 3px)"),
            Some(LengthPercentage::Calc {
                percent: 0.5,
                px: -7.0
            })
        );
        assert_eq!(
            dim("calc(2 * (1rem - 25%))"),
            Some(LengthPercentage::Calc {
                percent: -0.5,
                px: 32.0
            })
        );
        assert_eq!(
            dim("calc(100% - 100% + 10px)"),
            Some(LengthPercentage::Calc {
                percent: 0.0,
                px: 10.0
            })
        );
        for value in [
            "calc(50% + 1)",
            "calc(12%*3px)",
            "calc(5px/10%)",
            "calc(1e80% + 5px)",
        ] {
            assert_eq!(dim(value), None, "{value}");
        }
        assert_eq!(px("50% - 10px"), None);
    }

    #[test]
    fn computed_calc_requires_a_complete_finite_length() {
        for source in [
            "1em",
            "calc()",
            "calc(1px",
            "calc(1em) + calc(1px)",
            "min(2em)",
            "calc(1em + 1)",
            "calc(50% - 1px)",
            "calc(1px/0)",
            "calc(1e40px)",
        ] {
            assert_eq!(computed(source, 20.0), None, "{source}");
        }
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
