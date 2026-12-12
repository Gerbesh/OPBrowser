use super::{
    BoxDecoration, ClickRegion, DecorationBorder, DecorationPaintLayer, FontStyle, FontWeight,
    ImageBox, LayoutItem, LinkSpan, OverflowOutput, TextBox, TextColor, TextDecoration,
    TextMeasurer, TextMetrics,
};
use op_css::{Direction, PseudoElement, TextAlign, TextTransform, VerticalAlign, WhiteSpace};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct InlineBoxStyle {
    pub node: op_dom::NodeId,
    pub pseudo: Option<PseudoElement>,
    pub direction: Direction,
    pub font_size: i32,
    pub weight: FontWeight,
    pub font_style: FontStyle,
    pub positioned: bool,
    pub paint_key: Option<super::PaintKey>,
    pub offset_x: i32,
    pub offset_y: i32,
    pub margin_right: i32,
    pub margin_left: i32,
    pub padding_top: i32,
    pub padding_right: i32,
    pub padding_bottom: i32,
    pub padding_left: i32,
    pub background: TextColor,
    pub inherited_color: TextColor,
    pub background_currentcolor: bool,
    pub border_currentcolor: [bool; 4],
    pub border_top: DecorationBorder,
    pub border_right: DecorationBorder,
    pub border_bottom: DecorationBorder,
    pub border_left: DecorationBorder,
}

impl InlineBoxStyle {
    pub(super) fn left_extra(self) -> i32 {
        self.border_left.width.saturating_add(self.padding_left)
    }

    pub(super) fn right_extra(self) -> i32 {
        self.padding_right.saturating_add(self.border_right.width)
    }

    pub(super) fn left_advance(self) -> i32 {
        self.margin_left.saturating_add(self.left_extra())
    }

    pub(super) fn right_advance(self) -> i32 {
        self.right_extra().saturating_add(self.margin_right)
    }

    pub(super) fn horizontal_advance(self) -> i32 {
        self.left_advance().saturating_add(self.right_advance())
    }

    pub(super) fn top_extra(self) -> i32 {
        self.border_top.width.saturating_add(self.padding_top)
    }

    pub(super) fn bottom_extra(self) -> i32 {
        self.padding_bottom.saturating_add(self.border_bottom.width)
    }

    pub(super) fn reserves_empty_fragment(self) -> bool {
        self.margin_left != 0
            || self.margin_right != 0
            || self.padding_top > 0
            || self.padding_right > 0
            || self.padding_bottom > 0
            || self.padding_left > 0
            || self.border_top.width > 0
            || self.border_right.width > 0
            || self.border_bottom.width > 0
            || self.border_left.width > 0
    }
}

#[derive(Default)]
pub(super) struct InlineBoxes {
    nodes: Vec<InlineBoxNode>,
}

struct InlineBoxNode {
    style: InlineBoxStyle,
    parent: Option<usize>,
    continuation: Option<usize>,
    is_continuation: bool,
    had_visible_content_before: bool,
    depth: usize,
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

impl InlineBoxes {
    pub(super) fn push(&mut self, style: InlineBoxStyle, parent: Option<usize>) -> usize {
        let id = self.nodes.len();
        self.nodes.push(InlineBoxNode {
            style,
            parent,
            continuation: None,
            is_continuation: false,
            had_visible_content_before: false,
            depth: parent.map_or(1, |id| self.nodes[id].depth + 1),
            left: self.left(parent).saturating_add(style.left_advance()),
            right: self.right(parent).saturating_add(style.right_advance()),
            top: self.top(parent).saturating_add(style.top_extra()),
            bottom: self.bottom(parent).saturating_add(style.bottom_extra()),
        });
        id
    }

    pub(super) fn style(&self, id: usize) -> InlineBoxStyle {
        self.nodes[id].style
    }
    pub(super) fn parent(&self, id: usize) -> Option<usize> {
        self.nodes[id].parent
    }

    /// The innermost positioned inline owns the paint of its ordinary descendants.
    /// A nested absolute/fixed output retains its own key when merged into this line.
    pub(super) fn paint_key(&self, mut id: Option<usize>) -> Option<super::PaintKey> {
        while let Some(current) = id {
            let node = &self.nodes[current];
            if let Some(key) = node.style.paint_key {
                return Some(key);
            }
            id = node.parent;
        }
        None
    }

    pub(super) fn positioned_ancestor(&self, mut id: Option<usize>) -> Option<op_dom::NodeId> {
        while let Some(current) = id {
            let style = self.style(current);
            if style.positioned {
                return Some(style.node);
            }
            id = self.parent(current);
        }
        None
    }

    fn visual_offset(&self, mut id: Option<usize>) -> (i32, i32) {
        let (mut dx, mut dy) = (0i32, 0i32);
        while let Some(current) = id {
            let style = self.style(current);
            dx = dx.saturating_add(style.offset_x);
            dy = dy.saturating_add(style.offset_y);
            id = self.parent(current);
        }
        (dx, dy)
    }

    fn current_id(&self, mut id: usize) -> usize {
        while let Some(next) = self.nodes[id].continuation {
            id = next;
        }
        id
    }

    pub(super) fn current(&self, id: Option<usize>) -> Option<usize> {
        id.map(|id| self.current_id(id))
    }

    pub(super) fn is_continuation(&self, id: usize) -> bool {
        self.nodes[id].is_continuation
    }

    pub(super) fn had_visible_content_before(&self, id: usize) -> bool {
        self.nodes[id].had_visible_content_before
    }

    pub(super) fn contains(&self, leaf: Option<usize>, ancestor: usize) -> bool {
        let mut current = leaf;
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            current = self.parent(id);
        }
        false
    }

