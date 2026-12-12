//! Logical margin edges in the horizontal writing mode. Retain the earlier
//! inline-axis extension for flex and grid layouts used on the web.
use super::{
    BoxSide, Direction, Specified, TokenKind, global_keyword, significant_tokens, single_ident,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MarginTrim {
    pub block_start: bool,
    pub block_end: bool,
    pub inline_start: bool,
    pub inline_end: bool,
}

impl MarginTrim {
    pub const NONE: Self = Self {
        block_start: false,
        block_end: false,
        inline_start: false,
        inline_end: false,
    };
}

pub(super) fn logical_names(
    side: BoxSide,
    direction: Direction,
) -> (&'static str, &'static str, bool) {
    match (side, direction) {
        (BoxSide::Top, _) => ("margin-block", "margin-block-start", true),
        (BoxSide::Bottom, _) => ("margin-block", "margin-block-end", false),
        (BoxSide::Left, Direction::Ltr) | (BoxSide::Right, Direction::Rtl) => {
            ("margin-inline", "margin-inline-start", true)
        }
        _ => ("margin-inline", "margin-inline-end", false),
    }
}

pub(super) fn parse_trim(tokens: &[TokenKind]) -> Option<Specified<MarginTrim>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| MarginTrim::NONE));
    }
    if single_ident(tokens).is_some_and(|s| s.eq_ignore_ascii_case("none")) {
        return Some(Specified::Value(MarginTrim::NONE));
    }
    let mut edges = MarginTrim::NONE;
    for token in significant_tokens(tokens) {
        let TokenKind::Ident(keyword) = token else {
            return None;
        };
        match keyword.to_ascii_lowercase().as_str() {
            "block" if !edges.block_start && !edges.block_end => {
                edges.block_start = true;
                edges.block_end = true;
            }
            "inline" if !edges.inline_start && !edges.inline_end => {
                edges.inline_start = true;
                edges.inline_end = true;
            }
            "block-start" if !edges.block_start => edges.block_start = true,
            "block-end" if !edges.block_end => edges.block_end = true,
            "inline-start" if !edges.inline_start => edges.inline_start = true,
            "inline-end" if !edges.inline_end => edges.inline_end = true,
            _ => return None,
        }
    }
    (edges != MarginTrim::NONE).then_some(Specified::Value(edges))
}
