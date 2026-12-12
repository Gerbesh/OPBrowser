use op_css::{ComputedStyleMap, CssColor, StyleMap, compute_styles};
use op_dom::{Document, NodeId, NodeKind};
use op_image::RasterImage;
use std::collections::HashMap;
use std::sync::Arc;

pub type ImageResources = HashMap<NodeId, Arc<RasterImage>>;
#[derive(Debug, Clone, Default)]
pub struct GeneratedImageResources {
    pub content: HashMap<(NodeId, op_css::PseudoElement, usize), Arc<RasterImage>>,
    pub masks: HashMap<(NodeId, op_css::PseudoElement), Arc<RasterImage>>,
}

impl GeneratedImageResources {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(
        &mut self,
        key: (NodeId, op_css::PseudoElement, usize),
        image: Arc<RasterImage>,
    ) -> Option<Arc<RasterImage>> {
        self.content.insert(key, image)
    }
}
const DEFAULT_VIEWPORT_HEIGHT: i32 = 600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageBox {
    /// DOM owner for the final hit rectangle, including generated images.
    pub node: Option<NodeId>,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub image: Arc<RasterImage>,
    pub visible: bool,
    pub href: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontWeight {
    Normal,
    Bold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontStyle {
    Normal,
    Italic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextDecoration {
    pub underline: bool,
    pub line_through: bool,
}

impl TextDecoration {
    pub const NONE: Self = Self {
        underline: false,
        line_through: false,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextColor {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
}

impl From<CssColor> for TextColor {
    fn from(color: CssColor) -> Self {
        Self {
            red: color.red,
            green: color.green,
            blue: color.blue,
            alpha: color.alpha,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecorationBorder {
    pub width: i32,
    pub color: TextColor,
}

/// CSS2 block backgrounds paint before inline backgrounds, even where
/// neighboring blocks overlap an inline's font content area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecorationPaintLayer {
    Block,
    Inline,
    /// Initial foreground phase for out-of-flow positioned descendants.
    PositionedBlock,
    PositionedInline,
}

impl DecorationPaintLayer {
    pub fn positioned(self) -> Self {
        match self {
            Self::Block | Self::PositionedBlock => Self::PositionedBlock,
            Self::Inline | Self::PositionedInline => Self::PositionedInline,
        }
    }
}

/// Identity and local order of a positioned paint group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PaintKey {
    pub z_index: i32,
    pub source_order: usize,
}

/// A group and its nearest ancestor atomic stacking context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaintGroup {
    pub key: PaintKey,
    pub parent: Option<PaintKey>,
    /// Inline boxes paint their own fragment backgrounds before atomic children.
    pub inline_owner: bool,
    pub opacity: u8,
    pub invert: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoxDecoration {
    pub paint_layer: DecorationPaintLayer,
    pub paint_key: Option<PaintKey>,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub background: TextColor,
    pub background_image: Option<Arc<RasterImage>>,
    pub border_top: DecorationBorder,
    pub border_right: DecorationBorder,
    pub border_bottom: DecorationBorder,
    pub border_left: DecorationBorder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextBox {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub text: String,
    pub font_size: i32,
    pub weight: FontWeight,
    pub style: FontStyle,
    pub decoration: TextDecoration,
    pub letter_spacing: i32,
    pub word_spacing: i32,
    pub color: TextColor,
    pub visible: bool,
    pub links: Vec<LinkSpan>,
}

/// UTF-8 byte range within a laid-out line. The painter measures its glyph bounds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSpan {
    pub start: usize,
    pub end: usize,
    pub href: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutItem {
    Text(usize),
    Image(usize),
    PositionedText(usize, PaintKey),
    PositionedImage(usize, PaintKey),
}

impl LayoutItem {
    pub fn with_optional_paint_key(self, key: Option<PaintKey>) -> Self {
        key.map_or(self.clone(), |key| self.positioned(key))
    }

    pub fn positioned(self, key: PaintKey) -> Self {
        match self {
            Self::Text(index) => Self::PositionedText(index, key),
            Self::Image(index) => Self::PositionedImage(index, key),
            Self::PositionedText(index, existing) => Self::PositionedText(index, existing),
            Self::PositionedImage(index, existing) => Self::PositionedImage(index, existing),
        }
    }

    pub fn offset(self, text_base: usize, image_base: usize) -> Self {
        match self {
            Self::Text(index) => Self::Text(index + text_base),
            Self::Image(index) => Self::Image(index + image_base),
            Self::PositionedText(index, key) => Self::PositionedText(index + text_base, key),
            Self::PositionedImage(index, key) => Self::PositionedImage(index + image_base, key),
        }
    }
}

/// A bounded layout-coordinate CSS overflow clip (logical px).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl ClipRect {
    pub fn intersect(self, other: Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = self
            .x
            .saturating_add(self.width)
            .min(other.x.saturating_add(other.width));
        let bottom = self
            .y
            .saturating_add(self.height)
            .min(other.y.saturating_add(other.height));
        Self {
            x,
            y,
            width: right.saturating_sub(x).max(0),
            height: bottom.saturating_sub(y).max(0),
        }
    }
}

/// Per-primitive overflow clips survive stacking-order paint regrouping.
/// Missing entries (as in older hand-authored layout fixtures) mean visible.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutClips {
    pub decorations: Vec<Option<ClipRect>>,
    pub text: Vec<Option<ClipRect>>,
    pub images: Vec<Option<ClipRect>>,
}

/// Ranges identify local primitives even when painting later reorders them.
struct OverflowScope {
    rect: ClipRect,
    decorations: std::ops::Range<usize>,
    text: std::ops::Range<usize>,
    images: std::ops::Range<usize>,
    clicks: std::ops::Range<usize>,
    scrollbars: std::ops::Range<usize>,
}

/// Keep clips and scrollports in the same coordinate system as their output.
/// Intersect nested scopes only after all atomic boxes have reached the page.
#[derive(Default)]
struct OverflowOutput {
    scopes: Vec<OverflowScope>,
    containers: Vec<ScrollContainer>,
}

impl OverflowOutput {
    fn append(
        &mut self,
        mut child: Self,
        decorations: usize,
        text: usize,
        images: usize,
        clicks: usize,
    ) {
        for scope in &mut child.scopes {
            for (range, offset) in [
                (&mut scope.decorations, decorations),
                (&mut scope.text, text),
                (&mut scope.images, images),
                (&mut scope.clicks, clicks),
                (&mut scope.scrollbars, self.containers.len()),
            ] {
                range.start += offset;
                range.end += offset;
            }
        }
        self.scopes.extend(child.scopes);
        self.containers.extend(child.containers);
    }

    fn translate(
        &mut self,
        scopes: std::ops::Range<usize>,
        scrolls: std::ops::Range<usize>,
        dx: i32,
        dy: i32,
    ) {
        for scope in &mut self.scopes[scopes] {
            scope.rect.x = scope.rect.x.saturating_add(dx);
            scope.rect.y = scope.rect.y.saturating_add(dy);
        }
        for container in &mut self.containers[scrolls] {
            container.rect.x = container.rect.x.saturating_add(dx);
            container.rect.y = container.rect.y.saturating_add(dy);
        }
    }
}

/// Layout-coordinate bounds and available vertical scroll range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollContainer {
    pub node: NodeId,
    pub rect: ClipRect,
    pub clip: Option<ClipRect>,
    pub scroll_top: i32,
    pub max_scroll_top: i32,
    pub scroll_left: i32,
    pub max_scroll_left: i32,
    pub horizontal_scrollable: bool,
    pub horizontal_scrollbar_always_visible: bool,
    /// Hidden overflow permits script scrolling but not wheel input.
    pub wheel_scrollable: bool,
    /// CSS overflow:scroll paints a track even with no vertical excess.
    pub scrollbar_always_visible: bool,
}

/// Bounded, overlay-style vertical scrollbar geometry in document pixels.
/// Tracks intentionally do not change layout widths at this stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollbarGeometry {
    pub track: ClipRect,
    pub thumb: ClipRect,
}

impl ScrollContainer {
    pub fn visible_at(&self, x: i32, y: i32) -> bool {
        self.clip.is_none_or(|rect| {
            x >= rect.x
                && x < rect.x.saturating_add(rect.width)
                && y >= rect.y
                && y < rect.y.saturating_add(rect.height)
        })
    }

    pub fn scrollbar_geometry(&self) -> Option<ScrollbarGeometry> {
        if !self.wheel_scrollable
            || (self.max_scroll_top == 0 && !self.scrollbar_always_visible)
            || self.rect.width < 12
            || self.rect.height < 12
        {
            return None;
        }
        let width = 10;
        let track = ClipRect {
            x: self
                .rect
                .x
                .saturating_add(self.rect.width)
                .saturating_sub(width),
            y: self.rect.y,
            width,
            height: self.rect.height,
        };
        let height = i64::from(track.height);
        let content = height + i64::from(self.max_scroll_top);
        let thumb_height = ((height * height / content).max(16) as i32).min(track.height);
        let travel = track.height - thumb_height;
        let top = if self.max_scroll_top > 0 {
            (i64::from(travel) * i64::from(self.scroll_top.clamp(0, self.max_scroll_top))
                / i64::from(self.max_scroll_top)) as i32
        } else {
            0
        };
        Some(ScrollbarGeometry {
            track,
            thumb: ClipRect {
                x: track.x + 1,
                y: track.y.saturating_add(top),
                width: track.width - 2,
                height: thumb_height,
            },
        })
    }

    /// Horizontal overlay geometry; never reserves layout space.
    pub fn horizontal_scrollbar_geometry(&self) -> Option<ScrollbarGeometry> {
        if !self.horizontal_scrollable
            || (self.max_scroll_left == 0 && !self.horizontal_scrollbar_always_visible)
            || self.rect.width < 12
            || self.rect.height < 12
        {
            return None;
        }
        let track = ClipRect {
            x: self.rect.x,
            y: self
                .rect
                .y
                .saturating_add(self.rect.height)
                .saturating_sub(10),
            width: self.rect.width,
            height: 10,
        };
        let width = i64::from(track.width);
        let content = width + i64::from(self.max_scroll_left);
        let thumb_width = ((width * width / content).max(16) as i32).min(track.width);
        let travel = track.width - thumb_width;
        let left = if self.max_scroll_left > 0 {
            (i64::from(travel) * i64::from(self.scroll_left.clamp(0, self.max_scroll_left))
                / i64::from(self.max_scroll_left)) as i32
        } else {
            0
        };
        Some(ScrollbarGeometry {
            track,
            thumb: ClipRect {
                x: track.x.saturating_add(left),
                y: track.y + 1,
                width: thumb_width,
                height: track.height - 2,
            },
        })
    }

    /// Clicking the horizontal track moves directly toward that position.
    pub fn scroll_left_at_track_point(&self, x: i32, y: i32) -> Option<i32> {
        if !self.visible_at(x, y) {
            return None;
        }
        let geometry = self.horizontal_scrollbar_geometry()?;
        let track = geometry.track;
        if x < track.x
            || x >= track.x.saturating_add(track.width)
            || y < track.y
            || y >= track.y.saturating_add(track.height)
        {
            return None;
        }
        if x >= geometry.thumb.x && x < geometry.thumb.x.saturating_add(geometry.thumb.width) {
            return Some(self.scroll_left);
        }
        let travel = track.width.saturating_sub(geometry.thumb.width);
        if travel <= 0 {
            return Some(0);
        }
        let centered = x
            .saturating_sub(track.x)
            .saturating_sub(geometry.thumb.width / 2);
        Some(
            ((i64::from(centered.clamp(0, travel)) * i64::from(self.max_scroll_left))
                / i64::from(travel)) as i32,
        )
    }

    /// Pointer capture starts only on the painted thumb, not the track.
    pub fn thumb_grab_offset(&self, x: i32, y: i32) -> Option<i32> {
        if !self.visible_at(x, y) {
            return None;
        }
        let thumb = self.scrollbar_geometry()?.thumb;
        (x >= thumb.x
            && x < thumb.x.saturating_add(thumb.width)
            && y >= thumb.y
            && y < thumb.y.saturating_add(thumb.height))
        .then_some(y.saturating_sub(thumb.y))
    }

    /// Drag by preserving the original cursor-to-thumb offset. This works
    /// beyond track edges while Win32 holds capture, without accumulating
    /// rounding error across intermediate pointer movements.
    pub fn scroll_top_for_thumb_drag(&self, pointer_y: i32, grab_offset: i32) -> Option<i32> {
        let geometry = self.scrollbar_geometry()?;
        let travel = geometry.track.height.saturating_sub(geometry.thumb.height);
        if travel <= 0 || self.max_scroll_top <= 0 {
            return Some(0);
        }
        let thumb_top = pointer_y
            .saturating_sub(geometry.track.y)
            .saturating_sub(grab_offset)
            .clamp(0, travel);
        Some(((i64::from(thumb_top) * i64::from(self.max_scroll_top)) / i64::from(travel)) as i32)
    }

    /// Native click on the track jumps the thumb toward the pointer.
    pub fn scroll_top_at_track_point(&self, x: i32, y: i32) -> Option<i32> {
        if !self.visible_at(x, y) {
            return None;
        }
        let geometry = self.scrollbar_geometry()?;
        let track = geometry.track;
        if x < track.x
            || x >= track.x.saturating_add(track.width)
            || y < track.y
            || y >= track.y.saturating_add(track.height)
        {
            return None;
        }
        if y >= geometry.thumb.y && y < geometry.thumb.y.saturating_add(geometry.thumb.height) {
            return Some(self.scroll_top);
        }
        let travel = track.height - geometry.thumb.height;
        if travel <= 0 {
            return Some(0);
        }
        let centered = y
            .saturating_sub(track.y)
            .saturating_sub(geometry.thumb.height / 2);
        Some(
            ((i64::from(centered.clamp(0, travel)) * i64::from(self.max_scroll_top))
                / i64::from(travel)) as i32,
        )
    }
}

/// Generation-safe hit rectangles for native blocks and measured inline fragments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClickRegion {
    pub node: NodeId,
    /// The original stacking context that paints this hit fragment, if any.
    pub paint_key: Option<PaintKey>,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutTree {
    pub viewport_width: i32,
    pub content_height: i32,
    pub box_decorations: Vec<BoxDecoration>,
    pub text_boxes: Vec<TextBox>,
    pub image_boxes: Vec<ImageBox>,
    pub order: Vec<LayoutItem>,
    pub paint_groups: Vec<PaintGroup>,
    pub clips: LayoutClips,
    pub scroll_containers: Vec<ScrollContainer>,
    pub click_regions: Vec<ClickRegion>,
    /// Original un-clipped rectangles to reveal keyboard focused elements.
    pub focus_regions: Vec<ClickRegion>,
}

pub fn layout_document(document: &Document, viewport_width: i32) -> LayoutTree {
    layout_document_with_images(document, viewport_width, &ImageResources::new())
}

pub fn layout_document_with_images(
    document: &Document,
    viewport_width: i32,
    images: &ImageResources,
) -> LayoutTree {
    layout_document_with_metrics(
        document,
        viewport_width,
        images,
        &mut ApproximateTextMeasurer,
    )
}

pub fn layout_document_with_metrics(
    document: &Document,
    viewport_width: i32,
    images: &ImageResources,
    measurer: &mut dyn TextMeasurer,
) -> LayoutTree {
    let computed = compute_styles(document, &StyleMap::default());
    layout_document_with_computed_styles_and_metrics(
        document,
        viewport_width,
        images,
        &computed,
        measurer,
    )
}

pub fn layout_document_with_computed_styles_and_metrics(
    document: &Document,
    viewport_width: i32,
    images: &ImageResources,
    computed_styles: &ComputedStyleMap,
    measurer: &mut dyn TextMeasurer,
) -> LayoutTree {
    layout_document_with_computed_styles_and_viewport_metrics(
        document,
        viewport_width,
        DEFAULT_VIEWPORT_HEIGHT,
        images,
        computed_styles,
        measurer,
    )
}

pub fn layout_document_with_computed_styles_and_viewport_metrics(
    document: &Document,
    viewport_width: i32,
    viewport_height: i32,
    images: &ImageResources,
    computed_styles: &ComputedStyleMap,
    measurer: &mut dyn TextMeasurer,
) -> LayoutTree {
    layout_document_with_resources_and_viewport_metrics(
        document,
        viewport_width,
        viewport_height,
        images,
        &GeneratedImageResources::new(),
        computed_styles,
        measurer,
    )
}

pub fn layout_document_with_resources_and_metrics(
    document: &Document,
    viewport_width: i32,
    images: &ImageResources,
    generated_images: &GeneratedImageResources,
    computed_styles: &ComputedStyleMap,
    measurer: &mut dyn TextMeasurer,
) -> LayoutTree {
    layout_document_with_resources_and_viewport_metrics(
        document,
        viewport_width,
        DEFAULT_VIEWPORT_HEIGHT,
        images,
        generated_images,
        computed_styles,
        measurer,
    )
}

pub fn layout_document_with_resources_and_viewport_metrics(
    document: &Document,
    viewport_width: i32,
    viewport_height: i32,
    images: &ImageResources,
    generated_images: &GeneratedImageResources,
    computed_styles: &ComputedStyleMap,
    measurer: &mut dyn TextMeasurer,
) -> LayoutTree {
    layout_document_with_backgrounds_and_resources(
        document,
        viewport_width,
        viewport_height,
        (images, &ImageResources::new()),
        generated_images,
        computed_styles,
        measurer,
    )
}

pub fn layout_document_with_backgrounds_and_resources(
    document: &Document,
    viewport_width: i32,
    viewport_height: i32,
    images_and_backgrounds: (&ImageResources, &ImageResources),
    generated_images: &GeneratedImageResources,
    computed_styles: &ComputedStyleMap,
    measurer: &mut dyn TextMeasurer,
) -> LayoutTree {
    layout_document_with_scrolling(
        document,
        viewport_width,
        viewport_height,
        images_and_backgrounds,
        generated_images,
        (computed_styles, &std::collections::HashMap::new()),
        measurer,
    )
}

/// Layout with page-owned per-element vertical scroll offsets.
pub fn layout_document_with_scrolling(
    document: &Document,
    viewport_width: i32,
    viewport_height: i32,
    images_and_backgrounds: (&ImageResources, &ImageResources),
    generated_images: &GeneratedImageResources,
    styles_and_scroll: (&ComputedStyleMap, &std::collections::HashMap<usize, i32>),
    measurer: &mut dyn TextMeasurer,
) -> LayoutTree {
    layout_document_with_axis_scrolling(
        document,
        viewport_width,
        viewport_height,
        images_and_backgrounds,
        generated_images,
        (
            styles_and_scroll.0,
            styles_and_scroll.1,
            &std::collections::HashMap::new(),
        ),
        measurer,
    )
}

/// Independent vertical/horizontal scroll positions for native page reflow.
pub fn layout_document_with_axis_scrolling(
    document: &Document,
    viewport_width: i32,
    viewport_height: i32,
    images_and_backgrounds: (&ImageResources, &ImageResources),
    generated_images: &GeneratedImageResources,
    styles_and_scroll: (
        &ComputedStyleMap,
        &std::collections::HashMap<usize, i32>,
        &std::collections::HashMap<usize, i32>,
    ),
    measurer: &mut dyn TextMeasurer,
) -> LayoutTree {
    layout_document_with_form_scrolling(
        document,
        viewport_width,
        viewport_height,
        images_and_backgrounds,
        generated_images,
        (
            styles_and_scroll.0,
            styles_and_scroll.1,
            styles_and_scroll.2,
            &std::collections::HashMap::new(),
        ),
        measurer,
    )
}

/// Style, CSS scroll and native input visible starts for first-party forms.
pub type FormLayoutState<'a> = (
    &'a ComputedStyleMap,
    &'a std::collections::HashMap<usize, i32>,
    &'a std::collections::HashMap<usize, i32>,
    &'a std::collections::HashMap<usize, usize>,
);

/// Native form horizontal scroll uses scalar start positions, not CSS scrollLeft.
pub fn layout_document_with_form_scrolling(
    document: &Document,
    viewport_width: i32,
    viewport_height: i32,
    images_and_backgrounds: (&ImageResources, &ImageResources),
    generated_images: &GeneratedImageResources,
    styles_and_scroll: FormLayoutState<'_>,
    measurer: &mut dyn TextMeasurer,
) -> LayoutTree {
    flow::layout(
        document,
        viewport_width,
        viewport_height,
        images_and_backgrounds,
        generated_images,
        styles_and_scroll,
        measurer,
    )
}

/// A measured textarea visual row, addressed in Unicode scalar positions.
/// A soft break shares its boundary with the next row; an explicit newline
/// is omitted from both runs but remains in the original DOM value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextareaVisualLine {
    pub start: usize,
    pub end: usize,
}

/// First-party bounded hard/soft wrapping shared by layout and native editing.
/// A character wider than the box occupies its own row; CSS glyph clipping
/// remains the painter's responsibility. Positions never split UTF-8 scalars.
pub fn textarea_visual_lines(
    value: &str,
    width: i32,
    font_size: i32,
    measurer: &mut dyn TextMeasurer,
) -> Vec<TextareaVisualLine> {
    let chars: Vec<char> = value.chars().take(4096).collect();
    let mut result = Vec::new();
    let mut start = 0usize;
    loop {
        let hard_end = chars[start..]
            .iter()
            .position(|ch| *ch == '\n')
            .map_or(chars.len(), |index| start + index);
        if start == hard_end {
            result.push(TextareaVisualLine { start, end: start });
        } else {
            let mut position = start;
            while position < hard_end {
                let mut low = position;
                let mut high = hard_end;
                while low < high {
                    let mid = low + (high - low).div_ceil(2);
                    let candidate: String = chars[position..mid].iter().collect();
                    let measured = measurer
                        .measure(&candidate, font_size, FontWeight::Normal, FontStyle::Normal)
                        .width;
                    if measured <= width.max(0) {
                        low = mid;
                    } else {
                        high = mid - 1;
                    }
                }
                let mut end = low.max(position + 1);
                if end < hard_end && end > position + 1 {
                    // Prefer a word boundary if it fits; retain whitespace in
                    // the source range so DOM caret offsets stay reversible.
                    if let Some(last_space) = chars[position..end]
                        .iter()
                        .rposition(|ch| *ch == ' ' || *ch == '\t')
                        && last_space > 0
                    {
                        end = position + last_space + 1;
                    }
                }
                result.push(TextareaVisualLine {
                    start: position,
                    end,
                });
                position = end;
            }
        }
        if hard_end == chars.len() {
            break;
        }
        start = hard_end + 1;
    }
    result
}

#[derive(Debug, Clone, Copy)]
pub struct TextMetrics {
    pub width: i32,
    pub ascent: i32,
    pub descent: i32,
}

/// The layout algorithm owns wrapping and placement; this supplies only font extents.
pub trait TextMeasurer {
    fn measure(
        &mut self,
        text: &str,
        font_size: i32,
        weight: FontWeight,
        style: FontStyle,
    ) -> TextMetrics;
}

pub struct ApproximateTextMeasurer;
impl TextMeasurer for ApproximateTextMeasurer {
    fn measure(
        &mut self,
        text: &str,
        font_size: i32,
        _weight: FontWeight,
        _style: FontStyle,
    ) -> TextMetrics {
        TextMetrics {
            width: ((text.chars().count() as f32) * font_size as f32 * 0.55).ceil() as i32,
            ascent: font_size * 4 / 5,
            descent: font_size - font_size * 4 / 5,
        }
    }
}

mod flow;
mod inline;
mod masks;
mod replaced;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_blocks_use_nearest_positioned_padding_box_and_leave_flow_unchanged() {
        let document = op_html::parse_document(
            "<style>
               body { margin:0 }
               #parent { position:relative; width:200px; height:100px; padding:10px; margin:0; background:red }
               #absolute { position:absolute; left:30px; top:20px; width:40px; height:30px; margin:0; background:blue }
               #flow { width:50px; height:20px; margin:0; background:green }
             </style>
             <div id=parent><div id=absolute></div><div id=flow></div></div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let page = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let parent = page
            .box_decorations
            .iter()
            .find(|box_| box_.background == CssColor::RED.into())
            .unwrap();
        let absolute = page
            .box_decorations
            .iter()
            .find(|box_| box_.background == CssColor::BLUE.into())
            .unwrap();
        let flow = page
            .box_decorations
            .iter()
            .find(|box_| box_.background == CssColor::GREEN.into())
            .unwrap();

        assert_eq!(
            (parent.x, parent.y, parent.width, parent.height),
            (32, 28, 220, 120)
        );
        assert_eq!(
            (absolute.x, absolute.y, absolute.width, absolute.height),
            (62, 48, 40, 30)
        );
        assert_eq!((flow.x, flow.y, flow.width, flow.height), (42, 38, 50, 20));
    }

    #[test]
    fn absolute_auto_margins_respect_insets_instead_of_centering_in_viewport() {
        let document = op_html::parse_document(
            "<style>
                body { margin:0 }
                #balanced { position:fixed; left:20px; right:30px; top:0;
                    width:100px; height:10px; margin:auto; background:blue }
                #one-auto { position:fixed; left:20px; right:30px; top:20px;
                    width:100px; height:10px; margin-left:auto; margin-right:10px; background:red }
                #one-inset { position:fixed; left:10px; top:40px;
                    width:90px; height:10px; margin:auto; background:green }
                #right-only { position:fixed; right:30px; top:60px;
                    width:100px; height:10px; margin:auto; background:black }
              </style>
              <div id=balanced></div><div id=one-auto></div>
              <div id=one-inset></div><div id=right-only></div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let page = layout_document_with_computed_styles_and_viewport_metrics(
            &document,
            800,
            600,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let locate = |color: CssColor| {
            let box_ = page
                .box_decorations
                .iter()
                .find(|box_| box_.background == color.into())
                .unwrap();
            (box_.x, box_.width)
        };
        assert_eq!(locate(CssColor::BLUE), (345, 100));
        assert_eq!(locate(CssColor::RED), (660, 100));
        assert_eq!(locate(CssColor::GREEN), (10, 90));
        assert_eq!(locate(CssColor::BLACK), (670, 100));
    }

    #[test]
    fn absolute_overconstraints_obey_direction_and_negative_auto_margin_rules() {
        let document = op_html::parse_document(
            "<style>
                body { margin:0 }
                #ltr { direction:ltr; position:fixed; left:20px; right:30px; top:0;
                    width:100px; height:10px; margin:0 10px; background:blue }
                #rtl { direction:rtl; position:fixed; left:20px; right:30px; top:20px;
                    width:100px; height:10px; margin:0 10px; background:red }
                #negative-ltr { direction:ltr; position:fixed; left:40px; right:50px; top:40px;
                    width:760px; height:10px; margin:auto; background:green }
                #negative-rtl { direction:rtl; position:fixed; left:40px; right:50px; top:60px;
                    width:760px; height:10px; margin:auto; background:black }
              </style>
              <div id=ltr></div><div id=rtl></div>
              <div id=negative-ltr></div><div id=negative-rtl></div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let page = layout_document_with_computed_styles_and_viewport_metrics(
            &document,
            800,
            600,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let locate = |color: CssColor| {
            let box_ = page
                .box_decorations
                .iter()
                .find(|box_| box_.background == color.into())
                .unwrap();
            (box_.x, box_.width)
        };
        assert_eq!(locate(CssColor::BLUE), (30, 100));
        assert_eq!(locate(CssColor::RED), (660, 100));
        assert_eq!(locate(CssColor::GREEN), (40, 760));
        assert_eq!(locate(CssColor::BLACK), (-10, 760));
    }

    #[test]
    fn absolute_vertical_auto_margins_respect_insets_and_definite_height() {
        let document = op_html::parse_document(
            "<style>
                body { margin:0 }
                #balanced { position:fixed; top:20px; bottom:30px; left:0;
                    width:10px; height:100px; margin:auto; background:blue }
                #one-auto { position:fixed; top:20px; bottom:30px; left:20px;
                    width:10px; height:100px; margin-top:auto; margin-bottom:10px; background:red }
                #top-only { position:fixed; top:10px; left:40px;
                    width:10px; height:100px; margin:auto; background:green }
                #bottom-only { position:fixed; bottom:20px; left:60px;
                    width:10px; height:100px; margin:auto; background:black }
              </style>
              <div id=balanced></div><div id=one-auto></div>
              <div id=top-only></div><div id=bottom-only></div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let page = layout_document_with_computed_styles_and_viewport_metrics(
            &document,
            800,
            600,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let locate = |color: CssColor| {
            let box_ = page
                .box_decorations
                .iter()
                .find(|box_| box_.background == color.into())
                .unwrap();
            (box_.y, box_.height)
        };
        assert_eq!(locate(CssColor::BLUE), (245, 100));
        assert_eq!(locate(CssColor::RED), (460, 100));
        assert_eq!(locate(CssColor::GREEN), (10, 100));
        assert_eq!(locate(CssColor::BLACK), (480, 100));
    }

    #[test]
    fn absolute_vertical_negative_auto_margin_does_not_shift_top_edge() {
        let document = op_html::parse_document(
            "<style>
                body { margin:0 }
                #negative { position:fixed; top:40px; bottom:50px; left:0;
                    width:10px; height:560px; margin:auto; background:blue }
              </style><div id=negative></div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let page = layout_document_with_computed_styles_and_viewport_metrics(
            &document,
            800,
            600,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let positioned = page
            .box_decorations
            .iter()
            .find(|box_| box_.background == CssColor::BLUE.into())
            .unwrap();
        assert_eq!((positioned.y, positioned.height), (40, 560));
    }

    #[test]
    fn fixed_blocks_use_viewport_coordinates_and_do_not_consume_flow_space() {
        let document = op_html::parse_document(
            "<style>
               body { margin:0 }
               #fixed { position:fixed; left:10px; top:15px; width:40px; height:20px; margin:0; background:blue }
               #flow { width:50px; height:20px; margin:0; background:green }
             </style>
             <div id=fixed></div><div id=flow></div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let page = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let fixed = page
            .box_decorations
            .iter()
            .find(|box_| box_.background == CssColor::BLUE.into())
            .unwrap();
        let flow = page
            .box_decorations
            .iter()
            .find(|box_| box_.background == CssColor::GREEN.into())
            .unwrap();

        assert_eq!(
            (fixed.x, fixed.y, fixed.width, fixed.height),
            (10, 15, 40, 20)
        );
        assert_eq!((flow.x, flow.y, flow.width, flow.height), (32, 28, 50, 20));
    }

    #[test]
    fn fixed_bottom_and_percentage_right_resolve_against_viewport() {
        let document = op_html::parse_document(
            "<style>
               body { margin:0 }
               #fixed { position:fixed; right:10%; bottom:10%; width:40px; height:20px; margin:0; background:blue }
             </style>
             <div id=fixed></div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let page = layout_document_with_computed_styles_and_viewport_metrics(
            &document,
            800,
            600,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let fixed = page
            .box_decorations
            .iter()
            .find(|box_| box_.background == CssColor::BLUE.into())
            .unwrap();
        assert_eq!(
            (fixed.x, fixed.y, fixed.width, fixed.height),
            (680, 520, 40, 20)
        );
    }

    #[test]
    fn absolute_auto_size_stretches_between_all_four_insets() {
        let document = op_html::parse_document(
            "<style>
               body { margin:0 }
               #parent { position:relative; width:200px; height:100px; padding:10px; margin:0; background:red }
               #absolute { position:absolute; left:25%; right:25%; top:10%; bottom:20%; margin:0; background:blue }
             </style>
             <div id=parent><div id=absolute></div></div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let page = layout_document_with_computed_styles_and_viewport_metrics(
            &document,
            800,
            600,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let absolute = page
            .box_decorations
            .iter()
            .find(|box_| box_.background == CssColor::BLUE.into())
            .unwrap();
        assert_eq!(
            (absolute.x, absolute.y, absolute.width, absolute.height),
            (87, 40, 110, 84)
        );
    }

    #[test]
    fn percentage_height_uses_clamped_definite_positioned_parent_height() {
        let document = op_html::parse_document(
            "<style>
               body { margin:0 }
               #parent { position:absolute; width:100px; height:200px; max-height:100px; margin:0; background:red }
               #child { width:50%; height:50%; margin:0; background:blue }
             </style>
             <div id=parent><div id=child></div></div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let page = layout_document_with_computed_styles_and_viewport_metrics(
            &document,
            800,
            600,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let parent = page
            .box_decorations
            .iter()
            .find(|box_| box_.background == CssColor::RED.into())
            .unwrap();
        let child = page
            .box_decorations
            .iter()
            .find(|box_| box_.background == CssColor::BLUE.into())
            .unwrap();
        assert_eq!((parent.width, parent.height), (100, 100));
        assert_eq!((child.width, child.height), (50, 50));
    }

    #[test]
    fn relative_blocks_shift_visually_without_moving_following_flow() {
        let document = op_html::parse_document(
            "<style>
               body { margin:0 }
               #relative { position:relative; left:15px; top:7px; width:40px; height:20px; margin:0; background:blue }
               #after { width:40px; height:20px; margin:0; background:green }
             </style>
             <div id=relative></div><div id=after></div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let page = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let relative = page
            .box_decorations
            .iter()
            .find(|box_| box_.background == CssColor::BLUE.into())
            .unwrap();
        let after = page
            .box_decorations
            .iter()
            .find(|box_| box_.background == CssColor::GREEN.into())
            .unwrap();

        assert_eq!((relative.x, relative.y), (47, 35));
        assert_eq!((after.x, after.y), (32, 48));
    }

    #[test]
    fn image_hit_uses_the_final_paint_clip_and_keeps_unclipped_focus_bounds() {
        let document = op_html::parse_document(
            "<body><div style='overflow:hidden;height:10px;width:80px'>\
             <img style='display:block;width:40px;height:40px;position:relative;left:8px'></div></body>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let mut node = document.root();
        while let Some(&first) = document.children(node).last() {
            node = first;
        }
        assert_eq!(document.element(node).unwrap().tag_name, "img");
        let image = RasterImage::from_premultiplied_bgra(1, 1, vec![255; 4]).unwrap();
        let images = ImageResources::from([(node, Arc::new(image))]);
        let page = layout_document_with_computed_styles_and_metrics(
            &document,
            640,
            &images,
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let image = &page.image_boxes[0];
        let hit = page.click_regions.iter().find(|r| r.node == node).unwrap();
        let focus = page.focus_regions.iter().find(|r| r.node == node).unwrap();
        assert_eq!((hit.x, hit.y), (image.x, image.y));
        assert_eq!((hit.width, hit.height), (40, 10));
        assert_eq!((focus.width, focus.height), (40, 40));
    }

    #[test]
    fn block_dom_images_use_intrinsic_width_auto_margins_and_collapsed_vertical_margins() {
        let document = op_html::parse_document(
            "<style>p { width:200px } img { display:block; padding:4px; border:2px solid red; background:blue } #first { margin:0 auto 20px } #second { width:50%; height:40px; box-sizing:border-box; margin:12px 10px 5px auto }</style><p><a href=next.html><img id=first></a><img id=second>Tail</p>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let image = Arc::new(
            RasterImage::from_premultiplied_bgra(100, 50, vec![255; 100 * 50 * 4]).unwrap(),
        );
        let mut images = ImageResources::new();
        let mut nodes = vec![document.root()];
        while let Some(node) = nodes.pop() {
            if document
                .element(node)
                .is_some_and(|element| element.tag_name == "img")
            {
                images.insert(node, image.clone());
            }
            nodes.extend(document.children(node));
        }
        let page = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &images,
            &computed,
            &mut ApproximateTextMeasurer,
        );
        assert_eq!(page.image_boxes.len(), 2);
        let boxes = page
            .box_decorations
            .iter()
            .filter(|decoration| decoration.border_left.width == 2)
            .collect::<Vec<_>>();
        assert_eq!((boxes[0].width, boxes[0].height), (112, 62));
        assert_eq!((boxes[0].x, boxes[0].y), (76, 28));
        assert_eq!((page.image_boxes[0].x, page.image_boxes[0].y), (82, 34));
        assert_eq!(page.image_boxes[0].href.as_deref(), Some("next.html"));
        assert_eq!((boxes[1].width, boxes[1].height), (100, 40));
        assert_eq!(boxes[1].x, 122);
        assert_eq!(boxes[1].y, boxes[0].y + boxes[0].height + 20);
        assert_eq!(
            (page.image_boxes[1].width, page.image_boxes[1].height),
            (88, 28)
        );
        assert!(page.text_boxes[0].y >= boxes[1].y + boxes[1].height + 5);
    }

    #[test]
    fn generated_block_image_replacements_share_size_margin_and_decoration_geometry() {
        let document = op_html::parse_document(
            "<style>p { width:200px } a::before { display:block; content:url(icon.png); width:100px; height:40px; box-sizing:border-box; padding:4px; border:2px solid red; background:blue; margin:8px auto 12px }</style><p><a href=next.html>Body</a></p>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let image = Arc::new(
            RasterImage::from_premultiplied_bgra(100, 50, vec![255; 100 * 50 * 4]).unwrap(),
        );
        let mut generated = GeneratedImageResources::new();
        let mut nodes = vec![document.root()];
        while let Some(node) = nodes.pop() {
            if computed
                .pseudo_style_for(node, op_css::PseudoElement::Before)
                .is_some()
            {
                generated.insert((node, op_css::PseudoElement::Before, 0), image.clone());
            }
            nodes.extend(document.children(node));
        }
        let page = layout_document_with_resources_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &generated,
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let image = &page.image_boxes[0];
        assert_eq!((image.width, image.height), (88, 28));
        let decoration = page
            .box_decorations
            .iter()
            .find(|decoration| decoration.border_left.width == 2)
            .unwrap();
        assert_eq!(
            (
                decoration.x,
                decoration.y,
                decoration.width,
                decoration.height
            ),
            (82, 36, 100, 40)
        );
        assert_eq!((image.x, image.y), (88, 42));
        assert_eq!(image.href.as_deref(), Some("next.html"));
        assert!(page.text_boxes[0].y >= 88);
    }

    #[test]
    fn sole_inline_generated_images_use_css_sizes_and_own_decorated_boxes() {
        let document = op_html::parse_document(
            "<style>a::before { content:url(icon.png); width:64px; height:44px; box-sizing:border-box; padding:4px; border:2px solid red; background:blue } a::after { content:'' url(icon.png); width:200px; height:100px }</style><p><a href=next.html>Body</a></p>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let mut generated = GeneratedImageResources::new();
        let image =
            Arc::new(RasterImage::from_premultiplied_bgra(80, 32, vec![255; 80 * 32 * 4]).unwrap());
        let mut nodes = vec![document.root()];
        while let Some(node) = nodes.pop() {
            for pseudo in [op_css::PseudoElement::Before, op_css::PseudoElement::After] {
                if computed.pseudo_style_for(node, pseudo).is_some() {
                    generated.insert((node, pseudo, 0), image.clone());
                }
            }
            nodes.extend(document.children(node));
        }
        let page = layout_document_with_resources_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &generated,
            &computed,
            &mut ApproximateTextMeasurer,
        );
        assert_eq!(page.image_boxes.len(), 2);
        let before = &page.image_boxes[0];
        assert_eq!((before.width, before.height), (52, 32));
        let decoration = page
            .box_decorations
            .iter()
            .find(|decoration| decoration.border_left.width == 2)
            .unwrap();
        assert_eq!((decoration.width, decoration.height), (64, 44));
        assert_eq!((before.x, before.y), (decoration.x + 6, decoration.y + 6));
        assert_eq!(before.href.as_deref(), Some("next.html"));
        assert_eq!(
            (page.image_boxes[1].width, page.image_boxes[1].height),
            (80, 32)
        );
        let body = &page.text_boxes[0];
        assert_eq!(body.x, decoration.x + decoration.width);
    }

    #[test]
    fn css_image_sizes_override_attributes_and_use_containing_width_box_sizing_and_limits() {
        for (attributes, css, expected) in [
            ("width=300 height=150", "width:80px;height:auto", (80, 40)),
            ("width=300 height=150", "width:auto;height:auto", (100, 50)),
            ("", "height:30px", (60, 30)),
            ("", "width:50%", (100, 50)),
            ("", "font-size:20px;width:2em", (40, 20)),
            (
                "",
                "width:80px;height:50px;padding:6px;border:2px solid red;box-sizing:border-box",
                (64, 34),
            ),
            ("", "width:auto;height:auto;max-width:60px", (60, 30)),
            ("", "width:auto;height:auto;min-width:140px", (140, 70)),
            ("", "width:80px;min-height:60px", (80, 60)),
            ("", "width:80px;height:50%", (80, 40)),
            (
                "",
                "width:auto;height:auto;min-width:100px;max-width:50px",
                (100, 50),
            ),
            ("", "width:0;min-width:40px", (40, 20)),
        ] {
            let document = op_html::parse_document(&format!(
                "<style>p {{ width:200px }} img {{ {css} }}</style><p><img {attributes}></p>"
            ));
            let computed =
                compute_styles(&document, &op_css::collect_author_styles(&document).styles);
            let mut images = ImageResources::new();
            let image = Arc::new(
                RasterImage::from_premultiplied_bgra(100, 50, vec![255; 100 * 50 * 4]).unwrap(),
            );
            let mut nodes = vec![document.root()];
            while let Some(node) = nodes.pop() {
                if document
                    .element(node)
                    .is_some_and(|element| element.tag_name == "img")
                {
                    images.insert(node, image.clone());
                }
                nodes.extend(document.children(node));
            }
            let page = layout_document_with_computed_styles_and_metrics(
                &document,
                800,
                &images,
                &computed,
                &mut ApproximateTextMeasurer,
            );
            assert_eq!(page.image_boxes.len(), 1, "{css}");
            assert_eq!(
                (page.image_boxes[0].width, page.image_boxes[0].height),
                expected,
                "{attributes}: {css}"
            );
        }
    }

    #[test]
    fn image_padding_borders_and_background_form_atomic_inline_boxes() {
        let document = op_html::parse_document(
            "<style>p { width:176px } img { padding:3px 5px; border:2px solid red; background:blue }</style><p>X<a href='next.html'><img width=100 height=50></a><img width=100 height=50>Y</p>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let mut images = ImageResources::new();
        let image = Arc::new(RasterImage::from_premultiplied_bgra(2, 2, vec![255; 16]).unwrap());
        let mut nodes = vec![document.root()];
        while let Some(node) = nodes.pop() {
            if document
                .element(node)
                .is_some_and(|element| element.tag_name == "img")
            {
                images.insert(node, image.clone());
            }
            nodes.extend(document.children(node));
        }
        let page = layout_document_with_computed_styles_and_metrics(
            &document,
            240,
            &images,
            &computed,
            &mut ApproximateTextMeasurer,
        );
        assert_eq!(page.image_boxes.len(), 2);
        let boxes = page
            .box_decorations
            .iter()
            .filter(|decoration| decoration.border_left.width == 2)
            .collect::<Vec<_>>();
        assert_eq!(boxes.len(), 2);
        for (image, decoration) in page.image_boxes.iter().zip(&boxes) {
            assert_eq!((image.width, image.height), (100, 50));
            assert_eq!((decoration.width, decoration.height), (114, 60));
            assert_eq!((image.x, image.y), (decoration.x + 7, decoration.y + 5));
            assert_eq!(decoration.background, CssColor::BLUE.into());
            assert_eq!(decoration.border_top.color, CssColor::RED.into());
        }
        assert_eq!(page.image_boxes[0].href.as_deref(), Some("next.html"));
        assert!(boxes[1].y >= boxes[0].y + boxes[0].height);
        let before = page
            .text_boxes
            .iter()
            .find(|text| text.text == "X")
            .unwrap();
        assert_eq!(boxes[0].x, before.x + before.width);
        let after = page
            .text_boxes
            .iter()
            .find(|text| text.text == "Y")
            .unwrap();
        assert_eq!(after.x, boxes[1].x + boxes[1].width);
    }

    #[test]
    fn decorated_images_fit_content_width_and_respect_nowrap() {
        for nowrap in [false, true] {
            let document = op_html::parse_document(&format!(
                "<style>p {{ width:176px; white-space:{} }} img {{ padding:4px; border:2px solid red }}</style><p><img width=500 height=250><img width=100 height=50></p>",
                if nowrap { "nowrap" } else { "normal" }
            ));
            let computed =
                compute_styles(&document, &op_css::collect_author_styles(&document).styles);
            let mut images = ImageResources::new();
            let image =
                Arc::new(RasterImage::from_premultiplied_bgra(2, 2, vec![255; 16]).unwrap());
            let mut nodes = vec![document.root()];
            while let Some(node) = nodes.pop() {
                if document
                    .element(node)
                    .is_some_and(|element| element.tag_name == "img")
                {
                    images.insert(node, image.clone());
                }
                nodes.extend(document.children(node));
            }
            let page = layout_document_with_computed_styles_and_metrics(
                &document,
                240,
                &images,
                &computed,
                &mut ApproximateTextMeasurer,
            );
            assert_eq!(
                (page.image_boxes[0].width, page.image_boxes[0].height),
                (164, 82)
            );
            let boxes = page
                .box_decorations
                .iter()
                .filter(|decoration| decoration.border_left.width == 2)
                .collect::<Vec<_>>();
            assert_eq!(boxes[0].width, 176);
            if nowrap {
                assert_eq!(boxes[0].y + boxes[0].height, boxes[1].y + boxes[1].height);
                assert_eq!(boxes[1].x, boxes[0].x + boxes[0].width);
            } else {
                assert!(boxes[1].y >= boxes[0].y + boxes[0].height);
            }
        }
    }

    #[test]
    fn generated_images_share_inline_baselines_order_wrapping_and_block_flow() {
        let document = op_html::parse_document(
            "<style>a::before { content:'Before' url(icon.png) 'After' } p::after { content:url(icon.png); display:block; margin-top:8px }</style><p><a href='next.html'>Body</a></p><p>Tail</p>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let mut generated = GeneratedImageResources::new();
        let mut nodes = vec![document.root()];
        let image =
            Arc::new(RasterImage::from_premultiplied_bgra(80, 32, vec![255; 80 * 32 * 4]).unwrap());
        while let Some(node) = nodes.pop() {
            for pseudo in [op_css::PseudoElement::Before, op_css::PseudoElement::After] {
                if let Some(style) = computed.pseudo_style_for(node, pseudo) {
                    for (index, item) in style.items.iter().enumerate() {
                        if matches!(item, op_css::GeneratedContentItem::Image { .. }) {
                            generated.insert((node, pseudo, index), image.clone());
                        }
                    }
                }
            }
            nodes.extend(document.children(node));
        }
        let page = layout_document_with_resources_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &generated,
            &computed,
            &mut ApproximateTextMeasurer,
        );
        assert_eq!(page.image_boxes.len(), 3);
        let before = page
            .text_boxes
            .iter()
            .find(|text| text.text.contains("Before"))
            .unwrap();
        let after = page
            .text_boxes
            .iter()
            .find(|text| text.text.contains("After"))
            .unwrap();
        let inline_image = &page.image_boxes[0];
        assert_eq!(inline_image.href.as_deref(), Some("next.html"));
        assert_eq!(inline_image.x, before.x + before.width);
        assert_eq!(after.x, inline_image.x + inline_image.width);
        assert_eq!(
            inline_image.y + inline_image.height,
            before.y + before.font_size * 4 / 5
        );
        assert!(page.image_boxes[1].y > inline_image.y);
        let tail = page
            .text_boxes
            .iter()
            .find(|text| text.text == "Tail")
            .unwrap();
        assert!(tail.y >= page.image_boxes[1].y + page.image_boxes[1].height);
        let narrow = layout_document_with_resources_and_metrics(
            &document,
            240,
            &ImageResources::new(),
            &generated,
            &computed,
            &mut ApproximateTextMeasurer,
        );
        assert!(narrow.content_height > page.content_height);
        assert!(
            narrow
                .image_boxes
                .iter()
                .all(|image| image.x + image.width <= 208)
        );
    }

    #[test]
    fn sizes_image_boxes_preserves_text_order_and_uses_alt_for_failure() {
        let mut document = Document::new();
        let p = document.create_element("p");
        document.append_child(document.root(), p).unwrap();
        let before = document.create_text("before");
        document.append_child(p, before).unwrap();
        let image_node = document.create_element_with_attributes(
            "img",
            vec![op_dom::Attribute {
                name: "width".into(),
                value: "400".into(),
            }],
        );
        document.append_child(p, image_node).unwrap();
        let after = document.create_text("after");
        document.append_child(p, after).unwrap();
        let failed = document.create_element_with_attributes(
            "img",
            vec![op_dom::Attribute {
                name: "alt".into(),
                value: "fallback".into(),
            }],
        );
        document.append_child(p, failed).unwrap();
        let mut images = ImageResources::new();
        images.insert(
            image_node,
            Arc::new(RasterImage::from_premultiplied_bgra(2, 1, vec![255; 8]).unwrap()),
        );
        let layout = layout_document_with_images(&document, 264, &images);
        assert_eq!(
            (layout.image_boxes[0].width, layout.image_boxes[0].height),
            (200, 100)
        );
        assert_eq!(layout.text_boxes[0].text, "before");
        assert!(layout.text_boxes[0].y < layout.image_boxes[0].y);
        assert!(layout.text_boxes[1].y >= layout.image_boxes[0].y + 100);
        assert_eq!(layout.text_boxes[1].text, "afterfallback");
    }

    #[test]
    fn caps_extreme_aspect_ratios_and_zero_sized_fallbacks() {
        let mut document = Document::new();
        let node = document.create_element_with_attributes(
            "img",
            vec![op_dom::Attribute {
                name: "width".into(),
                value: "4096".into(),
            }],
        );
        document.append_child(document.root(), node).unwrap();
        let hidden = document.create_element_with_attributes(
            "img",
            vec![
                op_dom::Attribute {
                    name: "width".into(),
                    value: "0".into(),
                },
                op_dom::Attribute {
                    name: "alt".into(),
                    value: "hidden".into(),
                },
            ],
        );
        document.append_child(document.root(), hidden).unwrap();
        let mut images = ImageResources::new();
        images.insert(
            node,
            Arc::new(RasterImage::from_premultiplied_bgra(1, 4096, vec![255; 4096 * 4]).unwrap()),
        );
        let layout = layout_document_with_images(&document, 800, &images);
        assert_eq!(
            (layout.image_boxes[0].width, layout.image_boxes[0].height),
            (1, 4096)
        );
        assert!(layout.text_boxes.is_empty());
    }
    use op_dom::Document;

    #[test]
    fn lays_out_heading_and_paragraph_with_distinct_styles() {
        let mut document = Document::new();
        let body = document.create_element("body");
        let h1 = document.create_element("h1");
        let h1_text = document.create_text("OPBrowser");
        let p = document.create_element("p");
        let p_text = document.create_text("First paragraph");

        document.append_child(document.root(), body).unwrap();
        document.append_child(body, h1).unwrap();
        document.append_child(h1, h1_text).unwrap();
        document.append_child(body, p).unwrap();
        document.append_child(p, p_text).unwrap();

        let layout = layout_document(&document, 800);

        assert_eq!(layout.text_boxes.len(), 2);
        assert_eq!(layout.text_boxes[0].text, "OPBrowser");
        assert_eq!(layout.text_boxes[0].font_size, 34);
        assert_eq!(layout.text_boxes[0].weight, FontWeight::Bold);
        assert_eq!(layout.text_boxes[1].font_size, 16);
        assert!(layout.text_boxes[1].y > layout.text_boxes[0].y);
    }

    #[test]
    fn block_box_model_changes_content_geometry_and_emits_decoration() {
        let document = op_html::parse_document(
            "<style>.box { margin:10px 20px; padding:8px 12px; background-color:#eef2ff; border:2px solid #4338ca }</style>
             <div class='box'>inside</div><p>after</p>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        assert_eq!(layout.box_decorations.len(), 1);
        let decoration = &layout.box_decorations[0];
        assert_eq!(decoration.x, 52);
        assert_eq!(decoration.width, 696);
        assert_eq!(decoration.border_top.width, 2);
        assert_eq!(decoration.border_right.width, 2);
        assert_eq!(decoration.border_bottom.width, 2);
        assert_eq!(decoration.border_left.width, 2);
        assert_eq!(
            decoration.background,
            TextColor {
                red: 0xee,
                green: 0xf2,
                blue: 0xff,
                alpha: 255,
            }
        );
        let inside = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "inside")
            .unwrap();
        let after = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "after")
            .unwrap();
        assert_eq!(inside.x, 66);
        assert!(inside.y >= decoration.y + 10);
        assert!(after.y >= decoration.y + decoration.height + 10);
    }

    #[test]
    fn resolves_percent_width_auto_margins_box_sizing_and_per_side_borders() {
        let document = op_html::parse_document(
            "<style>
                .card {
                    width:50%; min-width:300px; max-width:500px;
                    margin:10px auto; padding:10%;
                    box-sizing:border-box;
                    background-color:#eee;
                    border-left:4px solid red;
                    border-right:6px solid blue;
                }
             </style>
             <div class='card'>centered</div>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = &layout.box_decorations[0];
        assert_eq!(decoration.x, 216);
        assert_eq!(decoration.width, 368);
        assert_eq!(decoration.border_left.width, 4);
        assert_eq!(decoration.border_right.width, 6);
        assert_eq!(decoration.border_top.width, 0);
        let text = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "centered")
            .unwrap();
        assert_eq!(text.x, 294);
    }

    #[test]
    fn border_box_height_includes_padding_and_border() {
        let document = op_html::parse_document(
            "<div style='height:100px; padding:10px; border:2px solid red; box-sizing:border-box; background-color:white'>height</div>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        assert_eq!(layout.box_decorations[0].height, 100);
    }

    #[test]
    fn block_height_limits_keep_percentages_tied_to_definite_content() {
        let document = op_html::parse_document(
            "<div style='height:140px;min-height:100px;max-height:80px;box-sizing:border-box;\
             padding:10px;background:red'><div style='height:50%;background:blue'></div></div>\
             <div style='min-height:100px;background:red'>\
             <div style='height:50%;background:blue'><div style='height:12px'></div></div></div>",
        );
        let styles = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &styles.styles);
        let tree = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let heights: Vec<_> = tree.box_decorations.iter().map(|d| d.height).collect();
        assert_eq!(heights, [100, 40, 100, 12]);
    }

    #[test]
    fn bare_form_controls_keep_ancestor_blocks_from_collapsing() {
        for markup in [
            "<body><input value='Solo😊'><script>let a=1;</script></body>",
            "<body><div><span><input value='Solo😊'></span></div></body>",
            "<body><textarea>Solo😊</textarea></body>",
        ] {
            let document = op_html::parse_document(markup);
            let author = op_css::collect_author_styles(&document);
            let computed = op_css::compute_styles(&document, &author.styles);
            let layout = layout_document_with_computed_styles_and_metrics(
                &document,
                640,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            );
            assert!(
                layout
                    .text_boxes
                    .iter()
                    .any(|run| run.text.contains("Solo😊")),
                "text field is not painted for {markup}"
            );
            assert!(
                !layout.click_regions.is_empty(),
                "text field must have a click target for {markup}"
            );
        }
    }

    #[test]
    fn textarea_visual_lines_respect_unicode_newlines_words_and_tiny_widths() {
        let rows = textarea_visual_lines("AB猫😊EF\n\nxy", 21, 16, &mut ApproximateTextMeasurer);
        assert_eq!(
            rows,
            vec![
                TextareaVisualLine { start: 0, end: 2 },
                TextareaVisualLine { start: 2, end: 4 },
                TextareaVisualLine { start: 4, end: 6 },
                TextareaVisualLine { start: 7, end: 7 },
                TextareaVisualLine { start: 8, end: 10 },
            ]
        );
        let words = textarea_visual_lines("one two", 40, 16, &mut ApproximateTextMeasurer);
        assert_eq!(
            words,
            vec![
                TextareaVisualLine { start: 0, end: 4 },
                TextareaVisualLine { start: 4, end: 7 },
            ]
        );
        assert_eq!(
            textarea_visual_lines("猫😊", 0, 16, &mut ApproximateTextMeasurer),
            vec![
                TextareaVisualLine { start: 0, end: 1 },
                TextareaVisualLine { start: 1, end: 2 },
            ]
        );
        assert_eq!(
            textarea_visual_lines("a\n", 100, 16, &mut ApproximateTextMeasurer),
            vec![
                TextareaVisualLine { start: 0, end: 1 },
                TextareaVisualLine { start: 2, end: 2 },
            ]
        );
        assert_eq!(
            textarea_visual_lines("", 100, 16, &mut ApproximateTextMeasurer),
            vec![TextareaVisualLine { start: 0, end: 0 }]
        );
    }

    #[test]
    fn atomic_textarea_has_fixed_css_geometry_and_whole_box_hit_target() {
        let inspect = |html: &str, first: usize| {
            let doc = op_html::parse_document(html);
            let author = op_css::collect_author_styles(&doc);
            let styles = op_css::compute_styles(&doc, &author.styles);
            let mut pending = vec![doc.root()];
            let textarea = loop {
                let id = pending.pop().expect("textarea in test document");
                if doc
                    .element(id)
                    .is_some_and(|element| element.tag_name == "textarea")
                {
                    break id;
                }
                pending.extend(doc.children(id).iter().rev().copied());
            };
            let starts = [(textarea.index(), first)].into_iter().collect();
            let layout = layout_document_with_form_scrolling(
                &doc,
                900,
                600,
                (&ImageResources::new(), &ImageResources::new()),
                &GeneratedImageResources::new(),
                (
                    &styles,
                    &std::collections::HashMap::new(),
                    &std::collections::HashMap::new(),
                    &starts,
                ),
                &mut ApproximateTextMeasurer,
            );
            let region = layout
                .click_regions
                .iter()
                .find(|region| {
                    doc.element(region.node)
                        .is_some_and(|e| e.tag_name == "textarea")
                })
                .copied()
                .expect("one textarea hit rectangle");
            (region, layout)
        };
        let (base, normal) = inspect(
            "<body><span>before</span><textarea rows='2' cols='8'>first\nsecond\nthird\nfourth</textarea><span>after</span></body>",
            0,
        );
        assert_eq!(base.height, 40);
        assert_eq!(
            normal
                .click_regions
                .iter()
                .filter(|hit| hit.node == base.node)
                .count(),
            1
        );
        assert!(normal.text_boxes.iter().any(|run| run.text == "first"));
        assert!(normal.text_boxes.iter().any(|run| run.text == "second"));
        assert!(!normal.text_boxes.iter().any(|run| run.text == "third"));
        assert!(normal.text_boxes.iter().any(|run| run.text == "after"));

        let (scrolled, scrolled_layout) = inspect(
            "<body><span>before</span><textarea rows='2' cols='8'>first\nsecond\nthird\nfourth</textarea><span>after</span></body>",
            2,
        );
        assert_eq!((scrolled.width, scrolled.height), (base.width, base.height));
        assert!(
            !scrolled_layout
                .text_boxes
                .iter()
                .any(|run| run.text == "first")
        );
        assert!(
            scrolled_layout
                .text_boxes
                .iter()
                .any(|run| run.text == "third")
        );
        assert!(
            scrolled_layout
                .text_boxes
                .iter()
                .any(|run| run.text == "fourth")
        );

        let (fixed, long) = inspect(
            "<body><textarea style='width:110px;height:48px' rows='20'>猫😊猫😊猫😊猫😊猫😊猫😊\ntail</textarea></body>",
            0,
        );
        assert_eq!((fixed.width, fixed.height), (110, 48));
        assert!(long.text_boxes.iter().all(|run| run.width <= 110));
        let (_short, shortened) = inspect(
            "<body><textarea rows='2' cols='8'>short</textarea></body>",
            1000,
        );
        assert!(
            shortened.text_boxes.iter().any(|run| run.text == "short"),
            "a stale scroll position must clamp after script-shortened content"
        );
    }

    #[test]
    fn atomic_input_has_css_dimensions_even_with_no_text_or_a_long_value() {
        let input = |markup: &str| {
            let doc = op_html::parse_document(markup);
            let author = op_css::collect_author_styles(&doc);
            let styles = op_css::compute_styles(&doc, &author.styles);
            let layout = layout_document_with_computed_styles_and_metrics(
                &doc,
                900,
                &ImageResources::new(),
                &styles,
                &mut ApproximateTextMeasurer,
            );
            let hit = layout
                .click_regions
                .iter()
                .find(|hit| doc.element(hit.node).is_some_and(|e| e.tag_name == "input"))
                .copied()
                .expect("atomic input must retain one whole-box hit target");
            (hit, layout)
        };

        let (empty, empty_layout) =
            input("<body><input style='width:108px;height:37px' value=''></body>");
        assert_eq!((empty.width, empty.height), (108, 37));
        assert!(empty_layout.text_boxes.is_empty());
        assert_eq!(
            empty_layout
                .click_regions
                .iter()
                .filter(|hit| hit.node == empty.node)
                .count(),
            1
        );

        let long = "猫😊".repeat(120);
        let markup = format!(
            "<body><input size='160' style='width:108px;height:37px' value='{long}'></body>"
        );
        let (full, layout) = input(&markup);
        assert_eq!((full.width, full.height), (empty.width, empty.height));
        assert_eq!(
            layout
                .click_regions
                .iter()
                .filter(|hit| hit.node == full.node)
                .count(),
            1,
            "one atomic field hit box instead of individual fake space spans"
        );
        assert!(
            layout
                .text_boxes
                .iter()
                .any(|text| text.text.starts_with("猫😊") && text.width <= full.width),
            "only an in-bounds Unicode prefix should be drawn"
        );
        assert!(layout.content_height <= empty_layout.content_height + 1);
        assert!(
            layout
                .text_boxes
                .iter()
                .all(|text| !text.text.contains('�')),
            "truncation must never split a Unicode scalar"
        );
        let (hint_small, _) = input("<body><input size='2' value='abc'></body>");
        let (hint_large, _) = input("<body><input size='18' value='abc'></body>");
        assert!(hint_large.width > hint_small.width + 60);
        let (minimum, _) =
            input("<body><input style='width:12px;min-width:60px;max-width:80px'></body>");
        assert_eq!(minimum.width, 60);
    }

    #[test]
    fn atomic_input_resolves_css_content_box_and_border_box_dimensions() {
        let measure = |sizing: &str| {
            let markup = format!(
                "<body><input style='width:100px;height:40px;padding:8px;border:2px solid red;box-sizing:{sizing}' value='x'></body>"
            );
            let doc = op_html::parse_document(&markup);
            let author = op_css::collect_author_styles(&doc);
            let styles = op_css::compute_styles(&doc, &author.styles);
            let layout = layout_document_with_computed_styles_and_metrics(
                &doc,
                800,
                &ImageResources::new(),
                &styles,
                &mut ApproximateTextMeasurer,
            );
            let hit = layout
                .click_regions
                .iter()
                .find(|hit| {
                    doc.element(hit.node)
                        .is_some_and(|element| element.tag_name == "input")
                })
                .unwrap();
            let decoration = layout
                .box_decorations
                .iter()
                .find(|decoration| {
                    decoration.border_left.width == 2 && decoration.border_right.width == 2
                })
                .expect("CSS border still paints around atomic field");
            (hit.width, hit.height, decoration.width, decoration.height)
        };
        let content = measure("content-box");
        let border = measure("border-box");
        assert_eq!((content.0, content.1), (100, 40));
        assert_eq!((border.0, border.1), (80, 20));
        assert!(content.2 > border.2);
        assert!(content.3 > border.3);
    }

    #[test]
    fn atomic_input_preserves_inline_sibling_flow_and_password_mask() {
        let doc = op_html::parse_document(
            "<body><span>before</span><input type='password' size='8' value='секрет😊'><span>after</span></body>",
        );
        let author = op_css::collect_author_styles(&doc);
        let styles = op_css::compute_styles(&doc, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &doc,
            900,
            &ImageResources::new(),
            &styles,
            &mut ApproximateTextMeasurer,
        );
        let before = layout
            .text_boxes
            .iter()
            .find(|run| run.text == "before")
            .unwrap();
        let after = layout
            .text_boxes
            .iter()
            .find(|run| run.text == "after")
            .unwrap();
        let input = layout
            .click_regions
            .iter()
            .find(|hit| {
                doc.element(hit.node)
                    .is_some_and(|element| element.tag_name == "input")
            })
            .unwrap();
        assert!(before.x + before.width <= input.x);
        assert!(after.x >= input.x + input.width);
        assert_eq!(before.y, after.y);
        assert!(layout.text_boxes.iter().any(|run| run.text.contains('•')));
        assert!(
            !layout
                .text_boxes
                .iter()
                .any(|run| run.text.contains("секрет"))
        );
    }

    #[test]
    fn form_size_and_cols_hints_change_native_inline_control_width() {
        let extent = |markup: &str| {
            let doc = op_html::parse_document(markup);
            let author = op_css::collect_author_styles(&doc);
            let styles = op_css::compute_styles(&doc, &author.styles);
            let layout = layout_document_with_computed_styles_and_metrics(
                &doc,
                1000,
                &ImageResources::new(),
                &styles,
                &mut ApproximateTextMeasurer,
            );
            let controls: Vec<_> = layout
                .click_regions
                .iter()
                .filter(|hit| {
                    doc.element(hit.node).is_some_and(|element| {
                        matches!(element.tag_name.as_str(), "input" | "textarea")
                    })
                })
                .collect();
            let min = controls.iter().map(|r| r.x).min().unwrap();
            let max = controls.iter().map(|r| r.x + r.width).max().unwrap();
            max - min
        };
        assert!(
            extent("<body><input size='24' value='x'></body>")
                > extent("<body><input size='4' value='x'></body>") + 80
        );
        assert!(
            extent("<body><textarea cols='30' rows='2'>x</textarea></body>")
                > extent("<body><textarea cols='5' rows='2'>x</textarea></body>") + 80
        );
        // Column padding is per explicit row: swapping a short and long
        // textarea line must not inflate the final row's text width.
        assert_eq!(
            extent("<body><textarea cols='8' rows='2'>x\nab</textarea></body>"),
            extent("<body><textarea cols='8' rows='2'>ab\nx</textarea></body>")
        );
        // Invalid or hostile sizing hints fall back to small bounded grids.
        assert_eq!(
            extent("<body><input size='999999999999' value='x'></body>"),
            extent("<body><input size='160' value='x'></body>")
        );
    }

    #[test]
    fn textarea_rows_attribute_allocates_only_missing_inline_rows() {
        let heights = |markup: &str| {
            let doc = op_html::parse_document(markup);
            let author = op_css::collect_author_styles(&doc);
            let styles = op_css::compute_styles(&doc, &author.styles);
            layout_document_with_computed_styles_and_metrics(
                &doc,
                1000,
                &ImageResources::new(),
                &styles,
                &mut ApproximateTextMeasurer,
            )
            .content_height
        };
        let one = heights("<body><textarea cols='6' rows='1'>a</textarea></body>");
        let four = heights("<body><textarea cols='6' rows='4'>a</textarea></body>");
        assert!(four > one + 35, "rows=4 must reserve several real lines");
        let two_existing = heights("<body><textarea cols='6' rows='2'>a\nb</textarea></body>");
        let four_existing = heights("<body><textarea cols='6' rows='4'>a\nb</textarea></body>");
        assert!(four_existing > two_existing + 15);
    }

    #[test]
    fn hidden_only_input_does_not_create_a_fake_text_control() {
        let document = op_html::parse_document(
            "<body><input type='hidden' value='SECRET'><input hidden value='HIDE'></body>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            640,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        assert!(layout.text_boxes.is_empty());
        assert!(layout.click_regions.is_empty());
    }

    #[test]
    fn self_collapsing_block_in_inline_collapses_through_empty_parent() {
        let document = op_html::parse_document(
            "<style>
               .prior,.next { width:100px; height:20px; background:green }
               .parent { width:100px }
               .empty { width:100px; height:0; margin-top:30px; margin-bottom:40px; background:red }
             </style>
             <div class='prior'></div>
             <div class='parent'><span><div class='empty'></div></span></div>
             <div class='next'></div>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let green = layout
            .box_decorations
            .iter()
            .filter(|decoration| {
                decoration.background
                    == TextColor {
                        red: 0,
                        green: 128,
                        blue: 0,
                        alpha: 255,
                    }
            })
            .collect::<Vec<_>>();
        assert_eq!(green.len(), 2);
        assert_eq!(green[1].y - (green[0].y + green[0].height), 40);
        assert!(
            layout.box_decorations.iter().all(|decoration| {
                decoration.background
                    != TextColor {
                        red: 255,
                        green: 0,
                        blue: 0,
                        alpha: 255,
                    }
                    || decoration.height == 0
            }),
            "self-collapsing red block must not paint visible area"
        );
    }

    #[test]
    fn flow_root_avoids_left_float_like_explicit_reference_margin() {
        fn render(source: &str) -> LayoutTree {
            let document = op_html::parse_document(source);
            let author = op_css::collect_author_styles(&document);
            let computed = op_css::compute_styles(&document, &author.styles);
            layout_document_with_computed_styles_and_metrics(
                &document,
                800,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            )
        }

        let test = render(
            "<style>.float{float:left;width:20px;height:40px;background:pink}</style>
             <div style='border:1px solid'>
               <div class='float'></div>
               <span style='display:flow-root;border:1px solid'>x</span>
             </div>",
        );
        let reference = render(
            "<style>.float{float:left;width:20px;height:40px;background:pink}</style>
             <div style='border:1px solid'>
               <div class='float'></div>
               <div style='display:block;border:1px solid;margin-left:20px'>x</div>
             </div>",
        );

        assert_eq!(test.box_decorations, reference.box_decorations);
        assert_eq!(test.text_boxes, reference.text_boxes);
    }

    #[test]
    fn flow_root_contains_child_float_like_clearfix_reference() {
        fn render(source: &str) -> LayoutTree {
            let document = op_html::parse_document(source);
            let author = op_css::collect_author_styles(&document);
            let computed = op_css::compute_styles(&document, &author.styles);
            layout_document_with_computed_styles_and_metrics(
                &document,
                800,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            )
        }

        let test = render(
            "<style>.float{float:left;width:20px;height:40px;background:pink}</style>
             <div style='border:1px solid'>
               <span style='display:flow-root'><div class='float'></div></span>
             </div>",
        );
        let reference = render(
            "<style>
               .float{float:left;width:20px;height:40px;background:pink}
               .clearfix::after{content:'.';display:block;height:0;clear:both}
             </style>
             <div style='border:1px solid'>
               <div class='float'></div><div class='clearfix'></div>
             </div>",
        );

        assert_eq!(
            test.box_decorations
                .iter()
                .map(|box_| (box_.x, box_.y, box_.width, box_.height, box_.background))
                .collect::<Vec<_>>(),
            reference
                .box_decorations
                .iter()
                .map(|box_| (box_.x, box_.y, box_.width, box_.height, box_.background))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn flow_root_keeps_child_margins_inside_bfc() {
        fn render(source: &str) -> LayoutTree {
            let document = op_html::parse_document(source);
            let author = op_css::collect_author_styles(&document);
            let computed = op_css::compute_styles(&document, &author.styles);
            layout_document_with_computed_styles_and_metrics(
                &document,
                800,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            )
        }

        let test = render(
            "<div style='border:1px solid'>
               <span style='display:flow-root;margin:20px 0'>
                 <div style='margin:20px 0'>x</div>
               </span>
             </div>",
        );
        let reference = render(
            "<div style='border:1px solid'>
               <div style='margin:40px 0'><div>x</div></div>
             </div>",
        );

        assert_eq!(test.box_decorations, reference.box_decorations);
        assert_eq!(test.text_boxes, reference.text_boxes);
    }

    mod flex_baselines {
        use super::*;

        fn render(style: &str, items: &str) -> LayoutTree {
            let html = format!(
                "<body style='margin:0'><div style='display:flex;align-items:baseline;\
                 width:300px;font-size:16px;line-height:20px;{style}'>{items}</div>\
                 <div style='height:1px;background:#0f0'></div></body>"
            );
            let doc = op_html::parse_document(&html);
            let styles = op_css::collect_author_styles(&doc);
            let computed = op_css::compute_styles(&doc, &styles.styles);
            layout_document_with_computed_styles_and_metrics(
                &doc,
                800,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            )
        }

        fn baseline(tree: &LayoutTree, text: &str) -> i32 {
            let t = tree.text_boxes.iter().find(|t| t.text == text).unwrap();
            let metrics = ApproximateTextMeasurer.measure(&t.text, t.font_size, t.weight, t.style);
            t.y + metrics.ascent
        }

        fn rect(tree: &LayoutTree, rgb: (u8, u8, u8)) -> &BoxDecoration {
            tree.box_decorations
                .iter()
                .find(|d| (d.background.red, d.background.green, d.background.blue) == rgb)
                .unwrap()
        }

        #[test]
        fn first_baseline_tracks_mixed_fonts_anonymous_text_and_auto_margins() {
            let tree = render(
                "height:100px;align-items:first baseline",
                "A<div style='font-size:30px;line-height:38px;padding-top:3px'>B</div>\
                 <div style='align-self:baseline;margin-top:auto;padding-top:50px'>C</div>",
            );
            assert_eq!(baseline(&tree, "A"), baseline(&tree, "B"));
            let marker = rect(&tree, (0, 255, 0));
            assert_eq!(
                tree.text_boxes.iter().find(|t| t.text == "B").unwrap().y - (marker.y - 100),
                7
            );
            assert!(baseline(&tree, "C") > baseline(&tree, "A") + 50);
        }

        #[test]
        fn wrapped_rows_reserve_both_sides_of_each_shared_baseline() {
            for wrap in ["wrap", "wrap-reverse"] {
                let tree = render(
                    &format!("width:100px;flex-wrap:{wrap};row-gap:7px"),
                    "<div style='width:50px;padding-top:18px;background:red'>A</div>\
                     <div style='width:50px;padding-bottom:25px;background:blue'>B</div>\
                     <div style='width:50px;background:#ff0'>C</div>\
                     <div style='width:50px;padding-top:4px;background:black'>D</div>",
                );
                let red = rect(&tree, (255, 0, 0));
                let blue = rect(&tree, (0, 0, 255));
                let black = rect(&tree, (0, 0, 0));
                assert_eq!(baseline(&tree, "A"), baseline(&tree, "B"));
                assert_eq!(baseline(&tree, "C"), baseline(&tree, "D"));
                assert_eq!(blue.y - red.y, 18);
                assert_eq!(black.y - red.y, if wrap == "wrap" { 70 } else { -31 });
                assert_eq!(rect(&tree, (0, 255, 0)).y - red.y.min(black.y), 63 + 7 + 24);
            }
        }

        #[test]
        fn first_and_last_groups_are_independent_within_a_tall_row() {
            let tree = render(
                "height:120px;align-items:flex-start",
                "<div style='align-self:baseline;padding-top:5px;background:red'>A<br>B</div>\
                 <div style='align-self:first baseline'>C</div>\
                 <div style='align-self:last baseline;padding-bottom:8px'>D<br>E</div>\
                 <div style='align-self:last baseline;background:blue'>F</div>",
            );
            assert_eq!(baseline(&tree, "A"), baseline(&tree, "C"));
            assert_eq!(baseline(&tree, "E"), baseline(&tree, "F"));
            assert_eq!(rect(&tree, (0, 0, 255)).y - rect(&tree, (255, 0, 0)).y, 92);
        }

        #[test]
        fn empty_item_synthesizes_baseline_at_bottom_border_edge() {
            let tree = render(
                "",
                "<div style='width:30px;height:40px;border-bottom:3px solid black;\
                 margin:6px 0 14px;background:red'></div><div>B</div>",
            );
            let red = rect(&tree, (255, 0, 0));
            assert_eq!(baseline(&tree, "B"), red.y + red.height);
            assert_eq!(rect(&tree, (0, 255, 0)).y, red.y + red.height + 14);
        }

        #[test]
        fn flex_width_distinguishes_forced_breaks_from_source_whitespace() {
            let tree = render(
                "",
                "<div style='background:red'>Alpha<br>Bravo</div>\
                 <div style='background:blue'>Alpha\nBravo</div>",
            );
            let forced = rect(&tree, (255, 0, 0));
            let collapsed = rect(&tree, (0, 0, 255));
            assert_eq!(forced.height, 40);
            assert_eq!(collapsed.height, 20);
            assert!(forced.width * 2 < collapsed.width);
        }

        #[test]
        fn last_baseline_uses_the_final_line_after_flex_shrink() {
            let tree = render(
                "align-items:last baseline;width:100px",
                "<div style='width:120px'>word next</div>\
                 <div style='width:50px;flex-shrink:0'>C</div>",
            );
            assert!(baseline(&tree, "word") < baseline(&tree, "next"));
            assert_eq!(baseline(&tree, "next"), baseline(&tree, "C"));
        }

        #[test]
        fn nested_flex_exports_placed_line_baselines_to_outer_row() {
            for (alignment, label) in [("baseline", "A"), ("last baseline", "B")] {
                let tree = render(
                    &format!("align-items:{alignment}"),
                    "<div style='display:flex;align-items:center;height:80px;padding:4px;width:100px'>\
                     <div style='width:50px'>A<br>B</div></div><div>C</div>",
                );
                assert_eq!(baseline(&tree, label), baseline(&tree, "C"));
            }
        }

        #[test]
        fn inline_flex_uses_shared_first_baseline_in_surrounding_text() {
            let tree = render(
                "",
                "<div>A<span style='display:inline-flex;align-items:baseline;padding:5px'>\
                 <span style='padding-top:8px'>B<br>C</span><span>D</span></span></div>",
            );
            assert_eq!(baseline(&tree, "A"), baseline(&tree, "B"));
            assert_eq!(baseline(&tree, "A"), baseline(&tree, "D"));
        }

        #[test]
        fn absolute_descendant_cannot_supply_a_flex_items_last_baseline() {
            let tree = render(
                "align-items:last baseline",
                "<div style='position:relative;width:100px;padding:8px'>A<br>B\
                 <span style='position:absolute;top:80px'>C</span></div><div>D</div>",
            );
            assert_eq!(baseline(&tree, "B"), baseline(&tree, "D"));
            assert!(baseline(&tree, "C") > baseline(&tree, "D"));
        }

        #[test]
        fn columns_use_item_direction_for_baseline_fallback_edges() {
            for direction in ["ltr", "rtl"] {
                let tree = render(
                    &format!("direction:{direction};flex-direction:column"),
                    "<div style='width:40px;background:red;direction:rtl'>A</div>\
                     <div style='width:40px;background:blue;direction:rtl;align-self:last baseline'>B</div>",
                );
                assert_eq!(rect(&tree, (255, 0, 0)).x - rect(&tree, (0, 0, 255)).x, 260);
            }
        }
    }

    mod flex_geometry {
        use super::*;

        const RED: (u8, u8, u8) = (255, 0, 0);
        const BLUE: (u8, u8, u8) = (0, 0, 255);
        const LIME: (u8, u8, u8) = (0, 255, 0);

        fn render(container: &str, items: &str) -> LayoutTree {
            let html = format!(
                "<body style='margin:0'><div style='display:flex;flex-direction:column;\
                 width:120px;background:black;{container}'>{items}</div>\
                 <div style='height:1px;background:#0f0'></div></body>"
            );
            let document = op_html::parse_document(&html);
            let styles = op_css::collect_author_styles(&document);
            let computed = op_css::compute_styles(&document, &styles.styles);
            layout_document_with_computed_styles_and_metrics(
                &document,
                800,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            )
        }

        // Measure from the container's border box, independent of page insets.
        fn rect(tree: &LayoutTree, rgb: (u8, u8, u8)) -> (i32, i32, i32, i32) {
            let find = |rgb| {
                tree.box_decorations
                    .iter()
                    .find(|d| (d.background.red, d.background.green, d.background.blue) == rgb)
                    .unwrap()
            };
            let origin = find((0, 0, 0));
            let d = find(rgb);
            (d.x - origin.x, d.y - origin.y, d.width, d.height)
        }

        #[test]
        fn flex_auto_minimum_freezes_long_words_and_redistributes_shrinkage() {
            for (extra, expected) in [
                ("", 88),
                ("min-width:auto", 88),
                ("overflow:clip", 88),
                ("min-width:0", 60),
                ("overflow:hidden", 60),
                ("overflow:auto", 60),
                ("overflow-y:scroll", 60),
                ("min-width:70px", 70),
            ] {
                let tree = render(
                    "flex-direction:row;font-size:20px",
                    &format!(
                        "<div style='width:100px;background:red;{extra}'>abcdefgh</div>\
                              <div style='width:100px;background:blue'></div>"
                    ),
                );
                assert_eq!(rect(&tree, RED).2, expected, "{extra}");
                assert_eq!(rect(&tree, BLUE).0, expected, "{extra}");
                assert_eq!(rect(&tree, BLUE).2, 120 - expected, "{extra}");
            }
        }

        #[test]
        fn flex_zero_basis_growth_shares_space_before_freezing_content_minimums() {
            for (label, expected) in [("abcd", 60), ("abcdefgh", 88), ("ab cd", 60)] {
                let tree = render(
                    "flex-direction:row;font-size:20px",
                    &format!(
                        "<div style='flex:1;background:red'>{label}</div>\
                              <div style='flex:1;background:blue'>Z</div>"
                    ),
                );
                assert_eq!(rect(&tree, RED).2, expected, "{label}");
                assert_eq!(rect(&tree, BLUE).2, 120 - expected, "{label}");
            }
        }

        #[test]
        fn flex_auto_minimum_uses_forced_breaks_and_whitespace_before_wrapping() {
            for (label, whitespace, wraps) in [
                ("aaaa bbbb", "normal", false),
                ("aaaa bbbb", "nowrap", true),
                ("aaaa<br>bbbb", "nowrap", false),
            ] {
                let tree = render(
                    "flex-direction:row;flex-wrap:wrap;font-size:20px;align-items:flex-start",
                    &format!(
                        "<div style='flex:0 1 0px;background:red;white-space:{whitespace}'>{label}</div>\
                              <div style='width:60px;height:20px;background:blue'></div>"
                    ),
                );
                assert_eq!(rect(&tree, BLUE).1 > 0, wraps, "{label} {whitespace}");
            }
        }

        #[test]
        fn flex_auto_minimum_caps_by_authored_size_and_accounts_for_edges_once() {
            for (constraint, expected) in [
                ("width:50%", 60),
                ("width:80px;max-width:56px", 56),
                ("width:100px", 100),
            ] {
                let tree = render(
                    "flex-direction:row;font-size:20px",
                    &format!(
                        "<div style='flex-basis:0px;{constraint};box-sizing:border-box;\
                              margin:0 3px;padding:4px;border:2px solid black;background:red'>abcdefgh</div>\
                              <div style='width:10px;height:10px;background:blue'></div>"
                    ),
                );
                assert_eq!(rect(&tree, RED).2, expected, "{constraint}");
                assert_eq!(rect(&tree, BLUE).0, expected + 6, "{constraint}");
            }
        }

        #[test]
        fn flex_auto_minimum_ignores_out_of_flow_subtrees() {
            for extra in [
                "<span style='position:absolute'>LongUnbrokenLabel</span>",
                "<span style='position:fixed;display:inline-flex;width:130px'>Z</span>",
                "<div style='position:absolute'><img style='width:150px'></div>",
            ] {
                let tree = render(
                    "flex-direction:row",
                    &format!(
                        "<div style='width:120px;background:red;position:relative'>A{extra}</div>\
                              <div style='width:120px;height:24px;background:blue'></div>"
                    ),
                );
                assert_eq!(rect(&tree, BLUE).0, 60, "{extra}");
            }
        }

        #[test]
        fn flex_column_auto_minimum_uses_natural_lines_capped_before_basis_override() {
            for (constraint, expected) in [
                ("", 48),
                ("height:80px", 48),
                ("height:40px", 40),
                ("max-height:42px", 42),
                ("min-height:0", 0),
                ("overflow-y:auto", 0),
            ] {
                let tree = render(
                    "height:70px;line-height:24px",
                    &format!(
                        "<div style='flex-basis:0px;{constraint}'>A<br>B</div>\
                              <div style='height:20px;background:blue'></div>"
                    ),
                );
                assert_eq!(rect(&tree, BLUE).1, expected, "{constraint}");
            }
        }

        #[test]
        fn flex_column_table_minimum_uses_the_measured_wrapper_once() {
            let items = "<table style='border-spacing:0;padding:5px;border:2px solid black;\
                         margin:4px 0'><tr><td>Cell</td></tr></table>\
                         <div style='height:16px;flex-shrink:0;background:blue'></div>";
            let natural = render("line-height:20px", items);
            let constrained = render("height:20px;line-height:20px", items);
            let start = rect(&natural, BLUE).1;
            assert!(start >= 42);
            assert_eq!(rect(&constrained, BLUE).1, start);
        }

        #[test]
        fn flex_column_minimum_includes_padding_borders_and_margins_once() {
            let tree = render(
                "height:55px;line-height:20px",
                "<div style='padding:4px;border:1px solid black;margin:3px 0;background:red'>A<br>B</div>\
                 <div style='height:15px;flex-shrink:0;background:blue'></div>",
            );
            assert_eq!(rect(&tree, RED).3, 50);
            assert_eq!(rect(&tree, BLUE).1, 56);
        }

        #[test]
        fn flex_min_height_controls_spacing_without_making_percentage_gaps_definite() {
            let tree = render(
                "min-height:120px;box-sizing:border-box;padding:10px;justify-content:center;gap:25%",
                "<div style='height:20px;background:red'></div>\
                 <div style='height:20px;background:blue'></div>",
            );
            assert_eq!(rect(&tree, RED), (10, 40, 100, 20));
            assert_eq!(rect(&tree, BLUE), (10, 60, 100, 20));
            assert_eq!(rect(&tree, LIME).1, 120);
        }

        #[test]
        fn flex_min_height_distributes_wrapped_lines_and_stretches_nowrap_items() {
            let tree = render(
                "flex-direction:row;flex-wrap:wrap;min-height:100px;align-content:space-between",
                "<div style='width:80px;height:20px;background:red'></div>\
                 <div style='width:80px;height:30px;background:blue'></div>",
            );
            assert_eq!(rect(&tree, BLUE).1, 70);
            let row = render(
                "flex-direction:row;min-height:80px",
                "<div style='width:40px;background:red'>A</div>",
            );
            assert_eq!(rect(&row, RED).3, 80);
        }

        #[test]
        fn flex_max_height_constrains_wrapping_and_shrinkage() {
            let items = "<div style='height:60px;width:40px;background:red'></div>\
                         <div style='height:60px;width:40px;background:blue'></div>";
            let wrapped = render(
                "max-height:90px;flex-wrap:wrap;align-content:flex-start;column-gap:10%",
                items,
            );
            assert_eq!(rect(&wrapped, BLUE), (52, 0, 40, 60));
            assert_eq!(rect(&wrapped, LIME).1, 90);
            let single = render("max-height:90px", items);
            assert_eq!(rect(&single, BLUE), (0, 45, 40, 45));
            let conflict = render("min-height:110px;max-height:90px", items);
            assert_eq!(rect(&conflict, LIME).1, 110);
            assert_eq!(rect(&conflict, BLUE), (0, 55, 40, 55));
        }

        #[test]
        fn flex_percentage_gaps_follow_physical_axes_before_column_wrapping() {
            let tree = render(
                "box-sizing:border-box;width:160px;height:120px;padding:10px;\
                 flex-wrap:wrap;align-content:flex-start;gap:10% 25%",
                "<div style='width:30px;height:45px;background:red'></div>\
                 <div style='width:30px;height:45px;background:blue'></div>\
                 <div style='width:30px;height:45px;background:#ff0'></div>",
            );
            assert_eq!(rect(&tree, RED), (10, 10, 30, 45));
            assert_eq!(rect(&tree, BLUE), (10, 65, 30, 45));
            assert_eq!(rect(&tree, (255, 255, 0)), (75, 10, 30, 45));
        }

        #[test]
        fn flex_percentage_gaps_do_not_feed_back_into_automatic_dimensions() {
            let items = "<div style='width:40px;height:20px;background:red'></div>\
                         <div style='width:40px;height:20px;background:blue'></div>";
            let column = render("row-gap:50%", items);
            assert_eq!(rect(&column, BLUE).1, 20);
            assert_eq!(rect(&column, LIME).1, 40);
            let inline = render(
                "display:inline-flex;flex-direction:row;width:auto;gap:25%",
                items,
            );
            assert_eq!(rect(&inline, BLUE), (40, 0, 40, 20));
            assert_eq!(rect(&inline, (0, 0, 0)).2, 80);
            let definite = render("display:inline-flex;flex-direction:row;gap:25%", items);
            assert_eq!(rect(&definite, BLUE).0, 70);
        }

        #[test]
        fn percentage_gap_precedes_growth_in_reversed_columns() {
            let tree = render(
                "height:200px;flex-direction:column-reverse;gap:12.5% 2px",
                "<div style='height:25px;flex-grow:1;background:red'></div>\
                 <div style='height:50px;flex-grow:1;background:blue'></div>",
            );
            assert_eq!(rect(&tree, RED), (0, 125, 120, 75));
            assert_eq!(rect(&tree, BLUE), (0, 0, 120, 100));
        }

        #[test]
        fn flex_column_natural_height_includes_gaps_and_margins() {
            let tree = render(
                "flex-direction:column-reverse;flex-wrap:wrap;gap:7px 30px",
                "<div style='height:20px;flex-grow:1;margin:3px 5px;background:red'></div>\
                 <div style='height:15px;max-width:70px;background:blue'></div>",
            );
            assert_eq!(rect(&tree, BLUE), (0, 0, 70, 15));
            assert_eq!(rect(&tree, RED), (5, 25, 110, 20));
            assert_eq!(rect(&tree, LIME).1, 48);
        }

        #[test]
        fn flex_column_grows_from_percentage_basis_through_contents() {
            let tree = render(
                "height:200px;row-gap:10px",
                "<div style='display:contents'>\
                 <div style='flex-basis:25%;height:90px;flex-grow:1;width:40px;background:red'></div>\
                 </div><div style='height:40%;flex-grow:2;background:blue'></div>",
            );
            // Bases 50 and 80 leave 60px to share after the 10px gap.
            assert_eq!(rect(&tree, RED), (0, 0, 40, 70));
            assert_eq!(rect(&tree, BLUE), (0, 80, 120, 120));
        }

        #[test]
        fn flex_column_shrink_respects_border_box_minimum_and_margins() {
            let tree = render(
                "height:110px",
                "<div style='box-sizing:border-box;height:80px;min-height:60px;\
                 padding:5px;border:2px solid black;margin:5px;background:red'></div>\
                 <div style='height:80px;background:blue'></div>",
            );
            assert_eq!(rect(&tree, RED), (5, 5, 110, 60));
            assert_eq!(rect(&tree, BLUE), (0, 70, 120, 40));
        }

        #[test]
        fn flex_column_auto_margins_override_justification_and_alignment() {
            let items = "<div style='width:20px;height:20px;margin-top:auto;margin-left:auto;background:red'></div>\
                         <div style='width:40px;height:20px;margin-bottom:auto;align-self:center;background:blue'></div>";
            let tree = render("height:120px;direction:rtl;justify-content:flex-end", items);
            assert_eq!(rect(&tree, RED), (100, 40, 20, 20));
            assert_eq!(rect(&tree, BLUE), (40, 60, 40, 20));
            let reversed = render("height:120px;flex-direction:column-reverse", items);
            assert_eq!(rect(&reversed, RED).1, 100);
            assert_eq!(rect(&reversed, BLUE).1, 0);
        }

        #[test]
        fn flex_column_reverse_separates_logical_and_flex_edges() {
            for (justify, y) in [
                ("start", 0),
                ("end", 80),
                ("flex-start", 80),
                ("flex-end", 0),
                ("left", 0),
                ("right", 0),
                ("center", 40),
            ] {
                let tree = render(
                    &format!(
                        "flex-direction:column-reverse;height:100px;justify-content:{justify}"
                    ),
                    "<div style='height:20px;background:red'></div>",
                );
                assert_eq!(rect(&tree, RED).1, y, "{justify}");
            }
        }

        #[test]
        fn flex_column_wrap_orders_items_before_sizing_each_line() {
            for (direction, wrap, first, second) in [
                ("ltr", "wrap", 0, 70),
                ("rtl", "wrap", 70, 0),
                ("ltr", "wrap-reverse", 70, 0),
                ("rtl", "wrap-reverse", 0, 70),
            ] {
                let tree = render(
                    &format!("direction:{direction};flex-wrap:{wrap};height:60px;gap:5px 20px"),
                    "<div style='flex-basis:40px;flex-grow:1;background:red'></div>\
                     <div style='order:-1;flex-basis:35px;flex-grow:1;background:blue'></div>",
                );
                assert_eq!(rect(&tree, BLUE), (first, 0, 50, 60));
                assert_eq!(rect(&tree, RED), (second, 0, 50, 60));
            }
        }

        #[test]
        fn flex_column_measures_wrapped_text_at_stretched_width() {
            let tree = render(
                "width:65px;row-gap:6px",
                "<div style='background:red'>one two three four five</div>\
                 <div style='height:12px;background:blue'></div>",
            );
            let (_, _, w, h) = rect(&tree, RED);
            assert_eq!(w, 65);
            assert!(tree.text_boxes.last().unwrap().y > tree.text_boxes.first().unwrap().y);
            assert_eq!(rect(&tree, BLUE), (0, h + 6, 65, 12));
            assert_eq!(rect(&tree, LIME).1, h + 18);
        }

        #[test]
        fn flex_wrappers_keep_button_and_inline_link_padding_around_labels() {
            let tree = render(
                "flex-direction:row;width:500px",
                "<div style='background:red'> <div style='display:contents'>\
                  <button style='display:flex;padding:0 10px'><span>Docs</span></button>\
                  <div hidden>Hidden label</div></div></div>\
                 <div style='background:blue'><a style='padding:0 11px' href='#'>Blog</a></div>",
            );
            let docs = tree.text_boxes.iter().find(|t| t.text == "Docs").unwrap();
            let blog = tree.text_boxes.iter().find(|t| t.text == "Blog").unwrap();
            assert_eq!(rect(&tree, RED).2, docs.width + 20);
            assert_eq!(rect(&tree, BLUE).2, blog.width + 22);
            assert_eq!(blog.x - (docs.x + docs.width), 21);
        }

        #[test]
        fn a_block_around_a_flex_row_preserves_the_full_row_width() {
            let tree = render(
                "flex-direction:row;width:500px",
                "<nav style='background:red'><div style='display:flex;gap:12px'>\
                   <div><div><button style='display:flex;padding:0 8px'>Start</button></div></div>\
                   <div><a style='display:flex;padding:0 8px'>End</a></div>\
                 </div></nav><div style='background:blue;width:10px;height:20px'></div>",
            );
            let text_width: i32 = tree.text_boxes.iter().map(|t| t.width).sum();
            assert_eq!(rect(&tree, RED).2, text_width + 32 + 12);
            assert_eq!(rect(&tree, BLUE).0, text_width + 32 + 12);
        }

        #[test]
        fn nested_auto_flex_row_reserves_gaps_and_each_labels_own_width() {
            for display in ["flex", "inline-flex"] {
                let tree = render(
                    "flex-direction:row;width:500px;align-items:center;font-size:16px",
                    &format!(
                        "<div>Brand</div><nav style='display:{display};margin-left:auto;\
                         gap:28px;background:red'><span style='font-size:20px'>Overview</span>\
                         <span>Examples</span><span>Reference</span></nav>"
                    ),
                );
                let (left, _, width, _) = rect(&tree, RED);
                let text = |s: &str| tree.text_boxes.iter().find(|t| t.text == s).unwrap();
                let first = text("Overview");
                let middle = text("Examples");
                let last = text("Reference");
                assert_eq!(width, first.width + middle.width + last.width + 2 * 28);
                assert_eq!(left + width, 500);
                assert_eq!(middle.x - first.x - first.width, 28);
                assert_eq!(last.x - middle.x - middle.width, 28);
                assert_eq!(last.x + last.width, first.x + width);
            }
        }

        #[test]
        fn nested_flex_counts_flattened_items_and_box_edges_once() {
            let tree = render(
                "flex-direction:row;width:400px",
                "<div style='display:flex;gap:6px;box-sizing:border-box;padding:5px;background:red'>\
                   <div style='width:32px;padding:2px;border:1px solid;margin:0 3px'></div> \n\
                   <span style='display:contents'><span style='display:none'>Ignored</span>\
                     <span style='display:flex;gap:7px;margin-left:auto'>\
                       <span style='width:25px;padding:4px;box-sizing:border-box'></span>\
                       <span style='width:30px;height:20px;background:blue'></span>\
                     </span>\
                   </span>\
                 </div>",
            );
            assert_eq!(rect(&tree, RED).2, 10 + 44 + 6 + 25 + 7 + 30);
            assert_eq!(rect(&tree, BLUE).0, 5 + 44 + 6 + 25 + 7);
        }

        #[test]
        fn auto_inline_flex_inside_a_flex_label_counts_anonymous_text_once() {
            let tree = render(
                "flex-direction:row;font-size:20px",
                "<div style='background:red'><span style='display:inline-flex;gap:5px'>\
                 AB<span>XYZ</span>C</span></div><div style='width:10px;background:blue'></div>",
            );
            let text_width: i32 = tree.text_boxes.iter().map(|text| text.width).sum();
            assert_eq!(rect(&tree, RED).2, text_width + 10);
            assert_eq!(rect(&tree, BLUE).0, text_width + 10);
        }

        #[test]
        fn nested_flex_wrap_can_shrink_below_the_full_line_width() {
            for (wrap, width, second_y) in [("nowrap", 88, 0), ("wrap", 70, 28)] {
                let tree = render(
                    "flex-direction:row;width:70px",
                    &format!(
                        "<div style='display:flex;flex-wrap:{wrap};gap:8px;background:red'>\
                         <span style='flex-shrink:0;width:40px;height:20px'></span>\
                         <span style='flex-shrink:0;width:40px;height:20px;background:blue'></span>\
                         </div>"
                    ),
                );
                assert_eq!(rect(&tree, RED).2, width);
                assert_eq!(rect(&tree, BLUE).1, second_y);
            }
        }

        #[test]
        fn nested_auto_flex_rows_reuse_intrinsic_sizes_and_unchanged_stretch() {
            #[derive(Default)]
            struct Counter(usize);
            impl TextMeasurer for Counter {
                fn measure(
                    &mut self,
                    text: &str,
                    size: i32,
                    weight: FontWeight,
                    style: FontStyle,
                ) -> TextMetrics {
                    if text == "Label" {
                        self.0 += 1;
                    }
                    ApproximateTextMeasurer.measure(text, size, weight, style)
                }
            }
            let count = |depth| {
                let html = format!(
                    "{}Label{}",
                    "<div style='display:flex'>".repeat(depth),
                    "</div>".repeat(depth)
                );
                let doc = op_html::parse_document(&html);
                let styles = op_css::collect_author_styles(&doc);
                let computed = op_css::compute_styles(&doc, &styles.styles);
                let mut counter = Counter::default();
                let tree = layout_document_with_computed_styles_and_metrics(
                    &doc,
                    800,
                    &ImageResources::new(),
                    &computed,
                    &mut counter,
                );
                assert_eq!(tree.text_boxes[0].text, "Label");
                assert!(counter.0 > 0);
                counter.0
            };
            assert_eq!(count(6), count(2));
        }

        #[test]
        fn flex_column_as_row_item_reserves_width_for_its_children() {
            let tree = render(
                "flex-direction:row",
                "<div style='display:flex;flex-direction:column;box-sizing:border-box;padding:5px'>\
                    <div style='width:60px;height:20px;background:red'></div>\
                 </div><div style='width:30px;height:10px;background:blue'></div>",
            );
            assert_eq!(rect(&tree, RED), (5, 5, 60, 20));
            assert_eq!(rect(&tree, BLUE), (70, 0, 30, 10));
        }

        #[test]
        fn flex_column_inline_border_box_adds_padding_to_intrinsic_size() {
            let tree = render(
                "display:inline-flex;width:auto;box-sizing:border-box;padding:5px",
                "<div style='width:60px;height:20px;background:red'></div>\
                 <div style='height:15px;background:blue'></div>",
            );
            assert_eq!(rect(&tree, (0, 0, 0)), (0, 0, 70, 45));
            assert_eq!(rect(&tree, BLUE), (5, 25, 60, 15));
        }

        #[test]
        fn flex_column_inline_size_uses_widest_item() {
            let tree = render(
                "display:inline-flex;width:auto",
                "<div style='width:75px;height:20px;background:red'></div>\
                 <div style='height:15px;background:blue'></div>",
            );
            assert_eq!(rect(&tree, RED), (0, 0, 75, 20));
            assert_eq!(rect(&tree, BLUE), (0, 20, 75, 15));
        }
    }

    #[test]
    fn flex_row_auto_margins_consume_free_space_after_growth() {
        fn geometry(container: &str, first: &str, second: &str) -> [(i32, i32); 2] {
            let html = format!(
                "<body style='margin:0'><div style='display:flex;width:200px;{container}'>\
                <div style='width:40px;height:20px;background:red;{first}'></div>\
                <div style='width:40px;height:20px;background:blue;{second}'></div></div></body>"
            );
            let document = op_html::parse_document(&html);
            let computed =
                op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
            let tree = layout_document_with_computed_styles_and_metrics(
                &document,
                800,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            );
            let rect = |r, b| {
                let d = tree
                    .box_decorations
                    .iter()
                    .find(|d| d.background.red == r && d.background.blue == b)
                    .unwrap();
                (d.x, d.width)
            };
            [rect(255, 0), rect(0, 255)]
        }
        let base = geometry("", "", "")[0].0;
        let relative = |rects: [(i32, i32); 2]| rects.map(|(x, w)| (x - base, w));
        assert_eq!(
            relative(geometry("justify-content:center", "", "margin-left:auto")),
            [(0, 40), (160, 40)]
        );
        assert_eq!(
            relative(geometry(
                "",
                "margin-left:auto",
                "margin-left:auto;margin-right:auto"
            )),
            [(40, 40), (120, 40)]
        );
        assert_eq!(
            relative(geometry(
                "flex-direction:row-reverse",
                "",
                "margin-left:auto"
            )),
            [(160, 40), (120, 40)]
        );
        assert_eq!(
            relative(geometry(
                "flex-direction:row-reverse",
                "",
                "margin-right:auto"
            )),
            [(160, 40), (0, 40)]
        );
        assert_eq!(
            relative(geometry("direction:rtl", "", "margin-right:auto")),
            [(160, 40), (0, 40)]
        );
        assert_eq!(
            relative(geometry("", "flex-grow:1", "margin-left:auto")),
            [(0, 160), (160, 40)]
        );
        assert_eq!(
            relative(geometry(
                "",
                "width:120px;flex-shrink:0",
                "width:120px;flex-shrink:0;margin-left:auto"
            )),
            [(0, 120), (120, 120)]
        );
    }

    #[test]
    fn flex_auto_margins_are_distributed_independently_on_wrapped_lines() {
        let html = "<body style='margin:0'><div style='display:flex;flex-wrap:wrap;width:100px;gap:10px'>\
            <div style='width:40px;height:20px;background:red'></div>\
            <div style='width:40px;height:20px;margin-left:auto;background:blue'></div>\
            <div style='width:40px;height:20px;margin-left:auto;background:green'></div></div></body>";
        let document = op_html::parse_document(html);
        let computed =
            op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let tree = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let rect = |r, g, b| {
            let d = tree
                .box_decorations
                .iter()
                .find(|d| {
                    d.background.red == r && d.background.green == g && d.background.blue == b
                })
                .unwrap();
            (d.x, d.y)
        };
        let red = rect(255, 0, 0);
        let blue = rect(0, 0, 255);
        let green = rect(0, 128, 0);
        assert_eq!(blue, (red.0 + 60, red.1));
        assert_eq!(green, (red.0 + 60, red.1 + 30));
    }

    #[test]
    fn flex_row_reverse_respects_rtl_and_justify_edges() {
        fn positions(direction: &str, flex: &str, justify: &str) -> Vec<i32> {
            let html = format!(
                "<body style='margin:0'><div style='display:flex;width:200px;gap:10px;direction:{direction};flex-direction:{flex};justify-content:{justify}'>\
                <div style='width:40px;height:20px;background:red'></div>\
                <div style='width:40px;height:20px;background:blue'></div></div></body>"
            );
            let document = op_html::parse_document(&html);
            let computed =
                op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
            let tree = layout_document_with_computed_styles_and_metrics(
                &document,
                800,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            );
            [(255, 0), (0, 255)]
                .iter()
                .map(|(r, b)| {
                    tree.box_decorations
                        .iter()
                        .find(|d| d.background.red == *r && d.background.blue == *b)
                        .unwrap()
                        .x
                })
                .collect()
        }
        let base = positions("ltr", "row", "flex-start")[0];
        for (direction, flex, justify, expected) in [
            ("ltr", "row-reverse", "flex-start", [160, 110]),
            ("rtl", "row", "flex-start", [160, 110]),
            ("rtl", "row-reverse", "flex-start", [0, 50]),
            ("ltr", "row-reverse", "flex-end", [50, 0]),
            ("ltr", "row-reverse", "start", [50, 0]),
            ("ltr", "row-reverse", "left", [50, 0]),
            ("ltr", "row-reverse", "right", [160, 110]),
            ("rtl", "row-reverse", "start", [110, 160]),
            ("rtl", "row-reverse", "end", [0, 50]),
        ] {
            let actual: Vec<_> = positions(direction, flex, justify)
                .iter()
                .map(|x| x - base)
                .collect();
            assert_eq!(actual, expected, "{direction} {flex} {justify}");
        }
    }

    #[test]
    fn flex_row_reverse_wraps_after_stable_ordering() {
        let html = "<body style='margin:0'><div style='display:flex;flex-wrap:wrap;flex-direction:row-reverse;width:180px;gap:10px'>\
            <div style='width:80px;height:20px;order:1;background:red'></div>\
            <div style='width:80px;height:20px;order:-1;background:blue'></div>\
            <div style='width:80px;height:20px;background:green'></div></div></body>";
        let document = op_html::parse_document(html);
        let computed =
            op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let tree = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let at = |r, g, b| {
            let d = tree
                .box_decorations
                .iter()
                .find(|d| {
                    d.background.red == r && d.background.green == g && d.background.blue == b
                })
                .unwrap();
            (d.x, d.y)
        };
        let blue = at(0, 0, 255);
        let green = at(0, 128, 0);
        let red = at(255, 0, 0);
        assert_eq!(blue.0 - green.0, 90);
        assert_eq!(blue.1, green.1);
        assert_eq!((red.0, red.1), (blue.0, blue.1 + 30));
    }

    #[test]
    fn flex_order_is_stable_and_applied_before_wrapping() {
        let source = "<body style='margin:0'><div style='display:flex;flex-wrap:wrap;width:100px;gap:10px'>\
            <div style='width:45px;height:20px;order:2'>A</div>\
            <div style='width:45px;height:20px;order:-1'>B</div>\
            <div style='width:45px;height:20px;order:2'>C</div>\
            <div style='width:45px;height:20px'>D</div>\
            <div style='width:45px;height:20px;order:-1'>E</div></div></body>";
        let document = op_html::parse_document(source);
        let computed =
            op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let tree = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let at = |label: &str| {
            let t = tree.text_boxes.iter().find(|t| t.text == label).unwrap();
            (t.x, t.y)
        };
        let (x, y) = at("B");
        assert_eq!(at("E"), (x + 55, y));
        assert_eq!(at("D"), (x, y + 30));
        assert_eq!(at("A"), (x + 55, y + 30));
        assert_eq!(at("C"), (x, y + 60));
    }

    #[test]
    fn flex_order_anonymous_text_has_initial_zero_order() {
        let source = "<body style='margin:0'><div style='display:flex;order:9;width:300px'>\
            <span style='order:1'>A</span>Text<span style='order:-1'>B</span><span>C</span></div></body>";
        let document = op_html::parse_document(source);
        let computed =
            op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let tree = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let x = |label: &str| tree.text_boxes.iter().find(|t| t.text == label).unwrap().x;
        assert!(x("B") < x("Text") && x("Text") < x("C") && x("C") < x("A"));
    }

    #[test]
    fn flex_wrap_reverse_preserves_order_and_aligns_against_correct_edges() {
        fn geometry(content: &str, item: &str) -> Vec<(i32, i32)> {
            let source = format!(
                "<body style='margin:0'><div style='display:flex;flex-wrap:wrap-reverse;width:100px;height:100px;gap:10px;align-content:{content};align-items:flex-start'>\
                <div style='width:45px;height:20px;{item};background:red'>A</div>\
                <div style='width:45px;height:40px;background:blue'>B</div>\
                <div style='width:45px;height:20px;background:green'>C</div></div></body>"
            );
            let document = op_html::parse_document(&source);
            let computed =
                op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
            let tree = layout_document_with_computed_styles_and_metrics(
                &document,
                800,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            );
            ["A", "B", "C"]
                .iter()
                .map(|label| {
                    let text = tree.text_boxes.iter().find(|t| t.text == *label).unwrap();
                    (text.x, text.y)
                })
                .collect()
        }
        let first = geometry("flex-start", "");
        let base_x = first[0].0;
        let base_y = first[1].1 - 60;
        let relative = |positions: Vec<(i32, i32)>| {
            positions
                .into_iter()
                .map(|(x, y)| (x - base_x, y - base_y))
                .collect::<Vec<_>>()
        };
        assert_eq!(relative(first), [(0, 80), (55, 60), (0, 30)]);
        assert_eq!(relative(geometry("start", "")), [(0, 50), (55, 30), (0, 0)]);
        assert_eq!(
            relative(geometry("center", "")),
            [(0, 65), (55, 45), (0, 15)]
        );
        assert_eq!(
            relative(geometry("flex-start", "align-self:start")),
            [(0, 60), (55, 60), (0, 30)]
        );
        assert_eq!(
            relative(geometry("flex-start", "margin-top:auto")),
            [(0, 80), (55, 60), (0, 30)]
        );
        assert_eq!(
            relative(geometry("flex-start", "margin-bottom:auto")),
            [(0, 60), (55, 60), (0, 30)]
        );
    }

    #[test]
    fn flex_wrap_reverse_without_definite_height_reverses_natural_lines() {
        let source = "<body style='margin:0'><div style='display:flex;flex-wrap:wrap-reverse;width:60px;gap:10px'>\
            <div style='width:60px;height:20px'>A</div><div style='width:60px;height:30px'>B</div></div><p>C</p></body>";
        let document = op_html::parse_document(source);
        let computed =
            op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let tree = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let y = |label: &str| tree.text_boxes.iter().find(|t| t.text == label).unwrap().y;
        assert_eq!(y("A") - y("B"), 40);
        assert!(y("C") >= y("A") + 20);
    }

    #[test]
    fn flex_align_content_distributes_lines_with_gaps_and_overflow_fallbacks() {
        fn positions(alignment: &str, height: i32) -> Vec<i32> {
            let source = format!(
                "<body style='margin:0'><div style='display:flex;flex-wrap:wrap;width:60px;height:{height}px;gap:10px;align-items:flex-start;align-content:{alignment}'>\
                <div style='width:60px;height:20px;background:red'>A</div>\
                <div style='width:60px;height:20px;background:blue'>B</div>\
                <div style='width:60px;height:20px;background:green'>C</div></div></body>"
            );
            let document = op_html::parse_document(&source);
            let computed =
                op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
            let tree = layout_document_with_computed_styles_and_metrics(
                &document,
                800,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            );
            ["A", "B", "C"]
                .iter()
                .map(|label| tree.text_boxes.iter().find(|t| t.text == *label).unwrap().y)
                .collect()
        }
        let base = positions("flex-start", 200)[0];
        for (value, expected) in [
            ("flex-start", [0, 30, 60]),
            ("flex-end", [120, 150, 180]),
            ("center", [60, 90, 120]),
            ("space-between", [0, 90, 180]),
            ("space-around", [20, 90, 160]),
            ("space-evenly", [30, 90, 150]),
            ("stretch", [0, 70, 140]),
        ] {
            let actual: Vec<_> = positions(value, 200).iter().map(|y| y - base).collect();
            assert_eq!(actual, expected, "{value}");
        }
        for (value, expected) in [
            ("flex-end", [-40, -10, 20]),
            ("center", [-20, 10, 40]),
            ("space-between", [0, 30, 60]),
            ("space-around", [-20, 10, 40]),
        ] {
            let actual: Vec<_> = positions(value, 40).iter().map(|y| y - base).collect();
            assert_eq!(actual, expected, "overflow {value}");
        }
    }

    #[test]
    fn flex_cross_alignment_offsets_each_wrapped_line_and_respects_auto_margin() {
        let source = "<body style='margin:0'><div style='display:flex;flex-wrap:wrap;width:100px;gap:10px;align-items:center'>\
            <div style='width:40px;height:60px;background:red'>A</div><div style='width:40px;height:20px;background:blue'>B</div>\
            <div style='width:40px;height:40px;background:green'>C</div><div style='width:40px;height:20px;align-self:flex-end;background:yellow'>D</div>\
            </div><div style='display:flex;width:100px;height:80px;align-items:center'>\
            <div style='width:40px;height:20px;margin-top:auto;background:purple'>E</div>\
            </div></body>";
        let document = op_html::parse_document(source);
        let computed =
            op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let tree = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let y = |label: &str| tree.text_boxes.iter().find(|t| t.text == label).unwrap().y;
        assert_eq!(y("B") - y("A"), 20);
        assert_eq!(y("C") - y("A"), 70);
        assert_eq!(y("D") - y("C"), 20);
        assert_eq!(y("E") - y("C"), 100);
    }

    #[test]
    fn flex_stretch_accounts_for_box_sizing_margins_and_max_height() {
        let source = "<body style='margin:0'><div style='display:flex;width:180px;height:100px'>\
            <div style='width:50px;box-sizing:border-box;padding:10px;border:2px solid red;margin:5px 0;background:red'></div>\
            <div style='width:50px;max-height:40px;background:blue'></div></div></body>";
        let document = op_html::parse_document(source);
        let computed =
            op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let tree = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let red = tree
            .box_decorations
            .iter()
            .find(|d| d.background.red == 255 && d.background.green == 0 && d.background.blue == 0)
            .unwrap();
        let blue = tree
            .box_decorations
            .iter()
            .find(|d| d.background.red == 0 && d.background.green == 0 && d.background.blue == 255)
            .unwrap();
        assert_eq!((red.width, red.height), (50, 90));
        assert_eq!(red.y - blue.y, 5);
        assert_eq!(blue.height, 40);
    }

    #[test]
    fn r2a_flex_gap_affects_column_advance_row_breaks_and_block_height() {
        let source = "<body style='margin:0'>\
            <div style='display:flex;flex-wrap:wrap;gap:7px 15px;width:200px'>\
              <div style='width:90px;height:25px;background:red'>One</div>\
              <div style='width:90px;height:25px;background:green'>Two</div>\
              <div style='width:90px;height:25px;background:blue'>Three</div>\
            </div><p>After</p></body>";
        let document = op_html::parse_document(source);
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let tree = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let at = |label: &str| {
            let item = tree.text_boxes.iter().find(|t| t.text == label).unwrap();
            (item.x, item.y)
        };
        let one = at("One");
        let two = at("Two");
        let three = at("Three");
        let after = at("After");
        assert_eq!(two.0 - one.0, 105, "90px first item + 15px column gap");
        assert_eq!(two.1, one.1);
        assert_eq!(three.0, one.0);
        assert_eq!(three.1 - one.1, 32, "25px line height + 7px row gap");
        assert!(after.1 >= three.1 + 25);
    }

    #[test]
    fn r2a_flex_wrap_creates_multiple_visual_lines_with_accurate_height() {
        fn render(property: &str, width: i32) -> LayoutTree {
            let source = format!(
                "<body style='margin:0'><div style='display:flex;flex-wrap:{property};width:{width}px'>\
                 <div style='width:90px;height:25px;background:red'>Alpha</div>\
                 <div style='width:90px;height:25px;background:green'>Beta</div>\
                 <div style='width:90px;height:25px;background:blue'>Gamma</div>\
                 </div><p>Below</p></body>"
            );
            let document = op_html::parse_document(&source);
            let author = op_css::collect_author_styles(&document);
            let computed = op_css::compute_styles(&document, &author.styles);
            layout_document_with_computed_styles_and_metrics(
                &document,
                800,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            )
        }
        fn pos(tree: &LayoutTree, label: &str) -> (i32, i32) {
            let text = tree
                .text_boxes
                .iter()
                .find(|text| text.text.contains(label))
                .unwrap();
            (text.x, text.y)
        }

        let wrapped = render("wrap", 190);
        let (a_x, a_y) = pos(&wrapped, "Alpha");
        let (b_x, b_y) = pos(&wrapped, "Beta");
        let (c_x, c_y) = pos(&wrapped, "Gamma");
        assert!(b_x > a_x && b_y == a_y, "first two items share a flex line");
        assert_eq!(c_x, a_x, "third item begins at the left of next line");
        assert!(
            c_y >= a_y + 25,
            "wrap advances by the preceding line height"
        );
        assert!(
            pos(&wrapped, "Below").1 >= c_y + 25,
            "following block clears all flex lines"
        );

        let unwrapped = render("nowrap", 190);
        let (a_x, a_y) = pos(&unwrapped, "Alpha");
        let (c_x, c_y) = pos(&unwrapped, "Gamma");
        assert!(
            c_x > a_x && c_y == a_y,
            "nowrap retains one overflowing row"
        );

        let wide = render("wrap", 300);
        assert_eq!(pos(&wide, "Alpha").1, pos(&wide, "Gamma").1);
    }

    #[test]
    fn flex_display_contents_flattens_into_the_flex_item_sequence() {
        fn render(source: &str) -> LayoutTree {
            let document = op_html::parse_document(source);
            let author = op_css::collect_author_styles(&document);
            let computed = op_css::compute_styles(&document, &author.styles);
            layout_document_with_computed_styles_and_metrics(
                &document,
                800,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            )
        }

        let test = render(
            "<div style='display:flex'>0<div style='display:contents;background:red'>x<span style='background:blue'>1</span>y</div>2</div>",
        );
        let reference =
            render("<div style='display:flex'>0x<span style='background:blue'>1</span>y2</div>");

        assert_eq!(test.box_decorations, reference.box_decorations);
        assert_eq!(test.text_boxes, reference.text_boxes);
        assert_eq!(test.image_boxes, reference.image_boxes);
        assert_eq!(test.order, reference.order);
    }

    #[test]
    fn inline_block_is_atomic_and_horizontal_margins_affect_inline_advance() {
        let document = op_html::parse_document(
            "<style>
               body { margin:0 }
               #host { font-size:10px; line-height:10px }
               #box { display:inline-block; width:20px; height:10px; margin-left:5px; margin-right:-3px; background:red }
             </style>
             <div id=host>A<span id=box></span>B</div>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let a = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "A")
            .unwrap();
        let b = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "B")
            .unwrap();
        let box_ = layout
            .box_decorations
            .iter()
            .find(|decoration| decoration.background == CssColor::RED.into())
            .unwrap();

        assert_eq!((box_.width, box_.height), (20, 10));
        assert_eq!(box_.x, a.x + a.width + 5);
        assert_eq!(b.x, box_.x + box_.width - 3);
        assert_eq!(a.y, b.y);
    }

    #[test]
    fn inline_absolute_static_marker_does_not_consume_inline_width() {
        let document = op_html::parse_document(
            "<style>
               body { margin:0 }
               #host { font-size:10px; line-height:10px }
               #absolute { position:absolute; width:10px; height:10px; margin:0; background:red }
             </style>
             <div id=host>A<span id=absolute></span>B</div>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let a = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "A")
            .unwrap();
        let b = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "B")
            .unwrap();
        let absolute = layout
            .box_decorations
            .iter()
            .find(|decoration| decoration.background == CssColor::RED.into())
            .unwrap();

        assert_eq!(
            (absolute.x, absolute.width, absolute.height),
            (a.x + a.width, 10, 10)
        );
        assert_eq!(b.x, absolute.x);
        assert_eq!(a.y, b.y);
    }

    #[test]
    fn inline_flex_is_atomic_and_display_contents_stays_transparent() {
        fn render(source: &str) -> LayoutTree {
            let document = op_html::parse_document(source);
            let author = op_css::collect_author_styles(&document);
            let computed = op_css::compute_styles(&document, &author.styles);
            layout_document_with_computed_styles_and_metrics(
                &document,
                800,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            )
        }

        let test = render(
            "<div>before<span style='display:inline-flex'><span style='display:contents;background:red'>0<b>1</b>2</span></span>after</div>",
        );
        let reference =
            render("<div>before<span style='display:inline-flex'>0<b>1</b>2</span>after</div>");

        assert_eq!(test.box_decorations, reference.box_decorations);
        assert_eq!(test.text_boxes, reference.text_boxes);
        assert_eq!(test.image_boxes, reference.image_boxes);
        assert_eq!(test.order, reference.order);

        let before = test
            .text_boxes
            .iter()
            .find(|text| text.text.contains("before"))
            .unwrap();
        let after = test
            .text_boxes
            .iter()
            .find(|text| text.text.contains("after"))
            .unwrap();
        assert_eq!(before.y, after.y);
        assert!(after.x > before.x);
    }

    #[test]
    fn visibility_hidden_keeps_text_geometry_but_marks_it_unpainted() {
        let document = op_html::parse_document(
            "<div><span style='visibility:hidden'>hidden</span><span>visible</span></div>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let hidden = layout
            .text_boxes
            .iter()
            .find(|text| text.text.contains("hidden"))
            .expect("hidden text should still participate in layout");
        assert!(!hidden.visible);
        assert!(hidden.width > 0);
        assert!(hidden.height > 0);

        let visible = layout
            .text_boxes
            .iter()
            .find(|text| text.text.contains("visible"))
            .expect("visible text should remain laid out");
        assert!(visible.visible);
        assert!(visible.x >= hidden.x.saturating_add(hidden.width));
    }

    #[test]
    fn collapses_adjacent_sibling_vertical_margins() {
        assert_eq!(flow::collapse_margins(20, 12), 20);
        assert_eq!(flow::collapse_margins(20, -8), 12);
        assert_eq!(flow::collapse_margins(-20, -8), -20);

        let document = op_html::parse_document(
            "<div style='height:20px; margin-bottom:30px; background-color:red'></div>
             <div style='height:20px; margin-top:10px; background-color:blue'></div>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        assert_eq!(layout.box_decorations.len(), 2);
        let first = &layout.box_decorations[0];
        let second = &layout.box_decorations[1];
        assert_eq!(second.y - (first.y + first.height), 30);
    }

    #[test]
    fn skips_hidden_head_content() {
        let mut document = Document::new();
        let html = document.create_element("html");
        let head = document.create_element("head");
        let title = document.create_element("title");
        let hidden = document.create_text("Do not render me");
        let body = document.create_element("body");
        let visible = document.create_text("Visible");

        document.append_child(document.root(), html).unwrap();
        document.append_child(html, head).unwrap();
        document.append_child(head, title).unwrap();
        document.append_child(title, hidden).unwrap();
        document.append_child(html, body).unwrap();
        document.append_child(body, visible).unwrap();

        let layout = layout_document(&document, 800);

        assert_eq!(layout.text_boxes.len(), 1);
        assert_eq!(layout.text_boxes[0].text, "Visible");
    }

    #[test]
    fn wraps_text_when_the_content_width_is_small() {
        let mut document = Document::new();
        let p = document.create_element("p");
        let text = document
            .create_text("This sentence is deliberately long enough to wrap across multiple lines");

        document.append_child(document.root(), p).unwrap();
        document.append_child(p, text).unwrap();

        let layout = layout_document(&document, 260);

        assert!(layout.text_boxes.len() > 1);
    }

    #[test]
    fn text_align_and_line_height_change_real_line_geometry() {
        let document = op_html::parse_document(
            "<p style='text-align:center'>center</p>
             <p style='text-align:right'>right</p>
             <p style='line-height:40px'>first<br>second</p>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            400,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let center = layout
            .text_boxes
            .iter()
            .find(|line| line.text == "center")
            .unwrap();
        let right = layout
            .text_boxes
            .iter()
            .find(|line| line.text == "right")
            .unwrap();
        let first = layout
            .text_boxes
            .iter()
            .find(|line| line.text == "first")
            .unwrap();
        let second = layout
            .text_boxes
            .iter()
            .find(|line| line.text == "second")
            .unwrap();
        let content_x = 32;
        let content_width = 336;

        assert_eq!(center.x, content_x + (content_width - center.width) / 2);
        assert_eq!(right.x, content_x + content_width - right.width);
        assert_eq!(second.y - first.y, 40);
    }

    #[test]
    fn white_space_modes_and_inline_text_styles_reach_real_layout() {
        let document = op_html::parse_document(
            "<div id='normal' style='width:90px'>a   b ccc ddd</div>
             <div id='nowrap' style='width:90px; white-space:nowrap'>a   b ccc ddd</div>
             <div id='pre' style='white-space:pre'>a  b\n c</div>
             <div id='preline' style='white-space:pre-line'>a   b\n c</div>
             <p><span style='font-style:italic; text-decoration:underline line-through'>styled</span></p>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            400,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let texts: Vec<&str> = layout
            .text_boxes
            .iter()
            .map(|line| line.text.as_str())
            .collect();
        assert!(
            texts
                .iter()
                .filter(|text| text.contains("ccc") || text.contains("ddd"))
                .count()
                >= 3
        );
        assert!(texts.contains(&"a  b"));
        assert!(texts.contains(&" c"));
        assert!(texts.contains(&"a b"));

        let nowrap_lines = layout
            .text_boxes
            .iter()
            .filter(|line| line.text == "a b ccc ddd")
            .count();
        assert_eq!(nowrap_lines, 1);
        let styled = layout
            .text_boxes
            .iter()
            .find(|line| line.text == "styled")
            .unwrap();
        assert_eq!(styled.style, FontStyle::Italic);
        assert!(styled.decoration.underline);
        assert!(styled.decoration.line_through);
    }

    #[test]
    fn text_transform_and_spacing_change_output_width_and_link_ranges() {
        let document = op_html::parse_document(
            "<div style='text-transform:uppercase; letter-spacing:3px; word-spacing:7px'><a href='next'>straße test</a></div>
             <div style='text-transform:capitalize'>hello world</div>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            500,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let transformed = layout
            .text_boxes
            .iter()
            .find(|line| line.text == "STRASSE TEST")
            .unwrap();
        assert_eq!(transformed.letter_spacing, 3);
        assert_eq!(transformed.word_spacing, 7);
        assert!(transformed.width > 120);
        assert_eq!(transformed.links.len(), 1);
        assert_eq!(
            &transformed.text[transformed.links[0].start..transformed.links[0].end],
            "STRASSE TEST"
        );
        assert_eq!(transformed.links[0].href, "next");
        assert!(
            layout
                .text_boxes
                .iter()
                .any(|line| line.text == "Hello World")
        );
    }

    #[test]
    fn inline_padding_background_and_borders_form_real_wrapping_fragments() {
        let document = op_html::parse_document(
            "<p>A <span style='padding:2px 5px;background-color:#eef2ff;border:2px solid #4338ca'>boxed <b>bold</b> content that wraps</span> Z</p>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            220,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let fragments: Vec<&BoxDecoration> = layout
            .box_decorations
            .iter()
            .filter(|fragment| {
                fragment.background
                    == TextColor {
                        red: 238,
                        green: 242,
                        blue: 255,
                        alpha: 255,
                    }
            })
            .collect();
        assert!(
            fragments.len() >= 2,
            "the inline span should fragment across wrapped lines"
        );
        // With font-derived inline content height, a 16px font reserves
        // 16px of content plus four pixels each of border and padding.
        assert!(fragments.iter().all(|fragment| {
            fragment.border_top.width == 2
                && fragment.border_right.width == 2
                && fragment.border_bottom.width == 2
                && fragment.border_left.width == 2
                && fragment.height == 24
        }));

        let boxed = layout
            .text_boxes
            .iter()
            .find(|text| text.text.contains("boxed"))
            .unwrap();
        let first_fragment = fragments
            .iter()
            .find(|fragment| boxed.x >= fragment.x && boxed.x < fragment.x + fragment.width)
            .unwrap();
        assert_eq!(boxed.x - first_fragment.x, 7);
        assert!(
            layout
                .text_boxes
                .iter()
                .any(|text| text.text.contains("bold") && text.weight == FontWeight::Bold)
        );
    }

    #[test]
    fn before_and_after_generated_text_join_inline_layout_with_own_styles() {
        let document = op_html::parse_document(
            "<style>
               #note { color:#123456; font-size:20px }
               #note::before { content:'['; color:#b42318; background:#eef2ff; padding:2px 4px; border:1px solid #4338ca }
               #note::after { content:']'; color:#087a35; font-weight:bold }
             </style><p id='note'>Body</p>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            500,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let before = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "[")
            .unwrap();
        let body = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "Body")
            .unwrap();
        let after = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "]")
            .unwrap();
        assert!(before.x < body.x && body.x < after.x);
        assert_eq!(
            before.color,
            TextColor {
                red: 180,
                green: 35,
                blue: 24,
                alpha: 255,
            }
        );
        assert_eq!(
            body.color,
            TextColor {
                red: 0x12,
                green: 0x34,
                blue: 0x56,
                alpha: 255,
            }
        );
        assert_eq!(after.weight, FontWeight::Bold);
        let fragment = layout
            .box_decorations
            .iter()
            .find(|fragment| fragment.background.red == 238 && fragment.border_left.width == 1)
            .unwrap();
        assert_eq!(before.x - fragment.x, 5);
        assert!(fragment.x + fragment.width <= body.x);
    }

    #[test]
    fn adjacent_equal_inline_boxes_stay_separate() {
        let document = op_html::parse_document(
            "<p><span style='padding:1px 4px;background-color:#eef2ff;border:1px solid #4338ca'>one</span><span style='padding:1px 4px;background-color:#eef2ff;border:1px solid #4338ca'>two</span></p>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            500,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let fragments: Vec<&BoxDecoration> = layout
            .box_decorations
            .iter()
            .filter(|fragment| fragment.background.red == 238 && fragment.border_left.width == 1)
            .collect();
        assert_eq!(fragments.len(), 2);
        assert!(fragments[0].x + fragments[0].width <= fragments[1].x);
    }

    #[test]
    fn generated_blocks_share_width_height_padding_borders_and_auto_margins() {
        let document = op_html::parse_document(
            "<style>
             #host { padding:10px; border:2px solid black }
             #host::before { display:block; content:'PRE'; width:50%; height:60px;
                 box-sizing:border-box; margin:10px auto 7px; padding:4px;
                 border:2px solid blue; background:red }
             #host::after { display:block; content:''; width:80px; min-height:20px;
                 box-sizing:border-box; margin:5px auto 0; padding:2px;
                 border:1px solid red; background:blue }
             </style><div id='host'>Body</div>",
        );
        let computed =
            op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            500,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let before = layout
            .box_decorations
            .iter()
            .find(|d| d.background.red == 255 && d.background.blue == 0)
            .unwrap();
        assert_eq!(
            (before.x, before.y, before.width, before.height),
            (147, 50, 206, 60)
        );
        let pre = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "PRE")
            .unwrap();
        // Approximate metrics center 18px glyph extents inside a 24px line box.
        assert_eq!((pre.x, pre.y), (before.x + 6, before.y + 9));
        let body = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "Body")
            .unwrap();
        assert_eq!(body.x, 44);
        assert_eq!(body.y, before.y + before.height + 10);
        let after = layout
            .box_decorations
            .iter()
            .find(|d| d.background.blue == 255)
            .unwrap();
        assert_eq!((after.x, after.width, after.height), (210, 80, 20));
        assert!(after.y >= body.y + body.height + 5);
        assert_eq!(
            layout.text_boxes.len(),
            2,
            "empty pseudo box must not invent glyphs"
        );
    }

    #[test]
    fn adjacent_empty_generated_blocks_collapse_margins_and_obey_min_max_sizes() {
        let document = op_html::parse_document(
            "<style>
             #host::before { display:block; content:''; width:200px; max-width:80px;
                 height:2px; min-height:10px; background:red; margin-bottom:12px }
             #host::after { display:block; content:''; width:10px; min-width:60px;
                 height:90px; max-height:15px; background:blue; margin-top:20px }
             </style><span id='host'></span>",
        );
        let computed =
            op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            500,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        assert!(layout.text_boxes.is_empty());
        let before = &layout.box_decorations[0];
        let after = &layout.box_decorations[1];
        assert_eq!((before.width, before.height), (80, 10));
        assert_eq!((after.width, after.height), (60, 15));
        assert_eq!(after.y - before.y - before.height, 20);
    }

    #[test]
    fn empty_inline_pseudos_reserve_edges_align_and_paint_without_glyphs() {
        let document = op_html::parse_document(
            "<style>#host { text-align:center }
             #host::before { content:''; padding:2px 5px; border:1px solid blue; background:red }
             #host::after { content:''; padding:3px 7px; border:2px solid red; background:blue }
             </style><div id='host'>Body</div>",
        );
        let computed =
            op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            500,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        assert_eq!(layout.text_boxes.len(), 1);
        assert_eq!(layout.text_boxes[0].text, "Body");
        assert_eq!(layout.order, vec![LayoutItem::Text(0)]);
        assert_eq!(layout.box_decorations.len(), 2);
        let before = &layout.box_decorations[0];
        let after = &layout.box_decorations[1];
        let body = &layout.text_boxes[0];
        assert_eq!(before.width, 12);
        assert_eq!(after.width, 18);
        assert_eq!(before.x + before.width, body.x);
        assert_eq!(body.x + body.width, after.x);
        // Different top padding/borders must meet at the same content
        // baseline rather than forcing identical border-box tops.
        assert_eq!(before.y + 3, after.y + 5);
        assert_eq!(before.height, 22);
        assert_eq!(after.height, 26);
        let total = before.width + body.width + after.width;
        assert_eq!(before.x, 32 + (436 - total) / 2);
    }

    #[test]
    fn empty_inline_pseudos_wrap_atomically_and_honor_nowrap() {
        for (white_space, same_line) in [("normal", false), ("nowrap", true)] {
            let document = op_html::parse_document(&format!(
                "<style>#host {{ width:80px; white-space:{white_space} }}
                 #host::before {{ content:''; padding:0 30px; background:red }}
                 #host::after {{ content:''; padding:0 30px; background:blue }}
                 </style><div id='host'>A</div>"
            ));
            let computed =
                op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
            let layout = layout_document_with_computed_styles_and_metrics(
                &document,
                500,
                &ImageResources::new(),
                &computed,
                &mut ApproximateTextMeasurer,
            );
            assert_eq!(layout.box_decorations.len(), 2);
            let before = &layout.box_decorations[0];
            let after = &layout.box_decorations[1];
            assert_eq!(before.y == after.y, same_line, "{white_space}");
            assert_eq!(before.width, 60);
            assert_eq!(after.width, 60);
            assert_eq!(layout.text_boxes.len(), 1);
            assert_eq!(layout.text_boxes[0].text, "A");
        }
    }

    #[test]
    fn standalone_empty_inline_pseudo_creates_only_a_decorated_line() {
        let document = op_html::parse_document(
            "<style>#host::before { content:''; padding:3px 5px; border:1px solid blue; background:red }
             #host::after { content:'' }
             </style><div id='host'></div>",
        );
        let computed =
            op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            500,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        assert!(layout.text_boxes.is_empty());
        assert!(layout.order.is_empty());
        assert_eq!(layout.box_decorations.len(), 1);
        assert_eq!(
            (
                layout.box_decorations[0].width,
                layout.box_decorations[0].height
            ),
            (12, 24)
        );
    }

    #[test]
    fn empty_dom_inline_boxes_use_the_same_edges_without_duplicating_inherited_boxes() {
        let document = op_html::parse_document(
            "<p>A<span style='padding:2px 5px;border:1px solid blue;background:red'></span>B
             <span style='padding:2px 5px;border:1px solid blue;background:red'>C<b></b>D</span></p>",
        );
        let computed =
            op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            500,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        assert_eq!(layout.box_decorations.len(), 2);
        assert_eq!(layout.box_decorations[0].width, 12);
        let a = &layout.text_boxes[0];
        let b = &layout.text_boxes[1];
        assert_eq!(b.x - a.x - a.width, 12);
        let text = layout
            .text_boxes
            .iter()
            .map(|text| text.text.as_str())
            .collect::<String>();
        assert_eq!(text, "AB CD");
        assert_eq!(
            layout.box_decorations[1].width,
            12 + layout.text_boxes.last().unwrap().width
        );
    }

    #[test]
    fn definite_block_height_keeps_overflow_outside_following_flow_geometry() {
        let document = op_html::parse_document(
            "<style>#small { width:80px; height:5px; border:1px solid red; background:blue }
             </style><div id='small'>many words wrapping onto multiple overflowing lines</div><div>Next</div>",
        );
        let computed =
            op_css::compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            500,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let small = &layout.box_decorations[0];
        assert_eq!(small.height, 7);
        let next = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "Next")
            .unwrap();
        assert_eq!(next.y, small.y + small.height + 3);
        assert!(layout.text_boxes.iter().any(|text| text.y > next.y));
    }

    #[test]
    fn html_table_layout_places_rows_and_columns_in_a_real_grid() {
        let document = op_html::parse_document(
            "<style>
               table { width:300px; background:#eeeeee; border:2px solid #222 }
               td, th { border:1px solid #000; padding:4px }
               #left { background:#ff0000 }
               #right { background:#0000ff }
             </style>
             <table>
               <caption>Title</caption>
               <tr><th>A</th><th>B</th></tr>
               <tr><td id='left'>one</td><td id='right'>two</td></tr>
             </table>
             <p>after</p>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let text = |value: &str| {
            layout
                .text_boxes
                .iter()
                .find(|line| line.text.contains(value))
                .unwrap()
        };
        let title = text("Title");
        let a = text("A");
        let b = text("B");
        let one = text("one");
        let two = text("two");
        let after = text("after");

        assert!(title.y < a.y);
        assert_eq!(a.y, b.y);
        assert_eq!(one.y, two.y);
        assert!(b.x > a.x + 100);
        assert!((one.x - a.x).abs() <= 2);
        assert!((two.x - b.x).abs() <= 2);
        assert!(after.y > one.y);

        let red = TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        };
        let blue = TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        };
        let left = layout
            .box_decorations
            .iter()
            .find(|decoration| decoration.background == red)
            .unwrap();
        let right = layout
            .box_decorations
            .iter()
            .find(|decoration| decoration.background == blue)
            .unwrap();
        assert_eq!(left.y, right.y);
        assert_eq!(left.width, right.width);
        assert!(right.x > left.x);
    }

    #[test]
    fn table_colspan_and_rowspan_affect_cell_geometry() {
        let document = op_html::parse_document(
            "<style>
               table { width:300px }
               td { border:1px solid #111; padding:3px }
               #wide { background:#ff0000 }
               #span { background:#0000ff }
               #right { background:#00ff00 }
               #bottom { background:#ffff00 }
             </style>
             <table>
               <tr><td id='wide' colspan='2'>wide</td></tr>
               <tr><td id='span' rowspan='2'>span</td><td id='right'>right</td></tr>
               <tr><td id='bottom'>bottom</td></tr>
             </table>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let wide = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let span = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });
        let right = decoration(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });
        let bottom = decoration(TextColor {
            red: 255,
            green: 255,
            blue: 0,
            alpha: 255,
        });

        assert!(wide.width > right.width);
        assert!(span.height > right.height);
        assert_eq!(right.x, bottom.x);
        assert!(bottom.y > right.y);
        assert_eq!(span.x, wide.x);
    }

    #[test]
    fn caption_side_bottom_places_caption_after_table_box() {
        let document = op_html::parse_document(
            "<style>
               table { width:220px; border-spacing:0; background:#0000ff }
               caption { caption-side:bottom; background:#ff0000; margin:0 }
               td { background:#00ff00; padding:0 }
             </style>
             <table>
               <caption>Bottom caption</caption>
               <tr><td>cell</td></tr>
             </table>
             <p>after</p>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let table = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });
        let caption = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let cell = decoration(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });
        let after = layout
            .text_boxes
            .iter()
            .find(|text| text.text.contains("after"))
            .unwrap();

        assert!(cell.y >= table.y);
        assert!(cell.y < table.y + table.height);
        assert!(caption.y >= table.y + table.height);
        assert!(after.y >= caption.y + caption.height);
    }

    #[test]
    fn auto_table_percentage_column_reserves_its_share_before_auto_tracks_expand() {
        let document = op_html::parse_document(
            "<style>
               table { width:400px; border-spacing:0 }
               #quarter { width:25% }
               td { padding:0 }
               #left { background:#ff0000 }
               #right { background:#0000ff }
             </style>
             <table>
               <colgroup><col id='quarter'><col></colgroup>
               <tr><td id='left'>a</td><td id='right'>b</td></tr>
             </table>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let left = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let right = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });

        assert!((left.width - 100).abs() <= 2, "{left:?}");
        assert!((right.width - 300).abs() <= 2, "{right:?}");
        assert_eq!(right.x, left.x + left.width);
    }

    #[test]
    fn fixed_table_uses_column_and_first_row_widths_not_late_content() {
        let document = op_html::parse_document(
            "<style>
               table { width:400px; table-layout:fixed; border-spacing:0 }
               #first-col { width:100px }
               td { padding:0 }
               #a { background:#ff0000 }
               #b { background:#0000ff }
               #late-a { background:#00ff00 }
               #late-b { background:#ffff00 }
             </style>
             <table>
               <colgroup><col id='first-col'><col></colgroup>
               <tr><td id='a'>a</td><td id='b'>b</td></tr>
               <tr>
                 <td id='late-a'>this late cell contains an absurdly long unbrokenwordunbrokenwordunbrokenword</td>
                 <td id='late-b'>z</td>
               </tr>
             </table>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let a = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let b = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });
        let late_a = decoration(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });
        let late_b = decoration(TextColor {
            red: 255,
            green: 255,
            blue: 0,
            alpha: 255,
        });

        assert!((a.width - 100).abs() <= 2, "{a:?}");
        assert!((b.width - 300).abs() <= 2, "{b:?}");
        assert_eq!(late_a.width, a.width);
        assert_eq!(late_b.width, b.width);
        assert_eq!(b.x, a.x + a.width);
    }

    #[test]
    fn fixed_table_first_row_percentage_width_drives_unspecified_tracks() {
        let document = op_html::parse_document(
            "<style>
               table { width:400px; table-layout:fixed; border-spacing:0 }
               td { padding:0 }
               #first { width:30%; background:#ff0000 }
               #second { background:#0000ff }
             </style>
             <table>
               <tr><td id='first'>a</td><td id='second'>b</td></tr>
               <tr><td>tiny</td><td>later content is intentionally much much much longer</td></tr>
             </table>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let first = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let second = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });

        assert!((first.width - 120).abs() <= 2, "{first:?}");
        assert!((second.width - 280).abs() <= 2, "{second:?}");
    }

    #[test]
    fn table_intrinsic_content_and_col_hints_drive_track_widths() {
        let document = op_html::parse_document(
            "<style>
               table { width:420px; border-spacing:4px }
               td { padding:2px }
               #short { background:#ff0000 }
               #long { background:#0000ff }
             </style>
             <table>
               <tr>
                 <td id='short'>x</td>
                 <td id='long'>a much much longer table cell value</td>
               </tr>
             </table>
             <table style='width:420px'>
               <colgroup><col style='width:260px'><col></colgroup>
               <tr>
                 <td id='hinted' style='background:#00ff00'>a</td>
                 <td id='rest' style='background:#ffff00'>b</td>
               </tr>
             </table>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let short = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let long = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });
        let hinted = decoration(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });
        let rest = decoration(TextColor {
            red: 255,
            green: 255,
            blue: 0,
            alpha: 255,
        });

        assert!(long.width > short.width * 2);
        assert!(hinted.width > rest.width);
        assert!(hinted.width >= 250);
    }

    #[test]
    fn first_letter_styles_one_unicode_grapheme_cluster_after_leading_space() {
        let document = op_html::parse_document(
            "<style>
               p { font-size:18px }
               p::first-letter { font-size:2em; color:red }
             </style>
             <p>   🇬🇧 UK flag</p>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let flag = layout
            .text_boxes
            .iter()
            .find(|text| text.text.contains("🇬🇧"))
            .expect("regional-indicator pair should remain one styled text run");
        assert_eq!(flag.text, "🇬🇧");
        assert_eq!(flag.font_size, 36);
        assert_eq!(
            flag.color,
            TextColor {
                red: 255,
                green: 0,
                blue: 0,
                alpha: 255,
            }
        );

        let following = layout
            .text_boxes
            .iter()
            .find(|text| text.text.contains("UK flag"))
            .expect("following text should remain present");
        assert_eq!(following.font_size, 18);
        assert_eq!(
            following.color,
            TextColor {
                red: 0,
                green: 0,
                blue: 0,
                alpha: 255,
            }
        );
    }

    #[test]
    fn first_letter_only_overrides_explicit_properties_across_display_contents() {
        let document = op_html::parse_document(
            "<style>
               div { color:red }
               div::first-letter { background:transparent }
               span { color:green; display:contents; background:red }
             </style>
             <div><span>PASS</span></div>",
        );
        let author = op_css::collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let pass = layout
            .text_boxes
            .iter()
            .find(|text| text.text.contains("PASS"))
            .expect("display:contents text should remain visible");
        assert_eq!(
            pass.color,
            TextColor {
                red: 0,
                green: 128,
                blue: 0,
                alpha: 255,
            }
        );
    }

    #[test]
    fn display_contents_rows_flatten_into_one_anonymous_table_row() {
        let document = op_html::parse_document(
            "<style>
               #table { display:table; width:320px; border-spacing:0 }
               .row { display:contents }
               .cell { display:table-cell; padding:0 }
               #a { background:#ff0000 }
               #b { background:#0000ff }
             </style>
             <div id='table'>
               <div class='row'><div id='a' class='cell'>PA</div></div>
               <div class='row'><div id='b' class='cell'>SS</div></div>
             </div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let a = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let b = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });

        assert_eq!(a.y, b.y);
        assert_eq!(b.x, a.x + a.width);
    }

    #[test]
    fn nested_display_contents_are_transparent_to_table_row_fixup() {
        let document = op_html::parse_document(
            "<style>
               #table { display:table; width:320px; border-spacing:0 }
               #outer, #inner { display:contents }
               #row { display:table-row }
               .cell { display:table-cell; padding:0 }
               #a { background:#00ff00 }
               #b { background:#ffff00 }
             </style>
             <div id='table'>
               <div id='outer'>
                 <div id='row'>
                   <div id='inner'>
                     <div id='a' class='cell'>A</div>
                     <div id='b' class='cell'>B</div>
                   </div>
                 </div>
               </div>
             </div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let a = decoration(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });
        let b = decoration(TextColor {
            red: 255,
            green: 255,
            blue: 0,
            alpha: 255,
        });

        assert_eq!(a.y, b.y);
        assert_eq!(b.x, a.x + a.width);
    }

    #[test]
    fn css_table_fixup_generates_missing_rows_for_direct_cells_and_row_groups() {
        let document = op_html::parse_document(
            "<style>
               #table { display:table; width:360px; border-spacing:0 }
               #group { display:table-row-group }
               .cell { display:table-cell; padding:0 }
               #a { background:#ff0000 }
               #b { background:#0000ff }
               #c { background:#00ff00 }
               #d { background:#ffff00 }
             </style>
             <div id='table'>
               <div id='a' class='cell'>A</div>
               <div id='b' class='cell'>B</div>
               <div id='group'>
                 <div id='c' class='cell'>C</div>
                 <div id='d' class='cell'>D</div>
               </div>
             </div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let a = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let b = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });
        let c = decoration(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });
        let d = decoration(TextColor {
            red: 255,
            green: 255,
            blue: 0,
            alpha: 255,
        });

        assert_eq!(a.y, b.y);
        assert_eq!(c.y, d.y);
        assert!(c.y > a.y);
        assert_eq!(b.x, a.x + a.width);
        assert_eq!(d.x, c.x + c.width);
    }

    #[test]
    fn css_table_fixup_wraps_non_cell_row_children_in_one_anonymous_cell() {
        let document = op_html::parse_document(
            "<style>
               #table { display:table; width:280px; border-spacing:0 }
               #row { display:table-row }
               #first, #second { display:block; margin:0; padding:0 }
               #first { background:#ff0000 }
               #second { background:#0000ff }
             </style>
             <div id='table'>
               <div id='row'>
                 <div id='first'>first</div>
                 <div id='second'>second</div>
               </div>
             </div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let first = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let second = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });

        assert_eq!(first.x, second.x);
        assert_eq!(first.width, second.width);
        assert!(second.y >= first.y + first.height);
    }

    #[test]
    fn css_table_fixup_wraps_orphan_cells_in_one_anonymous_table_row() {
        let document = op_html::parse_document(
            "<style>
               #host { width:360px }
               .cell { display:table-cell; padding:0 }
               #a { background:#ff0000 }
               #b { background:#0000ff }
               #after { display:block; margin:0; background:#00ff00 }
             </style>
             <div id='host'>
               <div id='a' class='cell'>A</div>
               
               <div id='b' class='cell'>B</div>
               <div id='after'>after</div>
             </div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let a = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let b = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });
        let after = decoration(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });

        assert_eq!(a.y, b.y);
        assert_eq!(b.x, a.x + a.width);
        assert!(after.y >= a.y + a.height);
    }

    #[test]
    fn css_table_fixup_wraps_orphan_rows_in_one_anonymous_table() {
        let document = op_html::parse_document(
            "<style>
               #host { width:320px }
               .row { display:table-row }
               .cell { display:table-cell; padding:0 }
               #a { background:#ff0000 }
               #b { background:#0000ff }
             </style>
             <div id='host'>
               <div class='row'><div id='a' class='cell'>A</div></div>
               <div class='row'><div id='b' class='cell'>B</div></div>
             </div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let a = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let b = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });

        assert_eq!(a.x, b.x);
        assert_eq!(a.width, b.width);
        assert!(b.y >= a.y + a.height);
    }

    #[test]
    fn orphan_table_row_still_gets_an_anonymous_cell_for_normal_children() {
        let document = op_html::parse_document(
            "<style>
               #host { width:300px; color:#ff0000 }
               #row { display:table-row }
               #first, #second { display:block; margin:0; padding:0 }
               #first { background:#0000ff }
               #second { background:#00ff00 }
             </style>
             <div id='host'>
               <div id='row'>
                 <div id='first'>first</div>
                 <div id='second'>second</div>
               </div>
             </div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let first = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });
        let second = decoration(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });

        assert_eq!(first.x, second.x);
        assert_eq!(first.width, second.width);
        assert!(second.y >= first.y + first.height);
        assert!(layout.text_boxes.iter().any(|text| {
            text.text == "first"
                && text.color
                    == TextColor {
                        red: 255,
                        green: 0,
                        blue: 0,
                        alpha: 255,
                    }
        }));
    }

    #[test]
    fn orphan_caption_and_cells_share_one_anonymous_table_wrapper() {
        let document = op_html::parse_document(
            "<style>
               #host { width:360px }
               #caption { display:table-caption; background:#ff0000; margin:0 }
               .cell { display:table-cell; padding:0 }
               #a { background:#0000ff }
               #b { background:#00ff00 }
             </style>
             <div id='host'>
               <div id='caption'>Caption</div>
               <div id='a' class='cell'>A</div>
               <div id='b' class='cell'>B</div>
             </div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let caption = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let a = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });
        let b = decoration(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });

        assert!(caption.y < a.y);
        assert_eq!(a.y, b.y);
        assert_eq!(b.x, a.x + a.width);
    }

    #[test]
    fn orphan_columns_feed_width_hints_into_the_repaired_anonymous_table() {
        let document = op_html::parse_document(
            "<style>
               #host { width:420px }
               #col { display:table-column; width:240px }
               .cell { display:table-cell; padding:0 }
               #a { background:#ff0000 }
               #b { background:#0000ff }
             </style>
             <div id='host'>
               <div id='col'></div>
               <div id='a' class='cell'>A</div>
               <div id='b' class='cell'>B</div>
             </div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let a = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let b = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });

        assert!(a.width >= 240);
        assert!(a.width > b.width);
        assert_eq!(b.x, a.x + a.width);
    }

    #[test]
    fn inline_table_vertical_align_top_middle_and_bottom_move_atomic_box_in_line() {
        let document = op_html::parse_document(
            "<style>
               .host { width:300px; font-size:40px; line-height:60px; margin:0 }
               .it { display:inline-table; width:40px; border-spacing:0; font-size:10px; line-height:10px }
               .cell { display:table-cell; padding:0 }
               #top { vertical-align:top; background:#ff0000 }
               #middle { vertical-align:middle; background:#00ff00 }
               #bottom { vertical-align:bottom; background:#0000ff }
             </style>
             <div class='host'>X<span id='top' class='it'><span class='cell'>a</span></span>X</div>
             <div class='host'>X<span id='middle' class='it'><span class='cell'>a</span></span>X</div>
             <div class='host'>X<span id='bottom' class='it'><span class='cell'>a</span></span>X</div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let top = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let middle = decoration(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });
        let bottom = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });

        let line_tops: Vec<i32> = layout
            .text_boxes
            .iter()
            .filter(|text| text.text == "X")
            .map(|text| text.y)
            .collect();
        assert!(line_tops.len() >= 6);

        let top_relative = top.y - line_tops[0];
        let middle_relative = middle.y - line_tops[2];
        let bottom_relative = bottom.y - line_tops[4];

        assert!(
            top_relative < middle_relative,
            "{top_relative} !< {middle_relative}"
        );
        assert!(
            middle_relative < bottom_relative,
            "{middle_relative} !< {bottom_relative}"
        );
    }

    #[test]
    fn inline_table_box_model_and_margins_contribute_to_atomic_width() {
        let document = op_html::parse_document(
            "<style>
               #host { width:420px; font-size:16px; line-height:20px }
               #it {
                 display:inline-table; width:100px; box-sizing:content-box;
                 padding:4px 10px; border:2px solid #ff0000;
                 margin:3px 7px 5px 6px; border-spacing:0; background:#0000ff
               }
               .cell { display:table-cell; padding:0 }
             </style>
             <div id='host'>left <span id='it'><span class='cell'>A</span></span> right</div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let table = layout
            .box_decorations
            .iter()
            .find(|decoration| {
                decoration.background
                    == TextColor {
                        red: 0,
                        green: 0,
                        blue: 255,
                        alpha: 255,
                    }
                    && decoration.border_left.width == 2
            })
            .unwrap();
        let right = layout
            .text_boxes
            .iter()
            .find(|text| text.text.contains("right"))
            .unwrap();

        assert_eq!(table.width, 124);
        assert!(table.height > 8);
        assert!(right.x >= table.x + table.width + 7);
    }

    #[test]
    fn inline_table_is_atomic_and_stays_between_surrounding_text() {
        let document = op_html::parse_document(
            "<style>
               #host { width:420px; font-size:16px; line-height:20px }
               #it { display:inline-table; width:100px; border-spacing:0; background:#ff0000 }
               .row { display:table-row }
               .cell { display:table-cell; padding:0 }
             </style>
             <div id='host'>before <span id='it'><span class='row'><span class='cell'>A</span><span class='cell'>B</span></span></span> after</div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let before = layout
            .text_boxes
            .iter()
            .find(|text| text.text.contains("before"))
            .unwrap();
        let a = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "A")
            .unwrap();
        let after = layout
            .text_boxes
            .iter()
            .find(|text| text.text.contains("after"))
            .unwrap();
        let table = layout
            .box_decorations
            .iter()
            .find(|decoration| {
                decoration.background
                    == TextColor {
                        red: 255,
                        green: 0,
                        blue: 0,
                        alpha: 255,
                    }
            })
            .unwrap();

        assert_eq!(before.y, a.y);
        assert_eq!(before.y, after.y);
        assert!(table.x >= before.x + before.width);
        assert!(after.x >= table.x + table.width);
        assert!(table.width >= 100);
    }

    #[test]
    fn inline_table_wraps_as_one_atomic_unit_and_keeps_anchor_linkage() {
        let document = op_html::parse_document(
            "<style>
               #host { width:120px; font-size:16px; line-height:20px }
               #it { display:inline-table; width:80px; border-spacing:0; background:#00ff00 }
               .cell { display:table-cell; padding:0 }
             </style>
             <div id='host'>abcdefgh <a href='next.html'><span id='it'><span class='cell'>cell</span></span></a> tail</div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let prefix = layout
            .text_boxes
            .iter()
            .find(|text| text.text.contains("abcdefgh"))
            .unwrap();
        let cell = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "cell")
            .unwrap();
        let table = layout
            .box_decorations
            .iter()
            .find(|decoration| {
                decoration.background
                    == TextColor {
                        red: 0,
                        green: 255,
                        blue: 0,
                        alpha: 255,
                    }
            })
            .unwrap();

        assert!(cell.y > prefix.y);
        assert!(table.y > prefix.y);
        assert_eq!(cell.links.len(), 1);
        assert_eq!(cell.links[0].href, "next.html");
        assert_eq!(cell.links[0].start, 0);
        assert_eq!(cell.links[0].end, cell.text.len());
    }

    #[test]
    fn inline_table_transfers_nested_images_and_outer_anchor_to_final_layout() {
        let document = op_html::parse_document(
            "<style>
               #host { width:300px }
               #it { display:inline-table; width:90px; border-spacing:0; background:#ffff00 }
               .cell { display:table-cell; padding:0 }
               img { width:20px; height:10px }
             </style>
             <div id='host'>x <a href='next.html'><span id='it'><span class='cell'><img id='pic'></span></span></a> y</div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let image =
            Arc::new(RasterImage::from_premultiplied_bgra(20, 10, vec![255; 20 * 10 * 4]).unwrap());
        let mut images = ImageResources::new();
        let mut nodes = vec![document.root()];
        while let Some(node) = nodes.pop() {
            if document.element(node).is_some_and(|element| {
                element
                    .attributes
                    .iter()
                    .any(|attr| attr.name == "id" && attr.value == "pic")
            }) {
                images.insert(node, image.clone());
            }
            nodes.extend(document.children(node));
        }

        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &images,
            &computed,
            &mut ApproximateTextMeasurer,
        );
        let table = layout
            .box_decorations
            .iter()
            .find(|decoration| {
                decoration.background
                    == TextColor {
                        red: 255,
                        green: 255,
                        blue: 0,
                        alpha: 255,
                    }
            })
            .unwrap();
        assert_eq!(layout.image_boxes.len(), 1);
        let image = &layout.image_boxes[0];
        assert_eq!(image.href.as_deref(), Some("next.html"));
        assert!(image.x >= table.x);
        assert!(image.x + image.width <= table.x + table.width);
        assert!(image.y >= table.y);
        assert!(image.y + image.height <= table.y + table.height);
    }

    #[test]
    fn inline_table_auto_width_shrinks_to_content_instead_of_filling_the_line() {
        let document = op_html::parse_document(
            "<style>
               #host { width:500px; font-size:16px; line-height:20px }
               #it { display:inline-table; border-spacing:0; background:#0000ff }
               .cell { display:table-cell; padding:0 }
             </style>
             <div id='host'>left <span id='it'><span class='cell'>tiny</span></span> right</div>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let left = layout
            .text_boxes
            .iter()
            .find(|text| text.text.contains("left"))
            .unwrap();
        let right = layout
            .text_boxes
            .iter()
            .find(|text| text.text.contains("right"))
            .unwrap();
        let table = layout
            .box_decorations
            .iter()
            .find(|decoration| {
                decoration.background
                    == TextColor {
                        red: 0,
                        green: 0,
                        blue: 255,
                        alpha: 255,
                    }
            })
            .unwrap();

        assert_eq!(left.y, right.y);
        assert!(
            table.width < 200,
            "auto inline-table should shrink: {table:?}"
        );
        assert!(right.x >= table.x + table.width);
    }

    #[test]
    fn table_border_spacing_controls_real_horizontal_and_vertical_gaps() {
        let document = op_html::parse_document(
            "<style>
               table { width:320px; border-spacing:12px 7px }
               td { padding:0; background:#ff0000 }
               #b { background:#0000ff }
               #c { background:#00ff00 }
             </style>
             <table>
               <tr><td id='a'>A</td><td id='b'>B</td></tr>
               <tr><td id='c'>C</td><td>D</td></tr>
             </table>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let a = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let b = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });
        let c = decoration(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });

        assert_eq!(b.x - (a.x + a.width), 12);
        assert_eq!(c.y - (a.y + a.height), 7);
    }

    #[test]
    fn collapsed_table_mode_removes_separate_border_spacing() {
        let document = op_html::parse_document(
            "<style>
               table { width:320px; border-collapse:collapse; border-spacing:30px 20px }
               td { padding:0; background:#ff0000 }
               #b { background:#0000ff }
               #c { background:#00ff00 }
             </style>
             <table>
               <tr><td id='a'>A</td><td id='b'>B</td></tr>
               <tr><td id='c'>C</td><td>D</td></tr>
             </table>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let a = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let b = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });
        let c = decoration(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });

        assert_eq!(b.x, a.x + a.width);
        assert_eq!(c.y, a.y + a.height);
    }

    #[test]
    fn collapsed_table_borders_choose_one_winning_shared_edge() {
        let document = op_html::parse_document(
            "<style>
               table { width:320px; border-collapse:collapse }
               td { padding:0 }
               #a { background:#ff0000; border-right:2px solid #ff0000; border-bottom:3px solid #ff0000 }
               #b { background:#0000ff; border-left:5px solid #0000ff }
               #c { background:#00ff00; border-top:6px solid #00ff00 }
             </style>
             <table>
               <tr><td id='a'>A</td><td id='b'>B</td></tr>
               <tr><td id='c'>C</td><td>D</td></tr>
             </table>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let decoration = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let a = decoration(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let b = decoration(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });
        let c = decoration(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });

        assert_eq!(a.border_right.width, 0);
        assert_eq!(b.border_left.width, 5);
        assert_eq!(
            b.border_left.color,
            TextColor {
                red: 0,
                green: 0,
                blue: 255,
                alpha: 255,
            }
        );
        assert_eq!(a.border_bottom.width, 0);
        assert_eq!(c.border_top.width, 6);
        assert_eq!(
            c.border_top.color,
            TextColor {
                red: 0,
                green: 255,
                blue: 0,
                alpha: 255,
            }
        );
    }

    #[test]
    fn table_cell_vertical_align_moves_content_inside_shared_row_height() {
        let document = op_html::parse_document(
            "<style>
               table { width:420px; border-spacing:0 }
               td { height:90px; padding:0 }
               #top { vertical-align:top; background:#ff0000 }
               #middle { vertical-align:middle; background:#0000ff }
               #bottom { vertical-align:bottom; background:#00ff00 }
               #inner { background:#ffff00; padding:1px }
             </style>
             <table><tr>
               <td id='top'>top</td>
               <td id='middle'>middle</td>
               <td id='bottom'><span id='inner'>bottom</span></td>
             </tr></table>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let text = |value: &str| {
            layout
                .text_boxes
                .iter()
                .find(|text| text.text == value)
                .unwrap()
        };
        let top = text("top");
        let middle = text("middle");
        let bottom = text("bottom");

        assert!(top.y < middle.y);
        assert!(middle.y < bottom.y);
        assert!((middle.y - top.y - (bottom.y - middle.y)).abs() <= 1);

        let cell = |color: TextColor| {
            layout
                .box_decorations
                .iter()
                .find(|decoration| decoration.background == color)
                .unwrap()
        };
        let top_cell = cell(TextColor {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        });
        let middle_cell = cell(TextColor {
            red: 0,
            green: 0,
            blue: 255,
            alpha: 255,
        });
        let bottom_cell = cell(TextColor {
            red: 0,
            green: 255,
            blue: 0,
            alpha: 255,
        });
        let inner = cell(TextColor {
            red: 255,
            green: 255,
            blue: 0,
            alpha: 255,
        });

        assert_eq!(top_cell.y, middle_cell.y);
        assert_eq!(middle_cell.y, bottom_cell.y);
        assert_eq!(top_cell.height, middle_cell.height);
        assert_eq!(middle_cell.height, bottom_cell.height);
        assert!(inner.y > bottom_cell.y + bottom_cell.height / 2);
    }

    #[test]
    fn table_cell_baseline_aligns_first_line_across_font_sizes() {
        let document = op_html::parse_document(
            "<style>
               table { width:320px; border-spacing:0 }
               td { padding:0; vertical-align:baseline }
               #big { font-size:40px }
               #small { font-size:16px }
             </style>
             <table><tr>
               <td id='big'>BIG</td>
               <td id='small'>small</td>
             </tr></table>",
        );
        let computed = compute_styles(&document, &op_css::collect_author_styles(&document).styles);
        let layout = layout_document_with_computed_styles_and_metrics(
            &document,
            800,
            &ImageResources::new(),
            &computed,
            &mut ApproximateTextMeasurer,
        );

        let big = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "BIG")
            .unwrap();
        let small = layout
            .text_boxes
            .iter()
            .find(|text| text.text == "small")
            .unwrap();

        let big_baseline = big.y + big.font_size * 4 / 5;
        let small_baseline = small.y + small.font_size * 4 / 5;
        assert_eq!(big_baseline, small_baseline);
        assert!(small.y > big.y);
    }

    #[test]
    fn wraps_link_spans_without_losing_unicode_or_nested_labels() {
        let mut document = Document::new();
        let p = document.create_element("p");
        let before = document.create_text("Before ");
        let link = document.create_element_with_attributes(
            "a",
            vec![op_dom::Attribute {
                name: "href".into(),
                value: "../next".into(),
            }],
        );
        let span = document.create_element("span");
        let label = document.create_text("Привет длинная ссылка с переносами");
        let after = document.create_text(" after");
        document.append_child(document.root(), p).unwrap();
        document.append_child(p, before).unwrap();
        document.append_child(p, link).unwrap();
        document.append_child(link, span).unwrap();
        document.append_child(span, label).unwrap();
        document.append_child(p, after).unwrap();
        let layout = layout_document(&document, 260);
        let linked: Vec<&str> = layout
            .text_boxes
            .iter()
            .flat_map(|line| {
                line.links.iter().map(|link| {
                    assert_eq!(link.href, "../next");
                    &line.text[link.start..link.end]
                })
            })
            .collect();
        assert!(linked.len() > 1);
        assert_eq!(
            linked
                .join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            "Привет длинная ссылка с переносами"
        );
        assert!(
            layout
                .text_boxes
                .first()
                .unwrap()
                .text
                .starts_with("Before")
        );
        assert!(layout.text_boxes.last().unwrap().text.ends_with("after"));
    }
}