    pub(super) fn split(
        &mut self,
        id: Option<usize>,
        fragment_has_visible_content: bool,
    ) -> Option<usize> {
        let tail = self.current(id)?;
        let path = self.path(Some(tail));
        let mut continuation_parent = None;

        for old_id in path {
            let original = self.nodes[old_id].style;

            let mut ending = original;
            let mut continuing = original;
            match original.direction {
                Direction::Ltr => {
                    ending.margin_right = 0;
                    ending.padding_right = 0;
                    ending.border_right.width = 0;
                    continuing.margin_left = 0;
                    continuing.padding_left = 0;
                    continuing.border_left.width = 0;
                }
                Direction::Rtl => {
                    ending.margin_left = 0;
                    ending.padding_left = 0;
                    ending.border_left.width = 0;
                    continuing.margin_right = 0;
                    continuing.padding_right = 0;
                    continuing.border_right.width = 0;
                }
            }
            self.nodes[old_id].style = ending;
            let new_id = self.push(continuing, continuation_parent);
            self.nodes[new_id].is_continuation = true;
            self.nodes[new_id].had_visible_content_before =
                self.nodes[old_id].had_visible_content_before || fragment_has_visible_content;
            self.nodes[old_id].continuation = Some(new_id);
            continuation_parent = Some(new_id);
        }

        self.recompute_metrics();
        continuation_parent
    }

    fn recompute_metrics(&mut self) {
        for id in 0..self.nodes.len() {
            let parent = self.nodes[id].parent;
            let style = self.nodes[id].style;
            self.nodes[id].depth = parent.map_or(1, |parent| self.nodes[parent].depth + 1);
            self.nodes[id].left = parent
                .map_or(0, |parent| self.nodes[parent].left)
                .saturating_add(style.left_advance());
            self.nodes[id].right = parent
                .map_or(0, |parent| self.nodes[parent].right)
                .saturating_add(style.right_advance());
            self.nodes[id].top = parent
                .map_or(0, |parent| self.nodes[parent].top)
                .saturating_add(style.top_extra());
            self.nodes[id].bottom = parent
                .map_or(0, |parent| self.nodes[parent].bottom)
                .saturating_add(style.bottom_extra());
        }
    }

    pub(super) fn horizontal(&self, id: Option<usize>) -> i32 {
        self.left(id).saturating_add(self.right(id))
    }
    fn left(&self, id: Option<usize>) -> i32 {
        id.map_or(0, |id| self.nodes[id].left)
    }
    fn right(&self, id: Option<usize>) -> i32 {
        id.map_or(0, |id| self.nodes[id].right)
    }
    fn top(&self, id: Option<usize>) -> i32 {
        id.map_or(0, |id| self.nodes[id].top)
    }
    fn bottom(&self, id: Option<usize>) -> i32 {
        id.map_or(0, |id| self.nodes[id].bottom)
    }
    fn path(&self, mut id: Option<usize>) -> Vec<usize> {
        let mut path = Vec::new();
        while let Some(current) = id {
            path.push(current);
            id = self.parent(current);
        }
        path.reverse();
        path
    }
    fn transition(&self, mut from: Option<usize>, mut to: Option<usize>) -> i32 {
        let mut width: i32 = 0;
        let depth = |id: Option<usize>| id.map_or(0, |id| self.nodes[id].depth);
        while from != to {
            if depth(from) >= depth(to) {
                let id = from.expect("unequal stack has a source node");
                width = width.saturating_add(self.style(id).right_advance());
                from = self.parent(id);
            } else {
                let id = to.expect("unequal stack has a target node");
                width = width.saturating_add(self.style(id).left_advance());
                to = self.parent(id);
            }
        }
        width
    }
    fn contribution(&self, from: Option<usize>, to: Option<usize>, content: i32) -> i32 {
        content
            .saturating_add(self.transition(from, to))
            .saturating_add(self.right(to))
            .saturating_sub(self.right(from))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct InlineStyle {
    pub font_size: i32,
    pub line_height: i32,
    pub weight: FontWeight,
    pub font_style: FontStyle,
    pub decoration: TextDecoration,
    pub white_space: WhiteSpace,
    pub letter_spacing: i32,
    pub word_spacing: i32,
    pub text_transform: TextTransform,
    pub color: TextColor,
    pub visible: bool,
    pub boxes: Option<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct FirstLinePaint {
    pub base_color: TextColor,
    pub text_color: Option<TextColor>,
    pub background: Option<TextColor>,
}

#[derive(Clone, Copy)]
pub(super) struct InlineChar<'a> {
    pub ch: char,
    pub href: Option<&'a str>,
    pub origin: Option<op_dom::NodeId>,
    pub style: InlineStyle,
}

pub(super) struct InlineImage {
    pub node: Option<op_dom::NodeId>,
    pub width: i32,
    pub height: i32,
    pub image: Option<std::sync::Arc<op_image::RasterImage>>,
    pub href: Option<String>,
}

/// In-flow baseline coordinates in the same space as the line boxes.
/// A missing pair means that the box has no line to export.
#[derive(Clone, Copy)]
pub(super) struct LineBaselines {
    pub first: i32,
    pub last: i32,
}

impl LineBaselines {
    pub fn single(y: i32) -> Self {
        Self { first: y, last: y }
    }

    pub fn translated(self, dy: i32) -> Self {
        Self {
            first: self.first.saturating_add(dy),
            last: self.last.saturating_add(dy),
        }
    }

    pub fn append_to(self, target: &mut Option<Self>) {
        target.get_or_insert(self).last = self.last;
    }
}

pub(super) struct InlineAtomic {
    /// Whole control hit target, including the empty area beyond its glyphs.
    pub hit_node: Option<op_dom::NodeId>,
    /// Descendant DOM rectangles measured inside the atomic formatting context.
    pub hit_regions: Vec<ClickRegion>,
    pub overflow: OverflowOutput,
    pub width: i32,
    pub height: i32,
    pub baselines: Option<LineBaselines>,
    pub decorations: Vec<BoxDecoration>,
    pub text_boxes: Vec<TextBox>,
    pub image_boxes: Vec<ImageBox>,
    pub order: Vec<LayoutItem>,
}

impl InlineAtomic {
    pub fn translate(&mut self, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        self.overflow.translate(
            0..self.overflow.scopes.len(),
            0..self.overflow.containers.len(),
            dx,
            dy,
        );
        for hit in &mut self.hit_regions {
            hit.x = hit.x.saturating_add(dx);
            hit.y = hit.y.saturating_add(dy);
        }
        for decoration in &mut self.decorations {
            decoration.x = decoration.x.saturating_add(dx);
            decoration.y = decoration.y.saturating_add(dy);
        }
        for text in &mut self.text_boxes {
            text.x = text.x.saturating_add(dx);
            text.y = text.y.saturating_add(dy);
        }
        for image in &mut self.image_boxes {
            image.x = image.x.saturating_add(dx);
            image.y = image.y.saturating_add(dy);
        }
    }

    pub fn first_baseline(&self) -> i32 {
        self.baselines.map_or(self.height, |b| b.first)
    }

    pub fn last_baseline(&self) -> i32 {
        self.baselines.map_or(self.height, |b| b.last)
    }
}

#[derive(Clone, Copy)]
pub(super) struct PositionedStatic {
    pub marker: usize,
    pub x: i32,
    pub y: i32,
    pub ancestor: Option<op_dom::NodeId>,
}

#[derive(Clone, Copy)]
pub(super) struct InlineFragment {
    pub node: op_dom::NodeId,
    pub paint_key: Option<super::PaintKey>,
    pub direction: Direction,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub border_left: i32,
    pub border_right: i32,
    pub border_top: i32,
    pub border_bottom: i32,
}

pub(super) enum Item<'a> {
    Char(InlineChar<'a>),
    EmptyInline(InlineStyle),
    Image(InlineImage, InlineStyle, Option<InlineBoxStyle>),
    Atomic(InlineAtomic, InlineStyle, VerticalAlign),
    Positioned(usize, InlineStyle),
    Break,
}

enum BoxItem<'a> {
    Text {
        chars: Vec<InlineChar<'a>>,
        width: i32,
    },
    Image(InlineImage, InlineStyle, Option<InlineBoxStyle>),
    Atomic(InlineAtomic, InlineStyle, VerticalAlign),
    EmptyInline(InlineStyle),
    Positioned(usize, InlineStyle),
}

struct InlineHitSpan {
    start: usize,
    end: usize,
    node: op_dom::NodeId,
}

struct PreparedText {
    text: String,
    links: Vec<LinkSpan>,
    origin_spans: Vec<InlineHitSpan>,
    width: i32,
    style: InlineStyle,
    metrics: TextMetrics,
    ascent: i32,
    descent: i32,
}

enum PreparedBox {
    Text(PreparedText),
    Image(InlineImage, InlineStyle, Option<InlineBoxStyle>),
    Atomic(InlineAtomic, InlineStyle, VerticalAlign),
    Positioned(usize, InlineStyle),
}

pub(super) struct Lines<'a, 'm> {
    measurer: &'m mut dyn TextMeasurer,
    inline_boxes: &'m InlineBoxes,
    default_style: InlineStyle,
    text_align: TextAlign,
    x: i32,
    y: i32,
    width: i32,
    line_width: i32,
    boxes: Vec<BoxItem<'a>>,
    pending_space: Option<InlineChar<'a>>,
    pub decorations: Vec<BoxDecoration>,
    pub text_boxes: Vec<TextBox>,
    pub image_boxes: Vec<ImageBox>,
    pub order: Vec<LayoutItem>,
    pub positioned: Vec<PositionedStatic>,
    pub fragments: Vec<InlineFragment>,
    pub hit_regions: Vec<ClickRegion>,
    pub overflow: OverflowOutput,
    /// Baseline of the final line in local layout coordinates.
    pub baselines: Option<LineBaselines>,
    first_line_paint: Option<FirstLinePaint>,
}

impl<'a, 'm> Lines<'a, 'm> {
    pub fn new(
        measurer: &'m mut dyn TextMeasurer,
        inline_boxes: &'m InlineBoxes,
        default_style: InlineStyle,
        text_align: TextAlign,
        x: i32,
        y: i32,
        width: i32,
    ) -> Self {
        Self {
            measurer,
            inline_boxes,
            default_style,
            text_align,
            x,
            y,
            width,
            line_width: 0,
            boxes: Vec::new(),
            pending_space: None,
            decorations: Vec::new(),
            text_boxes: Vec::new(),
            image_boxes: Vec::new(),
            order: Vec::new(),
            positioned: Vec::new(),
            fragments: Vec::new(),
            hit_regions: Vec::new(),
            overflow: OverflowOutput::default(),
            baselines: None,
            first_line_paint: None,
        }
    }

