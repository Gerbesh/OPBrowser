//! CSS screen media queries shared by at-rules and stylesheet attributes.
//! Parse directly from CSS tokens so malformed input cannot turn into a match
//! under negation. Keep unknown syntax distinct from a missing viewport.
mod calc;

use crate::{Token, TokenKind, computed::INITIAL_FONT_SIZE_PX, tokenize};

type Viewport = Option<(i32, i32)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Known(bool),
    DependsOnSize,
}

impl Outcome {
    fn invert(self) -> Self {
        match self {
            Self::Known(value) => Self::Known(!value),
            Self::DependsOnSize => self,
        }
    }

    fn combine(self, other: Self, and: bool) -> Self {
        match (self, other) {
            (Self::Known(x), Self::Known(y)) => Self::Known(if and { x && y } else { x || y }),
            (Self::Known(false), _) | (_, Self::Known(false)) if and => Self::Known(false),
            (Self::Known(true), _) | (_, Self::Known(true)) if !and => Self::Known(true),
            _ => Self::DependsOnSize,
        }
    }

    fn value(self) -> Option<bool> {
        match self {
            Self::Known(value) => Some(value),
            Self::DependsOnSize => None,
        }
    }
}

/// Whether an HTML media attribute applies to this screen viewport.
pub fn media_matches_screen(value: &str, width: i32, height: i32) -> bool {
    matches_attribute(value, Some((width, height))) == Some(true)
}

/// A conservative load-time check. Keep size-dependent sheets available for
/// later resizes, even if they don't match the initial viewport.
pub fn media_may_match_screen(value: &str) -> bool {
    matches!(
        attribute(value, None),
        Some(Outcome::Known(true) | Outcome::DependsOnSize)
    )
}

pub(crate) fn matches_attribute(value: &str, viewport: Viewport) -> Option<bool> {
    attribute(value, viewport)?.value()
}

fn attribute(value: &str, viewport: Viewport) -> Option<Outcome> {
    if value.trim().is_empty() {
        return Some(Outcome::Known(true));
    }
    let input = tokenize(value);
    if !input.errors.is_empty() {
        return None;
    }
    query_list(&input.tokens, viewport)
}

pub(crate) fn matches_query_list(tokens: &[Token], viewport: Viewport) -> Option<bool> {
    query_list(tokens, viewport)?.value()
}

