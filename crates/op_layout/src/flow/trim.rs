//! Trim the margins adjoining a container edge, preserving the original
//! computed values. Alignment and gaps do not change which edges adjoin it.
use super::{Direction, FlexAxis, FlexItem, MarginEdges, MarginValue, Style, resolve_margin};

/// Physical low and high sides along one axis.
#[derive(Clone, Copy, Default)]
pub(super) struct Sides {
    pub low: bool,
    pub high: bool,
}

impl Sides {
    pub fn for_axis(style: Style, axis: FlexAxis) -> Self {
        let trim = style.margin_trim;
        match axis {
            FlexAxis::Vertical => Self {
                low: trim.block_start,
                high: trim.block_end,
            },
            FlexAxis::Horizontal if style.direction == Direction::Rtl => Self {
                low: trim.inline_end,
                high: trim.inline_start,
            },
            FlexAxis::Horizontal => Self {
                low: trim.inline_start,
                high: trim.inline_end,
            },
        }
    }

    /// The order-modified first item (or line) is at the high edge when
    /// direction, flex-direction or wrap-reverse inverts the axis.
    pub fn at(self, reverse: bool, index: usize, count: usize) -> Self {
        let first = index == 0;
        let last = index + 1 == count;
        Self {
            low: self.low && if reverse { last } else { first },
            high: self.high && if reverse { first } else { last },
        }
    }

    pub fn clear(self, margins: &mut MarginEdges, axis: FlexAxis) {
        let (low, high) = match axis {
            FlexAxis::Horizontal => (&mut margins.left, &mut margins.right),
            FlexAxis::Vertical => (&mut margins.top, &mut margins.bottom),
        };
        if self.low {
            *low = MarginValue::ZERO
        }
        if self.high {
            *high = MarginValue::ZERO
        }
    }

    fn amount(self, item: &FlexItem<'_>, axis: FlexAxis, basis: i32) -> (i32, i32) {
        if item.node.is_none() || (!self.low && !self.high) {
            return (0, 0);
        }
        let m = item.style.margin;
        let (low, high) = axis.orient((m.left, m.right), (m.top, m.bottom)).0;
        let leading = if self.low {
            resolve_margin(low, basis).unwrap_or(0)
        } else {
            0
        };
        let trailing = if self.high {
            resolve_margin(high, basis).unwrap_or(0)
        } else {
            0
        };
        (leading, leading.saturating_add(trailing))
    }

    /// During line collection the candidate may become the line's final
    /// item. Only discount its end margin while testing whether it fits.
    pub fn contribution(self, item: &FlexItem<'_>, axis: FlexAxis, basis: i32) -> i32 {
        item.hypothetical_size(axis)
            .saturating_sub(self.amount(item, axis, basis).1)
            .max(0)
    }
}

impl FlexItem<'_> {
    pub(super) fn trim_margins(&mut self, main: FlexAxis, along: Sides, across: Sides, basis: i32) {
        if self.node.is_none() {
            return;
        }
        let (x, y) = main.orient(along, across);
        let (dx, w) = x.amount(self, FlexAxis::Horizontal, basis);
        let (dy, h) = y.amount(self, FlexAxis::Vertical, basis);
        x.clear(&mut self.style.margin, FlexAxis::Horizontal);
        y.clear(&mut self.style.margin, FlexAxis::Vertical);
        self.atomic.width = self.atomic.width.saturating_sub(w).max(0);
        self.atomic.height = self.atomic.height.saturating_sub(h).max(0);
        if self.auto_minimum > 0 {
            self.auto_minimum = self.auto_minimum.saturating_sub(main.orient(w, h).0).max(0);
        }
        if dx == 0 && dy == 0 {
            return;
        }
        // Rebase the whole fragment without recursively laying out a nested
        // flexbox a second time. Reflows use the trimmed local margin values.
        self.atomic.translate(-dx, -dy);
        for pending in &mut self.positioned {
            pending.translate(-dx, -dy);
        }
        if let Some(b) = &mut self.atomic.baselines {
            b.first = b.first.saturating_sub(dy);
            b.last = b.last.saturating_sub(dy);
        }
    }
}

/// Account for outer margins during shrink-to-fit without storing the whole
/// item list. Equal order values keep tree order, including anonymous items.
pub(super) struct Intrinsic {
    sides: Sides,
    row: bool,
    wrap: bool,
    reversed: bool,
    first: Option<(i32, i32)>,
    last: Option<(i32, i32)>,
}

impl Intrinsic {
    pub fn new(style: Style, row: bool) -> Self {
        Self {
            sides: Sides::for_axis(style, FlexAxis::Horizontal),
            row,
            wrap: style.flex_wrap != super::FlexWrap::NoWrap,
            reversed: (style.flex_direction == super::FlexDirection::RowReverse)
                ^ (style.direction == Direction::Rtl),
            first: None,
            last: None,
        }
    }

    pub fn include(&mut self, sizes: (i32, i32), order: i32, margin: MarginEdges) -> (i32, i32) {
        if !self.sides.low && !self.sides.high {
            return sizes;
        }
        let left = if self.sides.low {
            resolve_margin(margin.left, 0).unwrap_or(0)
        } else {
            0
        };
        let right = if self.sides.high {
            resolve_margin(margin.right, 0).unwrap_or(0)
        } else {
            0
        };
        let both = left.saturating_add(right);
        let minimum = sizes.0.saturating_sub(both).max(0);
        if !self.row {
            return (minimum, sizes.1.saturating_sub(both).max(0));
        }
        if self.first.is_none_or(|(n, _)| order < n) {
            self.first = Some((order, if self.reversed { right } else { left }));
        }
        if self.last.is_none_or(|(n, _)| order >= n) {
            self.last = Some((order, if self.reversed { left } else { right }));
        }
        (if self.wrap { minimum } else { sizes.0 }, sizes.1)
    }

    pub fn finish(self, min: i32, max: i32) -> (i32, i32) {
        let edges = self
            .first
            .map_or(0, |(_, n)| n)
            .saturating_add(self.last.map_or(0, |(_, n)| n));
        let min = if self.wrap {
            min
        } else {
            min.saturating_sub(edges).max(0)
        };
        (min, max.saturating_sub(edges).max(min))
    }
}
