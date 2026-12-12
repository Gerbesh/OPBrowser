//! Explicit grid columns with bounded repeat() expansion and row auto-placement.
use super::{
    LengthPercentage, MatchedDeclaration, Specified, TokenKind, find_function_end, global_keyword,
    parse_length_percentage_token, parse_number, resolve_non_inherited, significant_tokens,
    single_ident, single_significant_token, winning_value,
};
use std::sync::Arc;

const MAX_COLUMNS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GridTrack {
    Length(LengthPercentage),
    Fr(f32),
    MinContent,
    MaxContent,
    Auto,
    MinMax(LengthPercentage, f32),
}

/// Store the computed columns even when another property requires fallback.
/// A child can inherit just the columns without inheriting the placement mode.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Template {
    tracks: Option<Arc<[GridTrack]>>,
    explicit_rows: bool,
    named_areas: bool,
    column_or_dense: bool,
}

impl Template {
    pub(super) fn columns(&self) -> Option<&[GridTrack]> {
        if self.explicit_rows || self.named_areas || self.column_or_dense {
            return None;
        }
        self.tracks.as_deref()
    }

    pub(super) fn compute(
        declarations: &[MatchedDeclaration],
        font_px: f32,
        parent: Option<&Self>,
    ) -> Self {
        let tracks = winning_value(declarations, "grid-template-columns", |tokens| {
            parse_columns(tokens, font_px)
        })
        .and_then(|(_, value)| match value {
            Specified::Value(tracks) if !tracks.is_empty() => Some(Arc::from(tracks)),
            Specified::Inherit => parent.and_then(|p| p.tracks.clone()),
            _ => None,
        });
        let flag = |property,
                    parse: fn(&[TokenKind]) -> Option<Specified<bool>>,
                    get: fn(&Self) -> bool| {
            winning_value(declarations, property, parse)
                .is_some_and(|(_, value)| resolve_non_inherited(value, parent.map(get), false))
        };
        Self {
            tracks,
            explicit_rows: flag("grid-template-rows", parse_rows, |p| p.explicit_rows),
            named_areas: flag("grid-template-areas", parse_areas, |p| p.named_areas),
            column_or_dense: flag("grid-auto-flow", parse_flow, |p| p.column_or_dense),
        }
    }
}

fn parse_columns(tokens: &[TokenKind], font_px: f32) -> Option<Specified<Vec<GridTrack>>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| Vec::new()));
    }
    if single_ident(tokens).is_some_and(|word| word.eq_ignore_ascii_case("none")) {
        return Some(Specified::Value(Vec::new()));
    }
    let mut tracks = Vec::new();
    append_tracks(tokens, font_px, &mut tracks, true)?;
    Some(Specified::Value(tracks))
}

fn append_tracks(
    tokens: &[TokenKind],
    font_px: f32,
    tracks: &mut Vec<GridTrack>,
    allow_repeat: bool,
) -> Option<()> {
    let initial = tracks.len();
    let mut index = 0;
    while let Some(token) = tokens.get(index) {
        if matches!(token, TokenKind::Whitespace) {
            index += 1;
            continue;
        }
        if tracks.len() == MAX_COLUMNS {
            return None;
        }
        if let TokenKind::Function(name) = token {
            let end = find_function_end(tokens, index)?;
            let arguments = &tokens[index + 1..end];
            let comma = arguments.iter().position(|t| *t == TokenKind::Comma)?;
            let first = single_significant_token(&arguments[..comma])?;
            let rest = &arguments[comma + 1..];
            if name.eq_ignore_ascii_case("minmax") {
                let min = parse_length_percentage_token(first, font_px, false, true)?;
                let fr = fraction(single_significant_token(rest)?)?;
                tracks.push(GridTrack::MinMax(min, fr));
            } else if allow_repeat && name.eq_ignore_ascii_case("repeat") {
                let TokenKind::Number(number) = first else {
                    return None;
                };
                let count = number.parse::<usize>().ok()?;
                let start = tracks.len();
                if count == 0 || count > MAX_COLUMNS - start {
                    return None;
                }
                // A fixed repeat list cannot contain another repeat().
                append_tracks(rest, font_px, tracks, false)?;
                let end = tracks.len();
                if end - start > (MAX_COLUMNS - start) / count {
                    return None;
                }
                for _ in 1..count {
                    tracks.extend_from_within(start..end);
                }
            } else {
                return None;
            }
            index = end + 1;
            continue;
        }
        let track = match token {
            TokenKind::Ident(word) if word.eq_ignore_ascii_case("min-content") => {
                GridTrack::MinContent
            }
            TokenKind::Ident(word) if word.eq_ignore_ascii_case("max-content") => {
                GridTrack::MaxContent
            }
            TokenKind::Ident(word) if word.eq_ignore_ascii_case("auto") => GridTrack::Auto,
            TokenKind::Dimension { unit, .. } if unit.eq_ignore_ascii_case("fr") => {
                GridTrack::Fr(fraction(token)?)
            }
            _ => GridTrack::Length(parse_length_percentage_token(token, font_px, false, true)?),
        };
        tracks.push(track);
        index += 1;
    }
    (tracks.len() > initial).then_some(())
}