fn query_list(tokens: &[Token], viewport: Viewport) -> Option<Outcome> {
    let mut result = Some(Outcome::Known(false));
    let mut start = 0;
    let mut depth = 0usize;
    for i in 0..=tokens.len() {
        match tokens.get(i).map(|t| &t.kind) {
            Some(TokenKind::OpenParen | TokenKind::Function(_)) => depth += 1,
            Some(TokenKind::CloseParen) => depth = depth.saturating_sub(1),
            None | Some(TokenKind::Comma) if i == tokens.len() || depth == 0 => {
                let mut query = Query {
                    tokens: &tokens[start..i],
                    viewport,
                };
                match query.parse() {
                    Some(Outcome::Known(true)) => return Some(Outcome::Known(true)),
                    Some(Outcome::Known(false)) => {}
                    Some(Outcome::DependsOnSize) => result = Some(Outcome::DependsOnSize),
                    None if result == Some(Outcome::Known(false)) => result = None,
                    None => {}
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    result
}

struct Query<'a> {
    tokens: &'a [Token],
    viewport: Viewport,
}

impl<'a> Query<'a> {
    fn peek(&mut self) -> Option<&'a TokenKind> {
        while matches!(
            self.tokens.first().map(|t| &t.kind),
            Some(TokenKind::Whitespace)
        ) {
            self.tokens = &self.tokens[1..];
        }
        Some(&self.tokens.first()?.kind)
    }

    fn take(&mut self) -> Option<&'a TokenKind> {
        let kind = self.peek()?;
        self.tokens = &self.tokens[1..];
        Some(kind)
    }

    fn keyword(&mut self, word: &str) -> bool {
        if matches!(self.peek(), Some(TokenKind::Ident(s)) if s.eq_ignore_ascii_case(word)) {
            self.tokens = &self.tokens[1..];
            true
        } else {
            false
        }
    }

    fn parse(&mut self) -> Option<Outcome> {
        let negate = self.keyword("not");
        let only = !negate && self.keyword("only");
        let result = if matches!(self.peek(), Some(TokenKind::Ident(_))) {
            let screen = self.keyword("screen") || self.keyword("all");
            if !screen && !self.keyword("print") {
                return None;
            }
            let mut result = Outcome::Known(screen);
            if self.keyword("and") {
                result = result.combine(self.condition(false, 0)?, true);
            }
            result
        } else if only {
            return None;
        } else if negate {
            self.parenthesized(0)?
        } else {
            self.condition(true, 0)?
        };
        self.peek()
            .is_none()
            .then(|| if negate { result.invert() } else { result })
    }

    // "and" and "or" cannot be mixed at the same nesting level.
    fn condition(&mut self, allow_or: bool, depth: usize) -> Option<Outcome> {
        if self.keyword("not") {
            return Some(self.parenthesized(depth)?.invert());
        }
        let mut result = self.parenthesized(depth)?;
        let and = self.keyword("and");
        if !and && !(allow_or && self.keyword("or")) {
            return Some(result);
        }
        loop {
            result = result.combine(self.parenthesized(depth)?, and);
            if !self.keyword(if and { "and" } else { "or" }) {
                return Some(result);
            }
        }
    }

    fn parenthesized(&mut self, depth: usize) -> Option<Outcome> {
        if depth >= 32 || !matches!(self.take()?, TokenKind::OpenParen) {
            return None;
        }
        let value = match self.peek()? {
            TokenKind::OpenParen => self.condition(true, depth + 1)?,
            TokenKind::Ident(name) if name.eq_ignore_ascii_case("not") => {
                self.condition(true, depth + 1)?
            }
            _ => self.feature()?,
        };
        matches!(self.take()?, TokenKind::CloseParen).then_some(value)
    }

    fn feature(&mut self) -> Option<Outcome> {
        if let TokenKind::Ident(name) = self.peek()? {
            self.take()?;
            let name = name.to_ascii_lowercase();
            return match self.peek()? {
                TokenKind::CloseParen => match name.as_str() {
                    "width" | "height" => {
                        self.compare(&name, Comparison::Greater(false), Measure::Length(0.0))
                    }
                    "orientation" | "resolution" | "device-pixel-ratio" => {
                        Some(Outcome::Known(true))
                    }
                    _ => desktop_feature(&name, None),
                },
                TokenKind::Colon => {
                    self.take()?;
                    self.named_value(&name)
                }
                _ => {
                    let op = self.operator()?;
                    let value = self.measure()?;
                    self.compare(&name, op, value)
                }
            };
        }

        // A value on the left allows either one comparison or a two-sided
        // range. Both comparisons in a range must point in the same direction.
        let left = self.measure()?;
        let op = self.operator()?;
        let TokenKind::Ident(axis) = self.take()? else {
            return None;
        };
        let axis = axis.to_ascii_lowercase();
        let lower = self.compare(&axis, op.reverse(), left)?;
        if matches!(self.peek()?, TokenKind::CloseParen) {
            return Some(lower);
        }
        let other = self.operator()?;
        if !matches!(
            (op, other),
            (Comparison::Less(_), Comparison::Less(_))
                | (Comparison::Greater(_), Comparison::Greater(_))
        ) {
            return None;
        }
        let right = self.measure()?;
        Some(lower.combine(self.compare(&axis, other, right)?, true))
    }

    fn named_value(&mut self, name: &str) -> Option<Outcome> {
        if let TokenKind::Ident(word) = self.peek()? {
            self.take()?;
            let word = word.to_ascii_lowercase();
            if name == "orientation" {
                let portrait = match word.as_str() {
                    "portrait" => true,
                    "landscape" => false,
                    _ => return None,
                };
                return Some(self.viewport.map_or(Outcome::DependsOnSize, |(w, h)| {
                    Outcome::Known((h >= w) == portrait)
                }));
            }
            return desktop_feature(name, Some(&word));
        }
        let name = match name {
            "-moz-min-device-pixel-ratio" | "-webkit-min-device-pixel-ratio" => {
                "min-device-pixel-ratio"
            }
            "-moz-max-device-pixel-ratio" | "-webkit-max-device-pixel-ratio" => {
                "max-device-pixel-ratio"
            }
            "-moz-device-pixel-ratio" | "-webkit-device-pixel-ratio" => "device-pixel-ratio",
            _ => name,
        };
        let (axis, op) = if let Some(axis) = name.strip_prefix("min-") {
            (axis, Comparison::Greater(true))
        } else if let Some(axis) = name.strip_prefix("max-") {
            (axis, Comparison::Less(true))
        } else {
            (name, Comparison::Equal)
        };
        let value = self.measure()?;
        self.compare(axis, op, value)
    }

    fn measure(&mut self) -> Option<Measure> {
        if matches!(self.peek()?, TokenKind::Function(f) if f.eq_ignore_ascii_case("calc")) {
            let end = crate::parser::find_matching_close_paren(self.tokens, 0)?;
            let px = calc::length_px(&self.tokens[1..end])?;
            self.tokens = &self.tokens[end + 1..];
            return Some(Measure::Length(px));
        }
        let token = self.take()?;
        match token {
            TokenKind::Number(n) => {
                let value = n.parse::<f64>().ok()?;
                value.is_finite().then_some(Measure::Number(value))
            }
            TokenKind::Dimension { number, unit } => {
                let scale = match unit.to_ascii_lowercase().as_str() {
                    "dpi" => 1.0 / 96.0,
                    "dpcm" => 2.54 / 96.0,
                    "dppx" | "x" => 1.0,
                    _ => return length(token).map(Measure::Length),
                };
                let dppx = number.parse::<f64>().ok()? * scale;
                dppx.is_finite().then_some(Measure::Resolution(dppx))
            }
            _ => None,
        }
    }

    fn operator(&mut self) -> Option<Comparison> {
        let TokenKind::Delim(op @ ('<' | '>' | '=')) = self.take()? else {
            return None;
        };
        if *op == '=' {
            return Some(Comparison::Equal);
        }
        // The two delimiters must not be separated by a whitespace token.
        let inclusive = matches!(
            self.tokens.first().map(|t| &t.kind),
            Some(TokenKind::Delim('='))
        );
        if inclusive {
            self.tokens = &self.tokens[1..];
        }
        Some(if *op == '<' {
            Comparison::Less(inclusive)
        } else {
            Comparison::Greater(inclusive)
        })
    }

    fn compare(&self, axis: &str, op: Comparison, measure: Measure) -> Option<Outcome> {
        // The native renderer maps one CSS pixel to one output pixel.
        let (actual, value) = match (axis, measure) {
            ("resolution", Measure::Resolution(dppx))
            | ("device-pixel-ratio", Measure::Number(dppx)) => (1.0, dppx),
            ("width" | "height", Measure::Length(_) | Measure::Number(0.0)) => {
                let Some((w, h)) = self.viewport else {
                    return Some(Outcome::DependsOnSize);
                };
                let px = if let Measure::Length(px) = measure {
                    px
                } else {
                    0.0
                };
                (f64::from(if axis == "width" { w } else { h }), px)
            }
            _ => return None,
        };
        Some(Outcome::Known(match op {
            Comparison::Less(inclusive) => actual < value || (inclusive && actual == value),
            Comparison::Greater(inclusive) => actual > value || (inclusive && actual == value),
            Comparison::Equal => actual == value,
        }))
    }
}

#[derive(Clone, Copy)]
enum Measure {
    Number(f64),
    Length(f64),
    Resolution(f64),
}

#[derive(Clone, Copy)]
enum Comparison {
    Less(bool),
    Greater(bool),
    Equal,
}

impl Comparison {
    fn reverse(self) -> Self {
        match self {
            Self::Less(inclusive) => Self::Greater(inclusive),
            Self::Greater(inclusive) => Self::Less(inclusive),
            Self::Equal => Self::Equal,
        }
    }
}

fn length(token: &TokenKind) -> Option<f64> {
    let px = match token {
        TokenKind::Dimension { number, unit } => {
            // Media queries use initial font metrics, independent of the page cascade.
            let scale = match unit.to_ascii_lowercase().as_str() {
                "px" => 1.0,
                "em" | "rem" => f64::from(INITIAL_FONT_SIZE_PX),
                _ => return None,
            };
            number.parse::<f64>().ok()? * scale
        }
        _ => return None,
    };
    px.is_finite().then_some(px)
}

// OPBrowser's current screen profile is a light desktop with a mouse.
// These are engine defaults. We do not query or expose OS preferences here.
fn desktop_feature(name: &str, value: Option<&str>) -> Option<Outcome> {
    let (active, supported): (&str, &[&str]) = match name {
        "hover" | "any-hover" => ("hover", &["none", "hover"]),
        "pointer" | "any-pointer" => ("fine", &["none", "fine", "coarse"]),
        "prefers-color-scheme" => ("light", &["light", "dark"]),
        "prefers-reduced-motion" => ("no-preference", &["no-preference", "reduce"]),
        "forced-colors" => ("none", &["none", "active"]),
        _ => return None,
    };
    Some(Outcome::Known(match value {
        Some(word) if supported.contains(&word) => word == active,
        Some(_) => return None,
        None => !matches!(active, "none" | "no-preference"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse_stylesheet, parse_stylesheet_at_viewport};

    fn evaluate(condition: &str, width: i32) -> Option<bool> {
        matches_attribute(condition, Some((width, 600)))
    }

    #[test]
    fn fractional_thresholds_and_initial_font_units_keep_exact_boundaries() {
        for (query, expected) in [
            ("(width>=768px)", [false, true, true]),
            ("(width<=767.98px)", [true, false, false]),
            ("(48em = width)", [false, true, false]),
            ("(WIDTH:48REM)", [false, true, false]),
            ("(48em < width)", [false, false, true]),
            ("(MAX-WIDTH:768PX)", [true, true, false]),
            (
                "(min-width:48rem) and (height = 37.5em)",
                [false, true, true],
            ),
        ] {
            assert_eq!(
                [767, 768, 769].map(|w| evaluate(query, w)),
                expected.map(Some),
                "{query}"
            );
        }
        assert_eq!(evaluate("(width:0.0)", 0), Some(true));
        assert_eq!(evaluate("(width)", 0), Some(false));
        assert_eq!(evaluate("(width > -1px)", 0), Some(true));
    }

    #[test]
    fn ranges_support_both_directions_and_mixed_inclusivity() {
        for query in ["(32rem <= width < 48em)", "(768px > width >= 512px)"] {
            assert_eq!(
                [511, 512, 767, 768].map(|w| evaluate(query, w)),
                [false, true, true, false].map(Some),
                "{query}"
            );
        }
        assert_eq!(evaluate("(600px <= height <= 600px)", 500), Some(true));
        assert_eq!(evaluate("(601px > height > 600px)", 500), Some(false));
        assert_eq!(evaluate("(orientation:portrait)", 600), Some(true));
        assert_eq!(evaluate("(orientation:landscape)", 600), Some(false));
    }

    #[test]
    fn calc_lengths_work_on_either_side_and_inside_ranges() {
        let query = "(width < calc(1rem * 2 + 15rem + 2rem + 31rem))";
        assert_eq!(evaluate(query, 799), Some(true));
        assert_eq!(evaluate(query, 800), Some(false));
        let query = "(calc(50em) <= width < calc(1rem * 2 + (15rem + 2rem) * 2 + 31rem))";
        assert_eq!(evaluate(query, 800), Some(true));
        assert_eq!(evaluate(query, 1072), Some(false));
        assert_eq!(evaluate("(min-width:calc(50em - 1px))", 799), Some(true));
        assert_eq!(evaluate("(width >= calc(1em / 0))", 800), None);
    }

    #[test]
    fn resolution_uses_one_output_pixel_per_css_pixel() {
        for q in [
            "(resolution:96dpi)",
            "(1dppx <= resolution < 2x)",
            "(max-resolution:38dpcm)",
            "(-webkit-min-device-pixel-ratio:1)",
        ] {
            assert_eq!(evaluate(q, 900), Some(true), "{q}");
        }
        let high_density = "only screen and (-moz-min-device-pixel-ratio:2),
            only screen and (min-device-pixel-ratio:2),
            only screen and (resolution>=192dpi),only screen and (resolution>=2x)";
        assert_eq!(evaluate(high_density, 900), Some(false));
        assert!(!media_may_match_screen(high_density));
        for q in [
            "(resolution: 1px)",
            "(width < 2dppx)",
            "(resolution>=2)",
            "(device-pixel-ratio: 1em)",
            "(1em < resolution < 2x)",
        ] {
            assert_eq!(evaluate(q, 900), None, "{q}");
        }
    }

    #[test]
    fn desktop_features_distinguish_false_from_unsupported_values() {
        for query in [
            "(hover:hover) and (pointer:fine)",
            "(any-hover) and (any-pointer:fine)",
            "screen and (prefers-reduced-motion:no-preference)",
            "(prefers-color-scheme:light) and (forced-colors:none)",
            "not (prefers-reduced-motion)",
        ] {
            assert_eq!(evaluate(query, 800), Some(true), "{query}");
        }
        for query in [
            "(pointer:coarse)",
            "(hover:none)",
            "(forced-colors:active)",
            "(prefers-reduced-motion:reduce)",
            "(prefers-color-scheme:dark)",
        ] {
            assert_eq!(evaluate(query, 800), Some(false), "{query}");
        }
        assert_eq!(evaluate("not (hover:maybe)", 800), None);
        assert_eq!(evaluate("(pointer>fine)", 800), None);
    }

    #[test]
    fn nested_and_or_not_keep_media_type_and_list_scope() {
        let q = "only screen and ((width < 400px) or (width >= 48em)) and (height)";
        assert_eq!(
            [399, 400, 767, 768].map(|w| evaluate(q, w)),
            [true, false, false, true].map(Some)
        );
        assert_eq!(evaluate("not screen and (width<768px)", 768), Some(true));
        assert_eq!(evaluate("not (width <= 769px)", 769), Some(false));
        assert_eq!(
            evaluate("(width=1px) or (not (orientation:portrait))", 768),
            Some(true)
        );
        assert_eq!(
            evaluate("print, (unknown:foo), (width>=768px)", 768),
            Some(true)
        );
    }

    #[test]
    fn invalid_or_unbounded_conditions_cannot_activate_a_rule_under_not() {
        for condition in [
            "(width < = 768px)",
            "(width=>768px)",
            "(width==768px)",
            "(width < 10)",
            "(width:1e400px)",
            "(width > 5%)",
            "(100px < width > 200px)",
            "(100px = width = 100px)",
            "(width <= height)",
            "(min-width >= 1px)",
            "(width: 10px extra)",
            "(width: calc(3px + 1))",
            "(width >= 10px",
            "(unsupported-feature:yes)",
        ] {
            let query = format!("not {condition}");
            assert_eq!(evaluate(&query, 800), None, "{query}");
            assert!(!media_may_match_screen(&query), "{query}");
        }
        for query in [
            "not",
            "only",
            "only (width)",
            "screen (width)",
            "screen and",
            "(width) (height)",
            "(width) or (height) and (hover)",
            "screen and (width) or (height)",
        ] {
            assert_eq!(evaluate(query, 800), None, "{query}");
        }
        let deep = format!("{}width{}", "(".repeat(1024), ")".repeat(1024));
        assert_eq!(evaluate(&deep, 800), None);
    }

    #[test]
    fn absent_viewport_defers_only_potentially_active_sheets() {
        for value in [
            "",
            "screen",
            "print, (width>=48rem)",
            "not (width < 48em)",
            "not screen and (width >= 500px)",
            "(width < 10px) and (pointer:fine)",
        ] {
            assert!(media_may_match_screen(value), "{value}");
        }
        for value in [
            "print",
            "print and (width)",
            "(width) and (hover:none)",
            "not screen",
            "(unknown:foo)",
        ] {
            assert!(!media_may_match_screen(value), "{value}");
        }
        assert!(media_matches_screen("screen and (width>=48em)", 768, 600));
        assert!(!media_matches_screen("screen and (width>=48em)", 767, 600));
        assert_eq!(matches_attribute("(width>=48em)", None), None);
    }

    #[test]
    fn query_rules_share_attributes_semantics_and_keep_cascade_order() {
        let css = "@media (width>=48rem) { a{color:red} }
            @media screen and (hover:hover) { @media (width<768px){a{color:blue}} }
            @media not (width=>700px) {a{color:green}}
            @media (width>=1px) {a{display:block}}";
        let without_size = parse_stylesheet(css);
        assert!(without_size.value.rules.is_empty());
        for width in [767, 768] {
            let sheet = parse_stylesheet_at_viewport(css, width, 600);
            assert_eq!(sheet.errors.len(), 1);
            assert_eq!(sheet.value.rules.len(), 2);
            assert_eq!(sheet.value.rules[0].declarations[0].name, "color");
            assert_eq!(sheet.value.rules[1].declarations[0].name, "display");
        }
    }
}