    pub fn with_first_line(mut self, paint: Option<FirstLinePaint>) -> Self {
        self.first_line_paint = paint;
        self
    }

    pub fn layout(mut self, items: Vec<Item<'a>>) -> Self {
        let mut word = Vec::new();
        let mut preserved_cr = false;
        for item in items {
            match item {
                Item::Char(ch) => {
                    let preserve_newline = matches!(
                        ch.style.white_space,
                        WhiteSpace::Pre | WhiteSpace::PreWrap | WhiteSpace::PreLine
                    );
                    if preserve_newline && matches!(ch.ch, '\r' | '\n') {
                        if ch.ch == '\n' && preserved_cr {
                            preserved_cr = false;
                            continue;
                        }
                        preserved_cr = ch.ch == '\r';
                        self.word(std::mem::take(&mut word));
                        self.flush(true);
                        continue;
                    }
                    preserved_cr = false;

                    if matches!(ch.ch, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
                        self.word(std::mem::take(&mut word));
                        if matches!(ch.style.white_space, WhiteSpace::Pre | WhiteSpace::PreWrap) {
                            self.preserved_space(ch);
                        } else if self.pending_space.is_none() {
                            self.pending_space = Some(InlineChar {
                                ch: ' ',
                                href: ch.href,
                                origin: ch.origin,
                                style: ch.style,
                            });
                        }
                    } else {
                        word.push(ch);
                    }
                }
                Item::Image(image, style, own_box) => {
                    preserved_cr = false;
                    self.word(std::mem::take(&mut word));
                    self.image(image, style, own_box);
                }
                Item::Atomic(atomic, style, vertical_align) => {
                    preserved_cr = false;
                    self.word(std::mem::take(&mut word));
                    self.atomic(atomic, style, vertical_align);
                }
                Item::EmptyInline(style) => {
                    preserved_cr = false;
                    self.word(std::mem::take(&mut word));
                    self.empty_inline(style);
                }
                Item::Positioned(marker, style) => {
                    preserved_cr = false;
                    self.word(std::mem::take(&mut word));
                    self.positioned(marker, style);
                }
                Item::Break => {
                    preserved_cr = false;
                    self.word(std::mem::take(&mut word));
                    self.flush(true);
                }
            }
        }
        self.word(word);
        self.flush(false);
        self
    }