fn fraction(token: &TokenKind) -> Option<f32> {
    let TokenKind::Dimension { number, unit } = token else {
        return None;
    };
    let fr = parse_number(number)?;
    (unit.eq_ignore_ascii_case("fr") && fr >= 0.0).then_some(fr)
}

/// Accept integer line pairs and auto, retaining only full-row spans.
pub(super) fn parse_column(tokens: &[TokenKind]) -> Option<Specified<bool>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| false));
    }
    let line = |token: &TokenKind| match token {
        TokenKind::Number(number) => number.parse::<i32>().ok().filter(|n| *n != 0),
        TokenKind::Ident(word) if word.eq_ignore_ascii_case("auto") => Some(0),
        _ => None,
    };
    let mut values = significant_tokens(tokens);
    let start = line(values.next()?)?;
    let end = match values.next() {
        None => 0,
        Some(TokenKind::Delim('/')) => line(values.next()?)?,
        _ => return None,
    };
    values
        .next()
        .is_none()
        .then_some(Specified::Value(start == 1 && end == -1))
}

fn parse_rows(tokens: &[TokenKind]) -> Option<Specified<bool>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| false));
    }
    significant_tokens(tokens).next()?;
    Some(Specified::Value(
        !single_ident(tokens).is_some_and(|word| word.eq_ignore_ascii_case("none")),
    ))
}

fn parse_areas(tokens: &[TokenKind]) -> Option<Specified<bool>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| false));
    }
    if single_ident(tokens).is_some_and(|word| word.eq_ignore_ascii_case("none")) {
        return Some(Specified::Value(false));
    }
    let mut named = false;
    for token in significant_tokens(tokens) {
        let TokenKind::String(row) = token else {
            return None;
        };
        named |= row.chars().any(|c| !c.is_ascii_whitespace() && c != '.');
    }
    Some(Specified::Value(named))
}

fn parse_flow(tokens: &[TokenKind]) -> Option<Specified<bool>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| false));
    }
    let mut column = None;
    let mut dense = false;
    for token in significant_tokens(tokens) {
        let TokenKind::Ident(word) = token else {
            return None;
        };
        match word.to_ascii_lowercase().as_str() {
            "row" if column.is_none() => column = Some(false),
            "column" if column.is_none() => column = Some(true),
            "dense" if !dense => dense = true,
            _ => return None,
        }
    }
    (dense || column.is_some()).then_some(Specified::Value(dense || column == Some(true)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(css: &str) -> Option<Specified<Vec<GridTrack>>> {
        let tokens: Vec<_> = crate::tokenize(css)
            .tokens
            .into_iter()
            .map(|t| t.kind)
            .collect();
        parse_columns(&tokens, 16.0)
    }

    #[test]
    fn grid_repeat_enforces_the_total_bound_and_rejects_malformed_lists() {
        assert_eq!(
            columns("repeat(16, 1fr 1fr)"),
            Some(Specified::Value(vec![GridTrack::Fr(1.0); 32]))
        );
        for invalid in [
            "",
            "none 1fr",
            "1fr, 2fr",
            "1",
            "-1fr",
            "-10%",
            "1e90fr",
            "minmax(1fr,2fr)",
            "minmax(-1px,1fr)",
            "minmax(0,2px)",
            "minmax(0,1fr,2fr)",
            "repeat(0,1fr)",
            "repeat(1.5,1fr)",
            "repeat(2,)",
            "repeat(2,repeat(2,1fr))",
            "repeat(33,1fr)",
            "1fr repeat(16, auto 1fr)",
            "repeat(999999999999999999999,auto)",
        ] {
            assert_eq!(columns(invalid), None, "{invalid}");
        }
        assert_eq!(columns(&"1fr ".repeat(33)), None);
    }
}