    pub fn bottom(&self) -> i32 {
        self.y
    }

    fn content_width(&mut self, chars: &[InlineChar<'a>]) -> i32 {
        let mut width = 0i32;
        let mut start = 0;
        while start < chars.len() {
            let style = chars[start].style;
            let end = chars[start..]
                .iter()
                .position(|ch| ch.style != style)
                .map_or(chars.len(), |n| start + n);
            let text = transformed_text(&chars[start..end], style.text_transform);
            let measured = self
                .measurer
                .measure(&text, style.font_size, style.weight, style.font_style)
                .width;
            width = width.saturating_add(spaced_width(
                measured,
                &text,
                style.letter_spacing,
                style.word_spacing,
            ));
            start = end;
        }
        width
    }

    fn tail(&self) -> Option<usize> {
        self.box_tail(self.boxes.last())
    }

    fn box_tail(&self, item: Option<&BoxItem<'a>>) -> Option<usize> {
        match item {
            Some(BoxItem::Text { chars, .. }) => chars.last().and_then(|ch| ch.style.boxes),
            Some(
                BoxItem::Image(_, style, _)
                | BoxItem::Atomic(_, style, _)
                | BoxItem::EmptyInline(style)
                | BoxItem::Positioned(_, style),
            ) => style.boxes,
            None => None,
        }
    }

    fn text_width(&mut self, chars: &[InlineChar<'a>], prefix: Option<usize>) -> i32 {
        if chars.is_empty() {
            return 0;
        }
        let mut width = self.content_width(chars);
        let mut active = prefix;
        for ch in chars {
            width = width.saturating_add(self.inline_boxes.transition(active, ch.style.boxes));
            active = ch.style.boxes;
        }
        width
            .saturating_add(self.inline_boxes.right(active))
            .saturating_sub(self.inline_boxes.right(prefix))
    }

    fn appended_width(&mut self, chars: &[InlineChar<'a>], space: Option<InlineChar<'a>>) -> i32 {
        let mut combined = match self.boxes.last() {
            Some(BoxItem::Text { chars, .. }) => chars.clone(),
            _ => Vec::new(),
        };
        combined.extend(space);
        combined.extend_from_slice(chars);
        let old = match self.boxes.last() {
            Some(BoxItem::Text { width, .. }) => *width,
            _ => 0,
        };
        let prefix = if matches!(self.boxes.last(), Some(BoxItem::Text { .. })) {
            self.box_tail(
                self.boxes
                    .len()
                    .checked_sub(2)
                    .and_then(|index| self.boxes.get(index)),
            )
        } else {
            self.tail()
        };
        self.line_width
            .saturating_sub(old)
            .saturating_add(self.text_width(&combined, prefix))
    }

    // Exponential probing avoids repeatedly measuring giant remaining suffixes
    // when a long unbroken word must be split across many narrow lines.
    fn fitting_prefix(&mut self, word: &[InlineChar<'a>], space: Option<InlineChar<'a>>) -> usize {
        let (mut low, mut high) = (0, 1.min(word.len()));
        while high > 0 && self.appended_width(&word[..high], space) <= self.width {
            low = high;
            if high == word.len() {
                return high;
            }
            high = high.saturating_mul(2).min(word.len());
        }
        while high > low + 1 {
            let middle = low + (high - low) / 2;
            if self.appended_width(&word[..middle], space) <= self.width {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    }

    fn append(&mut self, chars: &[InlineChar<'a>], space: Option<InlineChar<'a>>) {
        let mut combined = match self.boxes.pop() {
            Some(BoxItem::Text { chars, width }) => {
                self.line_width -= width;
                chars
            }
            Some(image) => {
                self.boxes.push(image);
                Vec::new()
            }
            None => Vec::new(),
        };
        combined.extend(space);
        combined.extend_from_slice(chars);
        let width = self.text_width(&combined, self.tail());
        self.line_width = self.line_width.saturating_add(width);
        self.boxes.push(BoxItem::Text {
            chars: combined,
            width,
        });
    }

    fn word(&mut self, word: Vec<InlineChar<'a>>) {
        if word.is_empty() {
            return;
        }
        let space = if self.boxes.is_empty() {
            None
        } else {
            self.pending_space.take()
        };
        self.pending_space = None;
        let allows_wrap = word.iter().all(|ch| {
            matches!(
                ch.style.white_space,
                WhiteSpace::Normal | WhiteSpace::PreWrap | WhiteSpace::PreLine
            )
        });
        if !allows_wrap {
            self.append(&word, space);
            return;
        }
        if !self.boxes.is_empty() && self.fitting_prefix(&word, space) < word.len() {
            self.flush(false);
        }
        let mut start = 0;
        while start < word.len() {
            let space = if start == 0 && !self.boxes.is_empty() {
                space
            } else {
                None
            };
            let count = self.fitting_prefix(&word[start..], space).max(1);
            self.append(&word[start..start + count], space);
            start += count;
            if start < word.len() {
                self.flush(false);
            }
        }
    }

    fn preserved_space(&mut self, ch: InlineChar<'a>) {
        self.pending_space = None;
        let count = if ch.ch == '\t' { 4 } else { 1 };
        for _ in 0..count {
            let space = InlineChar { ch: ' ', ..ch };
            if ch.style.white_space == WhiteSpace::PreWrap
                && !self.boxes.is_empty()
                && self.appended_width(&[space], None) > self.width
            {
                self.flush(false);
            }
            self.append(&[space], None);
        }
    }

    fn image(&mut self, image: InlineImage, style: InlineStyle, own_box: Option<InlineBoxStyle>) {
        let space = if self.boxes.is_empty() {
            None
        } else {
            self.pending_space.take()
        };
        self.pending_space = None;
        let extras = own_box.map_or(0, InlineBoxStyle::horizontal_advance);
        let width = image.width.saturating_add(extras);
        let occupied =
            self.appended_width(&[], space)
                .saturating_add(self.inline_boxes.contribution(
                    space.map_or(self.tail(), |value| value.style.boxes),
                    style.boxes,
                    width,
                ));
        let allows_wrap = matches!(
            style.white_space,
            WhiteSpace::Normal | WhiteSpace::PreWrap | WhiteSpace::PreLine
        );
        if allows_wrap && !self.boxes.is_empty() && occupied > self.width {
            self.flush(false);
        }
        if !self.boxes.is_empty()
            && let Some(space) = space
        {
            self.append(&[], Some(space));
        }
        self.line_width = self
            .line_width
            .saturating_add(
                self.inline_boxes
                    .contribution(self.tail(), style.boxes, width),
            );
        self.boxes.push(BoxItem::Image(image, style, own_box));
    }

    fn atomic(&mut self, atomic: InlineAtomic, style: InlineStyle, vertical_align: VerticalAlign) {
        let space = if self.boxes.is_empty() {
            None
        } else {
            self.pending_space.take()
        };
        self.pending_space = None;
        let occupied =
            self.appended_width(&[], space)
                .saturating_add(self.inline_boxes.contribution(
                    space.map_or(self.tail(), |value| value.style.boxes),
                    style.boxes,
                    atomic.width,
                ));
        let allows_wrap = matches!(
            style.white_space,
            WhiteSpace::Normal | WhiteSpace::PreWrap | WhiteSpace::PreLine
        );
        if allows_wrap && !self.boxes.is_empty() && occupied > self.width {
            self.flush(false);
        }
        if !self.boxes.is_empty()
            && let Some(space) = space
        {
            self.append(&[], Some(space));
        }
        self.line_width = self
            .line_width
            .saturating_add(
                self.inline_boxes
                    .contribution(self.tail(), style.boxes, atomic.width),
            );
        self.boxes
            .push(BoxItem::Atomic(atomic, style, vertical_align));
    }

    fn empty_inline(&mut self, style: InlineStyle) {
        let Some(_) = style.boxes else {
            return;
        };
        let space = if self.boxes.is_empty() {
            None
        } else {
            self.pending_space.take()
        };
        self.pending_space = None;
        let occupied =
            self.appended_width(&[], space)
                .saturating_add(self.inline_boxes.contribution(
                    space.map_or(self.tail(), |value| value.style.boxes),
                    style.boxes,
                    0,
                ));
        let allows_wrap = matches!(
            style.white_space,
            WhiteSpace::Normal | WhiteSpace::PreWrap | WhiteSpace::PreLine
        );
        if allows_wrap && !self.boxes.is_empty() && occupied > self.width {
            self.flush(false);
        }
        if !self.boxes.is_empty()
            && let Some(space) = space
        {
            self.append(&[], Some(space));
        }
        self.line_width = self
            .line_width
            .saturating_add(self.inline_boxes.contribution(self.tail(), style.boxes, 0));
        self.boxes.push(BoxItem::EmptyInline(style));
    }

    fn positioned(&mut self, marker: usize, style: InlineStyle) {
        let space = if self.boxes.is_empty() {
            None
        } else {
            self.pending_space.take()
        };
        self.pending_space = None;
        let occupied =
            self.appended_width(&[], space)
                .saturating_add(self.inline_boxes.contribution(
                    space.map_or(self.tail(), |value| value.style.boxes),
                    style.boxes,
                    0,
                ));
        let allows_wrap = matches!(
            style.white_space,
            WhiteSpace::Normal | WhiteSpace::PreWrap | WhiteSpace::PreLine
        );
        if allows_wrap && !self.boxes.is_empty() && occupied > self.width {
            self.flush(false);
        }
        if !self.boxes.is_empty()
            && let Some(space) = space
        {
            self.append(&[], Some(space));
        }
        self.line_width = self
            .line_width
            .saturating_add(self.inline_boxes.contribution(self.tail(), style.boxes, 0));
        self.boxes.push(BoxItem::Positioned(marker, style));
    }

    fn metrics_for(&mut self, style: InlineStyle) -> (TextMetrics, i32, i32) {
        let metrics = self
            .measurer
            .measure("", style.font_size, style.weight, style.font_style);
        let line_height = style.line_height.max(0);
        let leading = line_height - metrics.ascent - metrics.descent;
        let ascent = (metrics.ascent + leading / 2).max(0);
        let descent = (line_height - ascent).max(0);
        (metrics, ascent, descent)
    }

    fn prepare_text(&mut self, chars: &[InlineChar<'a>], style: InlineStyle) -> PreparedText {
        let width = self.content_width(chars);
        let mut text = String::new();
        let mut links: Vec<LinkSpan> = Vec::new();
        let mut origin_spans: Vec<InlineHitSpan> = Vec::new();
        let mut capitalize_next = true;
        for ch in chars {
            let start = text.len();
            append_transformed_char(&mut text, ch.ch, style.text_transform, &mut capitalize_next);
            if let Some(node) = ch.origin {
                if let Some(last) = origin_spans.last_mut()
                    && last.end == start
                    && last.node == node
                {
                    last.end = text.len();
                } else if origin_spans.len() < 256 {
                    origin_spans.push(InlineHitSpan {
                        start,
                        end: text.len(),
                        node,
                    });
                }
            }
            if let Some(href) = ch.href {
                if let Some(last) = links.last_mut()
                    && last.end == start
                    && last.href == href
                {
                    last.end = text.len();
                } else {
                    links.push(LinkSpan {
                        start,
                        end: text.len(),
                        href: href.to_owned(),
                    });
                }
            }
        }
        let (metrics, mut ascent, mut descent) = self.metrics_for(style);
        ascent = ascent.saturating_add(self.inline_boxes.top(style.boxes));
        descent = descent.saturating_add(self.inline_boxes.bottom(style.boxes));
        PreparedText {
            text,
            links,
            origin_spans,
            width,
            style,
            metrics,
            ascent,
            descent,
        }
    }

    fn record_fragment(&mut self, id: usize, decoration: usize) {
        let style = self.inline_boxes.style(id);
        let bounds = &self.decorations[decoration];
        self.fragments.push(InlineFragment {
            node: style.node,
            paint_key: self.inline_boxes.paint_key(Some(id)),
            direction: style.direction,
            x: bounds.x,
            y: bounds.y,
            width: bounds.width,
            height: bounds.height,
            border_left: style.border_left.width,
            border_right: style.border_right.width,
            border_top: style.border_top.width,
            border_bottom: style.border_bottom.width,
        });
    }

    fn flush(&mut self, forced: bool) {
        self.pending_space = None;
        if self.boxes.is_empty() && !forced {
            return;
        }

        let first_line_paint = if self.baselines.is_none() {
            self.first_line_paint
        } else {
            None
        };
        let boxes = std::mem::take(&mut self.boxes);
        let mut prepared = Vec::new();
        for item in boxes {
            match item {
                BoxItem::Image(image, style, own_box) => {
                    prepared.push(PreparedBox::Image(image, style, own_box))
                }
                BoxItem::Atomic(atomic, style, vertical_align) => {
                    prepared.push(PreparedBox::Atomic(atomic, style, vertical_align))
                }
                BoxItem::EmptyInline(style) => {
                    prepared.push(PreparedBox::Text(self.prepare_text(&[], style)))
                }
                BoxItem::Positioned(marker, style) => {
                    prepared.push(PreparedBox::Positioned(marker, style))
                }
                BoxItem::Text { chars, .. } => {
                    let mut start = 0;
                    while start < chars.len() {
                        let style = chars[start].style;
                        let end = chars[start..]
                            .iter()
                            .position(|ch| ch.style != style)
                            .map_or(chars.len(), |n| start + n);
                        let mut text = self.prepare_text(&chars[start..end], style);
                        if let Some(first) = first_line_paint
                            && style.color == first.base_color
                            && let Some(color) = first.text_color
                        {
                            text.style.color = color;
                        }
                        prepared.push(PreparedBox::Text(text));
                        start = end;
                    }
                }
            }
        }

        let (_, default_ascent, default_descent) = self.metrics_for(self.default_style);
        let middle_shift = self.default_style.font_size / 4;
        let ascent = prepared
            .iter()
            .map(|item| match item {
                PreparedBox::Image(image, style, own_box) => image
                    .height
                    .saturating_add(own_box.map_or(0, |box_style| {
                        box_style
                            .top_extra()
                            .saturating_add(box_style.bottom_extra())
                    }))
                    .saturating_add(self.inline_boxes.top(style.boxes)),
                PreparedBox::Atomic(atomic, style, vertical_align) => match vertical_align {
                    VerticalAlign::Baseline => atomic
                        .first_baseline()
                        .saturating_add(self.inline_boxes.top(style.boxes)),
                    VerticalAlign::Middle => atomic
                        .height
                        .saturating_add(1)
                        .saturating_div(2)
                        .saturating_add(middle_shift)
                        .saturating_add(self.inline_boxes.top(style.boxes)),
                    VerticalAlign::Top | VerticalAlign::Bottom => 0,
                },
                PreparedBox::Text(text) => text.ascent,
                PreparedBox::Positioned(_, _) => 0,
            })
            .max()
            .unwrap_or(default_ascent)
            .max(default_ascent);
        let mut descent = prepared
            .iter()
            .map(|item| match item {
                PreparedBox::Text(text) => text.descent,
                PreparedBox::Image(_, style, _) => self.inline_boxes.bottom(style.boxes),
                PreparedBox::Atomic(atomic, style, vertical_align) => match vertical_align {
                    VerticalAlign::Baseline => atomic
                        .height
                        .saturating_sub(atomic.first_baseline())
                        .saturating_add(self.inline_boxes.bottom(style.boxes)),
                    VerticalAlign::Middle => atomic
                        .height
                        .saturating_div(2)
                        .saturating_sub(middle_shift)
                        .max(0)
                        .saturating_add(self.inline_boxes.bottom(style.boxes)),
                    VerticalAlign::Top | VerticalAlign::Bottom => 0,
                },
                PreparedBox::Positioned(_, _) => 0,
            })
            .max()
            .unwrap_or(default_descent)
            .max(default_descent);

        let aligned_height = prepared
            .iter()
            .filter_map(|item| match item {
                PreparedBox::Atomic(atomic, style, VerticalAlign::Top | VerticalAlign::Bottom) => {
                    Some(
                        atomic
                            .height
                            .saturating_add(self.inline_boxes.top(style.boxes))
                            .saturating_add(self.inline_boxes.bottom(style.boxes)),
                    )
                }
                _ => None,
            })
            .max()
            .unwrap_or(0);
        let line_height = ascent.saturating_add(descent);
        if aligned_height > line_height {
            descent = descent.saturating_add(aligned_height - line_height);
        }

        let baseline = self.y.saturating_add(ascent);
        // A static-position marker alone does not contribute a text line.
        if forced
            || prepared
                .iter()
                .any(|b| !matches!(b, PreparedBox::Positioned(..)))
        {
            LineBaselines::single(baseline).append_to(&mut self.baselines);
        }
        let remaining = self.width.saturating_sub(self.line_width).max(0);
        let offset = match self.text_align {
            TextAlign::Start | TextAlign::Left => 0,
            TextAlign::End | TextAlign::Right => remaining,
            TextAlign::Center => remaining / 2,
        };
        let mut x = self.x.saturating_add(offset);
        let mut active_fragments: Vec<(usize, i32, usize)> = Vec::new();
        for item in prepared {
            let next_box = match &item {
                PreparedBox::Text(text) => text.style.boxes,
                PreparedBox::Image(_, style, _)
                | PreparedBox::Atomic(_, style, _)
                | PreparedBox::Positioned(_, style) => style.boxes,
            };
            let path = self.inline_boxes.path(next_box);
            let common = active_fragments
                .iter()
                .zip(&path)
                .take_while(|((id, _, _), next)| id == *next)
                .count();
            while active_fragments.len() > common {
                let (id, start_x, decoration) =
                    active_fragments.pop().expect("active inline fragment");
                let style = self.inline_boxes.style(id);
                x = x.saturating_add(style.right_extra());
                self.decorations[decoration].width = x.saturating_sub(start_x).max(0);
                self.record_fragment(id, decoration);
                x = x.saturating_add(style.margin_right);
            }
            for id in path.into_iter().skip(common) {
                let style = self.inline_boxes.style(id);
                // CSS2's inline content box uses the element's font metrics;
                // line-height only changes the line box and its half-leading.
                let metrics =
                    self.measurer
                        .measure("", style.font_size, style.weight, style.font_style);
                x = x.saturating_add(style.margin_left);
                let decoration = self.decorations.len();
                let (dx, dy) = self.inline_boxes.visual_offset(Some(id));
                let paint_key = self.inline_boxes.paint_key(Some(id));
                let mut background = style.background;
                let mut borders = [
                    style.border_top,
                    style.border_right,
                    style.border_bottom,
                    style.border_left,
                ];
                if let Some(paint) = first_line_paint
                    && let Some(color) = paint.text_color
                    && style.inherited_color == paint.base_color
                    && style.background_currentcolor
                {
                    background = color;
                }
                if let Some(paint) = first_line_paint
                    && let Some(color) = paint.text_color
                    && style.inherited_color == paint.base_color
                {
                    for (index, border) in borders.iter_mut().enumerate() {
                        if style.border_currentcolor[index] {
                            border.color = color;
                        }
                    }
                }
                self.decorations.push(BoxDecoration {
                    paint_layer: if paint_key.is_some() {
                        DecorationPaintLayer::PositionedInline
                    } else {
                        DecorationPaintLayer::Inline
                    },
                    paint_key,
                    x: x.saturating_add(dx),
                    y: baseline
                        .saturating_sub(metrics.ascent)
                        .saturating_sub(style.top_extra())
                        .saturating_add(dy),
                    width: 0,
                    height: metrics
                        .ascent
                        .saturating_add(metrics.descent)
                        .saturating_add(style.top_extra())
                        .saturating_add(style.bottom_extra())
                        .max(0),
                    background,
                    background_image: None,
                    border_top: borders[0],
                    border_right: borders[1],
                    border_bottom: borders[2],
                    border_left: borders[3],
                });
                active_fragments.push((id, x, decoration));
                x = x.saturating_add(style.left_extra());
            }

            match item {
                PreparedBox::Image(image, style, own_box) => {
                    if let Some(box_style) = own_box {
                        let left = box_style.left_extra();
                        let right = box_style.right_extra();
                        let top = box_style.top_extra();
                        let bottom = box_style.bottom_extra();
                        x = x.saturating_add(box_style.margin_left);
                        let (dx, dy) = self.inline_boxes.visual_offset(style.boxes);
                        let paint_key = self.inline_boxes.paint_key(style.boxes);
                        self.decorations.push(BoxDecoration {
                            paint_layer: if paint_key.is_some() {
                                DecorationPaintLayer::PositionedInline
                            } else {
                                DecorationPaintLayer::Inline
                            },
                            paint_key,
                            x: x.saturating_add(dx),
                            y: (baseline - bottom - image.height - top).saturating_add(dy),
                            width: image.width.saturating_add(left).saturating_add(right),
                            height: image.height.saturating_add(top).saturating_add(bottom),
                            background: box_style.background,
                            background_image: None,
                            border_top: box_style.border_top,
                            border_right: box_style.border_right,
                            border_bottom: box_style.border_bottom,
                            border_left: box_style.border_left,
                        });
                        x = x.saturating_add(left);
                    }
                    if let Some(pixels) = image.image {
                        let (dx, dy) = self.inline_boxes.visual_offset(style.boxes);
                        let key = self.inline_boxes.paint_key(style.boxes);
                        let image_x = x.saturating_add(dx);
                        let image_y = (baseline
                            - image.height
                            - own_box.map_or(0, InlineBoxStyle::bottom_extra))
                        .saturating_add(dy);
                        self.order.push(
                            LayoutItem::Image(self.image_boxes.len()).with_optional_paint_key(key),
                        );
                        self.image_boxes.push(ImageBox {
                            node: image.node,
                            x: image_x,
                            y: image_y,
                            width: image.width,
                            height: image.height,
                            image: pixels,
                            visible: style.visible,
                            href: image.href,
                        });
                    }
                    x += image.width;
                    if let Some(box_style) = own_box {
                        x = x
                            .saturating_add(box_style.right_extra())
                            .saturating_add(box_style.margin_right);
                    }
                }
                PreparedBox::Atomic(mut atomic, style, vertical_align) => {
                    let (dx, dy) = self.inline_boxes.visual_offset(style.boxes);
                    if let Some(key) = self.inline_boxes.paint_key(style.boxes) {
                        // Only ordinary atomic output joins the enclosing inline
                        // group. Independently positioned children keep their keys.
                        for decoration in &mut atomic.decorations {
                            if decoration.paint_key.is_none() {
                                decoration.paint_key = Some(key);
                                decoration.paint_layer = decoration.paint_layer.positioned();
                            }
                        }
                        for hit in &mut atomic.hit_regions {
                            hit.paint_key.get_or_insert(key);
                        }
                        for item in &mut atomic.order {
                            *item = item.clone().positioned(key);
                        }
                    }
                    let top = match vertical_align {
                        VerticalAlign::Baseline => baseline.saturating_sub(atomic.first_baseline()),
                        VerticalAlign::Top => self.y,
                        VerticalAlign::Bottom => self
                            .y
                            .saturating_add(ascent)
                            .saturating_add(descent)
                            .saturating_sub(atomic.height),
                        VerticalAlign::Middle => baseline
                            .saturating_sub(self.default_style.font_size / 4)
                            .saturating_sub(atomic.height / 2),
                    };
                    if style.visible
                        && let Some(node) = atomic.hit_node
                    {
                        self.hit_regions.push(ClickRegion {
                            node,
                            paint_key: self.inline_boxes.paint_key(style.boxes),
                            x: x.saturating_add(dx),
                            y: top.saturating_add(dy),
                            width: atomic.width,
                            height: atomic.height,
                        });
                    }
                    // The HTML input owns an actual box height. Its CSS
                    // inline fragment border/background must follow that box
                    // instead of the surrounding font's fixed line metrics.
                    if let Some(node) = atomic.hit_node {
                        for (box_id, _, decoration) in &active_fragments {
                            let own = self.inline_boxes.style(*box_id);
                            if own.node == node && own.pseudo.is_none() {
                                let (_, offset_y) = self.inline_boxes.visual_offset(Some(*box_id));
                                let bounds = &mut self.decorations[*decoration];
                                bounds.y =
                                    top.saturating_add(offset_y).saturating_sub(own.top_extra());
                                bounds.height = atomic
                                    .height
                                    .saturating_add(own.top_extra())
                                    .saturating_add(own.bottom_extra());
                            }
                        }
                    }
                    let text_base = self.text_boxes.len();
                    let image_base = self.image_boxes.len();

                    atomic.translate(x.saturating_add(dx), top.saturating_add(dy));
                    self.overflow.append(
                        atomic.overflow,
                        self.decorations.len(),
                        text_base,
                        image_base,
                        self.hit_regions.len(),
                    );
                    self.hit_regions.extend(atomic.hit_regions);
                    self.decorations.extend(atomic.decorations);
                    self.text_boxes.extend(atomic.text_boxes);
                    self.image_boxes.extend(atomic.image_boxes);
                    self.order.extend(
                        atomic
                            .order
                            .into_iter()
                            .map(|item| item.offset(text_base, image_base)),
                    );
                    x = x.saturating_add(atomic.width);
                }
                PreparedBox::Text(text) => {
                    if text.text.is_empty() {
                        continue;
                    }
                    let (dx, dy) = self.inline_boxes.visual_offset(text.style.boxes);
                    if let Some(color) = first_line_paint.and_then(|paint| paint.background)
                        && color.alpha > 0
                    {
                        // The first-line background occupies the same
                        // glyph-metrics box as an ordinary inline span.
                        // Line-height leading is not part of its background.
                        let top = baseline
                            .saturating_sub(text.metrics.ascent)
                            .saturating_add(dy);
                        self.decorations.push(BoxDecoration {
                            paint_layer: DecorationPaintLayer::Inline,
                            paint_key: self.inline_boxes.paint_key(text.style.boxes),
                            x: x.saturating_add(dx),
                            y: top,
                            width: text.width,
                            height: text.metrics.ascent.saturating_add(text.metrics.descent),
                            background: color,
                            background_image: None,
                            border_top: DecorationBorder { width: 0, color },
                            border_right: DecorationBorder { width: 0, color },
                            border_bottom: DecorationBorder { width: 0, color },
                            border_left: DecorationBorder { width: 0, color },
                        });
                    }
                    let key = self.inline_boxes.paint_key(text.style.boxes);
                    self.order
                        .push(LayoutItem::Text(self.text_boxes.len()).with_optional_paint_key(key));
                    if text.style.visible {
                        for span in &text.origin_spans {
                            let measure_prefix = |measurer: &mut dyn TextMeasurer, bytes: usize| {
                                let prefix = &text.text[..bytes];
                                let metrics = measurer.measure(
                                    prefix,
                                    text.style.font_size,
                                    text.style.weight,
                                    text.style.font_style,
                                );
                                spaced_width(
                                    metrics.width,
                                    prefix,
                                    text.style.letter_spacing,
                                    text.style.word_spacing,
                                )
                                .clamp(0, text.width)
                            };
                            let left = measure_prefix(self.measurer, span.start);
                            let right = measure_prefix(self.measurer, span.end);
                            if right > left {
                                self.hit_regions.push(ClickRegion {
                                    node: span.node,
                                    paint_key: self.inline_boxes.paint_key(text.style.boxes),
                                    x: x.saturating_add(dx).saturating_add(left),
                                    y: (baseline - text.metrics.ascent).saturating_add(dy),
                                    width: right - left,
                                    height: text
                                        .metrics
                                        .ascent
                                        .saturating_add(text.metrics.descent),
                                });
                            }
                        }
                    }
                    self.text_boxes.push(TextBox {
                        x: x.saturating_add(dx),
                        y: (baseline - text.metrics.ascent).saturating_add(dy),
                        width: text.width,
                        height: text.metrics.ascent + text.metrics.descent,
                        text: text.text,
                        font_size: text.style.font_size,
                        weight: text.style.weight,
                        style: text.style.font_style,
                        decoration: text.style.decoration,
                        letter_spacing: text.style.letter_spacing,
                        word_spacing: text.style.word_spacing,
                        color: text.style.color,
                        visible: text.style.visible,
                        links: text.links,
                    });
                    x += text.width;
                }
                PreparedBox::Positioned(marker, style) => {
                    let (dx, dy) = self.inline_boxes.visual_offset(style.boxes);
                    self.positioned.push(PositionedStatic {
                        marker,
                        x: x.saturating_add(dx),
                        y: self.y.saturating_add(dy),
                        ancestor: self.inline_boxes.positioned_ancestor(style.boxes),
                    });
                }
            }
        }
        while let Some((id, start_x, decoration)) = active_fragments.pop() {
            let style = self.inline_boxes.style(id);
            x = x.saturating_add(style.right_extra());
            self.decorations[decoration].width = x.saturating_sub(start_x).max(0);
            self.record_fragment(id, decoration);
            x = x.saturating_add(style.margin_right);
        }

        self.y += ascent + descent;
        self.line_width = 0;
    }
}

fn transformed_text(chars: &[InlineChar<'_>], transform: TextTransform) -> String {
    let mut text = String::new();
    let mut capitalize_next = true;
    for ch in chars {
        append_transformed_char(&mut text, ch.ch, transform, &mut capitalize_next);
    }
    text
}

fn append_transformed_char(
    output: &mut String,
    ch: char,
    transform: TextTransform,
    capitalize_next: &mut bool,
) {
    match transform {
        TextTransform::None => output.push(ch),
        TextTransform::Uppercase => output.extend(ch.to_uppercase()),
        TextTransform::Lowercase => output.extend(ch.to_lowercase()),
        TextTransform::Capitalize if *capitalize_next && ch.is_alphabetic() => {
            output.extend(ch.to_uppercase());
        }
        TextTransform::Capitalize => output.push(ch),
    }
    *capitalize_next = ch.is_whitespace();
}

fn spaced_width(base: i32, text: &str, letter_spacing: i32, word_spacing: i32) -> i32 {
    let gaps = text.chars().count().saturating_sub(1) as i32;
    let spaces = text.chars().filter(|ch| *ch == ' ').count() as i32;
    base.saturating_add(letter_spacing.saturating_mul(gaps))
        .saturating_add(word_spacing.saturating_mul(spaces))
        .max(0)
}
