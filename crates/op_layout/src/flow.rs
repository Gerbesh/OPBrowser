mod choices;
mod grid;
mod icons;
mod sticky;
mod trim;

use super::inline::{
    FirstLinePaint, InlineAtomic, InlineBoxStyle, InlineBoxes, InlineChar, InlineFragment,
    InlineImage, InlineStyle, Item, LineBaselines, Lines,
};
use super::*;
use op_css::{
    AlignContent, AlignItems, BorderCollapse, BorderEdges, BorderSpacing, BorderStyle, BoxSizing,
    CaptionSide, Clear, ComputedFontWeight, ComputedLineHeight, ComputedStyle, ComputedStyleMap,
    Direction, Display, FlexDirection, FlexGap, FlexWrap, FloatSide, FontStyle as CssFontStyle,
    InsetEdges, JustifyContent, LengthPercentage, MarginEdges, MarginValue, Overflow, PaddingEdges,
    Position, PseudoElement, TableLayout, TextAlign, TextTransform, VerticalAlign, Visibility,
    WhiteSpace,
};
use unicode_segmentation::UnicodeSegmentation;

pub(super) fn layout(
    document: &Document,
    viewport_width: i32,
    viewport_height: i32,
    images_and_backgrounds: (&ImageResources, &ImageResources),
    generated_images: &GeneratedImageResources,
    styles_and_scroll: FormLayoutState<'_>,
    measurer: &mut dyn TextMeasurer,
) -> LayoutTree {
    let (computed_styles, scroll_offsets, scroll_left_offsets, input_scroll_starts) =
        styles_and_scroll;
    let (images, backgrounds) = images_and_backgrounds;
    let viewport_width = viewport_width.max(240);
    let viewport_height = viewport_height.max(1);
    let mut stack = vec![document.root()];
    let mut root = document.root();
    while let Some(id) = stack.pop() {
        if document.element(id).is_some_and(|e| e.tag_name == "body") {
            root = id;
            break;
        }
        stack.extend(document.children(id).iter().rev());
    }

    // Real tree order matters after HTML adoption-agency and foster-parenting moves.
    let mut dom_order = HashMap::new();
    let mut svg_geometry = HashMap::new();
    let mut pending = vec![document.root()];
    while let Some(node) = pending.pop() {
        dom_order.insert(node, dom_order.len());
        if let Some(element) = document.element(node)
            && element.tag_name == "svg"
            && !images.contains_key(&node)
            && let Some(size) = static_svg_geometry(document, node, element)
        {
            svg_geometry.insert(node, size);
        }
        pending.extend(document.children(node).iter().rev());
    }

    let mut flex_widths = HashMap::new();
    let mut mask_cache = masks::MaskCache::default();
    let [top, right, bottom, left] = computed_styles.body_margins(root);
    let fallback_left = if left { 0 } else { 32 };
    let fallback_right = if right { 0 } else { 32 };
    let mut context = Context {
        document,
        images,
        generated_images,
        backgrounds,
        computed_styles,
        measurer,
        scroll_offsets,
        scroll_left_offsets,
        input_scroll_starts,
        dom_order: &dom_order,
        svg_geometry: &svg_geometry,
        flex_widths: &mut flex_widths,
        mask_cache: &mut mask_cache,
        inline_boxes: InlineBoxes::default(),
        viewport_width,
        viewport_height,
        width: (viewport_width - fallback_left - fallback_right).max(160),
        y: if top { 0 } else { 28 },
        pending_margin: None,
        positioning_stack: Vec::new(),
        flow_height_stack: vec![Some(viewport_height)],
        inline_positioned: Vec::new(),
        inline_fragments: Vec::new(),
        deferred_inline: Vec::new(),
        float_inline_anchor: None,
        deferred_flex: None,
        block_epoch: 0,
        sticky: Vec::new(),
        line_baselines: None,
        floats: Vec::new(),
        decorations: Vec::new(),
        text: Vec::new(),
        images_out: Vec::new(),
        order: Vec::new(),
        click_regions: Vec::new(),
        overflow: OverflowOutput::default(),
    };

    let root_style = document
        .element(root)
        .map_or_else(default_style, |element| {
            context.element_style(root, element.tag_name.as_str(), default_style())
        });
    if document.element(root).is_none_or(|element| {
        context.element_display(root, element.tag_name.as_str()) != Display::None
    }) {
        context.block(
            BlockContent::Element(root),
            None,
            root_style,
            fallback_left,
            context.width,
        );
        context.flush_pending_margin();
    }
    context.resolve_sticky(
        0,
        ClipRect {
            x: 0,
            y: 0,
            width: viewport_width,
            height: viewport_height,
        },
    );
    context.finish_deferred_inline();
    // Preserve offscreen target bounds before overflow clipping removes hit pixels.
    let mut focus_regions = context.click_regions.clone();
    let clips = context.collect_overflow_clips();
    context.append_image_hits(&clips, &mut focus_regions);
    let paint_groups = collect_paint_groups(
        document,
        computed_styles,
        context.dom_order,
        &context.decorations,
        &context.order,
    );
    LayoutTree {
        viewport_width,
        content_height: context.y.saturating_add(if bottom { 0 } else { 24 }),
        box_decorations: context.decorations,
        text_boxes: context.text,
        image_boxes: context.images_out,
        order: context.order,
        paint_groups,
        clips,
        click_regions: context.click_regions,
        focus_regions,
        scroll_containers: context.overflow.containers,
    }
}

fn collect_paint_groups(
    document: &Document,
    styles: &ComputedStyleMap,
    dom_order: &HashMap<NodeId, usize>,
    decorations: &[BoxDecoration],
    order: &[LayoutItem],
) -> Vec<PaintGroup> {
    // Reconstruct context relationships after independently formatted outputs
    // have been merged; source indices reflect final DOM preorder.
    let mut node_by_order = vec![document.root(); dom_order.len()];
    for (&node, &index) in dom_order {
        node_by_order[index] = node;
    }
    let mut groups: HashMap<PaintKey, Option<PaintKey>> = HashMap::new();
    let output_keys =
        decorations
            .iter()
            .filter_map(|item| item.paint_key)
            .chain(order.iter().filter_map(|item| match item {
                LayoutItem::PositionedText(_, key) | LayoutItem::PositionedImage(_, key) => {
                    Some(*key)
                }
                LayoutItem::Text(_) | LayoutItem::Image(_) => None,
            }));
    for key in output_keys {
        let Some(&node) = node_by_order.get(key.source_order) else {
            continue;
        };
        let mut child_key = key;
        let mut ancestor = document.node(node).and_then(|node| node.parent);
        while let Some(node) = ancestor {
            if let Some(style) = styles.style_for(node)
                && style.position != Position::Static
                && (style.z_index.is_some()
                    || matches!(style.position, Position::Fixed | Position::Sticky)
                    || style.opacity < 1.0
                    || style.invert_filter > 0.0)
                && !matches!(style.display, Display::None | Display::Contents)
                && let Some(&index) = dom_order.get(&node)
            {
                let parent_key = PaintKey {
                    z_index: style.z_index.unwrap_or(0),
                    source_order: index,
                };
                // Invisible parents must still isolate their descendants.
                groups.entry(child_key).or_insert(Some(parent_key));
                child_key = parent_key;
            }
            ancestor = document.node(node).and_then(|node| node.parent);
        }
        groups.entry(child_key).or_insert(None);
    }
    groups
        .into_iter()
        .map(|(key, parent)| {
            let inline_owner = node_by_order
                .get(key.source_order)
                .and_then(|node| styles.style_for(*node))
                .is_some_and(|style| style.display == Display::Inline);
            let style = node_by_order
                .get(key.source_order)
                .and_then(|node| styles.style_for(*node));
            PaintGroup {
                key,
                parent,
                inline_owner,
                opacity: style.map_or(255, |s| (s.opacity * 255.0).round() as u8),
                invert: style.map_or(0, |s| (s.invert_filter * 255.0).round() as u8),
            }
        })
        .collect()
}

struct Context<'a, 'm> {
    document: &'a Document,
    images: &'a ImageResources,
    generated_images: &'a GeneratedImageResources,
    backgrounds: &'a ImageResources,
    computed_styles: &'a ComputedStyleMap,
    measurer: &'m mut dyn TextMeasurer,
    scroll_offsets: &'a HashMap<usize, i32>,
    scroll_left_offsets: &'a HashMap<usize, i32>,
    input_scroll_starts: &'a HashMap<usize, usize>,
    dom_order: &'m HashMap<NodeId, usize>,
    svg_geometry: &'m HashMap<NodeId, SvgGeometry>,
    // Intrinsic content sizes only, before a containing width is assigned.
    flex_widths: &'m mut HashMap<NodeId, (i32, i32)>,
    mask_cache: &'m mut masks::MaskCache,
    inline_boxes: InlineBoxes,
    viewport_width: i32,
    viewport_height: i32,
    width: i32,
    y: i32,
    pending_margin: Option<i32>,
    positioning_stack: Vec<PositioningContext>,
    flow_height_stack: Vec<Option<i32>>,
    inline_positioned: Vec<InlinePositioned<'a>>,
    inline_fragments: Vec<InlineFragment>,
    deferred_inline: Vec<DeferredInlinePositioned<'a>>,
    // Floats have a separate inline formatting context but can still have
    // an inline containing block outside the float for absolute descendants.
    float_inline_anchor: Option<(NodeId, usize)>,
    // Only a flex item's temporary context needs to export descendants
    // whose containing block lies outside that item.
    deferred_flex: Option<Vec<DeferredFlexPositioned<'a>>>,
    block_epoch: usize,
    line_baselines: Option<LineBaselines>,
    sticky: Vec<sticky::Pending>,
    floats: Vec<FloatBox>,
    decorations: Vec<BoxDecoration>,
    text: Vec<TextBox>,
    images_out: Vec<ImageBox>,
    order: Vec<LayoutItem>,
    click_regions: Vec<ClickRegion>,
    overflow: OverflowOutput,
}

/// Generated blocks share ordinary block sizing without adding synthetic DOM nodes.
#[derive(Clone, Copy)]
enum BlockContent {
    Element(NodeId),
    Generated(NodeId, PseudoElement),
    ImageAlt(NodeId),
}

#[derive(Clone, Copy)]
struct Edges {
    top: i32,
    right: i32,
    bottom: i32,
    left: i32,
}

#[derive(Debug, Clone, Copy)]
struct UsedBorderSide {
    width: i32,
    color: TextColor,
}

#[derive(Clone, Copy)]
struct UsedBorderEdges {
    top: UsedBorderSide,
    right: UsedBorderSide,
    bottom: UsedBorderSide,
    left: UsedBorderSide,
}

#[derive(Debug, Clone, Copy)]
struct FloatBox {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    side: FloatSide,
}

#[derive(Debug, Clone, Copy)]
struct PositioningContext {
    x: i32,
    y: i32,
    width: i32,
    height: Option<i32>,
}

#[derive(Debug, Clone, Copy)]
struct OutputStart {
    decorations: usize,
    text: usize,
    images: usize,
    order: usize,
    clicks: usize,
    fragments: usize,
    deferred: usize,
    deferred_flex: usize,
    scopes: usize,
    scrolls: usize,
}

#[derive(Clone, Copy)]
struct InlinePositioned<'a> {
    id: NodeId,
    href: Option<&'a str>,
    style: Style,
    display: Display,
}

#[derive(Clone, Copy)]
struct DeferredInlinePositioned<'a> {
    element: InlinePositioned<'a>,
    static_position: (i32, i32, i32),
    ancestor: NodeId,
    fallback: PositioningContext,
}

struct DeferredFlexPositioned<'a> {
    element: InlinePositioned<'a>,
    static_position: (i32, i32, i32),
}

impl DeferredFlexPositioned<'_> {
    fn translate(&mut self, dx: i32, dy: i32) {
        self.static_position.0 = self.static_position.0.saturating_add(dx);
        self.static_position.1 = self.static_position.1.saturating_add(dy);
    }
}

impl FloatBox {
    fn right(self) -> i32 {
        self.x.saturating_add(self.width)
    }

    fn bottom(self) -> i32 {
        self.y.saturating_add(self.height)
    }

    fn overlaps_y(self, y: i32) -> bool {
        y >= self.y && y < self.bottom()
    }
}

#[derive(Clone, Copy)]
struct UsedBlockHorizontal {
    margin_left: i32,
    margin_right: i32,
    padding: Edges,
    border: UsedBorderEdges,
    content_width: i32,
    border_width: i32,
}

impl UsedBlockHorizontal {
    fn horizontal_extras(self) -> i32 {
        self.padding
            .left
            .saturating_add(self.padding.right)
            .saturating_add(self.border.left.width)
            .saturating_add(self.border.right.width)
    }

    fn vertical_extras(self) -> i32 {
        self.padding
            .top
            .saturating_add(self.padding.bottom)
            .saturating_add(self.border.top.width)
            .saturating_add(self.border.bottom.width)
    }

    fn specified_width(self, sizing: BoxSizing, content: i32) -> LengthPercentage {
        let width = match sizing {
            BoxSizing::ContentBox => content,
            BoxSizing::BorderBox => content.saturating_add(self.horizontal_extras()),
        };
        LengthPercentage::Px(width as f32)
    }

    fn flex_width(self, sizing: BoxSizing, outer: i32) -> LengthPercentage {
        let content = outer
            .saturating_sub(self.margin_left)
            .saturating_sub(self.margin_right)
            .saturating_sub(self.horizontal_extras())
            .clamp(0, 100_000);
        self.specified_width(sizing, content)
    }
}

#[derive(Clone, Copy)]
struct Style {
    inline: InlineStyle,
    flex_wrap: FlexWrap,
    flex_direction: FlexDirection,
    flex_gap: FlexGap,
    margin_trim: op_css::MarginTrim,
    justify_content: JustifyContent,
    align_items: AlignItems,
    align_content: AlignContent,
    align_self: Option<AlignItems>,
    order: i32,
    flex_grow: f32,
    flex_shrink: f32,
    flex_basis: Option<LengthPercentage>,
    inline_ancestor_dx: i32,
    inline_ancestor_dy: i32,
    direction: Direction,
    text_align: TextAlign,
    vertical_align: VerticalAlign,
    position: Position,
    z_index: Option<i32>,
    inset: InsetEdges,
    float_side: FloatSide,
    clear: Clear,
    margin: MarginEdges,
    padding: PaddingEdges,
    background: TextColor,
    opacity: f32,
    invert_filter: f32,
    border: BorderEdges,
    width: Option<LengthPercentage>,
    min_width: LengthPercentage,
    max_width: Option<LengthPercentage>,
    height: Option<LengthPercentage>,
    min_height: LengthPercentage,
    max_height: Option<LengthPercentage>,
    box_sizing: BoxSizing,
    border_collapse: BorderCollapse,
    border_spacing: BorderSpacing,
    table_layout: TableLayout,
    caption_side: CaptionSide,
    overflow_x: Overflow,
    overflow_y: Overflow,
}

/// Flex sizing uses logical axes. Text, padding and percentage margins
/// still resolve against the physical containing block.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FlexAxis {
    Horizontal,
    Vertical,
}

impl FlexAxis {
    fn orient<T>(self, horizontal: T, vertical: T) -> (T, T) {
        match self {
            Self::Horizontal => (horizontal, vertical),
            Self::Vertical => (vertical, horizontal),
        }
    }

    fn size(self, item: &FlexItem<'_>) -> i32 {
        self.orient(item.atomic.width, item.atomic.height).0.max(0)
    }

    fn auto_margins(self, item: &FlexItem<'_>, reversed: bool) -> (bool, bool) {
        if item.node.is_none() {
            return (false, false);
        }
        let m = item.style.margin;
        let (first, last) = self.orient((m.left, m.right), (m.top, m.bottom)).0;
        let auto = (first == MarginValue::Auto, last == MarginValue::Auto);
        if reversed { (auto.1, auto.0) } else { auto }
    }
}

#[derive(Clone, Copy)]
struct FlexConstraints {
    main: FlexAxis,
    width: i32,
    height: Option<i32>,
    // A single column with a known width can stretch before measuring
    // text, so wrapping contributes to the initial main size.
    column_align: Option<AlignItems>,
    // A non-wrapping column has a definite pair of cross edges even before
    // line collection. Trim them before stretching auto-width descendants.
    column_trim: trim::Sides,
}

impl FlexConstraints {
    fn gaps(self, gap: FlexGap) -> (i32, i32) {
        // Resolve physical dimensions before swapping axes for a column.
        // An indefinite height cannot provide a basis for its own row gap.
        self.main.orient(
            resolve_length(gap.column, self.width).max(0),
            resolve_length(gap.row, self.height.unwrap_or(0)).max(0),
        )
    }

    fn stretches_width(self, style: Style) -> bool {
        self.column_align.is_some_and(|align| {
            style.align_self.unwrap_or(align) == AlignItems::Stretch
                && style.margin.left != MarginValue::Auto
                && style.margin.right != MarginValue::Auto
        })
    }

    fn uses_auto_minimum(self, style: &ComputedStyle) -> bool {
        // A scrollable overflow value on either axis makes the other
        // visible/clip axis compute to auto/hidden.
        matches!(style.overflow_x, Overflow::Visible | Overflow::Clip)
            && matches!(style.overflow_y, Overflow::Visible | Overflow::Clip)
            && match self.main {
                FlexAxis::Horizontal => style.min_width.is_none(),
                FlexAxis::Vertical => style.min_height.is_none(),
            }
    }

    /// Convert a content minimum to an outer size once. The preferred
    /// size is the author's width/height, even when flex-basis replaces it.
    fn content_minimum(
        self,
        style: &ComputedStyle,
        used: UsedBlockHorizontal,
        content: i32,
    ) -> i32 {
        let (extras, margins, specified, maximum) = match self.main {
            FlexAxis::Horizontal => {
                let extras = used.horizontal_extras();
                let resolve =
                    |size| size_to_content_width(size, style.box_sizing, self.width, extras);
                (
                    extras,
                    used.margin_left.saturating_add(used.margin_right),
                    style.width.map(resolve),
                    style.max_width.map(resolve),
                )
            }
            FlexAxis::Vertical => {
                let extras = used.vertical_extras();
                let margins = resolve_vertical_margin(style.margin.top, self.width)
                    .saturating_add(resolve_vertical_margin(style.margin.bottom, self.width));
                let resolve =
                    |size| size_to_content_height(size, style.box_sizing, self.height, extras);
                (
                    extras,
                    margins,
                    style.height.and_then(resolve),
                    style.max_height.and_then(resolve),
                )
            }
        };
        content
            .min(specified.unwrap_or(i32::MAX))
            .min(maximum.unwrap_or(i32::MAX))
            .saturating_add(extras)
            .saturating_add(margins)
            .max(0)
    }

    fn minimum_main_size(self, item: &FlexItem<'_>) -> i32 {
        if item.node.is_none() {
            return self.main.size(item);
        }
        let mut zero = flex_item_zero_auto_margins(item.style);
        zero.width = Some(LengthPercentage::Px(0.0));
        zero.height = Some(LengthPercentage::Px(0.0));
        let metrics = resolve_block_horizontal(zero, self.width);
        match self.main {
            FlexAxis::Horizontal => metrics
                .margin_left
                .saturating_add(metrics.border_width)
                .saturating_add(metrics.margin_right)
                .max(0),
            FlexAxis::Vertical => {
                let content = resolve_block_content_height(
                    zero,
                    0,
                    metrics.padding.top,
                    metrics.padding.bottom,
                    metrics.border,
                    self.height,
                );
                content
                    .saturating_add(metrics.padding.top)
                    .saturating_add(metrics.padding.bottom)
                    .saturating_add(metrics.border.top.width)
                    .saturating_add(metrics.border.bottom.width)
                    .saturating_add(resolve_vertical_margin(zero.margin.top, self.width))
                    .saturating_add(resolve_vertical_margin(zero.margin.bottom, self.width))
                    .max(0)
            }
        }
    }
}

/// Keep each element source so a changed flex size can reflow its contents.
struct FlexItem<'a> {
    atomic: InlineAtomic,
    positioned: Vec<DeferredFlexPositioned<'a>>,
    node: Option<NodeId>,
    style: Style,
    href: Option<&'a str>,
    grow: f32,
    shrink: f32,
    // Preserve the unclamped basis for growth. Line breaking uses the
    // hypothetical size, while flexing can freeze an item at this floor.
    auto_minimum: i32,
}

impl FlexItem<'_> {
    fn hypothetical_size(&self, main: FlexAxis) -> i32 {
        main.size(self).max(self.auto_minimum)
    }

    fn alignment(&self, parent: AlignItems) -> AlignItems {
        if self.node.is_some() {
            self.style.align_self.unwrap_or(parent)
        } else {
            parent
        }
    }
}

/// A row can have independent first- and last-baseline groups. The
/// tallest ascender and deepest descender can come from different items.
#[derive(Clone, Copy)]
struct BaselineGroup {
    above: i32,
    below: i32,
}

impl BaselineGroup {
    fn include(group: &mut Option<Self>, above: i32, height: i32) -> i32 {
        let below = height.saturating_sub(above);
        let metrics = group.get_or_insert(Self { above, below });
        metrics.above = metrics.above.max(above);
        metrics.below = metrics.below.max(below);
        metrics.above.saturating_add(metrics.below)
    }

    fn offset(self, baseline: i32, height: i32, reversed: bool, last: bool, free: i32) -> i32 {
        let from_top = self.above.saturating_sub(baseline);
        let from_bottom = self.below.saturating_sub(height.saturating_sub(baseline));
        let (start, end) = if reversed {
            (from_bottom, from_top)
        } else {
            (from_top, from_bottom)
        };
        if last {
            free.saturating_sub(end).max(start)
        } else {
            start
        }
    }
}

#[derive(Default)]
struct FlexLineMetrics {
    size: i32,
    first: Option<BaselineGroup>,
    last: Option<BaselineGroup>,
}

impl FlexLineMetrics {
    fn measure(line: &[FlexItem<'_>], cross: FlexAxis, align: AlignItems) -> Self {
        let mut metrics = Self::default();
        for item in line {
            let height = cross.size(item);
            metrics.size = metrics.size.max(height);
            if cross != FlexAxis::Vertical || cross.auto_margins(item, false) != (false, false) {
                continue;
            }
            let (group, baseline) = match item.alignment(align) {
                AlignItems::Baseline => (&mut metrics.first, item.atomic.first_baseline()),
                AlignItems::LastBaseline => (&mut metrics.last, item.atomic.last_baseline()),
                _ => continue,
            };
            metrics.size = metrics
                .size
                .max(BaselineGroup::include(group, baseline, height));
        }
        metrics
    }

    fn baseline_offset(&self, child: &FlexItem<'_>, last: bool, reversed: bool, free: i32) -> i32 {
        let (group, baseline) = if last {
            (self.last, child.atomic.last_baseline())
        } else {
            (self.first, child.atomic.first_baseline())
        };
        if let Some(group) = group {
            group.offset(baseline, child.atomic.height, reversed, last, free)
        } else {
            // In a column the text baselines run along the cross axis.
            // Fall back to the item's own inline start/end edge.
            let right = (child.style.direction == Direction::Rtl) ^ last;
            let physical = if right { free.max(0) } else { 0 };
            if reversed {
                free.saturating_sub(physical)
            } else {
                physical
            }
        }
    }
}

#[derive(Debug, Clone)]
enum TableCellSource {
    Element(NodeId),
    Anonymous {
        nodes: Vec<NodeId>,
        inherited_from: NodeId,
    },
}

#[derive(Debug, Clone)]
struct TableCellPlacement {
    source: TableCellSource,
    row: usize,
    column: usize,
    colspan: usize,
    rowspan: usize,
}

#[derive(Debug)]
struct TableRowSource {
    cells: Vec<TableCellSource>,
}

#[derive(Debug, Default)]
struct TableGrid {
    row_count: usize,
    cells: Vec<TableCellPlacement>,
    columns: usize,
}

#[derive(Debug, Clone, Copy)]
struct TableBoxMetrics {
    width: i32,
    height: i32,
    baseline: i32,
}

#[derive(Debug, Clone, Copy)]
struct TableCellLayout {
    decoration: Option<usize>,
    row: usize,
    rowspan: usize,
    natural_height: i32,
    content_height: i32,
    vertical_extras: i32,
    vertical_align: VerticalAlign,
    baseline_from_top: Option<i32>,
    has_line: bool,
    decoration_start: usize,
    decoration_end: usize,
    text_start: usize,
    text_end: usize,
    image_start: usize,
    image_end: usize,
}

#[derive(Debug, Clone, Copy)]
struct TableColumnIntrinsic {
    min: i32,
    max: i32,
    percent: f32,
}

impl Default for TableColumnIntrinsic {
    fn default() -> Self {
        Self {
            min: 1,
            max: 1,
            percent: 0.0,
        }
    }
}

#[derive(Debug)]
struct TableCollapsedBorders {
    rows: usize,
    columns: usize,
    vertical: Vec<UsedBorderSide>,
    horizontal: Vec<UsedBorderSide>,
}

impl TableCollapsedBorders {
    fn new(rows: usize, columns: usize) -> Self {
        Self {
            rows,
            columns,
            vertical: vec![
                empty_used_border_side();
                rows.saturating_mul(columns.saturating_add(1))
            ],
            horizontal: vec![
                empty_used_border_side();
                rows.saturating_add(1).saturating_mul(columns)
            ],
        }
    }

    fn vertical_mut(&mut self, row: usize, boundary: usize) -> Option<&mut UsedBorderSide> {
        if row >= self.rows || boundary > self.columns {
            return None;
        }
        let stride = self.columns.saturating_add(1);
        self.vertical
            .get_mut(row.saturating_mul(stride).saturating_add(boundary))
    }

    fn horizontal_mut(&mut self, boundary: usize, column: usize) -> Option<&mut UsedBorderSide> {
        if boundary > self.rows || column >= self.columns {
            return None;
        }
        self.horizontal
            .get_mut(boundary.saturating_mul(self.columns).saturating_add(column))
    }

    fn vertical_winner(&self, row_start: usize, row_end: usize, boundary: usize) -> UsedBorderSide {
        let mut winner = empty_used_border_side();
        if boundary > self.columns {
            return winner;
        }
        let stride = self.columns.saturating_add(1);
        for row in row_start.min(self.rows)..row_end.min(self.rows) {
            if let Some(candidate) = self
                .vertical
                .get(row.saturating_mul(stride).saturating_add(boundary))
                .copied()
            {
                choose_collapsed_border(&mut winner, candidate);
            }
        }
        winner
    }

    fn horizontal_winner(
        &self,
        boundary: usize,
        column_start: usize,
        column_end: usize,
    ) -> UsedBorderSide {
        let mut winner = empty_used_border_side();
        if boundary > self.rows {
            return winner;
        }
        for column in column_start.min(self.columns)..column_end.min(self.columns) {
            if let Some(candidate) = self
                .horizontal
                .get(boundary.saturating_mul(self.columns).saturating_add(column))
                .copied()
            {
                choose_collapsed_border(&mut winner, candidate);
            }
        }
        winner
    }
}

fn collapsible_inline_char(ch: InlineChar<'_>) -> bool {
    matches!(ch.ch, ' ' | '\t' | '\n' | '\r' | '\u{c}')
        && matches!(
            ch.style.white_space,
            WhiteSpace::Normal | WhiteSpace::NoWrap
        )
}

fn collapsible_inline_items(items: &[Item<'_>]) -> bool {
    items
        .iter()
        .all(|item| matches!(item, Item::Char(ch) if collapsible_inline_char(*ch)))
}

fn inline_fragment_has_visible_content(
    items: &[Item<'_>],
    boxes: &InlineBoxes,
    active: usize,
) -> bool {
    items.iter().any(|item| match item {
        Item::Char(ch) => !collapsible_inline_char(*ch) && boxes.contains(ch.style.boxes, active),
        Item::EmptyInline(style) | Item::Image(_, style, _) | Item::Atomic(_, style, _) => {
            boxes.contains(style.boxes, active)
        }
        Item::Positioned(_, _) | Item::Break => false,
    })
}

impl<'a> Context<'a, '_> {
    fn emit(&mut self, items: &mut Vec<Item<'a>>, style: Style, x: i32, width: i32) {
        self.emit_with_first_line(items, style, x, width, None);
    }

    fn emit_with_first_line(
        &mut self,
        items: &mut Vec<Item<'a>>,
        style: Style,
        x: i32,
        width: i32,
        host: Option<NodeId>,
    ) {
        if collapsible_inline_items(items) {
            items.clear();
            return;
        }
        self.flush_pending_margin();
        let first_line_paint = host.and_then(|node| {
            let pseudo = self
                .computed_styles
                .pseudo_style_for(node, PseudoElement::FirstLine)?;
            let first = computed_style(pseudo.style);
            Some(FirstLinePaint {
                base_color: style.inline.color,
                text_color: pseudo
                    .fragment_properties
                    .color
                    .then_some(first.inline.color),
                background: (first.background.alpha > 0).then_some(first.background),
            })
        });
        let lines = Lines::new(
            self.measurer,
            &self.inline_boxes,
            style.inline,
            style.text_align,
            x,
            self.y,
            width.max(1),
        )
        .with_first_line(first_line_paint)
        .layout(std::mem::take(items));
        self.y = lines.bottom();
        if let Some(baselines) = lines.baselines {
            baselines.append_to(&mut self.line_baselines);
        }
        self.order.extend(
            lines
                .order
                .into_iter()
                .map(|item| item.offset(self.text.len(), self.images_out.len())),
        );
        let positioned = lines.positioned.clone();
        self.overflow.append(
            lines.overflow,
            self.decorations.len(),
            self.text.len(),
            self.images_out.len(),
            self.click_regions.len(),
        );
        self.click_regions.extend(lines.hit_regions);
        // Inline glyph boxes already have accurate line-wrap and positioning.
        // Reuse their DOM-backed fragments for hover/click hit testing.
        self.click_regions.extend(
            lines
                .fragments
                .iter()
                .filter(|fragment| {
                    fragment.width > 0
                        && fragment.height > 0
                        && self.document.element(fragment.node).is_some()
                })
                .map(|fragment| ClickRegion {
                    node: fragment.node,
                    paint_key: fragment.paint_key,
                    x: fragment.x,
                    y: fragment.y,
                    width: fragment.width,
                    height: fragment.height,
                }),
        );
        self.inline_fragments.extend(lines.fragments);
        self.decorations.extend(lines.decorations);
        self.text.extend(lines.text_boxes);
        self.images_out.extend(lines.image_boxes);

        for marker in positioned {
            if let Some(positioned) = self.inline_positioned.get(marker.marker).copied() {
                if let Some(ancestor) = marker.ancestor
                    && positioned.style.position == Position::Absolute
                {
                    self.deferred_inline.push(DeferredInlinePositioned {
                        element: positioned,
                        static_position: (marker.x, marker.y, width),
                        ancestor,
                        fallback: self.current_positioning_context(),
                    });
                } else {
                    self.positioned_element(
                        positioned.id,
                        positioned.href,
                        positioned.style,
                        positioned.display,
                        (marker.x, marker.y, width),
                        None,
                    );
                }
            }
        }
    }

    fn finish_deferred_inline(&mut self) {
        let mut cursor = 0;
        // A deferred absolute subtree can enqueue another positioned inline
        // descendant, so drain the growing queue rather than a one-time snapshot.
        while cursor < self.deferred_inline.len() {
            let pending = self.deferred_inline[cursor];
            cursor += 1;
            let containing =
                Self::inline_containing_context(pending.ancestor, &self.inline_fragments)
                    .unwrap_or(pending.fallback);
            self.positioned_element(
                pending.element.id,
                pending.element.href,
                pending.element.style,
                pending.element.display,
                pending.static_position,
                Some(containing),
            );
        }
        self.deferred_inline.clear();
    }

    fn inline_containing_context(
        ancestor: NodeId,
        fragments: &[InlineFragment],
    ) -> Option<PositioningContext> {
        let first = fragments
            .iter()
            .find(|fragment| fragment.node == ancestor)?;
        let last = fragments
            .iter()
            .rfind(|fragment| fragment.node == ancestor)?;
        // CSS2.1 inline containing blocks use the first fragment's padding
        // start and the last fragment's padding end, not the parent block.
        let left = match first.direction {
            Direction::Ltr => first.x.saturating_add(first.border_left),
            Direction::Rtl => last.x.saturating_add(last.border_left),
        };
        let top = first.y.saturating_add(first.border_top);
        let right = match first.direction {
            Direction::Ltr => last
                .x
                .saturating_add(last.width)
                .saturating_sub(last.border_right),
            Direction::Rtl => first
                .x
                .saturating_add(first.width)
                .saturating_sub(first.border_right),
        };
        let bottom = last
            .y
            .saturating_add(last.height)
            .saturating_sub(last.border_bottom);
        Some(PositioningContext {
            x: left,
            y: top,
            width: right.saturating_sub(left).max(1),
            height: Some(bottom.saturating_sub(top).max(0)),
        })
    }

    fn output_start(&self) -> OutputStart {
        OutputStart {
            decorations: self.decorations.len(),
            text: self.text.len(),
            images: self.images_out.len(),
            order: self.order.len(),
            clicks: self.click_regions.len(),
            fragments: self.inline_fragments.len(),
            deferred: self.deferred_inline.len(),
            deferred_flex: self.deferred_flex.as_ref().map_or(0, Vec::len),
            scopes: self.overflow.scopes.len(),
            scrolls: self.overflow.containers.len(),
        }
    }

    fn paint_group(&self, id: NodeId, style: Style) -> PaintKey {
        PaintKey {
            z_index: style.z_index.unwrap_or(0),
            source_order: self.dom_order.get(&id).copied().unwrap_or(id.index()),
        }
    }

    fn mark_positioned_outputs_since(&mut self, start: OutputStart, key: PaintKey) {
        for region in &mut self.click_regions[start.clicks..] {
            if region.paint_key.is_none() {
                region.paint_key = Some(key);
            }
        }
        for decoration in &mut self.decorations[start.decorations..] {
            if decoration.paint_key.is_none() {
                decoration.paint_layer = decoration.paint_layer.positioned();
                decoration.paint_key = Some(key);
            }
        }
        for item in &mut self.order[start.order..] {
            *item = item.clone().positioned(key);
        }
    }

    fn translate_outputs_since(&mut self, start: OutputStart, dx: i32, dy: i32) {
        self.translate_output_range(start, self.output_start(), dx, dy);
    }

    fn translate_output_range(&mut self, start: OutputStart, end: OutputStart, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        self.overflow
            .translate(start.scopes..end.scopes, start.scrolls..end.scrolls, dx, dy);
        for region in &mut self.click_regions[start.clicks..end.clicks] {
            region.x = region.x.saturating_add(dx);
            region.y = region.y.saturating_add(dy);
        }
        for fragment in &mut self.inline_fragments[start.fragments..end.fragments] {
            fragment.x = fragment.x.saturating_add(dx);
            fragment.y = fragment.y.saturating_add(dy);
        }
        for pending in &mut self.deferred_inline[start.deferred..end.deferred] {
            pending.static_position.0 = pending.static_position.0.saturating_add(dx);
            pending.static_position.1 = pending.static_position.1.saturating_add(dy);
            pending.fallback.x = pending.fallback.x.saturating_add(dx);
            pending.fallback.y = pending.fallback.y.saturating_add(dy);
        }
        if let Some(positioned) = &mut self.deferred_flex {
            for pending in &mut positioned[start.deferred_flex..end.deferred_flex] {
                pending.translate(dx, dy);
            }
        }
        for decoration in &mut self.decorations[start.decorations..end.decorations] {
            decoration.x = decoration.x.saturating_add(dx);
            decoration.y = decoration.y.saturating_add(dy);
        }
        for text in &mut self.text[start.text..end.text] {
            text.x = text.x.saturating_add(dx);
            text.y = text.y.saturating_add(dy);
        }
        for image in &mut self.images_out[start.images..end.images] {
            image.x = image.x.saturating_add(dx);
            image.y = image.y.saturating_add(dy);
        }
    }

    fn viewport_positioning_context(&self) -> PositioningContext {
        PositioningContext {
            x: 0,
            y: 0,
            width: self.viewport_width.max(1),
            height: Some(self.viewport_height),
        }
    }

    fn current_positioning_context(&self) -> PositioningContext {
        self.positioning_stack
            .last()
            .copied()
            .unwrap_or_else(|| self.viewport_positioning_context())
    }

    fn positioned_element(
        &mut self,
        id: NodeId,
        href: Option<&'a str>,
        mut style: Style,
        display: Display,
        static_position: (i32, i32, i32),
        containing_override: Option<PositioningContext>,
    ) {
        if containing_override.is_none()
            && style.position == Position::Absolute
            && let Some((ancestor, depth)) = self.float_inline_anchor
            && self.positioning_stack.len() == depth
        {
            self.deferred_inline.push(DeferredInlinePositioned {
                element: InlinePositioned {
                    id,
                    href,
                    style,
                    display,
                },
                static_position,
                ancestor,
                fallback: self.current_positioning_context(),
            });
            return;
        }
        // A temporary flex layout starts at (0, 0). Preserve the hypothetical
        // position until the final item offset and the real ancestor are known.
        if let Some(pending) = &mut self.deferred_flex
            && containing_override.is_none()
            && (self.positioning_stack.is_empty() || style.position == Position::Fixed)
        {
            // Inline box indices are local to the item being measured.
            style.inline.boxes = None;
            pending.push(DeferredFlexPositioned {
                element: InlinePositioned {
                    id,
                    href,
                    style,
                    display,
                },
                static_position,
            });
            return;
        }
        let (static_x, static_y, static_width) = static_position;
        self.flush_pending_margin();
        let saved_baselines = self.line_baselines.take();
        let saved_y = self.y;
        let saved_margin = self.pending_margin.take();
        let saved_floats = std::mem::take(&mut self.floats);
        let output_start = self.output_start();

        let positioning = if style.position == Position::Fixed {
            self.viewport_positioning_context()
        } else {
            containing_override.unwrap_or_else(|| self.current_positioning_context())
        };
        let left = style
            .inset
            .left
            .map(|value| resolve_length(value, positioning.width));
        let right = style
            .inset
            .right
            .map(|value| resolve_length(value, positioning.width));
        if style.width.is_none()
            && let (Some(left), Some(right)) = (left, right)
        {
            stretch_auto_positioned_width(&mut style, positioning.width, left, right);
        } else if style.width.is_none() {
            let available = positioning
                .width
                .saturating_sub(left.unwrap_or(0))
                .saturating_sub(right.unwrap_or(0))
                .max(1);
            let shrink_to_fit = self.positioned_shrink_to_fit_content_width(id, style, available);
            style.width = Some(LengthPercentage::Px(shrink_to_fit as f32));
        }
        let layout_width_basis = if style.width.is_some() {
            positioning.width
        } else {
            positioning
                .width
                .saturating_sub(left.unwrap_or(0))
                .saturating_sub(right.unwrap_or(0))
                .max(1)
        };
        let mut used = resolve_block_horizontal(style, layout_width_basis);
        // The absolute-position equation has its own auto-margin rules. Normal
        // block layout must not center margins over the full containing width.
        let specified_left_margin = resolve_margin(style.margin.left, positioning.width);
        let specified_right_margin = resolve_margin(style.margin.right, positioning.width);
        let (margin_left, margin_right) = if let (Some(left), Some(right)) = (left, right) {
            let free = positioning
                .width
                .saturating_sub(left)
                .saturating_sub(right)
                .saturating_sub(used.border_width);
            match (specified_left_margin, specified_right_margin) {
                (None, None) if free < 0 && style.direction == Direction::Ltr => (0, free),
                (None, None) if free < 0 => (free, 0),
                (None, None) => (free / 2, free - free / 2),
                (None, Some(right)) => (free.saturating_sub(right), right),
                (Some(left), None) => (left, free.saturating_sub(left)),
                (Some(left), Some(right)) => (left, right),
            }
        } else {
            (
                specified_left_margin.unwrap_or(0),
                specified_right_margin.unwrap_or(0),
            )
        };
        used.margin_left = margin_left;
        used.margin_right = margin_right;
        // Pass the solved margins to the actual block renderer too; computing an
        // x offset without updating its box margins would shift the border twice.
        style.margin.left = MarginValue::Length(LengthPercentage::Px(margin_left as f32));
        style.margin.right = MarginValue::Length(LengthPercentage::Px(margin_right as f32));
        // For fully specified horizontal constraints CSS2 ignores the end inset:
        // right in LTR, left in RTL (including over-constrained cases).
        let right_dominant = left.is_some() && right.is_some() && style.direction == Direction::Rtl;
        let containing_x = if let Some(left) = left.filter(|_| !right_dominant) {
            positioning.x.saturating_add(left)
        } else if let Some(right) = right {
            positioning
                .x
                .saturating_add(positioning.width)
                .saturating_sub(right)
                .saturating_sub(used.margin_left)
                .saturating_sub(used.border_width)
                .saturating_sub(used.margin_right)
        } else if style.direction == Direction::Rtl && display != Display::Inline {
            // With both horizontal insets auto, a hypothetical block in RTL
            // starts at the containing block's right content edge.
            static_x
                .saturating_add(static_width)
                .saturating_sub(used.margin_left)
                .saturating_sub(used.border_width)
                .saturating_sub(used.margin_right)
        } else {
            static_x
        };

        let top = style
            .inset
            .top
            .and_then(|value| resolve_position_inset(value, positioning.height));
        let bottom = style
            .inset
            .bottom
            .and_then(|value| resolve_position_inset(value, positioning.height));
        if style.height.is_none()
            && let (Some(height), Some(top), Some(bottom)) = (positioning.height, top, bottom)
        {
            stretch_auto_positioned_height(&mut style, positioning.width, height, top, bottom);
        }

        // CSS2 10.6.4: vertical auto margins share the remaining space
        // between two definite insets. A negative remainder belongs entirely
        // to the bottom margin; a missing inset makes auto margins zero.
        let specified_top_margin = resolve_margin(style.margin.top, positioning.width);
        let specified_bottom_margin = resolve_margin(style.margin.bottom, positioning.width);
        let (margin_top, margin_bottom) =
            if let (Some(height), Some(top), Some(bottom)) = (positioning.height, top, bottom) {
                let border = resolve_border_edges(style.border);
                let padding_top = resolve_length(style.padding.top, positioning.width).max(0);
                let padding_bottom = resolve_length(style.padding.bottom, positioning.width).max(0);
                if let Some(content_height) = ContentHeight::resolve(
                    style,
                    positioning.height,
                    padding_top,
                    padding_bottom,
                    border,
                )
                .definite
                {
                    let border_height = content_height
                        .saturating_add(padding_top)
                        .saturating_add(padding_bottom)
                        .saturating_add(border.top.width)
                        .saturating_add(border.bottom.width);
                    let free = height
                        .saturating_sub(top)
                        .saturating_sub(bottom)
                        .saturating_sub(border_height);
                    match (specified_top_margin, specified_bottom_margin) {
                        (None, None) if free < 0 => (0, free),
                        (None, None) => (free / 2, free - free / 2),
                        (None, Some(bottom)) => (free.saturating_sub(bottom), bottom),
                        (Some(top), None) => (top, free.saturating_sub(top)),
                        (Some(top), Some(bottom)) => (top, bottom),
                    }
                } else {
                    (
                        specified_top_margin.unwrap_or(0),
                        specified_bottom_margin.unwrap_or(0),
                    )
                }
            } else {
                (
                    specified_top_margin.unwrap_or(0),
                    specified_bottom_margin.unwrap_or(0),
                )
            };
        style.margin.top = MarginValue::Length(LengthPercentage::Px(margin_top as f32));
        style.margin.bottom = MarginValue::Length(LengthPercentage::Px(margin_bottom as f32));

        let provisional_y = top
            .map(|top| positioning.y.saturating_add(top))
            .unwrap_or(static_y);
        self.y = provisional_y;
        self.pending_margin = None;
        // Percent heights on out-of-flow boxes use the positioned padding box
        // (or viewport), even when their immediate parent has auto height.
        self.flow_height_stack.push(positioning.height);
        style.float_side = FloatSide::None;
        style.clear = Clear::None;

        let tag = self
            .document
            .element(id)
            .map(|element| element.tag_name.as_str())
            .unwrap_or_default();
        if matches!(display, Display::Table | Display::InlineTable) {
            self.table(id, style, containing_x, layout_width_basis);
        } else if self.is_replaced(id, tag) {
            let element = self.document.element(id);
            let image = self.images.get(&id).cloned();
            if image.is_some()
                || element
                    .and_then(|element| attribute(element, "alt"))
                    .is_none_or(str::is_empty)
            {
                self.block_image(
                    (id, None),
                    href,
                    style,
                    image.as_ref(),
                    (containing_x, layout_width_basis),
                );
            } else {
                self.block(
                    BlockContent::ImageAlt(id),
                    href,
                    style,
                    containing_x,
                    layout_width_basis,
                );
            }
        } else {
            self.block(
                BlockContent::Element(id),
                href,
                style,
                containing_x,
                layout_width_basis,
            );
        }
        self.flow_height_stack.pop();
        self.flush_pending_margin();

        if top.is_none()
            && let (Some(bottom), Some(height)) = (bottom, positioning.height)
        {
            let laid_out_height = self.y.saturating_sub(provisional_y);
            let desired_y = positioning
                .y
                .saturating_add(height)
                .saturating_sub(bottom)
                .saturating_sub(laid_out_height);
            self.translate_outputs_since(output_start, 0, desired_y.saturating_sub(provisional_y));
        }

        // Non-auto positioned descendants participate in foreground painting.
        self.mark_positioned_outputs_since(output_start, self.paint_group(id, style));

        self.line_baselines = saved_baselines;
        self.y = saved_y;
        self.pending_margin = saved_margin;
        self.floats = saved_floats;
    }

    // Inline, flex and block images can be shifted inside independent
    // formatting contexts. Use the final paint coordinates and clip, including
    // icons that extend outside a zero-width inline anchor.
    fn append_image_hits(&mut self, clips: &LayoutClips, focus: &mut Vec<ClickRegion>) {
        if self.images_out.is_empty() {
            return;
        }
        for item in &self.order {
            let (index, paint_key) = match *item {
                LayoutItem::Image(index) => (index, None),
                LayoutItem::PositionedImage(index, key) => (index, Some(key)),
                _ => continue,
            };
            let image = &self.images_out[index];
            let Some(node) = image.node.filter(|_| image.visible) else {
                continue;
            };
            let bounds = ClipRect {
                x: image.x,
                y: image.y,
                width: image.width,
                height: image.height,
            };
            let hit = |rect: ClipRect| ClickRegion {
                node,
                paint_key,
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            };
            focus.push(hit(bounds));
            self.click_regions.push(hit(
                clips.images[index].map_or(bounds, |clip| bounds.intersect(clip))
            ));
        }
    }

    /// Intersect nested overflow clips on primitive identities before
    /// stacking-context reordering. Click hit regions are clipped as well.
    fn collect_overflow_clips(&mut self) -> LayoutClips {
        let mut clips = LayoutClips {
            decorations: vec![None; self.decorations.len()],
            text: vec![None; self.text.len()],
            images: vec![None; self.images_out.len()],
        };
        for scope in &self.overflow.scopes {
            for index in scope.decorations.clone() {
                let clip = &mut clips.decorations[index];
                *clip = Some(clip.map_or(scope.rect, |old| old.intersect(scope.rect)));
            }
            for index in scope.text.clone() {
                let clip = &mut clips.text[index];
                *clip = Some(clip.map_or(scope.rect, |old| old.intersect(scope.rect)));
            }
            for index in scope.images.clone() {
                let clip = &mut clips.images[index];
                *clip = Some(clip.map_or(scope.rect, |old| old.intersect(scope.rect)));
            }
            for index in scope.clicks.clone() {
                let region = &mut self.click_regions[index];
                let intersected = ClipRect {
                    x: region.x,
                    y: region.y,
                    width: region.width,
                    height: region.height,
                }
                .intersect(scope.rect);
                region.x = intersected.x;
                region.y = intersected.y;
                region.width = intersected.width;
                region.height = intersected.height;
            }
            // Overlay scrollbars must obey the same ancestor clips as ink and
            // click targets, even after the parent scrolls out of view.
            for index in scope.scrollbars.clone() {
                let container = &mut self.overflow.containers[index];
                container.clip = Some(
                    container
                        .clip
                        .map_or(scope.rect, |old| old.intersect(scope.rect)),
                );
            }
        }
        clips
    }

    fn block(
        &mut self,
        content: BlockContent,
        href: Option<&'a str>,
        style: Style,
        containing_x: i32,
        containing_width: i32,
    ) -> i32 {
        let display = self.block_content_display(content);
        self.block_with_display(
            content,
            href,
            style,
            containing_x,
            containing_width,
            display,
        )
    }

    fn block_with_display(
        &mut self,
        content: BlockContent,
        href: Option<&'a str>,
        style: Style,
        containing_x: i32,
        containing_width: i32,
        display: Display,
    ) -> i32 {
        let containing_height = self.flow_height_stack.last().copied().flatten();
        self.block_epoch = self.block_epoch.saturating_add(1);

        if style.clear != Clear::None {
            self.flush_pending_margin();
            self.y = self.y.max(self.clearance_bottom(style.clear));
        }

        if let BlockContent::Element(id) = content
            && display == Display::Block
            && !matches!(style.position, Position::Absolute | Position::Fixed)
            && let Some(margin) =
                self.self_collapsing_block_margin(id, style, containing_width, containing_height)
        {
            self.merge_pending_margin(margin);
            return 0;
        }

        let output_start = self.output_start();
        let establishes_bfc = matches!(
            display,
            Display::FlowRoot
                | Display::FlowRootListItem
                | Display::Flex
                | Display::Grid
                | Display::InlineGrid
                | Display::InlineFlex
                | Display::InlineBlock
        );
        let (containing_x, containing_width) = if establishes_bfc {
            self.available_around_floats(containing_x, containing_width, self.y)
        } else {
            (containing_x, containing_width)
        };
        let outer_floats = establishes_bfc.then(|| std::mem::take(&mut self.floats));

        let used = resolve_block_horizontal(style, containing_width);
        let margin_top = resolve_vertical_margin(style.margin.top, containing_width);
        let margin_bottom = resolve_vertical_margin(style.margin.bottom, containing_width);
        let padding_top = used.padding.top;
        let padding_bottom = used.padding.bottom;
        let height_limits = ContentHeight::resolve(
            style,
            containing_height,
            padding_top,
            padding_bottom,
            used.border,
        );
        let definite_content_height = height_limits.definite;

        self.apply_collapsed_margin(margin_top);
        let border_x = containing_x.saturating_add(used.margin_left);
        let border_y = self.y;
        let content_x = border_x
            .saturating_add(used.border.left.width)
            .saturating_add(used.padding.left);
        let content_width = used.content_width.max(1);

        let has_border = used.border.top.width > 0
            || used.border.right.width > 0
            || used.border.bottom.width > 0
            || used.border.left.width > 0;
        let bg_image = match content {
            BlockContent::Element(id) => self.backgrounds.get(&id).cloned(),
            _ => None,
        };
        let decoration = if style.background.alpha > 0 || has_border || bg_image.is_some() {
            let index = self.decorations.len();
            self.decorations.push(BoxDecoration {
                paint_layer: DecorationPaintLayer::Block,
                paint_key: None,
                x: border_x,
                y: border_y,
                width: used.border_width,
                height: 0,
                background: style.background,
                background_image: bg_image,
                border_top: DecorationBorder {
                    width: used.border.top.width,
                    color: used.border.top.color,
                },
                border_right: DecorationBorder {
                    width: used.border.right.width,
                    color: used.border.right.color,
                },
                border_bottom: DecorationBorder {
                    width: used.border.bottom.width,
                    color: used.border.bottom.color,
                },
                border_left: DecorationBorder {
                    width: used.border.left.width,
                    color: used.border.left.color,
                },
            });
            Some(index)
        } else {
            None
        };

        // Own background/border is never clipped by the box's overflow.
        // Only subsequent descendants are captured for clipping.
        let child_output_start = self.output_start();
        let first_sticky = self.sticky.len();
        let child_scroll_start = self.overflow.containers.len();
        let child_decoration_start = self.decorations.len();
        let child_text_start = self.text.len();
        let child_image_start = self.images_out.len();
        let child_click_start = self.click_regions.len();
        self.y = self
            .y
            .saturating_add(used.border.top.width)
            .saturating_add(padding_top);
        let content_top = self.y;
        let establishes_positioning = style.position != Position::Static;
        if establishes_positioning {
            self.positioning_stack.push(PositioningContext {
                x: border_x.saturating_add(used.border.left.width),
                y: border_y.saturating_add(used.border.top.width),
                width: used
                    .border_width
                    .saturating_sub(used.border.left.width)
                    .saturating_sub(used.border.right.width)
                    .max(1),
                height: definite_content_height.map(|height| {
                    height
                        .saturating_add(padding_top)
                        .saturating_add(padding_bottom)
                }),
            });
        }
        self.flow_height_stack.push(definite_content_height);

        let grid = match content {
            BlockContent::Element(id) if matches!(display, Display::Grid | Display::InlineGrid) => {
                self.layout_grid(id, href, style, content_x, content_width, height_limits)
            }
            _ => false,
        };
        if let BlockContent::Element(id) = content
            && matches!(display, Display::Flex | Display::InlineFlex)
        {
            let (flex, positioned) =
                self.flex_atomic(id, href, style, content_width, height_limits, false);
            let height = flex.height;
            if let Some(baselines) = flex.baselines {
                baselines
                    .translated(content_top)
                    .append_to(&mut self.line_baselines);
            }
            self.append_atomic_output(flex, content_x, content_top);
            for mut pending in positioned {
                pending.translate(content_x, content_top);
                let element = pending.element;
                self.positioned_element(
                    element.id,
                    element.href,
                    element.style,
                    element.display,
                    pending.static_position,
                    None,
                );
            }
            self.y = content_top.saturating_add(height);
        } else if !grid {
            let first_letter_host = match content {
                BlockContent::Element(id) => Some(id),
                BlockContent::Generated(_, _) | BlockContent::ImageAlt(_) => None,
            };

            let mut items = Vec::new();
            match content {
                BlockContent::Element(id) => {
                    self.collect_generated(
                        id,
                        PseudoElement::Before,
                        href,
                        style,
                        (content_x, content_width),
                        &mut items,
                    );
                    self.collect_children(
                        id,
                        self.document.rendered_children(id),
                        href,
                        style,
                        (content_x, content_width),
                        &mut items,
                    );
                    self.collect_generated(
                        id,
                        PseudoElement::After,
                        href,
                        style,
                        (content_x, content_width),
                        &mut items,
                    );
                }
                BlockContent::Generated(id, pseudo) => self.collect_generated_items(
                    (id, pseudo),
                    href,
                    style,
                    content_width,
                    &mut items,
                ),
                BlockContent::ImageAlt(id) => {
                    if let Some(element) = self.document.element(id) {
                        self.collect_image(id, element, href, style, content_width, &mut items);
                    }
                }
            }
            if let Some(host) = first_letter_host {
                self.apply_first_letter_style(host, &mut items);
            }
            self.emit_with_first_line(
                &mut items,
                style,
                content_x,
                content_width,
                first_letter_host,
            );
        }
        self.flow_height_stack.pop();
        // The last collapsed margin is still pending at the parent's inner
        // boundary. Trimming it must leave the parent's own margin unchanged.
        if style.margin_trim.block_end
            && !grid
            && !matches!(display, Display::Flex | Display::InlineFlex)
        {
            self.pending_margin = None;
        } else {
            self.flush_pending_margin();
        }
        if establishes_bfc {
            let float_bottom = self
                .floats
                .iter()
                .copied()
                .map(FloatBox::bottom)
                .max()
                .unwrap_or(content_top);
            self.y = self.y.max(float_bottom);
        }

        let natural_content_height = self.y.saturating_sub(content_top).max(0);
        let target_content_height = height_limits.used(natural_content_height);
        // Scroll offset moves only descendant ink/hit regions, not the
        // box's own background or its ordinary document flow height.
        let vertical_scrollable = matches!(
            style.overflow_y,
            Overflow::Auto | Overflow::Scroll | Overflow::Hidden
        );
        let horizontal_scrollable = matches!(
            style.overflow_x,
            Overflow::Auto | Overflow::Scroll | Overflow::Hidden
        );
        let is_scroll_container = vertical_scrollable || horizontal_scrollable;
        // Measure child ink extents before scroll translation.
        let content_right = content_x.saturating_add(content_width);
        let furthest_right = self.decorations[child_decoration_start..]
            .iter()
            .map(|box_| box_.x.saturating_add(box_.width))
            .chain(
                self.text[child_text_start..]
                    .iter()
                    .map(|box_| box_.x.saturating_add(box_.width)),
            )
            .chain(
                self.images_out[child_image_start..]
                    .iter()
                    .map(|box_| box_.x.saturating_add(box_.width)),
            )
            .chain(
                self.click_regions[child_click_start..]
                    .iter()
                    .map(|box_| box_.x.saturating_add(box_.width)),
            )
            .max()
            .unwrap_or(content_right);
        let max_scroll_left = if horizontal_scrollable {
            furthest_right.saturating_sub(content_right).max(0)
        } else {
            0
        };
        let scroll_left = if horizontal_scrollable {
            match content {
                BlockContent::Element(node) => self
                    .scroll_left_offsets
                    .get(&node.index())
                    .copied()
                    .unwrap_or(0)
                    .clamp(0, max_scroll_left),
                _ => 0,
            }
        } else {
            0
        };
        let max_scroll_top = natural_content_height
            .saturating_sub(target_content_height)
            .max(0);
        let scroll_top = if vertical_scrollable {
            match content {
                BlockContent::Element(node) => self
                    .scroll_offsets
                    .get(&node.index())
                    .copied()
                    .unwrap_or(0)
                    .clamp(0, max_scroll_top),
                _ => 0,
            }
        } else {
            0
        };
        if self.sticky.len() > first_sticky {
            self.constrain_sticky(
                first_sticky,
                ClipRect {
                    x: content_x,
                    y: content_top,
                    width: content_width.saturating_add(max_scroll_left),
                    height: target_content_height.saturating_add(if vertical_scrollable {
                        max_scroll_top
                    } else {
                        0
                    }),
                },
            );
            if is_scroll_container {
                self.resolve_sticky(
                    first_sticky,
                    ClipRect {
                        x: border_x
                            .saturating_add(used.border.left.width)
                            .saturating_add(scroll_left),
                        y: border_y
                            .saturating_add(used.border.top.width)
                            .saturating_add(scroll_top),
                        width: used
                            .border_width
                            .saturating_sub(used.border.left.width)
                            .saturating_sub(used.border.right.width)
                            .max(0),
                        height: target_content_height
                            .saturating_add(padding_top)
                            .saturating_add(padding_bottom)
                            .max(0),
                    },
                );
            }
        }
        if scroll_top != 0 || scroll_left != 0 {
            self.translate_outputs_since(child_output_start, -scroll_left, -scroll_top);
        }
        // Definite height/min/max controls the box even when its text overflows.
        self.y = content_top.saturating_add(target_content_height);

        self.y = self
            .y
            .saturating_add(padding_bottom)
            .saturating_add(used.border.bottom.width);

        if let Some(index) = decoration {
            self.decorations[index].height = self.y.saturating_sub(border_y).max(0);
        }
        if establishes_positioning {
            self.positioning_stack.pop();
        }
        if let Some(outer_floats) = outer_floats {
            self.floats = outer_floats;
        }
        self.pending_margin = Some(margin_bottom);

        if style.overflow_x.clips() || style.overflow_y.clips() {
            let rect = ClipRect {
                x: border_x.saturating_add(used.border.left.width),
                y: border_y.saturating_add(used.border.top.width),
                width: used
                    .border_width
                    .saturating_sub(used.border.left.width)
                    .saturating_sub(used.border.right.width)
                    .max(0),
                height: target_content_height
                    .saturating_add(padding_top)
                    .saturating_add(padding_bottom)
                    .max(0),
            };
            self.overflow.scopes.push(OverflowScope {
                rect,
                decorations: child_decoration_start..self.decorations.len(),
                text: child_text_start..self.text.len(),
                images: child_image_start..self.images_out.len(),
                clicks: child_click_start..self.click_regions.len(),
                scrollbars: child_scroll_start..self.overflow.containers.len(),
            });
        }
        if is_scroll_container && let BlockContent::Element(node) = content {
            self.overflow.containers.push(ScrollContainer {
                node,
                clip: None,
                wheel_scrollable: matches!(style.overflow_y, Overflow::Auto | Overflow::Scroll),
                scrollbar_always_visible: style.overflow_y == Overflow::Scroll,
                horizontal_scrollable: matches!(
                    style.overflow_x,
                    Overflow::Auto | Overflow::Scroll
                ),
                horizontal_scrollbar_always_visible: style.overflow_x == Overflow::Scroll,
                rect: ClipRect {
                    x: border_x.saturating_add(used.border.left.width),
                    y: border_y.saturating_add(used.border.top.width),
                    width: used
                        .border_width
                        .saturating_sub(used.border.left.width)
                        .saturating_sub(used.border.right.width)
                        .max(0),
                    height: target_content_height
                        .saturating_add(padding_top)
                        .saturating_add(padding_bottom)
                        .max(0),
                },
                scroll_top,
                max_scroll_top,
                scroll_left,
                max_scroll_left,
            });
        }

        if let BlockContent::Element(node) = content {
            // The common translation path moves this hit rectangle along with
            // the box. Applying the relative offsets here too would double them.
            self.click_regions.push(ClickRegion {
                node,
                paint_key: None,
                x: border_x,
                y: border_y,
                width: used.border_width.max(0),
                height: self.y.saturating_sub(border_y).max(0),
            });
        }

        if style.position == Position::Relative {
            let (dx, dy) = relative_position_offset(style, containing_width, containing_height);
            self.translate_outputs_since(output_start, dx, dy);
            // Paint this relative box's *own* ink at z=0 for 'auto', even
            // when it contains separately positioned children. Existing keys
            // are retained by mark_positioned_outputs_since, so those children
            // remain in the ancestor stacking context rather than becoming
            // atomic descendants of the auto-z parent.
            let id = match content {
                BlockContent::Element(id)
                | BlockContent::Generated(id, _)
                | BlockContent::ImageAlt(id) => id,
            };
            self.mark_positioned_outputs_since(output_start, self.paint_group(id, style));
        } else if style.position == Position::Sticky
            || style.opacity < 1.0
            || style.invert_filter > 0.0
        {
            if style.position == Position::Sticky && matches!(content, BlockContent::Element(_)) {
                self.sticky.push(sticky::Pending {
                    start: output_start,
                    end: self.output_start(),
                    inset: style.inset,
                    margins: Edges {
                        left: used.margin_left,
                        right: used.margin_right,
                        top: margin_top,
                        bottom: margin_bottom,
                    },
                    travel: None,
                });
            }
            let id = match content {
                BlockContent::Element(id)
                | BlockContent::Generated(id, _)
                | BlockContent::ImageAlt(id) => id,
            };
            self.mark_positioned_outputs_since(output_start, self.paint_group(id, style));
        }
        // A flex parent can reuse the measured content height before
        // height constraints, avoiding a second layout of the subtree.
        natural_content_height
    }

    fn table(&mut self, id: NodeId, style: Style, containing_x: i32, containing_width: i32) {
        let children = self.document.children(id).to_vec();
        self.table_box(&children, id, style, containing_x, containing_width);
    }

    fn finish_atomic(
        self,
        width: i32,
        height: i32,
        baselines: Option<LineBaselines>,
        dx: i32,
        dy: i32,
    ) -> InlineAtomic {
        let mut atomic = InlineAtomic {
            hit_node: None,
            hit_regions: self.click_regions,
            overflow: self.overflow,
            width,
            height,
            baselines,
            decorations: self.decorations,
            text_boxes: self.text,
            image_boxes: self.images_out,
            order: self.order,
        };
        atomic.translate(dx, dy);
        atomic
    }

    fn inline_table_atomic(
        &mut self,
        id: NodeId,
        mut style: Style,
        containing_width: i32,
    ) -> InlineAtomic {
        // Inline box arena indices belong to the caller, not this local context.
        style.inline.boxes = None;
        let children = self.document.children(id).to_vec();
        let margin_left = resolve_margin(style.margin.left, containing_width).unwrap_or(0);
        let margin_right = resolve_margin(style.margin.right, containing_width).unwrap_or(0);
        let margin_top = resolve_vertical_margin(style.margin.top, containing_width);
        let margin_bottom = resolve_vertical_margin(style.margin.bottom, containing_width);
        let available = containing_width
            .saturating_sub(margin_left)
            .saturating_sub(margin_right)
            .max(1);

        if style.width.is_none() {
            let grid = self.build_table_grid(&children, id);
            if grid.columns > 0 {
                let (horizontal_spacing, _) = used_table_spacing(style);
                let intrinsic = self.table_intrinsic_columns(
                    &children,
                    &grid,
                    style,
                    available,
                    horizontal_spacing,
                );
                let spacing =
                    horizontal_spacing.saturating_mul(intrinsic.len().saturating_add(1) as i32);
                let preferred_min = intrinsic
                    .iter()
                    .map(|column| column.min.max(1))
                    .fold(spacing, i32::saturating_add);
                let preferred = intrinsic
                    .iter()
                    .map(|column| column.max.max(column.min).max(1))
                    .fold(spacing, i32::saturating_add);
                let extras = table_horizontal_extras(style, available);
                let available_content = available.saturating_sub(extras).max(1);
                let content_width = preferred_min.max(available_content.min(preferred));
                let specified = match style.box_sizing {
                    BoxSizing::ContentBox => content_width,
                    BoxSizing::BorderBox => content_width.saturating_add(extras),
                };
                style.width = Some(LengthPercentage::Px(specified.max(1) as f32));
            }
        }

        style.margin = MarginEdges {
            top: MarginValue::ZERO,
            right: MarginValue::ZERO,
            bottom: MarginValue::ZERO,
            left: MarginValue::ZERO,
        };

        let document = self.document;
        let images = self.images;
        let generated_images = self.generated_images;
        let computed_styles = self.computed_styles;
        let mut local = Context {
            document,
            images,
            generated_images,
            backgrounds: self.backgrounds,
            computed_styles,
            measurer: &mut *self.measurer,
            scroll_offsets: self.scroll_offsets,
            scroll_left_offsets: self.scroll_left_offsets,
            input_scroll_starts: self.input_scroll_starts,
            dom_order: self.dom_order,
            svg_geometry: self.svg_geometry,
            flex_widths: self.flex_widths,
            mask_cache: self.mask_cache,
            inline_boxes: InlineBoxes::default(),
            viewport_width: self.viewport_width,
            viewport_height: self.viewport_height,
            width: available,
            y: 0,
            pending_margin: None,
            positioning_stack: Vec::new(),
            flow_height_stack: vec![None],
            inline_positioned: Vec::new(),
            inline_fragments: Vec::new(),
            deferred_inline: Vec::new(),
            float_inline_anchor: None,
            deferred_flex: None,
            block_epoch: 0,
            sticky: Vec::new(),
            line_baselines: None,
            floats: Vec::new(),
            decorations: Vec::new(),
            text: Vec::new(),
            images_out: Vec::new(),
            order: Vec::new(),
            click_regions: Vec::new(),
            overflow: OverflowOutput::default(),
        };
        let metrics = local.table_box(&children, id, style, 0, available);
        local.finish_deferred_inline();

        local.finish_atomic(
            margin_left
                .saturating_add(metrics.width)
                .saturating_add(margin_right)
                .max(1),
            margin_top
                .saturating_add(metrics.height)
                .saturating_add(margin_bottom)
                .max(0),
            Some(LineBaselines::single(
                margin_top
                    .saturating_add(metrics.baseline)
                    .clamp(0, margin_top.saturating_add(metrics.height).max(0)),
            )),
            margin_left,
            margin_top,
        )
    }

    /// One fixed-size multi-row control, independent of the page's line flow.
    /// The first iteration lays out explicit newline rows and a caret-driven
    /// row viewport; soft wrapping requires shared editor visual-line metrics.
    fn textarea_atomic(
        &mut self,
        id: NodeId,
        element: &op_dom::ElementData,
        style: Style,
        containing_width: i32,
    ) -> InlineAtomic {
        let columns = attribute(element, "cols")
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(20)
            .min(160);
        let rows = attribute(element, "rows")
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(2)
            .min(100);
        let font = style.inline.font_size.max(1);
        let line_height = font.saturating_add(4);
        let cell = self
            .measurer
            .measure("0", font, style.inline.weight, style.inline.font_style)
            .width
            .max(1);
        let border = resolve_border_edges(style.border);
        let horizontal_extras = resolve_length(style.padding.left, containing_width)
            .max(0)
            .saturating_add(resolve_length(style.padding.right, containing_width).max(0))
            .saturating_add(border.left.width)
            .saturating_add(border.right.width);
        let vertical_extras = resolve_length(style.padding.top, containing_width)
            .max(0)
            .saturating_add(resolve_length(style.padding.bottom, containing_width).max(0))
            .saturating_add(border.top.width)
            .saturating_add(border.bottom.width);
        let to_width = |value| {
            size_to_content_width(value, style.box_sizing, containing_width, horizontal_extras)
        };
        let mut width = style
            .width
            .map(to_width)
            .unwrap_or_else(|| cell.saturating_mul(columns as i32).saturating_add(4));
        width = width.max(to_width(style.min_width));
        if let Some(max) = style.max_width {
            width = width.min(to_width(max));
        }
        let width = width.clamp(1, 4096);
        let to_height =
            |value| size_to_content_height(value, style.box_sizing, None, vertical_extras);
        let mut height = style
            .height
            .and_then(to_height)
            .unwrap_or_else(|| line_height.saturating_mul(rows as i32));
        if let Some(min) = to_height(style.min_height) {
            height = height.max(min);
        }
        if let Some(max) = style.max_height.and_then(to_height) {
            height = height.min(max);
        }
        let height = height.clamp(1, 4096);
        let original: String = self
            .document
            .children(id)
            .iter()
            .filter_map(|child| self.document.node(*child))
            .filter_map(|child| match &child.kind {
                NodeKind::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        let value = attribute(element, "value").unwrap_or(&original);
        let source: String = if value.is_empty() {
            attribute(element, "placeholder")
                .unwrap_or("")
                .chars()
                .take(80)
                .collect()
        } else {
            value.chars().take(4096).collect()
        };
        let first_row = self
            .input_scroll_starts
            .get(&id.index())
            .copied()
            .unwrap_or(0);
        let visible_rows = (height / line_height).max(1) as usize;
        let available = width.saturating_sub(4).max(0);
        let visual = textarea_visual_lines(&source, available, font, self.measurer);
        // A script may shorten an unfocused, manually scrolled textarea.
        // Never leave its viewport pointing beyond the new final visual row.
        let first_row = first_row.min(visual.len().saturating_sub(visible_rows));
        let mut text_boxes = Vec::new();
        let mut order = Vec::new();
        for (row, line) in visual.iter().enumerate().skip(first_row).take(visible_rows) {
            let y = (row - first_row) as i32 * line_height;
            if y >= height {
                break;
            }
            let shown: String = source
                .chars()
                .skip(line.start)
                .take(line.end - line.start)
                .collect();
            if shown.is_empty() {
                continue;
            }
            let measured = self
                .measurer
                .measure(&shown, font, style.inline.weight, style.inline.font_style)
                .width
                .min(available);
            order.push(LayoutItem::Text(text_boxes.len()));
            text_boxes.push(TextBox {
                x: 0,
                y,
                width: measured,
                height: font.min(height - y),
                text: shown,
                font_size: font,
                weight: style.inline.weight,
                style: style.inline.font_style,
                decoration: style.inline.decoration,
                letter_spacing: style.inline.letter_spacing,
                word_spacing: style.inline.word_spacing,
                color: style.inline.color,
                visible: style.inline.visible,
                links: Vec::new(),
            });
        }
        InlineAtomic {
            hit_node: Some(id),
            hit_regions: Vec::new(),
            overflow: OverflowOutput::default(),
            width,
            height,
            baselines: None,
            decorations: Vec::new(),
            text_boxes,
            image_boxes: Vec::new(),
            order,
        }
    }

    /// A single-line HTML input participates as one sized inline box. The
    /// DOM value is untouched; only the provisional visible prefix is clipped
    /// until native horizontal editing scroll is implemented.
    fn text_input_atomic(
        &mut self,
        id: NodeId,
        element: &op_dom::ElementData,
        style: Style,
        containing_width: i32,
        inside_control_block: bool,
    ) -> InlineAtomic {
        let columns = attribute(element, "size")
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(20)
            .min(160);
        let font = style.inline.font_size.max(1);
        let cell = self
            .measurer
            .measure("0", font, style.inline.weight, style.inline.font_style)
            .width
            .max(1);
        let choice = element.is_checkable();
        let dropdown = element.is_dropdown().then(|| {
            let options = self.document.dropdown_options(id);
            let label = self
                .document
                .dropdown_index(&options)
                .map(|index| self.document.option_label(options[index].0))
                .unwrap_or_default();
            let columns = options
                .iter()
                .take(256)
                .map(|&(n, _)| self.document.option_label(n).chars().count())
                .max()
                .unwrap_or(0)
                .clamp(6, 40);
            (label, columns)
        });
        let intrinsic = if let Some((_, columns)) = &dropdown {
            cell.saturating_mul(*columns as i32)
                .saturating_add(28)
                .min(containing_width)
        } else if choice {
            18
        } else {
            cell.saturating_mul(columns as i32).saturating_add(4)
        };
        let border = resolve_border_edges(style.border);
        let horizontal_extras = resolve_length(style.padding.left, containing_width)
            .max(0)
            .saturating_add(resolve_length(style.padding.right, containing_width).max(0))
            .saturating_add(border.left.width)
            .saturating_add(border.right.width);
        let vertical_extras = resolve_length(style.padding.top, containing_width)
            .max(0)
            .saturating_add(resolve_length(style.padding.bottom, containing_width).max(0))
            .saturating_add(border.top.width)
            .saturating_add(border.bottom.width);
        let to_width = |value| {
            size_to_content_width(value, style.box_sizing, containing_width, horizontal_extras)
        };
        let mut width = style.width.map(to_width).unwrap_or(intrinsic);
        width = width.max(to_width(style.min_width));
        if let Some(max) = style.max_width {
            width = width.min(to_width(max));
        }
        // The block path has already resolved insets, percentages and box sizing.
        // Its label lives inside that content box. Applying width again here
        // would resolve percentages against the control itself.
        let width = if inside_control_block {
            containing_width
        } else {
            width
        }
        .clamp(1, 4096);
        // A percentage height without a definite containing block is auto.
        let to_height =
            |value| size_to_content_height(value, style.box_sizing, None, vertical_extras);
        let mut height = style.height.and_then(to_height).unwrap_or(if choice {
            18
        } else {
            font.saturating_add(6)
        });
        if let Some(min) = to_height(style.min_height) {
            height = height.max(min);
        }
        if let Some(max) = style.max_height.and_then(to_height) {
            height = height.min(max);
        }
        if inside_control_block {
            height = self
                .flow_height_stack
                .last()
                .copied()
                .flatten()
                .unwrap_or(height);
        }
        let height = height.clamp(1, 4096);
        if choice {
            return choices::atomic(id, element, width, height, style.inline.visible);
        }
        let value = attribute(element, "value").unwrap_or("");
        let kind = attribute(element, "type").unwrap_or("text");
        let source = if let Some((label, _)) = &dropdown {
            label.clone()
        } else if kind == "password" && !value.is_empty() {
            "•".repeat(value.chars().count().min(4096))
        } else if value.is_empty() {
            attribute(element, "placeholder")
                .unwrap_or("")
                .chars()
                .take(80)
                .collect::<String>()
        } else {
            value.chars().take(4096).collect::<String>()
        };
        let chars: Vec<char> = source.chars().collect();
        let scroll_start = self
            .input_scroll_starts
            .get(&id.index())
            .copied()
            .unwrap_or(0)
            .min(chars.len());
        let chars = &chars[scroll_start..];
        let arrow = if dropdown.is_some() {
            font.min(width).min(height)
        } else {
            0
        };
        let available = width.saturating_sub(4 + arrow).max(0);
        let measure = |text: &str, measurer: &mut dyn TextMeasurer| {
            measurer
                .measure(text, font, style.inline.weight, style.inline.font_style)
                .width
        };
        let mut low = 0;
        let mut high = chars.len();
        while low < high {
            let mid = low + (high - low).div_ceil(2);
            let candidate = chars[..mid].iter().collect::<String>();
            if measure(&candidate, self.measurer) <= available {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        let shown = chars[..low].iter().collect::<String>();
        let measured = measure(&shown, self.measurer).min(available);
        let mut text_boxes = if shown.is_empty() {
            Vec::new()
        } else {
            vec![TextBox {
                x: 0,
                y: 0,
                width: measured,
                height: font.min(height),
                text: shown,
                font_size: font,
                weight: style.inline.weight,
                style: style.inline.font_style,
                decoration: style.inline.decoration,
                letter_spacing: style.inline.letter_spacing,
                word_spacing: style.inline.word_spacing,
                color: style.inline.color,
                visible: style.inline.visible,
                links: Vec::new(),
            }]
        };
        if arrow > 0 {
            let y = (height - font).max(0) / 2;
            if let Some(label) = text_boxes.first_mut() {
                label.x = 2;
                label.y = y;
            }
            text_boxes.push(TextBox {
                x: width - arrow,
                y: (height - arrow) / 2,
                width: arrow,
                height: arrow,
                text: "▾".into(),
                font_size: arrow,
                weight: style.inline.weight,
                style: style.inline.font_style,
                decoration: style.inline.decoration,
                letter_spacing: 0,
                word_spacing: 0,
                color: style.inline.color,
                visible: style.inline.visible,
                links: Vec::new(),
            });
        }
        let order = (0..text_boxes.len()).map(LayoutItem::Text).collect();
        InlineAtomic {
            hit_node: Some(id),
            hit_regions: Vec::new(),
            overflow: OverflowOutput::default(),
            width,
            height,
            baselines: None,
            decorations: Vec::new(),
            text_boxes,
            image_boxes: Vec::new(),
            order,
        }
    }

    fn inline_block_atomic(
        &mut self,
        id: NodeId,
        mut style: Style,
        containing_width: i32,
    ) -> InlineAtomic {
        style.inline.boxes = None;
        let margin_left = resolve_margin(style.margin.left, containing_width).unwrap_or(0);
        let margin_right = resolve_margin(style.margin.right, containing_width).unwrap_or(0);
        let margin_top = resolve_vertical_margin(style.margin.top, containing_width);
        let margin_bottom = resolve_vertical_margin(style.margin.bottom, containing_width);
        let available = containing_width
            .saturating_sub(margin_left)
            .saturating_sub(margin_right)
            .max(1);

        if style.width.is_none() {
            let intrinsic =
                if self.block_content_display(BlockContent::Element(id)) == Display::InlineGrid {
                    self.inline_grid_size(id, style, available)
                } else {
                    None
                };
            let intrinsic = intrinsic.unwrap_or_else(|| {
                self.positioned_shrink_to_fit_content_width(id, style, available)
            });
            style.width = Some(LengthPercentage::Px(intrinsic.max(1) as f32));
        }

        style.margin = MarginEdges::ZERO;
        let used = resolve_block_horizontal(style, available);
        let document = self.document;
        let images = self.images;
        let generated_images = self.generated_images;
        let computed_styles = self.computed_styles;
        let mut local = Context {
            document,
            images,
            generated_images,
            backgrounds: self.backgrounds,
            computed_styles,
            measurer: &mut *self.measurer,
            scroll_offsets: self.scroll_offsets,
            scroll_left_offsets: self.scroll_left_offsets,
            input_scroll_starts: self.input_scroll_starts,
            dom_order: self.dom_order,
            svg_geometry: self.svg_geometry,
            flex_widths: self.flex_widths,
            mask_cache: self.mask_cache,
            inline_boxes: InlineBoxes::default(),
            viewport_width: self.viewport_width,
            viewport_height: self.viewport_height,
            width: available,
            y: 0,
            pending_margin: None,
            positioning_stack: Vec::new(),
            flow_height_stack: vec![None],
            inline_positioned: Vec::new(),
            inline_fragments: Vec::new(),
            deferred_inline: Vec::new(),
            float_inline_anchor: None,
            deferred_flex: None,
            block_epoch: 0,
            sticky: Vec::new(),
            line_baselines: None,
            floats: Vec::new(),
            decorations: Vec::new(),
            text: Vec::new(),
            images_out: Vec::new(),
            order: Vec::new(),
            click_regions: Vec::new(),
            overflow: OverflowOutput::default(),
        };
        local.block(BlockContent::Element(id), None, style, 0, available);
        local.flush_pending_margin();
        local.finish_deferred_inline();

        let border_height = local.y.max(0);
        let baseline = local.line_baselines.map_or(border_height, |b| b.last);
        local.finish_atomic(
            margin_left
                .saturating_add(used.border_width)
                .saturating_add(margin_right)
                .max(1),
            margin_top
                .saturating_add(border_height)
                .saturating_add(margin_bottom)
                .max(0),
            Some(LineBaselines::single(
                margin_top.saturating_add(baseline).max(0),
            )),
            margin_left,
            margin_top,
        )
    }

    fn inline_flex_atomic(
        &mut self,
        id: NodeId,
        mut style: Style,
        containing_width: i32,
    ) -> InlineAtomic {
        style.inline.boxes = None;
        let margin_left = resolve_margin(style.margin.left, containing_width).unwrap_or(0);
        let margin_right = resolve_margin(style.margin.right, containing_width).unwrap_or(0);
        let margin_top = resolve_vertical_margin(style.margin.top, containing_width);
        let margin_bottom = resolve_vertical_margin(style.margin.bottom, containing_width);
        let available = containing_width
            .saturating_sub(margin_left)
            .saturating_sub(margin_right)
            .max(1);

        let parent_height = self.flow_height_stack.last().copied().flatten();
        if style.width.is_none() {
            let metrics = resolve_block_horizontal(style, available);
            // An auto-width inline flex box depends on its contents. A cyclic
            // percentage gap stays zero during both measurement and placement.
            if matches!(style.flex_gap.column, LengthPercentage::Percent(_)) {
                style.flex_gap.column = LengthPercentage::ZERO;
            }
            let content = if style.flex_wrap != FlexWrap::NoWrap
                && matches!(
                    style.flex_direction,
                    FlexDirection::Column | FlexDirection::ColumnReverse
                ) {
                // Wrapped columns need item heights to count the column tracks.
                let height = ContentHeight::resolve(
                    style,
                    parent_height,
                    metrics.padding.top,
                    metrics.padding.bottom,
                    metrics.border,
                );
                self.flex_atomic(id, None, style, available, height, true)
                    .0
                    .width
            } else {
                let (min, preferred) =
                    self.flex_content_widths(id, style, Display::InlineFlex, available);
                preferred
                    .min(available.saturating_sub(metrics.horizontal_extras()))
                    .max(min)
            };
            style.width = Some(metrics.specified_width(style.box_sizing, content.max(1)));
        }

        style.margin = MarginEdges::ZERO;
        let used = resolve_block_horizontal(style, available);
        let document = self.document;
        let images = self.images;
        let generated_images = self.generated_images;
        let computed_styles = self.computed_styles;
        let mut local = Context {
            document,
            images,
            generated_images,
            backgrounds: self.backgrounds,
            computed_styles,
            measurer: &mut *self.measurer,
            scroll_offsets: self.scroll_offsets,
            scroll_left_offsets: self.scroll_left_offsets,
            input_scroll_starts: self.input_scroll_starts,
            dom_order: self.dom_order,
            svg_geometry: self.svg_geometry,
            flex_widths: self.flex_widths,
            mask_cache: self.mask_cache,
            inline_boxes: InlineBoxes::default(),
            viewport_width: self.viewport_width,
            viewport_height: self.viewport_height,
            width: available,
            y: 0,
            pending_margin: None,
            positioning_stack: Vec::new(),
            flow_height_stack: vec![parent_height],
            inline_positioned: Vec::new(),
            inline_fragments: Vec::new(),
            deferred_inline: Vec::new(),
            float_inline_anchor: None,
            deferred_flex: None,
            block_epoch: 0,
            sticky: Vec::new(),
            line_baselines: None,
            floats: Vec::new(),
            decorations: Vec::new(),
            text: Vec::new(),
            images_out: Vec::new(),
            order: Vec::new(),
            click_regions: Vec::new(),
            overflow: OverflowOutput::default(),
        };
        local.block(BlockContent::Element(id), None, style, 0, available);
        local.flush_pending_margin();
        local.finish_deferred_inline();

        let content_height = local.y.max(0);
        let baselines = local
            .line_baselines
            .unwrap_or(LineBaselines::single(content_height))
            .translated(margin_top);
        local.finish_atomic(
            margin_left
                .saturating_add(used.border_width)
                .saturating_add(margin_right)
                .max(1),
            margin_top
                .saturating_add(content_height)
                .saturating_add(margin_bottom)
                .max(0),
            Some(baselines),
            margin_left,
            margin_top,
        )
    }

    fn flex_atomic(
        &mut self,
        id: NodeId,
        href: Option<&'a str>,
        style: Style,
        containing_width: i32,
        height: ContentHeight,
        intrinsic: bool,
    ) -> (InlineAtomic, Vec<DeferredFlexPositioned<'a>>) {
        let (main, cross) = match style.flex_direction {
            FlexDirection::Row | FlexDirection::RowReverse => {
                (FlexAxis::Horizontal, FlexAxis::Vertical)
            }
            FlexDirection::Column | FlexDirection::ColumnReverse => {
                (FlexAxis::Vertical, FlexAxis::Horizontal)
            }
        };
        let column = main == FlexAxis::Vertical;
        let wrap = style.flex_wrap != FlexWrap::NoWrap;
        let width = containing_width.max(1);
        let main_trim = trim::Sides::for_axis(style, main);
        let cross_trim = trim::Sides::for_axis(style, cross);
        let constraints = FlexConstraints {
            main,
            width,
            height: height.definite,
            column_align: (column && !wrap && !intrinsic).then_some(style.align_items),
            column_trim: if column && !wrap {
                cross_trim
            } else {
                trim::Sides::default()
            },
        };
        let children = self.document.rendered_children(id).to_vec();
        let mut pending = Vec::new();
        let mut children_out = Vec::new();
        let mut positioned = Vec::new();
        self.push_flex_icon(id, PseudoElement::Before, href, width, &mut children_out);
        self.collect_flex_nodes(
            &children,
            href,
            style,
            constraints,
            &mut pending,
            &mut children_out,
        );
        self.flush_anonymous_flex_item(&mut pending, style, constraints, &mut children_out);
        self.push_flex_icon(id, PseudoElement::After, href, width, &mut children_out);
        // Stable ordering is visual only: anonymous items have the initial
        // order of zero and equal values retain their flattened tree order.
        children_out.sort_by_key(|item| {
            if item.node.is_some() {
                item.style.order
            } else {
                0
            }
        });

        let mut output = InlineAtomic {
            hit_node: None,
            hit_regions: Vec::new(),
            overflow: OverflowOutput::default(),
            width: 0,
            height: 0,
            baselines: None,
            decorations: Vec::new(),
            text_boxes: Vec::new(),
            image_boxes: Vec::new(),
            order: Vec::new(),
        };
        let rtl = style.direction == Direction::Rtl;
        let reverse = matches!(
            style.flex_direction,
            FlexDirection::RowReverse | FlexDirection::ColumnReverse
        );
        let wrap_reverse = style.flex_wrap == FlexWrap::WrapReverse;
        let main_reversed = reverse ^ (!column && rtl);
        let cross_reversed = wrap_reverse ^ (column && rtl);
        let (main_gap, cross_gap) = constraints.gaps(style.flex_gap);
        let mut lines = Vec::new();
        let mut current = Vec::new();
        let mut occupied = 0i32;
        // The container can acquire a used height through min/max constraints
        // without providing a definite basis for percentage gaps or children.
        let limit = if column {
            height.definite.unwrap_or_else(|| {
                let gaps = main_gap.saturating_mul(children_out.len().saturating_sub(1) as i32);
                height.used(
                    children_out
                        .iter()
                        .enumerate()
                        .map(|(i, item)| {
                            main_trim
                                .at(main_reversed, i, children_out.len())
                                .contribution(item, main, width)
                        })
                        .fold(gaps, i32::saturating_add),
                )
            })
        } else {
            width
        };
        let first = main_trim.at(main_reversed, 0, 2);
        let last = main_trim.at(main_reversed, 1, 2);
        for child in children_out {
            let next = occupied.saturating_add(main_gap);
            if wrap
                && !current.is_empty()
                && next.saturating_add(last.contribution(&child, main, width)) > limit
            {
                lines.push(std::mem::take(&mut current));
            }
            occupied = if current.is_empty() {
                first.contribution(&child, main, width)
            } else {
                next.saturating_add(child.hypothetical_size(main))
            };
            current.push(child);
        }
        if !current.is_empty() {
            lines.push(current);
        }
        let line_count = lines.len();
        for (index, line) in lines.iter_mut().enumerate() {
            if style.margin_trim != op_css::MarginTrim::NONE {
                let across = cross_trim.at(cross_reversed, index, line_count);
                let count = line.len();
                for (i, item) in line.iter_mut().enumerate() {
                    item.trim_margins(main, main_trim.at(main_reversed, i, count), across, width);
                }
            }
            self.resolve_flex_line(line, limit, main_gap, constraints);
        }
        let line_metrics: Vec<_> = lines
            .iter()
            .map(|line| FlexLineMetrics::measure(line, cross, style.align_items))
            .collect();
        let gaps = cross_gap.saturating_mul(line_count.saturating_sub(1) as i32);
        let natural_cross = line_metrics
            .iter()
            .map(|metrics| metrics.size)
            .fold(gaps, i32::saturating_add);
        let cross_limit = if column {
            if intrinsic { natural_cross } else { width }
        } else {
            height.used(natural_cross)
        };
        let available_cross = if wrap {
            cross_limit.saturating_sub(natural_cross)
        } else {
            0
        };
        let mut cross_cursor = 0i32;
        let mut main_extent = if column { limit } else { 0 };
        for (line_index, line) in lines.into_iter().enumerate() {
            if line_index > 0 {
                cross_cursor = cross_cursor.saturating_add(cross_gap);
            }
            let count = line.len();
            let gap_total = main_gap.saturating_mul(count.saturating_sub(1) as i32);
            let used = line
                .iter()
                .map(|item| main.size(item))
                .fold(gap_total, i32::saturating_add);
            let remaining = limit.saturating_sub(used).max(0);
            let auto_margin_count = line
                .iter()
                .map(|item| {
                    let (before, after) = main.auto_margins(item, main_reversed);
                    usize::from(before) + usize::from(after)
                })
                .sum::<usize>();
            let mut allocated_margins = 0usize;
            let justify_free = if auto_margin_count > 0 { 0 } else { remaining };
            let mut main_cursor = 0i32;
            let metrics = &line_metrics[line_index];
            let natural_line_size = metrics.size;
            let positive_free = i64::from(available_cross.max(0));
            let stretch = if style.align_content == AlignContent::Stretch && line_count > 0 {
                (positive_free * (line_index + 1) as i64 / line_count as i64
                    - positive_free * line_index as i64 / line_count as i64) as i32
            } else {
                0
            };
            let line_size = if !wrap {
                cross_limit
            } else {
                natural_line_size.saturating_add(stretch)
            };
            let distribution_offset = if wrap {
                match style.align_content {
                    AlignContent::End => available_cross,
                    AlignContent::PhysicalStart if wrap_reverse => available_cross,
                    AlignContent::PhysicalEnd if !wrap_reverse => available_cross,
                    AlignContent::Center => available_cross / 2,
                    AlignContent::SpaceBetween if available_cross > 0 && line_count > 1 => {
                        (positive_free * line_index as i64 / (line_count - 1) as i64) as i32
                    }
                    AlignContent::SpaceAround if available_cross > 0 => {
                        (positive_free * (2 * line_index + 1) as i64 / (2 * line_count) as i64)
                            as i32
                    }
                    AlignContent::SpaceEvenly if available_cross > 0 => {
                        (positive_free * (line_index + 1) as i64 / (line_count + 1) as i64) as i32
                    }
                    AlignContent::SpaceAround | AlignContent::SpaceEvenly => available_cross / 2,
                    _ => 0,
                }
            } else {
                0
            };
            let mut first = None;
            let mut last = None;
            for (i, mut child) in line.into_iter().enumerate() {
                let align = child.alignment(style.align_items);
                let (cross_before, cross_after) = cross.auto_margins(&child, cross_reversed);
                if align == AlignItems::Stretch
                    && !cross_before
                    && !cross_after
                    && child.node.is_some()
                {
                    match cross {
                        // A definite stretch can resolve percentage descendants.
                        // In an auto-height row, skip re-laying out an unchanged
                        // subtree at every nesting level.
                        FlexAxis::Vertical
                            if child.style.height.is_none()
                                && (constraints.height.is_some()
                                    || child.atomic.height != line_size) =>
                        {
                            self.reflow_flex_item_to_outer_height(
                                &mut child,
                                line_size,
                                constraints,
                            );
                        }
                        FlexAxis::Horizontal
                            if child.style.width.is_none()
                                && wrap
                                && !intrinsic
                                && child.atomic.width != line_size =>
                        {
                            self.reflow_flex_item_to_outer_width(
                                &mut child,
                                line_size,
                                constraints,
                            );
                        }
                        _ => {}
                    }
                }
                let free_cross = line_size.saturating_sub(cross.size(&child));
                let cross_offset = if cross_before || cross_after {
                    match (cross_before, cross_after) {
                        (true, true) => free_cross.max(0) / 2,
                        (true, false) => free_cross.max(0),
                        _ => 0,
                    }
                } else {
                    match align {
                        AlignItems::End => free_cross,
                        AlignItems::PhysicalStart if wrap_reverse => free_cross,
                        AlignItems::PhysicalEnd if !wrap_reverse => free_cross,
                        AlignItems::Center => free_cross / 2,
                        AlignItems::Baseline | AlignItems::LastBaseline => metrics.baseline_offset(
                            &child,
                            align == AlignItems::LastBaseline,
                            cross_reversed,
                            free_cross,
                        ),
                        _ => 0,
                    }
                };
                if i > 0 {
                    main_cursor = main_cursor.saturating_add(main_gap);
                }
                let (before_auto, after_auto) = main.auto_margins(&child, main_reversed);
                let share = |index: usize| -> i32 {
                    let free = i64::from(remaining);
                    (free * (index + 1) as i64 / auto_margin_count as i64
                        - free * index as i64 / auto_margin_count as i64) as i32
                };
                if before_auto {
                    main_cursor = main_cursor.saturating_add(share(allocated_margins));
                    allocated_margins += 1;
                }
                let offset = match style.justify_content {
                    JustifyContent::Start => 0,
                    JustifyContent::End => justify_free,
                    JustifyContent::InlineStart if reverse => justify_free,
                    JustifyContent::InlineEnd if !reverse => justify_free,
                    // Both physical keywords fall back to logical start in a column.
                    JustifyContent::Left | JustifyContent::Right if column => {
                        if reverse {
                            justify_free
                        } else {
                            0
                        }
                    }
                    JustifyContent::Left if main_reversed => justify_free,
                    JustifyContent::Right if !main_reversed => justify_free,
                    JustifyContent::Center => justify_free / 2,
                    JustifyContent::SpaceBetween if count > 1 => {
                        (i64::from(justify_free) * i as i64 / (count - 1) as i64) as i32
                    }
                    JustifyContent::SpaceAround => {
                        (i64::from(justify_free) * (2 * i + 1) as i64 / (2 * count) as i64) as i32
                    }
                    JustifyContent::SpaceEvenly => {
                        (i64::from(justify_free) * (i + 1) as i64 / (count + 1) as i64) as i32
                    }
                    _ => 0,
                };
                let size = main.size(&child);
                let mut cross_pos = cross_cursor
                    .saturating_add(distribution_offset)
                    .saturating_add(cross_offset);
                if cross_reversed {
                    cross_pos = cross_limit
                        .saturating_sub(cross_pos)
                        .saturating_sub(cross.size(&child));
                }
                let mut main_pos = main_cursor.saturating_add(offset);
                if main_reversed {
                    main_pos = limit.saturating_sub(main_pos).saturating_sub(size);
                }
                let (x, y) = main.orient(main_pos, cross_pos);
                // Export the shared baseline, or use the item at the corresponding
                // logical edge if there is no participating group on this line.
                let participates = !cross_before && !cross_after;
                let logical_index = if reverse { count - 1 - i } else { i };
                if (metrics.first.is_some() && participates && align == AlignItems::Baseline)
                    || (metrics.first.is_none() && logical_index == 0)
                {
                    first = Some(y.saturating_add(child.atomic.first_baseline()));
                }
                if (metrics.last.is_some() && participates && align == AlignItems::LastBaseline)
                    || (metrics.last.is_none() && logical_index == count - 1)
                {
                    last = Some(y.saturating_add(child.atomic.last_baseline()));
                }
                append_atomic(&mut output, child.atomic, x, y);
                for mut pending in child.positioned {
                    pending.translate(x, y);
                    positioned.push(pending);
                }
                main_cursor = main_cursor.saturating_add(size);
                if after_auto {
                    main_cursor = main_cursor.saturating_add(share(allocated_margins));
                    allocated_margins += 1;
                }
                main_extent = main_extent.max(main_cursor.saturating_add(offset));
            }
            if let (Some(first), Some(last)) = (first, last) {
                let baselines = LineBaselines { first, last };
                if wrap_reverse {
                    output.baselines.get_or_insert(baselines).first = first;
                } else {
                    baselines.append_to(&mut output.baselines);
                }
            }
            cross_cursor = cross_cursor.saturating_add(line_size);
        }
        (output.width, output.height) = main.orient(main_extent, cross_cursor);
        (output, positioned)
    }

    /// Resolve flexible lengths before measuring line cross sizes.
    fn resolve_flex_line(
        &mut self,
        line: &mut [FlexItem<'a>],
        limit: i32,
        main_gap: i32,
        constraints: FlexConstraints,
    ) {
        let main = constraints.main;
        let count = line.len();
        let gap_total = main_gap.saturating_mul(count.saturating_sub(1) as i32);
        let occupied = line
            .iter()
            .map(|item| item.hypothetical_size(main))
            .fold(gap_total, i32::saturating_add);
        let grow = occupied < limit && line.iter().any(|item| item.grow > 0.0);
        if !grow
            && occupied <= limit
            && line.iter().all(|item| main.size(item) >= item.auto_minimum)
        {
            return;
        }

        let mut sizes: Vec<i32> = line
            .iter()
            .map(|item| item.hypothetical_size(main))
            .collect();
        if grow {
            // Distribute from the bases, not from already clamped sizes.
            // If a share is too small, freeze that item and redistribute.
            let mut active: Vec<bool> = line.iter().map(|item| item.grow > 0.0).collect();
            for _ in 0..count {
                let mut reserved = gap_total;
                let mut total = 0.0;
                let mut last = None;
                for (i, item) in line.iter().enumerate() {
                    if active[i] {
                        total += f64::from(item.grow);
                        reserved = reserved.saturating_add(main.size(item));
                        last = Some(i);
                    } else {
                        reserved = reserved.saturating_add(sizes[i]);
                    }
                }
                let Some(last) = last else { break };
                let free = limit.saturating_sub(reserved).max(0);
                let mut left = free;
                let mut froze = false;
                for (i, item) in line.iter().enumerate() {
                    if !active[i] {
                        continue;
                    }
                    let share = if i == last {
                        left
                    } else {
                        ((f64::from(free) * f64::from(item.grow) / total).floor() as i32)
                            .clamp(0, left)
                    };
                    left -= share;
                    let proposal = main.size(item).saturating_add(share);
                    sizes[i] = proposal.max(item.auto_minimum);
                    if proposal < item.auto_minimum {
                        active[i] = false;
                        froze = true;
                    }
                }
                if !froze {
                    break;
                }
            }
        } else if occupied > limit {
            // Redistribute the deficit when an item reaches its minimum.
            let minimums: Vec<i32> = line
                .iter()
                .map(|item| constraints.minimum_main_size(item).max(item.auto_minimum))
                .collect();
            let weights: Vec<f64> = line
                .iter()
                .map(|item| {
                    if item.node.is_some() {
                        f64::from(item.shrink) * f64::from(main.size(item))
                    } else {
                        0.0
                    }
                })
                .collect();
            let mut deficit = occupied.saturating_sub(limit);
            for _ in 0..line.len() {
                if deficit == 0 {
                    break;
                }
                let eligible: Vec<bool> = (0..line.len())
                    .map(|i| weights[i] > 0.0 && sizes[i] > minimums[i])
                    .collect();
                let total: f64 = (0..line.len())
                    .filter(|&i| eligible[i])
                    .map(|i| weights[i])
                    .sum();
                if total <= 0.0 {
                    break;
                }
                let last = (0..line.len()).rfind(|&i| eligible[i]);
                let mut reduced = 0i32;
                for i in 0..line.len() {
                    if !eligible[i] {
                        continue;
                    }
                    let share = if Some(i) == last {
                        deficit.saturating_sub(reduced)
                    } else {
                        ((f64::from(deficit) * weights[i] / total).floor() as i32)
                            .clamp(0, deficit.saturating_sub(reduced))
                    };
                    let actual = share.min(sizes[i].saturating_sub(minimums[i]));
                    sizes[i] = sizes[i].saturating_sub(actual);
                    reduced = reduced.saturating_add(actual);
                }
                if reduced == 0 {
                    break;
                }
                deficit = deficit.saturating_sub(reduced);
            }
        }
        for (item, size) in line.iter_mut().zip(sizes) {
            if item.node.is_some() && size != main.size(item) {
                self.reflow_flex_main(item, size, constraints);
            }
        }
    }

    fn reflow_flex_main(
        &mut self,
        item: &mut FlexItem<'a>,
        size: i32,
        constraints: FlexConstraints,
    ) {
        match constraints.main {
            FlexAxis::Horizontal => self.reflow_flex_item_to_outer_width(item, size, constraints),
            FlexAxis::Vertical => self.reflow_flex_item_to_outer_height(item, size, constraints),
        }
    }

    /// Keep the measured width when flexing a column or stretching a row.
    fn reflow_flex_item_to_outer_height(
        &mut self,
        item: &mut FlexItem<'a>,
        outer_height: i32,
        constraints: FlexConstraints,
    ) {
        let Some(node) = item.node else { return };
        let containing_width = constraints.width;
        let mut resized = flex_item_zero_auto_margins(item.style);
        let metrics = resolve_block_horizontal(resized, containing_width);
        resized.width = Some(metrics.flex_width(resized.box_sizing, item.atomic.width));
        let margins = resolve_vertical_margin(resized.margin.top, containing_width).saturating_add(
            resolve_vertical_margin(resized.margin.bottom, containing_width),
        );
        let vertical_extras = metrics
            .padding
            .top
            .saturating_add(metrics.padding.bottom)
            .saturating_add(metrics.border.top.width)
            .saturating_add(metrics.border.bottom.width);
        let border_height = outer_height.saturating_sub(margins).max(0);
        let specified_height = match resized.box_sizing {
            BoxSizing::BorderBox => border_height,
            BoxSizing::ContentBox => border_height.saturating_sub(vertical_extras).max(0),
        };
        resized.height = Some(LengthPercentage::Px(specified_height as f32));
        // A later stretch across a wrapped column must keep its flexed height.
        item.style.height = resized.height;
        (item.atomic, item.positioned, _) =
            self.flex_element_atomic(node, item.href, resized, constraints, None);
    }

    /// Convert an assigned outer flex width back into a content/border
    /// width and re-layout the item, including its text and paint fragments.
    fn reflow_flex_item_to_outer_width(
        &mut self,
        item: &mut FlexItem<'a>,
        outer_width: i32,
        constraints: FlexConstraints,
    ) {
        let Some(node) = item.node else { return };
        let containing_width = constraints.width;
        let mut resized = flex_item_zero_auto_margins(item.style);
        let metrics = resolve_block_horizontal(resized, containing_width);
        resized.width = Some(metrics.flex_width(resized.box_sizing, outer_width));
        (item.atomic, item.positioned, _) =
            self.flex_element_atomic(node, item.href, resized, constraints, None);
    }

    fn collect_flex_nodes(
        &mut self,
        nodes: &[NodeId],
        href: Option<&'a str>,
        inherited: Style,
        constraints: FlexConstraints,
        pending: &mut Vec<Item<'a>>,
        output: &mut Vec<FlexItem<'a>>,
    ) {
        for id in nodes {
            let Some(node) = self.document.node(*id) else {
                continue;
            };
            match &node.kind {
                NodeKind::Text(text) => pending.extend(text.chars().map(|ch| {
                    Item::Char(InlineChar {
                        ch,
                        href,
                        origin: None,
                        style: inherited.inline,
                    })
                })),
                NodeKind::Element(element) => {
                    let display = self.element_display(*id, &element.tag_name);
                    if display == Display::None {
                        continue;
                    }
                    let current = self.element_style(*id, &element.tag_name, inherited);
                    let current_href = if element.tag_name == "a" {
                        attribute(element, "href")
                    } else {
                        href
                    };
                    if display == Display::Contents {
                        let children = self.document.children(*id).to_vec();
                        self.collect_flex_nodes(
                            &children,
                            current_href,
                            current,
                            constraints,
                            pending,
                            output,
                        );
                    } else {
                        self.flush_anonymous_flex_item(pending, inherited, constraints, output);
                        // Keep the container's axis across display:contents wrappers.
                        let mut base_style = current;
                        constraints
                            .column_trim
                            .clear(&mut base_style.margin, FlexAxis::Horizontal);
                        if let Some(basis) = current.flex_basis {
                            match constraints.main {
                                FlexAxis::Horizontal => base_style.width = Some(basis),
                                FlexAxis::Vertical => base_style.height = Some(basis),
                            }
                        }
                        let minimum_style = self
                            .computed_styles
                            .style_for(*id)
                            .filter(|s| constraints.uses_auto_minimum(s));
                        let (atomic, positioned, auto_minimum) = self.flex_element_atomic(
                            *id,
                            current_href,
                            base_style,
                            constraints,
                            minimum_style,
                        );
                        output.push(FlexItem {
                            atomic,
                            positioned,
                            node: Some(*id),
                            style: base_style,
                            href: current_href,
                            grow: current.flex_grow,
                            shrink: current.flex_shrink,
                            auto_minimum,
                        });
                    }
                }
                NodeKind::Document => {
                    let children = node.children.clone();
                    self.collect_flex_nodes(
                        &children,
                        href,
                        inherited,
                        constraints,
                        pending,
                        output,
                    );
                }
                NodeKind::Comment(_) | NodeKind::DocumentType(_) => {}
            }
        }
    }

    fn flush_anonymous_flex_item(
        &mut self,
        items: &mut Vec<Item<'a>>,
        style: Style,
        constraints: FlexConstraints,
        output: &mut Vec<FlexItem<'a>>,
    ) {
        if items.is_empty() {
            return;
        }
        let boxes = InlineBoxes::default();
        let lines = Lines::new(
            self.measurer,
            &boxes,
            style.inline,
            style.text_align,
            0,
            0,
            match constraints.main {
                FlexAxis::Horizontal => 1_000_000,
                FlexAxis::Vertical => constraints.width,
            },
        )
        .layout(std::mem::take(items));
        if lines.text_boxes.is_empty()
            && lines.image_boxes.is_empty()
            && lines.decorations.is_empty()
        {
            return;
        }
        let width = lines
            .text_boxes
            .iter()
            .map(|item| item.x.saturating_add(item.width))
            .chain(
                lines
                    .image_boxes
                    .iter()
                    .map(|item| item.x.saturating_add(item.width)),
            )
            .chain(
                lines
                    .decorations
                    .iter()
                    .map(|item| item.x.saturating_add(item.width)),
            )
            .max()
            .unwrap_or(0)
            .max(0);
        let height = lines.bottom().max(0);
        output.push(FlexItem {
            positioned: Vec::new(),
            atomic: InlineAtomic {
                hit_node: None,
                hit_regions: lines.hit_regions,
                overflow: lines.overflow,
                width,
                height,
                baselines: lines.baselines,
                decorations: lines.decorations,
                text_boxes: lines.text_boxes,
                image_boxes: lines.image_boxes,
                order: lines.order,
            },
            node: None,
            style,
            href: None,
            grow: 0.0,
            shrink: 1.0,
            auto_minimum: 0,
        });
    }

    fn flex_element_atomic(
        &mut self,
        id: NodeId,
        href: Option<&'a str>,
        mut style: Style,
        constraints: FlexConstraints,
        minimum_style: Option<&ComputedStyle>,
    ) -> (InlineAtomic, Vec<DeferredFlexPositioned<'a>>, i32) {
        let containing_width = constraints.width;
        let display = self.document.element(id).map_or(Display::Block, |element| {
            self.element_display(id, &element.tag_name)
        });
        let svg = self.images.get(&id).filter(|_| {
            self.document
                .element(id)
                .is_some_and(|e| e.tag_name == "svg")
        });
        let stretch = constraints.stretches_width(style);
        style = flex_item_zero_auto_margins(style);
        let preferred_width = style.width.is_none() && !stretch;
        let mut min_content_width = 0;
        if preferred_width || (constraints.main == FlexAxis::Horizontal && minimum_style.is_some())
        {
            let (minimum, mut preferred) =
                self.flex_content_widths(id, style, display, containing_width);
            let metrics = resolve_block_horizontal(style, containing_width);
            if constraints.main == FlexAxis::Vertical {
                preferred = preferred.min(metrics.content_width).max(minimum);
            }
            min_content_width = minimum;
            if preferred_width {
                style.width = Some(metrics.specified_width(style.box_sizing, preferred.max(1)));
            }
        }

        let used = resolve_block_horizontal(style, containing_width);
        let margin_right = resolve_margin(style.margin.right, containing_width).unwrap_or(0);
        let document = self.document;
        let images = self.images;
        let generated_images = self.generated_images;
        let computed_styles = self.computed_styles;
        let mut local = Context {
            document,
            images,
            generated_images,
            backgrounds: self.backgrounds,
            computed_styles,
            measurer: &mut *self.measurer,
            scroll_offsets: self.scroll_offsets,
            scroll_left_offsets: self.scroll_left_offsets,
            input_scroll_starts: self.input_scroll_starts,
            dom_order: self.dom_order,
            svg_geometry: self.svg_geometry,
            flex_widths: self.flex_widths,
            mask_cache: self.mask_cache,
            inline_boxes: InlineBoxes::default(),
            viewport_width: self.viewport_width,
            viewport_height: self.viewport_height,
            width: containing_width.max(1),
            y: 0,
            pending_margin: None,
            positioning_stack: Vec::new(),
            flow_height_stack: vec![constraints.height],
            inline_positioned: Vec::new(),
            inline_fragments: Vec::new(),
            deferred_inline: Vec::new(),
            float_inline_anchor: None,
            deferred_flex: Some(Vec::new()),
            block_epoch: 0,
            sticky: Vec::new(),
            line_baselines: None,
            floats: Vec::new(),
            decorations: Vec::new(),
            text: Vec::new(),
            images_out: Vec::new(),
            order: Vec::new(),
            click_regions: Vec::new(),
            overflow: OverflowOutput::default(),
        };

        let natural_height = if svg.is_some() || self.svg_geometry.contains_key(&id) {
            local.block_image((id, None), href, style, svg, (0, containing_width.max(1)));
            local.images_out.first().map_or_else(
                || {
                    local
                        .y
                        .saturating_sub(resolve_vertical_margin(style.margin.top, containing_width))
                        .saturating_sub(used.vertical_extras())
                        .max(0)
                },
                |item| item.height,
            )
        } else if matches!(display, Display::Table | Display::InlineTable) {
            local.table(id, style, 0, containing_width.max(1));
            // The table wrapper already includes its top margin and border box.
            local
                .y
                .saturating_sub(resolve_vertical_margin(style.margin.top, containing_width))
                .saturating_sub(used.vertical_extras())
                .max(0)
        } else {
            // A flex item establishes an independent formatting context. Include
            // its floats in the natural height before applying height constraints.
            let display = match display {
                Display::Block | Display::Inline => Display::FlowRoot,
                Display::ListItem => Display::FlowRootListItem,
                other => other,
            };
            local.block_with_display(
                BlockContent::Element(id),
                href,
                style,
                0,
                containing_width.max(1),
                display,
            )
        };
        local.flush_pending_margin();
        local.finish_deferred_inline();
        let height = local.y.max(0);
        let auto_minimum = minimum_style.map_or(0, |author| {
            let content = constraints.main.orient(min_content_width, natural_height).0;
            constraints.content_minimum(author, used, content)
        });
        let width = used
            .margin_left
            .saturating_add(used.border_width)
            .saturating_add(margin_right)
            .max(1);
        // Synthesize at the bottom border edge, excluding the bottom margin.
        let baselines = local.line_baselines.unwrap_or_else(|| {
            LineBaselines::single(height.saturating_sub(resolve_vertical_margin(
                style.margin.bottom,
                containing_width,
            )))
        });
        let positioned = local.deferred_flex.take().unwrap_or_default();
        (
            local.finish_atomic(width, height, Some(baselines), 0, 0),
            positioned,
            auto_minimum,
        )
    }

    fn append_atomic_output(&mut self, mut atomic: InlineAtomic, x: i32, y: i32) {
        atomic.translate(x, y);
        self.overflow.append(
            atomic.overflow,
            self.decorations.len(),
            self.text.len(),
            self.images_out.len(),
            self.click_regions.len(),
        );
        let text_offset = self.text.len();
        let image_offset = self.images_out.len();
        self.order.extend(
            atomic
                .order
                .into_iter()
                .map(|item| item.offset(text_offset, image_offset)),
        );
        self.decorations.extend(atomic.decorations);
        self.text.extend(atomic.text_boxes);
        self.images_out.extend(atomic.image_boxes);
        self.click_regions.extend(atomic.hit_regions);
    }

    fn anonymous_table(
        &mut self,
        children: &[NodeId],
        inherited_from: NodeId,
        inherited: Style,
        containing_x: i32,
        containing_width: i32,
    ) {
        let style = anonymous_table_style(inherited);
        self.table_box(
            children,
            inherited_from,
            style,
            containing_x,
            containing_width,
        );
    }

    fn layout_table_captions(
        &mut self,
        children: &[NodeId],
        inherited: Style,
        side: CaptionSide,
        containing_x: i32,
        containing_width: i32,
    ) {
        for child in children {
            let Some(element) = self.document.element(*child) else {
                continue;
            };
            if self.element_display(*child, &element.tag_name) != Display::TableCaption {
                continue;
            }
            let caption_style = self.element_style(*child, &element.tag_name, inherited);
            if caption_style.caption_side != side {
                continue;
            }
            self.block(
                BlockContent::Element(*child),
                None,
                caption_style,
                containing_x,
                containing_width,
            );
            self.flush_pending_margin();
        }
    }

    fn table_box(
        &mut self,
        children: &[NodeId],
        inherited_from: NodeId,
        style: Style,
        containing_x: i32,
        containing_width: i32,
    ) -> TableBoxMetrics {
        self.block_epoch = self.block_epoch.saturating_add(1);
        let children = self.table_fixup_expand_structural_contents(children);
        let grid = self.build_table_grid(&children, inherited_from);
        let mut style = style;
        let auto_width = style.width.is_none();
        let mut used = resolve_block_horizontal(style, containing_width);
        if auto_width && grid.columns > 0 {
            // The table wrapper and its columns must share the same intrinsic
            // width decision. Otherwise the column grid shrinks while the table
            // background, captions and inline-table metrics still span the parent.
            let (horizontal_spacing, _) = used_table_spacing(style);
            let intrinsic = self.table_intrinsic_columns(
                &children,
                &grid,
                style,
                used.content_width.max(1),
                horizontal_spacing,
            );
            let total_spacing =
                horizontal_spacing.saturating_mul(intrinsic.len().saturating_add(1) as i32);
            let minimum = intrinsic
                .iter()
                .map(|column| column.min)
                .fold(0, i32::saturating_add);
            let preferred = intrinsic
                .iter()
                .map(|column| column.max)
                .fold(0, i32::saturating_add);
            let content_width = preferred
                .saturating_add(total_spacing)
                .min(used.content_width)
                .max(minimum.saturating_add(total_spacing))
                .max(1);
            let specified_width = if style.box_sizing == BoxSizing::BorderBox {
                content_width.saturating_add(used.border_width.saturating_sub(used.content_width))
            } else {
                content_width
            };
            style.width = Some(LengthPercentage::Px(specified_width as f32));
            used = resolve_block_horizontal(style, containing_width);
        }
        let margin_top = resolve_vertical_margin(style.margin.top, containing_width);
        let margin_bottom = resolve_vertical_margin(style.margin.bottom, containing_width);

        self.apply_collapsed_margin(margin_top);
        let wrapper_y = self.y;
        let border_x = containing_x.saturating_add(used.margin_left);
        self.layout_table_captions(
            &children,
            style,
            CaptionSide::Top,
            border_x,
            used.border_width.max(1),
        );
        let border_y = self.y;
        let content_x = border_x
            .saturating_add(used.border.left.width)
            .saturating_add(used.padding.left);
        let content_width = used.content_width.max(1);

        let has_border = used.border.top.width > 0
            || used.border.right.width > 0
            || used.border.bottom.width > 0
            || used.border.left.width > 0;
        let bg_image = self.backgrounds.get(&inherited_from).cloned();
        let table_decoration = if style.background.alpha > 0 || has_border || bg_image.is_some() {
            let index = self.decorations.len();
            self.decorations.push(BoxDecoration {
                paint_layer: DecorationPaintLayer::Block,
                paint_key: None,
                x: border_x,
                y: border_y,
                width: used.border_width,
                height: 0,
                background: style.background,
                background_image: bg_image,
                border_top: DecorationBorder {
                    width: used.border.top.width,
                    color: used.border.top.color,
                },
                border_right: DecorationBorder {
                    width: used.border.right.width,
                    color: used.border.right.color,
                },
                border_bottom: DecorationBorder {
                    width: used.border.bottom.width,
                    color: used.border.bottom.color,
                },
                border_left: DecorationBorder {
                    width: used.border.left.width,
                    color: used.border.left.color,
                },
            });
            Some(index)
        } else {
            None
        };

        self.y = self
            .y
            .saturating_add(used.border.top.width)
            .saturating_add(used.padding.top);

        let mut first_row_baseline = None;
        if grid.row_count > 0 && grid.columns > 0 {
            let (horizontal_spacing, vertical_spacing) = used_table_spacing(style);
            let column_widths = if style.table_layout == TableLayout::Fixed && !auto_width {
                self.fixed_table_column_widths(
                    &children,
                    &grid,
                    style,
                    content_width,
                    horizontal_spacing,
                )
            } else {
                let intrinsic = self.table_intrinsic_columns(
                    &children,
                    &grid,
                    style,
                    content_width,
                    horizontal_spacing,
                );
                let used_width = if style.width.is_none() {
                    // CSS auto tables shrink to the larger of their minimum
                    // content width and the available-space-capped preferred width.
                    let min = intrinsic
                        .iter()
                        .map(|col| col.min)
                        .fold(0, i32::saturating_add);
                    let max = intrinsic
                        .iter()
                        .map(|col| col.max)
                        .fold(0, i32::saturating_add);
                    let spacing =
                        horizontal_spacing.saturating_mul(intrinsic.len().saturating_add(1) as i32);
                    max.saturating_add(spacing)
                        .min(content_width)
                        .max(min.saturating_add(spacing))
                } else {
                    content_width
                };
                table_column_widths(used_width, &intrinsic, horizontal_spacing)
            };
            let column_offsets =
                table_column_offsets(content_x, &column_widths, horizontal_spacing);
            let collapsed_borders = (style.border_collapse == BorderCollapse::Collapse)
                .then(|| self.collapsed_table_borders(&grid, style));
            let mut row_heights = vec![0; grid.row_count];
            let mut row_baselines = vec![None; grid.row_count];
            let mut row_has_line = vec![false; grid.row_count];
            let mut cell_layouts = Vec::new();
            let mut row_origins = vec![0; grid.row_count];
            let mut row_top = self.y.saturating_add(vertical_spacing);

            for (row, row_height) in row_heights.iter_mut().enumerate() {
                let current_row_top = row_top;
                row_origins[row] = current_row_top;
                let row_cells_start = cell_layouts.len();
                for placement in grid.cells.iter().filter(|cell| cell.row == row) {
                    let slot_width = table_cell_slot_width(
                        &column_widths,
                        placement.column,
                        placement.colspan,
                        horizontal_spacing,
                    );
                    let x = column_offsets
                        .get(placement.column)
                        .copied()
                        .unwrap_or(content_x);
                    let collapsed_border = collapsed_borders
                        .as_ref()
                        .map(|borders| self.collapsed_border_for_cell(placement, &grid, borders));
                    let layout = self.layout_table_cell(
                        placement,
                        (x, row_top),
                        slot_width,
                        style,
                        collapsed_border,
                        (
                            column_offsets.first().copied().unwrap_or(content_x),
                            table_cell_slot_width(
                                &column_widths,
                                0,
                                column_widths.len(),
                                horizontal_spacing,
                            ),
                        ),
                    );
                    // A spanning cell requires height across its entire span,
                    // not independently in the first row.
                    if layout.rowspan == 1 {
                        *row_height = (*row_height).max(layout.natural_height);
                    }
                    cell_layouts.push(layout);
                }
                let mut baseline = 0i32;
                let mut below_baseline = 0i32;
                let mut has_baseline = false;
                for cell in &cell_layouts[row_cells_start..] {
                    if cell.rowspan == 1
                        && let Some(cell_baseline) = cell.baseline_from_top
                    {
                        has_baseline = true;
                        row_has_line[row] |= cell.has_line;
                        baseline = baseline.max(cell_baseline);
                        below_baseline =
                            below_baseline.max(cell.natural_height.saturating_sub(cell_baseline));
                    }
                }
                if has_baseline {
                    *row_height = (*row_height).max(baseline.saturating_add(below_baseline));
                    row_baselines[row] = Some(baseline);
                }
                *row_height = (*row_height).max(1);
                if row == 0 {
                    first_row_baseline = row_baselines[row].map(|baseline| {
                        current_row_top
                            .saturating_sub(border_y)
                            .saturating_add(baseline)
                    });
                }
                row_top = row_top
                    .saturating_add(*row_height)
                    .saturating_add(vertical_spacing);
            }

            // Satisfy each rowspan against the combined height of all its
            // tracks, including internal border-spacing. Grow the final track
            // of each span so earlier rows keep their established baselines.
            // Process shorter end positions first for overlapping spans.
            let mut spanning = (0..cell_layouts.len())
                .filter(|&index| cell_layouts[index].rowspan > 1)
                .collect::<Vec<_>>();
            spanning.sort_by_key(|&index| {
                let cell = cell_layouts[index];
                cell.row.saturating_add(cell.rowspan).min(row_heights.len())
            });
            for index in spanning {
                let cell = cell_layouts[index];
                let end = cell.row.saturating_add(cell.rowspan).min(row_heights.len());
                if end <= cell.row {
                    continue;
                }
                let current_height = row_heights[cell.row..end]
                    .iter()
                    .copied()
                    .fold(0i32, i32::saturating_add)
                    .saturating_add(
                        vertical_spacing.saturating_mul(end.saturating_sub(cell.row + 1) as i32),
                    );
                let shortage = cell.natural_height.saturating_sub(current_height).max(0);
                row_heights[end - 1] = row_heights[end - 1].saturating_add(shortage);
            }

            // Cells were measured before span deficits were distributed. Move
            // cells in later rows down by only the additional preceding height.
            let mut row_offsets = vec![0; grid.row_count];
            let mut final_row_top = self.y.saturating_add(vertical_spacing);
            for (row, &height) in row_heights.iter().enumerate() {
                row_offsets[row] = final_row_top.saturating_sub(row_origins[row]);
                // A synthesized bottom edge aligns empty cells within a row, but
                // it is not an in-flow line box for an enclosing inline-block.
                if let Some(baseline) = row_baselines[row].filter(|_| row_has_line[row]) {
                    LineBaselines::single(final_row_top.saturating_add(baseline))
                        .append_to(&mut self.line_baselines);
                }
                final_row_top = final_row_top
                    .saturating_add(height)
                    .saturating_add(vertical_spacing);
            }
            row_top = final_row_top;

            // A row containing only out-of-flow elements has no in-flow
            // background area, even though the grid retains a 1px track for
            // stable placement of absolute descendants.
            let mut row_has_inflow = vec![false; grid.row_count];
            for cell in &cell_layouts {
                if cell.content_height > 0 || cell.natural_height > 1 || cell.vertical_extras > 0 {
                    row_has_inflow[cell.row] = true;
                }
            }
            for (cell, placement) in cell_layouts.into_iter().zip(&grid.cells) {
                self.translate_table_cell(cell, 0, row_offsets[cell.row]);
                let end = cell.row.saturating_add(cell.rowspan).min(row_heights.len());
                let span_height = row_heights[cell.row..end]
                    .iter()
                    .copied()
                    .fold(0i32, i32::saturating_add)
                    .saturating_add(
                        vertical_spacing.saturating_mul(end.saturating_sub(cell.row + 1) as i32),
                    )
                    .max(cell.natural_height);
                if let Some(index) = cell.decoration {
                    self.decorations[index].height = span_height;
                }

                let free_space = span_height
                    .saturating_sub(cell.vertical_extras)
                    .saturating_sub(cell.content_height)
                    .max(0);
                let offset = match cell.vertical_align {
                    VerticalAlign::Top => 0,
                    VerticalAlign::Middle => free_space / 2,
                    VerticalAlign::Bottom => free_space,
                    VerticalAlign::Baseline => row_baselines
                        .get(cell.row)
                        .and_then(|baseline| *baseline)
                        .zip(cell.baseline_from_top)
                        .map_or(0, |(row_baseline, cell_baseline)| {
                            row_baseline.saturating_sub(cell_baseline).min(free_space)
                        }),
                };
                self.shift_table_cell_content(cell, offset);
                let ancestors = self.table_part_ancestors(&placement.source);
                let (dx, dy) =
                    self.table_part_offset(&ancestors, style, content_width, span_height);
                self.translate_table_cell(cell, dx, dy);
            }

            self.paint_positioned_table_part_backgrounds(
                &grid,
                (&row_heights, &row_has_inflow),
                (&column_widths, &column_offsets),
                (vertical_spacing, horizontal_spacing),
                style,
                content_width,
            );

            self.y = row_top;
        }

        self.y = self
            .y
            .saturating_add(used.padding.bottom)
            .saturating_add(used.border.bottom.width);

        let table_height = self.y.saturating_sub(border_y).max(0);
        if let Some(index) = table_decoration {
            self.decorations[index].height = table_height;
        }

        self.layout_table_captions(
            &children,
            style,
            CaptionSide::Bottom,
            border_x,
            used.border_width.max(1),
        );

        let height = self.y.saturating_sub(wrapper_y).max(0);
        let table_offset = border_y.saturating_sub(wrapper_y).max(0);
        self.pending_margin = Some(margin_bottom);
        TableBoxMetrics {
            width: used.border_width,
            height,
            baseline: table_offset
                .saturating_add(first_row_baseline.unwrap_or(table_height))
                .min(height),
        }
    }

    fn table_part_ancestors(&self, source: &TableCellSource) -> Vec<NodeId> {
        let mut node = match source {
            TableCellSource::Element(id) => Some(*id),
            TableCellSource::Anonymous { inherited_from, .. } => Some(*inherited_from),
        };
        let mut ancestors = Vec::new();
        while let Some(id) = node {
            let Some(element) = self.document.element(id) else {
                break;
            };
            let display = self.element_display(id, &element.tag_name);
            if matches!(display, Display::Table | Display::InlineTable) {
                break;
            }
            if matches!(
                display,
                Display::TableCell
                    | Display::TableRow
                    | Display::TableRowGroup
                    | Display::TableHeaderGroup
                    | Display::TableFooterGroup
            ) {
                ancestors.push(id);
            }
            node = self.document.node(id).and_then(|node| node.parent);
        }
        ancestors.reverse();
        ancestors
    }

    fn table_part_style(&self, id: NodeId, inherited: Style) -> Option<Style> {
        let element = self.document.element(id)?;
        Some(self.element_style(id, &element.tag_name, inherited))
    }

    fn table_part_offset(
        &self,
        ancestors: &[NodeId],
        inherited: Style,
        width: i32,
        height: i32,
    ) -> (i32, i32) {
        ancestors.iter().fold((0i32, 0i32), |(x, y), &id| {
            let Some(part) = self.table_part_style(id, inherited) else {
                return (x, y);
            };
            if part.position != Position::Relative {
                return (x, y);
            }
            let (dx, dy) = relative_position_offset(part, width, Some(height));
            (x.saturating_add(dx), y.saturating_add(dy))
        })
    }

    fn translate_table_cell(&mut self, cell: TableCellLayout, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        if let Some(index) = cell.decoration {
            let decoration = &mut self.decorations[index];
            decoration.x = decoration.x.saturating_add(dx);
            decoration.y = decoration.y.saturating_add(dy);
        }
        for decoration in &mut self.decorations[cell.decoration_start..cell.decoration_end] {
            decoration.x = decoration.x.saturating_add(dx);
            decoration.y = decoration.y.saturating_add(dy);
        }
        for text in &mut self.text[cell.text_start..cell.text_end] {
            text.x = text.x.saturating_add(dx);
            text.y = text.y.saturating_add(dy);
        }
        for image in &mut self.images_out[cell.image_start..cell.image_end] {
            image.x = image.x.saturating_add(dx);
            image.y = image.y.saturating_add(dy);
        }
    }

    fn paint_positioned_table_part_backgrounds(
        &mut self,
        grid: &TableGrid,
        rows: (&[i32], &[bool]),
        columns: (&[i32], &[i32]),
        spacing: (i32, i32),
        inherited: Style,
        containing_width: i32,
    ) {
        let (row_heights, row_has_inflow) = rows;
        let (column_widths, column_offsets) = columns;
        let (vertical_spacing, horizontal_spacing) = spacing;
        let table_x = column_offsets.first().copied().unwrap_or(0);
        let table_width = column_widths
            .iter()
            .copied()
            .fold(0i32, i32::saturating_add)
            .saturating_add(
                horizontal_spacing.saturating_mul(column_widths.len().saturating_sub(1) as i32),
            );
        let mut row_y = self.y.saturating_add(vertical_spacing);
        for (row, &height) in row_heights.iter().enumerate() {
            if row_has_inflow.get(row) == Some(&false) {
                row_y = row_y
                    .saturating_add(height)
                    .saturating_add(vertical_spacing);
                continue;
            }
            if let Some(placement) = grid.cells.iter().find(|cell| cell.row == row) {
                let ancestors = self.table_part_ancestors(&placement.source);
                let mut shift = (0i32, 0i32);
                for &id in &ancestors {
                    let Some(part) = self.table_part_style(id, inherited) else {
                        continue;
                    };
                    if part.position != Position::Relative {
                        continue;
                    }
                    let (dx, dy) = relative_position_offset(part, containing_width, Some(height));
                    shift.0 = shift.0.saturating_add(dx);
                    shift.1 = shift.1.saturating_add(dy);
                    let Some(element) = self.document.element(id) else {
                        continue;
                    };
                    let display = self.element_display(id, &element.tag_name);
                    // Cell backgrounds are already emitted by layout_table_cell.
                    // A positioned row or section has its own paintable table layer.
                    if !matches!(
                        display,
                        Display::TableRow
                            | Display::TableRowGroup
                            | Display::TableHeaderGroup
                            | Display::TableFooterGroup
                    ) || part.background.alpha == 0
                    {
                        continue;
                    }
                    let transparent = DecorationBorder {
                        width: 0,
                        color: TextColor {
                            red: 0,
                            green: 0,
                            blue: 0,
                            alpha: 0,
                        },
                    };
                    self.decorations.push(BoxDecoration {
                        paint_layer: DecorationPaintLayer::PositionedBlock,
                        paint_key: Some(self.paint_group(id, part)),
                        x: table_x.saturating_add(shift.0),
                        y: row_y.saturating_add(shift.1),
                        width: table_width.max(1),
                        height,
                        background: part.background,
                        background_image: None,
                        border_top: transparent,
                        border_right: transparent,
                        border_bottom: transparent,
                        border_left: transparent,
                    });
                }
            }
            row_y = row_y
                .saturating_add(height)
                .saturating_add(vertical_spacing);
        }
    }

    fn build_table_grid(&self, children: &[NodeId], inherited_from: NodeId) -> TableGrid {
        let rows = self.table_row_sources(children, inherited_from);
        let row_count = rows.len();
        let mut grid = TableGrid {
            columns: self.table_declared_columns(children),
            row_count,
            cells: Vec::new(),
        };
        let mut occupied_until = Vec::<usize>::new();

        for (row_index, row) in rows.into_iter().enumerate() {
            for source in row.cells {
                let (colspan, rowspan) = match &source {
                    TableCellSource::Element(node) => {
                        let Some(element) = self.document.element(*node) else {
                            continue;
                        };
                        let colspan = table_span(element, "colspan", 1, 1000).max(1);
                        let rowspan = match table_span(element, "rowspan", 1, 65534) {
                            0 => row_count.saturating_sub(row_index).max(1),
                            value => value,
                        };
                        (colspan, rowspan)
                    }
                    TableCellSource::Anonymous { .. } => (1, 1),
                };

                let mut column = 0usize;
                loop {
                    let end = column.saturating_add(colspan);
                    if occupied_until.len() < end {
                        occupied_until.resize(end, 0);
                    }
                    if occupied_until[column..end]
                        .iter()
                        .all(|occupied| *occupied <= row_index)
                    {
                        break;
                    }
                    column = column.saturating_add(1);
                }

                let end = column.saturating_add(colspan);
                for occupied in &mut occupied_until[column..end] {
                    *occupied = row_index.saturating_add(rowspan);
                }
                grid.columns = grid.columns.max(end);
                grid.cells.push(TableCellPlacement {
                    source,
                    row: row_index,
                    column,
                    colspan,
                    rowspan,
                });
            }
        }

        grid
    }

    fn table_fixup_flatten_contents(&self, children: &[NodeId]) -> Vec<NodeId> {
        let mut flattened = Vec::new();
        let mut stack = children.iter().rev().copied().collect::<Vec<_>>();

        while let Some(node) = stack.pop() {
            let is_contents = self.document.element(node).is_some_and(|element| {
                self.element_display(node, &element.tag_name) == Display::Contents
            });
            if is_contents {
                stack.extend(self.document.children(node).iter().rev().copied());
            } else {
                flattened.push(node);
            }
        }

        flattened
    }

    fn table_fixup_expand_structural_contents(&self, children: &[NodeId]) -> Vec<NodeId> {
        let mut expanded = Vec::new();

        for child in children.iter().copied() {
            let is_contents = self.document.element(child).is_some_and(|element| {
                self.element_display(child, &element.tag_name) == Display::Contents
            });
            if !is_contents {
                expanded.push(child);
                continue;
            }

            let flattened = self.table_fixup_flatten_contents(self.document.children(child));
            let structural = flattened
                .iter()
                .copied()
                .filter(|node| !self.table_fixup_ignorable(*node))
                .collect::<Vec<_>>();
            if !structural.is_empty()
                && structural
                    .iter()
                    .copied()
                    .all(|node| self.table_internal_node(node))
            {
                expanded.extend(flattened);
            } else {
                expanded.push(child);
            }
        }

        expanded
    }

    fn table_row_sources(
        &self,
        children: &[NodeId],
        inherited_from: NodeId,
    ) -> Vec<TableRowSource> {
        let mut rows = Vec::new();
        let mut anonymous_row_children = Vec::new();

        for child in children.iter().copied() {
            if self.table_fixup_ignorable(child) {
                continue;
            }
            match self.table_fixup_display(child) {
                Some(Display::TableRow) => {
                    self.flush_anonymous_table_row(
                        &mut rows,
                        &mut anonymous_row_children,
                        inherited_from,
                    );
                    rows.push(self.table_row_from_node(child));
                }
                Some(
                    Display::TableHeaderGroup | Display::TableRowGroup | Display::TableFooterGroup,
                ) => {
                    self.flush_anonymous_table_row(
                        &mut rows,
                        &mut anonymous_row_children,
                        inherited_from,
                    );
                    self.append_table_row_group(child, &mut rows);
                }
                Some(Display::TableColumn | Display::TableColumnGroup | Display::TableCaption) => {
                    self.flush_anonymous_table_row(
                        &mut rows,
                        &mut anonymous_row_children,
                        inherited_from,
                    );
                }
                _ => anonymous_row_children.push(child),
            }
        }
        self.flush_anonymous_table_row(&mut rows, &mut anonymous_row_children, inherited_from);
        rows
    }

    fn append_table_row_group(&self, group: NodeId, rows: &mut Vec<TableRowSource>) {
        let mut anonymous_row_children = Vec::new();
        let children = self.table_fixup_expand_structural_contents(self.document.children(group));
        for child in children {
            if self.table_fixup_ignorable(child) {
                continue;
            }
            if self.table_fixup_display(child) == Some(Display::TableRow) {
                self.flush_anonymous_table_row(rows, &mut anonymous_row_children, group);
                rows.push(self.table_row_from_node(child));
            } else {
                anonymous_row_children.push(child);
            }
        }
        self.flush_anonymous_table_row(rows, &mut anonymous_row_children, group);
    }

    fn flush_anonymous_table_row(
        &self,
        rows: &mut Vec<TableRowSource>,
        children: &mut Vec<NodeId>,
        inherited_from: NodeId,
    ) {
        if children.is_empty() {
            return;
        }
        rows.push(self.table_row_from_children(std::mem::take(children), inherited_from));
    }

    fn table_row_from_node(&self, row: NodeId) -> TableRowSource {
        self.table_row_from_children(self.document.children(row).to_vec(), row)
    }

    fn table_row_from_children(
        &self,
        children: Vec<NodeId>,
        inherited_from: NodeId,
    ) -> TableRowSource {
        let mut cells = Vec::new();
        let mut anonymous_cell_children = Vec::new();
        let children = self.table_fixup_expand_structural_contents(&children);

        for child in children {
            if self.table_fixup_ignorable(child) {
                continue;
            }
            if self.table_fixup_display(child) == Some(Display::TableCell) {
                if !anonymous_cell_children.is_empty() {
                    cells.push(TableCellSource::Anonymous {
                        nodes: std::mem::take(&mut anonymous_cell_children),
                        inherited_from,
                    });
                }
                cells.push(TableCellSource::Element(child));
            } else {
                anonymous_cell_children.push(child);
            }
        }

        if !anonymous_cell_children.is_empty() {
            cells.push(TableCellSource::Anonymous {
                nodes: anonymous_cell_children,
                inherited_from,
            });
        }
        TableRowSource { cells }
    }

    fn table_fixup_display(&self, node: NodeId) -> Option<Display> {
        let element = self.document.element(node)?;
        Some(self.element_display(node, &element.tag_name))
    }

    fn table_fixup_ignorable(&self, node: NodeId) -> bool {
        let Some(node_data) = self.document.node(node) else {
            return true;
        };
        match &node_data.kind {
            NodeKind::Text(text) => text
                .chars()
                .all(|ch| matches!(ch, ' ' | '\t' | '\n' | '\r' | '\u{c}')),
            NodeKind::Element(element) => {
                self.element_display(node, &element.tag_name) == Display::None
            }
            NodeKind::Comment(_) | NodeKind::DocumentType(_) | NodeKind::Document => true,
        }
    }

    fn table_declared_columns(&self, children: &[NodeId]) -> usize {
        let mut columns = 0usize;
        for child in children {
            let Some(element) = self.document.element(*child) else {
                continue;
            };
            match self.element_display(*child, &element.tag_name) {
                Display::TableColumn => {
                    columns = columns.saturating_add(table_span(element, "span", 1, 1000).max(1));
                }
                Display::TableColumnGroup => {
                    let child_columns = self
                        .document
                        .children(*child)
                        .iter()
                        .filter_map(|column| {
                            let element = self.document.element(*column)?;
                            (self.element_display(*column, &element.tag_name)
                                == Display::TableColumn)
                                .then_some(table_span(element, "span", 1, 1000).max(1))
                        })
                        .sum::<usize>();
                    columns = columns.saturating_add(if child_columns == 0 {
                        table_span(element, "span", 1, 1000).max(1)
                    } else {
                        child_columns
                    });
                }
                _ => {}
            }
        }
        columns
    }

    fn fixed_table_column_widths(
        &self,
        children: &[NodeId],
        grid: &TableGrid,
        inherited: Style,
        content_width: i32,
        spacing: i32,
    ) -> Vec<i32> {
        if grid.columns == 0 {
            return Vec::new();
        }

        let columns = grid.columns;
        let total_spacing = spacing.saturating_mul(columns.saturating_add(1) as i32);
        let usable = content_width
            .saturating_sub(total_spacing)
            .max(columns as i32);
        let mut widths = vec![None; columns];

        self.apply_fixed_column_hints(children, inherited, usable, &mut widths);

        for placement in grid.cells.iter().filter(|cell| cell.row == 0) {
            let style = self.table_cell_source_style(&placement.source, inherited);
            let Some(width) = style.width else {
                continue;
            };
            let border_box = fixed_cell_border_box_width(style, width, usable);
            apply_fixed_span_width(
                &mut widths,
                placement.column,
                placement.colspan,
                border_box,
                spacing,
            );
        }

        resolve_fixed_track_widths(widths, usable)
    }

    fn apply_fixed_column_hints(
        &self,
        children: &[NodeId],
        inherited: Style,
        basis: i32,
        widths: &mut [Option<i32>],
    ) {
        let mut cursor = 0usize;
        for child in children {
            let Some(element) = self.document.element(*child) else {
                continue;
            };
            match self.element_display(*child, &element.tag_name) {
                Display::TableColumn => {
                    let style = self.element_style(*child, &element.tag_name, inherited);
                    let span = table_span(element, "span", 1, 1000).max(1);
                    apply_fixed_column_length(widths, &mut cursor, span, style.width, basis, false);
                }
                Display::TableColumnGroup => {
                    let group_style = self.element_style(*child, &element.tag_name, inherited);
                    let mut child_columns = 0usize;
                    for column in self.document.children(*child) {
                        let Some(column_element) = self.document.element(*column) else {
                            continue;
                        };
                        if self.element_display(*column, &column_element.tag_name)
                            != Display::TableColumn
                        {
                            continue;
                        }
                        let style =
                            self.element_style(*column, &column_element.tag_name, group_style);
                        let span = table_span(column_element, "span", 1, 1000).max(1);
                        apply_fixed_column_length(
                            widths,
                            &mut cursor,
                            span,
                            style.width.or(group_style.width),
                            basis,
                            false,
                        );
                        child_columns = child_columns.saturating_add(span);
                    }
                    if child_columns == 0 {
                        let span = table_span(element, "span", 1, 1000).max(1);
                        apply_fixed_column_length(
                            widths,
                            &mut cursor,
                            span,
                            group_style.width,
                            basis,
                            true,
                        );
                    }
                }
                _ => {}
            }
        }
    }

    fn table_intrinsic_columns(
        &mut self,
        children: &[NodeId],
        grid: &TableGrid,
        inherited: Style,
        content_width: i32,
        spacing: i32,
    ) -> Vec<TableColumnIntrinsic> {
        let mut columns = vec![TableColumnIntrinsic::default(); grid.columns];
        self.apply_table_column_width_hints(children, inherited, content_width, &mut columns);

        for placement in grid.cells.iter().filter(|cell| cell.colspan == 1) {
            let cell_style = self.table_cell_source_style(&placement.source, inherited);
            let (min, max) =
                self.table_cell_intrinsic_widths(&placement.source, inherited, content_width);
            if let Some(column) = columns.get_mut(placement.column) {
                column.min = column.min.max(min);
                column.max = column.max.max(max).max(column.min);
                if let Some(LengthPercentage::Percent(percent)) = cell_style.width {
                    column.percent = column.percent.max(percent.max(0.0));
                }
            }
        }

        for placement in grid.cells.iter().filter(|cell| cell.colspan > 1) {
            let end = placement
                .column
                .saturating_add(placement.colspan)
                .min(columns.len());
            if placement.column >= end {
                continue;
            }

            let cell_style = self.table_cell_source_style(&placement.source, inherited);
            let (required_min, required_max) =
                self.table_cell_intrinsic_widths(&placement.source, inherited, content_width);
            let internal_spacing =
                spacing.saturating_mul(end.saturating_sub(placement.column + 1) as i32);
            grow_intrinsic_span(
                &mut columns[placement.column..end],
                required_min.saturating_sub(internal_spacing).max(1),
                required_max.saturating_sub(internal_spacing).max(1),
            );
            if let Some(LengthPercentage::Percent(percent)) = cell_style.width {
                grow_percent_span(&mut columns[placement.column..end], percent.max(0.0));
            }
        }

        columns
    }

    fn apply_table_column_width_hints(
        &self,
        children: &[NodeId],
        inherited: Style,
        content_width: i32,
        columns: &mut [TableColumnIntrinsic],
    ) {
        let mut cursor = 0usize;
        for child in children {
            let Some(element) = self.document.element(*child) else {
                continue;
            };
            match self.element_display(*child, &element.tag_name) {
                Display::TableColumn => {
                    let style = self.element_style(*child, &element.tag_name, inherited);
                    let span = table_span(element, "span", 1, 1000).max(1);
                    apply_column_length_hint(
                        columns,
                        &mut cursor,
                        span,
                        style.width,
                        content_width,
                        false,
                    );
                }
                Display::TableColumnGroup => {
                    let group_style = self.element_style(*child, &element.tag_name, inherited);
                    let group_hint = group_style.width;
                    let mut child_columns = 0usize;
                    for column in self.document.children(*child) {
                        let Some(column_element) = self.document.element(*column) else {
                            continue;
                        };
                        if self.element_display(*column, &column_element.tag_name)
                            != Display::TableColumn
                        {
                            continue;
                        }
                        let style =
                            self.element_style(*column, &column_element.tag_name, group_style);
                        let span = table_span(column_element, "span", 1, 1000).max(1);
                        apply_column_length_hint(
                            columns,
                            &mut cursor,
                            span,
                            style.width.or(group_hint),
                            content_width,
                            false,
                        );
                        child_columns = child_columns.saturating_add(span);
                    }

                    if child_columns == 0 {
                        let span = table_span(element, "span", 1, 1000).max(1);
                        apply_column_length_hint(
                            columns,
                            &mut cursor,
                            span,
                            group_hint,
                            content_width,
                            true,
                        );
                    }
                }
                _ => {}
            }
        }
    }

    fn out_of_flow_descendant(&self, id: NodeId) -> bool {
        self.computed_styles.style_for(id).is_some_and(|style| {
            style.display != Display::Contents
                && matches!(style.position, Position::Absolute | Position::Fixed)
        })
    }

    fn table_cell_explicit_descendant_width(&self, source: &TableCellSource) -> i32 {
        let mut stack = match source {
            TableCellSource::Element(id) => self.document.children(*id).to_vec(),
            TableCellSource::Anonymous { nodes, .. } => nodes.clone(),
        };
        let mut widest = 0i32;
        while let Some(id) = stack.pop() {
            let Some(element) = self.document.element(id) else {
                continue;
            };
            if self.out_of_flow_descendant(id) {
                continue;
            }
            if let Some(style) = self.computed_styles.style_for(id)
                && !matches!(style.display, Display::None | Display::Contents)
                && let Some(LengthPercentage::Px(width)) = style.width
            {
                let padding = resolve_length(style.padding.left, 0)
                    .max(0)
                    .saturating_add(resolve_length(style.padding.right, 0).max(0));
                let border = resolve_border_edges(style.border);
                let extras = padding
                    .saturating_add(border.left.width)
                    .saturating_add(border.right.width);
                let pixels = bounded_round(width).max(0);
                widest = widest.max(match style.box_sizing {
                    BoxSizing::ContentBox => pixels.saturating_add(extras),
                    BoxSizing::BorderBox => pixels.max(extras),
                });
            }
            if self.element_display(id, &element.tag_name) != Display::None {
                stack.extend(self.document.children(id));
            }
        }
        widest
    }

    fn table_cell_intrinsic_widths(
        &mut self,
        source: &TableCellSource,
        inherited: Style,
        width_basis: i32,
    ) -> (i32, i32) {
        let style = self.table_cell_source_style(source, inherited);
        let padding = Edges {
            top: resolve_length(style.padding.top, width_basis).max(0),
            right: resolve_length(style.padding.right, width_basis).max(0),
            bottom: resolve_length(style.padding.bottom, width_basis).max(0),
            left: resolve_length(style.padding.left, width_basis).max(0),
        };
        let border = resolve_border_edges(style.border);
        let extras = padding
            .left
            .saturating_add(padding.right)
            .saturating_add(border.left.width)
            .saturating_add(border.right.width);

        let mut text = String::new();
        let image_width = match source {
            TableCellSource::Element(node) => {
                for child in self.document.children(*node) {
                    self.collect_table_intrinsic_text(*child, &mut text);
                }
                self.table_intrinsic_image_width(*node, style, width_basis)
            }
            TableCellSource::Anonymous { nodes, .. } => {
                for node in nodes {
                    self.collect_table_intrinsic_text(*node, &mut text);
                }
                nodes
                    .iter()
                    .map(|node| self.table_intrinsic_image_width(*node, style, width_basis))
                    .max()
                    .unwrap_or(0)
            }
        };
        let (text_min, text_max) = self.measure_table_intrinsic_text(&text, style.inline);
        let specified_child = self.table_cell_explicit_descendant_width(source);
        let mut min = text_min
            .max(image_width)
            .max(specified_child)
            .saturating_add(extras)
            .max(1);
        let mut max = text_max
            .max(text_min)
            .max(image_width)
            .max(specified_child)
            .saturating_add(extras)
            .max(min);

        let border_box_width = |value: LengthPercentage| {
            let resolved = resolve_length(value, width_basis).max(0);
            match style.box_sizing {
                BoxSizing::ContentBox => resolved.saturating_add(extras),
                BoxSizing::BorderBox => resolved.max(extras),
            }
        };

        if let Some(width) = style.width {
            let width = border_box_width(width).max(1);
            min = min.max(width);
            max = max.max(width);
        }

        let min_constraint = border_box_width(style.min_width).max(1);
        min = min.max(min_constraint);
        max = max.max(min);

        if let Some(max_width) = style.max_width {
            let cap = border_box_width(max_width).max(1);
            max = max.min(cap).max(min);
        }

        (min, max)
    }

    fn table_cell_source_style(&self, source: &TableCellSource, inherited: Style) -> Style {
        match source {
            TableCellSource::Element(node) => self
                .document
                .element(*node)
                .map_or_else(default_style, |element| {
                    self.element_style(*node, &element.tag_name, inherited)
                }),
            TableCellSource::Anonymous { inherited_from, .. } => {
                let parent = self
                    .document
                    .element(*inherited_from)
                    .map_or(inherited, |element| {
                        self.element_style(*inherited_from, &element.tag_name, inherited)
                    });
                anonymous_table_cell_style(parent)
            }
        }
    }

    // A block wrapper with a single in-flow box takes its intrinsic width
    // from that box, including horizontal edges. Reading just the descendant
    // text loses padding on links and the whole row width on a nested flex.
    fn sole_flow_box(&self, id: NodeId, style: Style) -> Option<(NodeId, Display)> {
        // A decoded SVG is one replaced box, even for a single child path.
        if self.images.contains_key(&id) {
            return None;
        }
        let mut nodes: Vec<_> = self.document.children(id).iter().copied().rev().collect();
        let mut result = None;
        while let Some(child) = nodes.pop() {
            let node = self.document.node(child)?;
            match &node.kind {
                NodeKind::Text(text) => {
                    if !matches!(
                        style.inline.white_space,
                        WhiteSpace::Normal | WhiteSpace::NoWrap
                    ) || !text
                        .chars()
                        .all(|c| matches!(c, ' ' | '\t' | '\r' | '\n' | '\x0c'))
                    {
                        return None;
                    }
                }
                NodeKind::Element(element) => {
                    let display = self.element_display(child, &element.tag_name);
                    if display == Display::None || self.out_of_flow_descendant(child) {
                        continue;
                    }
                    if display == Display::Contents {
                        nodes.extend(node.children.iter().rev().copied());
                        continue;
                    }
                    if result.is_some()
                        || !matches!(
                            display,
                            Display::Block
                                | Display::FlowRoot
                                | Display::Flex
                                | Display::Inline
                                | Display::InlineBlock
                                | Display::InlineFlex
                        )
                        || matches!(
                            element.tag_name.as_str(),
                            "br" | "img" | "input" | "textarea" | "svg" | "canvas"
                        )
                    {
                        return None;
                    }
                    result = Some((child, display));
                }
                _ => {}
            }
        }
        result
    }

    fn flex_content_widths(
        &mut self,
        mut id: NodeId,
        mut style: Style,
        mut display: Display,
        width: i32,
    ) -> (i32, i32) {
        let mut wrappers = Vec::new();
        while matches!(
            display,
            Display::Block
                | Display::FlowRoot
                | Display::ListItem
                | Display::Inline
                | Display::InlineBlock
        ) && let Some((child, child_display)) = self.sole_flow_box(id, style)
        {
            let element = self.document.element(child).unwrap();
            let mut item = self.element_style(child, &element.tag_name, style);
            if child_display == Display::Inline {
                // Width constraints do not apply to ordinary inline boxes.
                item.width = None;
                item.min_width = LengthPercentage::ZERO;
                item.max_width = None;
            }
            wrappers.push(item);
            (id, style, display) = (child, item, child_display);
        }
        let mut sizes = self.flex_box_content_widths(id, style, display, width);
        for item in wrappers.into_iter().rev() {
            sizes = intrinsic_flex_outer_widths(item, false, sizes.0, sizes.1);
        }
        sizes
    }

    /// Measure nested flex items without constructing a second layout tree.
    /// Cyclic percentages have no basis here, so a container's intrinsic pair
    /// is reusable across local contexts and subsequent flexing in this pass.
    fn flex_box_content_widths(
        &mut self,
        id: NodeId,
        style: Style,
        display: Display,
        width: i32,
    ) -> (i32, i32) {
        if !matches!(display, Display::Flex | Display::InlineFlex) {
            let (min, preferred) = self.flex_intrinsic_text_widths(id, style.inline, width);
            let image = self.table_intrinsic_image_width(id, style, width);
            return (min.max(image), preferred.max(image));
        }
        if let Some(&sizes) = self.flex_widths.get(&id) {
            return sizes;
        }
        let row = matches!(
            style.flex_direction,
            FlexDirection::Row | FlexDirection::RowReverse
        );
        let gap = resolve_length(style.flex_gap.column, 0).max(0);
        let mut minimum = 0i32;
        let mut preferred = 0i32;
        let mut spacing = 0;
        let mut trim = trim::Intrinsic::new(style, row);
        let mut include = |sizes: (i32, i32), order: i32, margin: MarginEdges| {
            let (min, max) = trim.include(sizes, order, margin);
            // A wrapped row can put each item on its own line at min-content.
            minimum = if row && style.flex_wrap == FlexWrap::NoWrap {
                minimum.saturating_add(spacing).saturating_add(min)
            } else {
                minimum.max(min)
            };
            preferred = if row {
                preferred.saturating_add(spacing).saturating_add(max)
            } else {
                preferred.max(max)
            };
            spacing = gap;
        };
        if let Some(width) = self.flex_icon_width(id, PseudoElement::Before) {
            include((width, width), 0, MarginEdges::ZERO);
        }
        let mut nodes: Vec<_> = self.document.children(id).iter().copied().rev().collect();
        let mut text = String::new();
        loop {
            // Adjacent text forms one anonymous item. Whitespace between
            // element children must not create additional gaps.
            let next = loop {
                let Some(child) = nodes.pop() else { break None };
                let Some(node) = self.document.node(child) else {
                    continue;
                };
                match &node.kind {
                    NodeKind::Text(value) => text.push_str(value),
                    NodeKind::Element(element) => {
                        let display = self.element_display(child, &element.tag_name);
                        if display == Display::None || self.out_of_flow_descendant(child) {
                            continue;
                        }
                        if display == Display::Contents {
                            nodes.extend(node.children.iter().rev().copied());
                            continue;
                        }
                        let item = self.element_style(child, &element.tag_name, style);
                        break Some((child, display, item));
                    }
                    _ => {}
                }
            };
            if !text.is_empty() {
                let sizes = self.measure_table_intrinsic_text(&text, style.inline);
                if sizes.1 > 0 {
                    include(sizes, 0, MarginEdges::ZERO);
                }
                text.clear();
            }
            let Some((child, display, item)) = next else {
                break;
            };
            let (mut min, mut max) = self.flex_content_widths(child, item, display, 0);
            if !matches!(display, Display::Flex | Display::InlineFlex) && item.width.is_none() {
                let descendant =
                    self.table_cell_explicit_descendant_width(&TableCellSource::Element(child));
                min = min.max(descendant);
                max = max.max(descendant);
            }
            include(
                intrinsic_flex_outer_widths(item, row, min, max),
                item.order,
                item.margin,
            );
        }
        if let Some(width) = self.flex_icon_width(id, PseudoElement::After) {
            include((width, width), 0, MarginEdges::ZERO);
        }
        let sizes = trim.finish(minimum, preferred);
        self.flex_widths.insert(id, sizes);
        sizes
    }

    /// Measure forced lines independently. Raw source newlines collapse
    /// in normal/nowrap, whereas a br still ends the current line.
    fn flex_intrinsic_text_widths(
        &mut self,
        id: NodeId,
        style: InlineStyle,
        width: i32,
    ) -> (i32, i32) {
        let collapse_source = matches!(style.white_space, WhiteSpace::Normal | WhiteSpace::NoWrap);
        let mut text = String::new();
        let mut minimum = 0;
        let mut preferred = 0;
        let mut line_width = 0i32;
        // Flush the current text run at an inline flex boundary and once at
        // the end. Breaks inside the atomic box do not break its parent's line.
        let children = self.document.children(id);
        for child in children.iter().copied().map(Some).chain([None]) {
            let inline_flex = if let Some(node) = child {
                let Some(item) = self.computed_styles.style_for(node).filter(|s| {
                    s.display == Display::InlineFlex
                        && !matches!(s.position, Position::Absolute | Position::Fixed)
                }) else {
                    self.collect_intrinsic_text(node, &mut text, collapse_source);
                    continue;
                };
                Some((node, computed_style(*item)))
            } else {
                None
            };
            for run in text.split_inclusive('\n') {
                let (min, max) = self.measure_table_intrinsic_text(run, style);
                minimum = minimum.max(min);
                line_width = line_width.saturating_add(max);
                preferred = preferred.max(line_width);
                if run.ends_with('\n') {
                    line_width = 0;
                }
            }
            text.clear();
            if let Some((node, mut item)) = inline_flex {
                if item.width.is_none() {
                    let (_, content) =
                        self.flex_content_widths(node, item, Display::InlineFlex, width);
                    let metrics = resolve_block_horizontal(item, width);
                    item.width = Some(metrics.specified_width(item.box_sizing, content));
                }
                let metrics = resolve_block_horizontal(flex_item_zero_auto_margins(item), width);
                let outer = metrics
                    .margin_left
                    .saturating_add(metrics.border_width)
                    .saturating_add(metrics.margin_right);
                minimum = minimum.max(outer);
                line_width = line_width.saturating_add(outer);
                preferred = preferred.max(line_width);
            }
        }
        (minimum, preferred)
    }

    fn collect_table_intrinsic_text(&self, node: NodeId, output: &mut String) {
        self.collect_intrinsic_text(node, output, false);
    }

    fn collect_intrinsic_text(&self, node: NodeId, output: &mut String, collapse_source: bool) {
        let Some(node_data) = self.document.node(node) else {
            return;
        };
        match &node_data.kind {
            NodeKind::Text(text) if collapse_source && text.contains(['\n', '\r']) => {
                output.extend(text.chars().map(|ch| match ch {
                    '\n' | '\r' => ' ',
                    _ => ch,
                }));
            }
            NodeKind::Text(text) => output.push_str(text),
            NodeKind::Element(element) => {
                let display = self.element_display(node, &element.tag_name);
                if display == Display::None || self.out_of_flow_descendant(node) {
                    return;
                }
                if self.is_replaced(node, &element.tag_name) {
                    if !self.images.contains_key(&node)
                        && let Some(alt) = attribute(element, "alt")
                    {
                        output.push_str(alt);
                    }
                    return;
                }
                if element.tag_name == "br" {
                    output.push('\n');
                    return;
                }

                let block_boundary =
                    is_block_level_display(display) || is_table_internal_display(display);
                if block_boundary
                    && !output.ends_with('\n')
                    && (collapse_source || !output.ends_with(' '))
                {
                    output.push('\n');
                }
                for child in self.document.children(node) {
                    self.collect_intrinsic_text(*child, output, collapse_source);
                }
                if block_boundary
                    && !output.ends_with('\n')
                    && (collapse_source || !output.ends_with(' '))
                {
                    output.push('\n');
                }
            }
            _ => {}
        }
    }

    fn table_intrinsic_image_width(&self, node: NodeId, inherited: Style, width_basis: i32) -> i32 {
        let Some(node_data) = self.document.node(node) else {
            return 0;
        };
        let NodeKind::Element(element) = &node_data.kind else {
            return 0;
        };
        if self.element_display(node, &element.tag_name) == Display::None {
            return 0;
        }

        let style = self.element_style(node, &element.tag_name, inherited);
        if self.is_replaced(node, &element.tag_name) {
            if let Some(intrinsic) = self.image_intrinsic(node)
                && let Some((width, _)) = resolve_image_size(
                    style,
                    Some(intrinsic),
                    None,
                    width_basis,
                    // Intrinsic flex measurement passes a zero percentage
                    // basis. It is not a request to scale the image to 1px.
                    if width_basis == 0 {
                        i32::MAX
                    } else {
                        width_basis
                    },
                )
            {
                return width.max(0);
            }
            if let Some(width) = style.width {
                return resolve_length(width, width_basis).max(0);
            }
            return 0;
        }

        self.document
            .children(node)
            .iter()
            .filter(|child| !self.out_of_flow_descendant(**child))
            .map(|child| self.table_intrinsic_image_width(*child, style, width_basis))
            .max()
            .unwrap_or(0)
    }

    fn measure_table_intrinsic_text(&mut self, text: &str, style: InlineStyle) -> (i32, i32) {
        if text.is_empty() {
            return (0, 0);
        }

        let normalized = match style.white_space {
            WhiteSpace::Pre | WhiteSpace::PreWrap => text.to_owned(),
            WhiteSpace::Normal | WhiteSpace::NoWrap | WhiteSpace::PreLine => {
                collapse_intrinsic_whitespace(text)
            }
        };

        let max = normalized
            .lines()
            .map(|line| measure_intrinsic_text_run(self.measurer, line, style))
            .max()
            .unwrap_or(0);

        if matches!(style.white_space, WhiteSpace::NoWrap | WhiteSpace::Pre) {
            return (max, max);
        }

        let min = normalized
            .split_whitespace()
            .map(|word| measure_intrinsic_text_run(self.measurer, word, style))
            .max()
            .unwrap_or(0);
        (min.min(max), max.max(min))
    }

    fn positioned_shrink_to_fit_content_width(
        &mut self,
        id: NodeId,
        style: Style,
        available_width: i32,
    ) -> i32 {
        let padding_left = resolve_length(style.padding.left, available_width).max(0);
        let padding_right = resolve_length(style.padding.right, available_width).max(0);
        let border = resolve_border_edges(style.border);
        let horizontal_extras = padding_left
            .saturating_add(padding_right)
            .saturating_add(border.left.width)
            .saturating_add(border.right.width);
        let margin_left = resolve_margin(style.margin.left, available_width).unwrap_or(0);
        let margin_right = resolve_margin(style.margin.right, available_width).unwrap_or(0);
        let available_content = available_width
            .saturating_sub(horizontal_extras)
            .saturating_sub(margin_left)
            .saturating_sub(margin_right)
            .max(0);

        let mut text = String::new();
        for child in self.document.children(id) {
            self.collect_table_intrinsic_text(*child, &mut text);
        }
        let (text_min, text_max) = self.measure_table_intrinsic_text(&text, style.inline);
        let image_width = self.table_intrinsic_image_width(id, style, available_width);
        let preferred_min = text_min.max(image_width).max(0);
        let preferred = text_max.max(preferred_min).max(image_width);

        preferred_min.max(available_content.min(preferred))
    }

    fn collapsed_table_borders(&self, grid: &TableGrid, inherited: Style) -> TableCollapsedBorders {
        let mut borders = TableCollapsedBorders::new(grid.row_count, grid.columns);

        for placement in &grid.cells {
            let TableCellSource::Element(node) = &placement.source else {
                continue;
            };
            let Some(element) = self.document.element(*node) else {
                continue;
            };
            let style = self.element_style(*node, &element.tag_name, inherited);
            let cell = resolve_border_edges(style.border);
            let column_end = placement
                .column
                .saturating_add(placement.colspan)
                .min(grid.columns);
            let row_end = placement
                .row
                .saturating_add(placement.rowspan)
                .min(grid.row_count);

            for row in placement.row..row_end {
                if let Some(boundary) = borders.vertical_mut(row, placement.column) {
                    choose_collapsed_border(boundary, cell.left);
                }
                if let Some(boundary) = borders.vertical_mut(row, column_end) {
                    choose_collapsed_border(boundary, cell.right);
                }
            }
            for column in placement.column..column_end {
                if let Some(boundary) = borders.horizontal_mut(placement.row, column) {
                    choose_collapsed_border(boundary, cell.top);
                }
                if let Some(boundary) = borders.horizontal_mut(row_end, column) {
                    choose_collapsed_border(boundary, cell.bottom);
                }
            }
        }

        borders
    }

    fn collapsed_border_for_cell(
        &self,
        placement: &TableCellPlacement,
        grid: &TableGrid,
        borders: &TableCollapsedBorders,
    ) -> UsedBorderEdges {
        let column_end = placement
            .column
            .saturating_add(placement.colspan)
            .min(grid.columns);
        let row_end = placement
            .row
            .saturating_add(placement.rowspan)
            .min(grid.row_count);

        UsedBorderEdges {
            top: borders.horizontal_winner(placement.row, placement.column, column_end),
            right: if column_end == grid.columns {
                borders.vertical_winner(placement.row, row_end, column_end)
            } else {
                empty_used_border_side()
            },
            bottom: if row_end == grid.row_count {
                borders.horizontal_winner(row_end, placement.column, column_end)
            } else {
                empty_used_border_side()
            },
            left: borders.vertical_winner(placement.row, row_end, placement.column),
        }
    }

    fn shift_table_cell_content(&mut self, cell: TableCellLayout, offset: i32) {
        if offset <= 0 {
            return;
        }
        for decoration in &mut self.decorations[cell.decoration_start..cell.decoration_end] {
            decoration.y = decoration.y.saturating_add(offset);
        }
        for text in &mut self.text[cell.text_start..cell.text_end] {
            text.y = text.y.saturating_add(offset);
        }
        for image in &mut self.images_out[cell.image_start..cell.image_end] {
            image.y = image.y.saturating_add(offset);
        }
    }

    fn table_cell_baseline_from_top(
        &mut self,
        row_top: i32,
        text_start: usize,
        text_end: usize,
        image_start: usize,
        image_end: usize,
        fallback: i32,
    ) -> i32 {
        if let Some((y, text, font_size, weight, font_style)) = self
            .text
            .get(text_start..text_end)
            .and_then(|items| items.first())
            .map(|item| {
                (
                    item.y,
                    item.text.clone(),
                    item.font_size,
                    item.weight,
                    item.style,
                )
            })
        {
            let ascent = self
                .measurer
                .measure(&text, font_size, weight, font_style)
                .ascent;
            return y.saturating_add(ascent).saturating_sub(row_top).max(0);
        }

        if let Some(image) = self
            .images_out
            .get(image_start..image_end)
            .and_then(|items| items.first())
        {
            return image
                .y
                .saturating_add(image.height)
                .saturating_sub(row_top)
                .max(0);
        }

        fallback.max(0)
    }

    fn layout_table_cell(
        &mut self,
        placement: &TableCellPlacement,
        origin: (i32, i32),
        slot_width: i32,
        inherited: Style,
        border_override: Option<UsedBorderEdges>,
        table_origin: (i32, i32),
    ) -> TableCellLayout {
        let (x, row_top) = origin;
        let (table_x, table_width) = table_origin;
        let style = self.table_cell_source_style(&placement.source, inherited);
        let padding = Edges {
            top: resolve_length(style.padding.top, slot_width).max(0),
            right: resolve_length(style.padding.right, slot_width).max(0),
            bottom: resolve_length(style.padding.bottom, slot_width).max(0),
            left: resolve_length(style.padding.left, slot_width).max(0),
        };
        let border = border_override.unwrap_or_else(|| resolve_border_edges(style.border));
        let horizontal_extras = padding
            .left
            .saturating_add(padding.right)
            .saturating_add(border.left.width)
            .saturating_add(border.right.width);
        let content_width = slot_width.saturating_sub(horizontal_extras).max(1);

        let has_border = border.top.width > 0
            || border.right.width > 0
            || border.bottom.width > 0
            || border.left.width > 0;
        let cell_paint_key = match placement.source {
            TableCellSource::Element(id) if style.position == Position::Relative => {
                Some(self.paint_group(id, style))
            }
            _ => None,
        };
        let cell_bg_image = match placement.source {
            TableCellSource::Element(id) => self.backgrounds.get(&id).cloned(),
            _ => None,
        };
        let decoration = if style.background.alpha > 0 || has_border || cell_bg_image.is_some() {
            let index = self.decorations.len();
            self.decorations.push(BoxDecoration {
                paint_layer: if cell_paint_key.is_some() {
                    DecorationPaintLayer::PositionedBlock
                } else {
                    DecorationPaintLayer::Block
                },
                paint_key: cell_paint_key,
                x,
                y: row_top,
                width: slot_width.max(1),
                height: 0,
                background: style.background,
                background_image: cell_bg_image,
                border_top: DecorationBorder {
                    width: border.top.width,
                    color: border.top.color,
                },
                border_right: DecorationBorder {
                    width: border.right.width,
                    color: border.right.color,
                },
                border_bottom: DecorationBorder {
                    width: border.bottom.width,
                    color: border.bottom.color,
                },
                border_left: DecorationBorder {
                    width: border.left.width,
                    color: border.left.color,
                },
            });
            Some(index)
        } else {
            None
        };

        let decoration_start = self.decorations.len();
        let text_start = self.text.len();
        let image_start = self.images_out.len();

        let saved_baselines = self.line_baselines.take();
        let saved_y = self.y;
        let saved_margin = self.pending_margin.take();
        let content_x = x
            .saturating_add(border.left.width)
            .saturating_add(padding.left);
        let content_top = row_top
            .saturating_add(border.top.width)
            .saturating_add(padding.top);
        self.y = content_top;
        self.pending_margin = None;

        // Table sections/rows/cells can establish an absolute containing block.
        // Lay out absolute descendants relative to the unshifted row origin;
        // the table-relative visual offset is applied to their output later.
        let relative_ancestor = self
            .table_part_ancestors(&placement.source)
            .into_iter()
            .rev()
            .find(|id| {
                self.table_part_style(*id, inherited)
                    .is_some_and(|part| part.position == Position::Relative)
            });
        if let Some(id) = relative_ancestor {
            let cell_owner = self.document.element(id).is_some_and(|element| {
                self.element_display(id, &element.tag_name) == Display::TableCell
            });
            self.positioning_stack.push(PositioningContext {
                x: if cell_owner { x } else { table_x },
                y: row_top,
                width: if cell_owner { slot_width } else { table_width },
                height: None,
            });
        }

        let mut items = Vec::new();
        match &placement.source {
            TableCellSource::Element(node) => {
                self.collect_generated(
                    *node,
                    PseudoElement::Before,
                    None,
                    style,
                    (content_x, content_width),
                    &mut items,
                );
                let children = self.document.children(*node).to_vec();
                self.collect_children(
                    *node,
                    &children,
                    None,
                    style,
                    (content_x, content_width),
                    &mut items,
                );
                self.collect_generated(
                    *node,
                    PseudoElement::After,
                    None,
                    style,
                    (content_x, content_width),
                    &mut items,
                );
            }
            TableCellSource::Anonymous {
                nodes,
                inherited_from,
            } => {
                self.collect_children(
                    *inherited_from,
                    nodes,
                    None,
                    style,
                    (content_x, content_width),
                    &mut items,
                );
            }
        }
        self.emit(&mut items, style, content_x, content_width);
        self.flush_pending_margin();
        if relative_ancestor.is_some() {
            self.positioning_stack.pop();
        }

        let decoration_end = self.decorations.len();
        let text_end = self.text.len();
        let image_end = self.images_out.len();
        let natural_content_height = self.y.saturating_sub(content_top).max(0);
        let baseline_from_top = (style.vertical_align == VerticalAlign::Baseline).then(|| {
            self.table_cell_baseline_from_top(
                row_top,
                text_start,
                text_end,
                image_start,
                image_end,
                content_top
                    .saturating_sub(row_top)
                    .saturating_add(natural_content_height),
            )
        });
        let target_content_height = resolve_block_content_height(
            style,
            natural_content_height,
            padding.top,
            padding.bottom,
            border,
            None,
        );
        let vertical_extras = padding
            .top
            .saturating_add(padding.bottom)
            .saturating_add(border.top.width)
            .saturating_add(border.bottom.width);
        let natural_height = target_content_height.saturating_add(vertical_extras).max(1);

        let has_line = self.line_baselines.is_some();
        self.line_baselines = saved_baselines;
        self.y = saved_y;
        self.pending_margin = saved_margin;

        TableCellLayout {
            has_line,
            decoration,
            row: placement.row,
            rowspan: placement.rowspan,
            natural_height,
            content_height: natural_content_height,
            vertical_extras,
            vertical_align: style.vertical_align,
            baseline_from_top,
            decoration_start,
            decoration_end,
            text_start,
            text_end,
            image_start,
            image_end,
        }
    }

    fn block_content_display(&self, content: BlockContent) -> Display {
        match content {
            BlockContent::Element(id) | BlockContent::ImageAlt(id) => {
                self.document.element(id).map_or(Display::Block, |element| {
                    self.element_display(id, &element.tag_name)
                })
            }
            BlockContent::Generated(id, pseudo) => self
                .computed_styles
                .pseudo_style_for(id, pseudo)
                .map_or(Display::Inline, |generated| generated.style.display),
        }
    }

    fn available_around_floats(
        &self,
        containing_x: i32,
        containing_width: i32,
        y: i32,
    ) -> (i32, i32) {
        let containing_right = containing_x.saturating_add(containing_width);
        let mut left = containing_x;
        let mut right = containing_right;

        for float in self
            .floats
            .iter()
            .copied()
            .filter(|float| float.overlaps_y(y))
        {
            match float.side {
                FloatSide::Left => left = left.max(float.right()),
                FloatSide::Right => right = right.min(float.x),
                FloatSide::None => {}
            }
        }

        left = left.clamp(containing_x, containing_right);
        right = right.clamp(left, containing_right);
        (left, right.saturating_sub(left).max(1))
    }

    fn clearance_bottom(&self, clear: Clear) -> i32 {
        self.floats
            .iter()
            .copied()
            .filter(|float| match clear {
                Clear::None => false,
                Clear::Left => float.side == FloatSide::Left,
                Clear::Right => float.side == FloatSide::Right,
                Clear::Both => matches!(float.side, FloatSide::Left | FloatSide::Right),
            })
            .map(FloatBox::bottom)
            .max()
            .unwrap_or(self.y)
    }

    fn float_block(
        &mut self,
        id: NodeId,
        href: Option<&'a str>,
        mut style: Style,
        containing_x: i32,
        containing_width: i32,
        side: FloatSide,
    ) {
        if style.clear != Clear::None {
            self.flush_pending_margin();
            self.y = self.y.max(self.clearance_bottom(style.clear));
        } else {
            self.flush_pending_margin();
        }

        let normal_y = self.y;
        // A later float cannot start above an earlier one, even if the earlier
        // float had to drop below a crowded line.
        let mut float_y = self.floats.last().map_or(normal_y, |f| normal_y.max(f.y));
        style = flex_item_zero_auto_margins(style);
        let (float_containing_x, margin_box_width, basis) = loop {
            let (left, available) =
                self.available_around_floats(containing_x, containing_width, float_y);
            // Earlier floats constrain placement and auto widths. Specified
            // percentages still resolve against the entire containing block.
            let basis = if style.width.is_some() {
                containing_width
            } else {
                available
            };
            let used = resolve_block_horizontal(style, basis);
            let width = used
                .margin_left
                .saturating_add(used.border_width)
                .saturating_add(used.margin_right)
                .max(1);
            if width <= available || available >= containing_width {
                let x = match side {
                    FloatSide::Left | FloatSide::None => left,
                    FloatSide::Right => left.saturating_add(available).saturating_sub(width),
                };
                break (x, width, basis);
            }
            // Two halves of an odd-width block round up independently. Give
            // the second float the remaining pixel-aligned width.
            if width - available == 1
                && let Some(LengthPercentage::Percent(percent)) = style.width
                && (percent * basis as f32).fract() == 0.5
            {
                style.width = Some(LengthPercentage::Px((percent * basis as f32).floor()));
                continue;
            }
            let Some(bottom) = self
                .floats
                .iter()
                .copied()
                .filter(|f| f.overlaps_y(float_y))
                .map(FloatBox::bottom)
                .min()
            else {
                break (left, width, basis);
            };
            float_y = bottom;
        };

        let outer_floats = std::mem::take(&mut self.floats);
        let saved_baselines = self.line_baselines.take();
        let saved_pending_margin = self.pending_margin.take();
        self.y = float_y;
        style.inline.boxes = None;
        style.float_side = FloatSide::None;
        style.clear = Clear::None;
        let display = self.document.element(id).map_or(Display::Block, |element| {
            self.element_display(id, &element.tag_name)
        });
        if matches!(display, Display::Table | Display::InlineTable) {
            self.table(id, style, float_containing_x, basis);
        } else {
            self.block(
                BlockContent::Element(id),
                href,
                style,
                float_containing_x,
                basis,
            );
        }
        self.flush_pending_margin();

        let descendant_float_bottom = self
            .floats
            .iter()
            .copied()
            .map(FloatBox::bottom)
            .max()
            .unwrap_or(self.y);
        let float_bottom = self.y.max(descendant_float_bottom);
        self.floats = outer_floats;
        self.y = normal_y;
        self.line_baselines = saved_baselines;
        self.pending_margin = saved_pending_margin;
        self.floats.push(FloatBox {
            x: float_containing_x,
            y: float_y,
            width: margin_box_width,
            height: float_bottom.saturating_sub(float_y).max(0),
            side,
        });
    }

    fn apply_collapsed_margin(&mut self, next: i32) {
        let used = self
            .pending_margin
            .take()
            .map_or(next, |previous| collapse_margins(previous, next));
        self.y = self.y.saturating_add(used);
    }

    fn merge_pending_margin(&mut self, next: i32) {
        self.pending_margin = Some(
            self.pending_margin
                .take()
                .map_or(next, |previous| collapse_margins(previous, next)),
        );
    }

    fn self_collapsing_block_margin(
        &self,
        id: NodeId,
        style: Style,
        containing_width: i32,
        containing_height: Option<i32>,
    ) -> Option<i32> {
        self.self_collapsing_block_margin_inner(id, style, containing_width, containing_height, 0)
    }

    fn self_collapsing_block_margin_inner(
        &self,
        id: NodeId,
        style: Style,
        containing_width: i32,
        containing_height: Option<i32>,
        depth: usize,
    ) -> Option<i32> {
        if depth >= 256 {
            return None;
        }

        let used = resolve_block_horizontal(style, containing_width);
        if used.padding.top != 0
            || used.padding.bottom != 0
            || used.border.top.width != 0
            || used.border.bottom.width != 0
            || resolve_block_content_height(
                style,
                0,
                used.padding.top,
                used.padding.bottom,
                used.border,
                containing_height,
            ) != 0
        {
            return None;
        }

        if self
            .computed_styles
            .pseudo_style_for(id, PseudoElement::Before)
            .is_some()
            || self
                .computed_styles
                .pseudo_style_for(id, PseudoElement::After)
                .is_some()
        {
            return None;
        }

        let own = collapse_margins(
            resolve_vertical_margin(style.margin.top, containing_width),
            resolve_vertical_margin(style.margin.bottom, containing_width),
        );
        let descendants =
            self.self_collapsing_children_margin(id, style, containing_width, depth + 1)?;
        Some(
            if style.margin_trim.block_start || style.margin_trim.block_end {
                own
            } else {
                collapse_margins(own, descendants)
            },
        )
    }

    fn self_collapsing_children_margin(
        &self,
        parent: NodeId,
        inherited: Style,
        containing_width: i32,
        depth: usize,
    ) -> Option<i32> {
        if depth >= 256 {
            return None;
        }

        let mut collapsed = 0;
        for child in self.document.children(parent) {
            let Some(node) = self.document.node(*child) else {
                continue;
            };
            match &node.kind {
                NodeKind::Text(text) => {
                    if !text.is_empty()
                        && (!text.chars().all(char::is_whitespace)
                            || !matches!(
                                inherited.inline.white_space,
                                WhiteSpace::Normal | WhiteSpace::NoWrap
                            ))
                    {
                        return None;
                    }
                }
                NodeKind::Element(element) => {
                    let tag = element.tag_name.as_str();
                    let display = self.element_display(*child, tag);
                    if display == Display::None {
                        continue;
                    }
                    // Native text controls generate actual inline glyphs and
                    // click regions from their value/placeholder even without
                    // child text. Treating them as empty allows the body (and
                    // ancestor blocks) to collapse away before layout visits
                    // the controls. Input[type=hidden] and unsupported native
                    // control types still follow the existing non-render path.
                    let painted_form_control = match tag {
                        "textarea" => true,
                        "select" => element.is_dropdown(),
                        "input" => {
                            element.is_checkable()
                                || matches!(
                                    attribute(element, "type").unwrap_or("text"),
                                    "text"
                                        | "search"
                                        | "email"
                                        | "url"
                                        | "tel"
                                        | "password"
                                        | "number"
                                )
                        }
                        _ => false,
                    };
                    if tag == "br" || self.is_replaced(*child, tag) || painted_form_control {
                        return None;
                    }
                    let child_style = self.element_style(*child, tag, inherited);
                    let margin = match display {
                        Display::Block => self.self_collapsing_block_margin_inner(
                            *child,
                            child_style,
                            containing_width,
                            None,
                            depth + 1,
                        )?,
                        Display::Inline => {
                            if resolve_inline_box_style(*child, None, child_style, containing_width)
                                .is_some_and(|box_style| {
                                    box_style.reserves_empty_fragment()
                                        || box_style.background.alpha > 0
                                })
                                || self
                                    .computed_styles
                                    .pseudo_style_for(*child, PseudoElement::Before)
                                    .is_some()
                                || self
                                    .computed_styles
                                    .pseudo_style_for(*child, PseudoElement::After)
                                    .is_some()
                            {
                                return None;
                            }
                            self.self_collapsing_children_margin(
                                *child,
                                child_style,
                                containing_width,
                                depth + 1,
                            )?
                        }
                        Display::Contents => self.self_collapsing_children_margin(
                            *child,
                            child_style,
                            containing_width,
                            depth + 1,
                        )?,
                        _ => return None,
                    };
                    collapsed = collapse_margins(collapsed, margin);
                }
                NodeKind::Document | NodeKind::Comment(_) | NodeKind::DocumentType { .. } => {}
            }
        }
        Some(collapsed)
    }

    fn flush_pending_margin(&mut self) {
        if let Some(margin) = self.pending_margin.take() {
            self.y = self.y.saturating_add(margin);
        }
    }

    fn collect_children(
        &mut self,
        parent: NodeId,
        children: &[NodeId],
        href: Option<&'a str>,
        inherited: Style,
        containing: (i32, i32),
        items: &mut Vec<Item<'a>>,
    ) {
        let (containing_x, containing_width) = containing;
        if let Some(element) = self.document.element(parent).filter(|el| el.is_dropdown()) {
            let atomic = self.text_input_atomic(parent, element, inherited, containing_width, true);
            items.push(Item::Atomic(
                atomic,
                inherited.inline,
                inherited.vertical_align,
            ));
            return;
        }
        // Raw text directly under a select is not a rendered option label.
        // The control's visible value comes from option elements, not text nodes.
        let select_parent = self
            .document
            .element(parent)
            .is_some_and(|element| element.tag_name == "select");
        let mut inherited = inherited;
        inherited.margin_trim.block_start &= collapsible_inline_items(items);
        let start_y = self.y;
        let mut index = 0usize;
        while index < children.len() {
            let child = children[index];
            if select_parent
                && self
                    .document
                    .node(child)
                    .is_some_and(|node| matches!(node.kind, NodeKind::Text(_)))
            {
                index = index.saturating_add(1);
                continue;
            }
            if !self.table_internal_node(child) {
                self.collect(
                    child,
                    href,
                    inherited,
                    containing_x,
                    containing_width,
                    items,
                );
                // A zero-height, self-collapsing block leaves a pending
                // margin at the same edge. It cannot consume the trim.
                if inherited.margin_trim.block_start {
                    if self.y == start_y && collapsible_inline_items(items) {
                        self.pending_margin = None;
                    } else {
                        inherited.margin_trim.block_start = false;
                    }
                }
                index = index.saturating_add(1);
                continue;
            }

            let mut group = Vec::new();
            while index < children.len() {
                let candidate = children[index];
                if self.table_internal_node(candidate) {
                    group.push(candidate);
                    index = index.saturating_add(1);
                    continue;
                }

                if self.table_fixup_ignorable(candidate) {
                    let mut next = index.saturating_add(1);
                    while next < children.len() && self.table_fixup_ignorable(children[next]) {
                        next = next.saturating_add(1);
                    }
                    if next < children.len() && self.table_internal_node(children[next]) {
                        index = next;
                        continue;
                    }
                }
                break;
            }

            self.emit(items, inherited, containing_x, containing_width);
            self.anonymous_table(&group, parent, inherited, containing_x, containing_width);
            inherited.margin_trim.block_start = false;
        }
    }

    fn table_internal_node(&self, node: NodeId) -> bool {
        self.table_fixup_display(node)
            .is_some_and(is_table_internal_display)
    }

    fn has_svg_ancestor(&self, id: NodeId) -> bool {
        let mut parent = self.document.node(id).and_then(|node| node.parent);
        while let Some(ancestor) = parent {
            if self
                .document
                .element(ancestor)
                .is_some_and(|element| element.tag_name == "svg")
            {
                return true;
            }
            parent = self.document.node(ancestor).and_then(|node| node.parent);
        }
        false
    }

    fn svg_use_target(&self, reference: &str) -> Option<NodeId> {
        let target_id = reference.strip_prefix('#')?;
        if target_id.is_empty() {
            return None;
        }
        let mut stack = vec![self.document.root()];
        let mut inspected = 0usize;
        while let Some(id) = stack.pop() {
            inspected += 1;
            if inspected > 20_000 {
                return None;
            }
            if self
                .document
                .element(id)
                .is_some_and(|element| attribute(element, "id") == Some(target_id))
            {
                return Some(id);
            }
            stack.extend(self.document.children(id).iter().rev().copied());
        }
        None
    }

    fn collect(
        &mut self,
        id: NodeId,
        href: Option<&'a str>,
        mut inherited: Style,
        containing_x: i32,
        containing_width: i32,
        items: &mut Vec<Item<'a>>,
    ) {
        inherited.inline.boxes = self.inline_boxes.current(inherited.inline.boxes);
        let Some(node) = self.document.node(id) else {
            return;
        };
        match &node.kind {
            NodeKind::Text(text) => {
                let origin = node.parent.and_then(|parent| {
                    let element = self.document.element(parent)?;
                    (self.element_display(parent, &element.tag_name) == Display::Inline)
                        .then_some(parent)
                });
                items.extend(text.chars().map(|ch| {
                    Item::Char(InlineChar {
                        ch,
                        href,
                        origin,
                        style: inherited.inline,
                    })
                }));
            }
            NodeKind::Element(element) => {
                let tag = element.tag_name.as_str();
                let display = self.element_display(id, tag);
                if display == Display::None {
                    return;
                }
                let inside_svg = self.has_svg_ancestor(id);
                // SVG definitions are non-rendering resources. display:contents
                // unboxes nested SVG containers, but an outermost SVG has no
                // SVG painting context once its own box is removed.
                if (inside_svg && tag == "defs")
                    || (inside_svg && tag == "text" && display == Display::Contents)
                    || (!inside_svg && tag == "svg" && display == Display::Contents)
                {
                    return;
                }
                if inside_svg && tag == "use" {
                    let reference =
                        attribute(element, "href").or_else(|| attribute(element, "xlink:href"));
                    if let Some(target) = reference.and_then(|value| self.svg_use_target(value))
                        && self
                            .document
                            .element(target)
                            .is_some_and(|ref_element| ref_element.tag_name == "text")
                    {
                        let children = self.document.children(target).to_vec();
                        self.collect_children(
                            target,
                            &children,
                            href,
                            inherited,
                            (containing_x, containing_width),
                            items,
                        );
                    }
                    return;
                }
                let mut current = self.element_style(id, tag, inherited);
                if inherited.margin_trim.block_start
                    && is_block_level_display(display)
                    && current.float_side == FloatSide::None
                    && !matches!(current.position, Position::Absolute | Position::Fixed)
                {
                    current.margin.top = MarginValue::ZERO;
                }
                current.inline_ancestor_dx = inherited.inline_ancestor_dx;
                current.inline_ancestor_dy = inherited.inline_ancestor_dy;
                if display == Display::Inline && current.position == Position::Relative {
                    let containing_height = self.flow_height_stack.last().copied().flatten();
                    let (dx, dy) =
                        relative_position_offset(current, containing_width, containing_height);
                    current.inline_ancestor_dx = current.inline_ancestor_dx.saturating_add(dx);
                    current.inline_ancestor_dy = current.inline_ancestor_dy.saturating_add(dy);
                }
                let href = if tag == "a" {
                    attribute(element, "href")
                } else {
                    href
                };

                if matches!(current.position, Position::Absolute | Position::Fixed)
                    && display != Display::Contents
                {
                    if display == Display::Inline
                        || self
                            .inline_boxes
                            .positioned_ancestor(inherited.inline.boxes)
                            .is_some()
                    {
                        let marker = self.inline_positioned.len();
                        current.inline.boxes = inherited.inline.boxes;
                        self.inline_positioned.push(InlinePositioned {
                            id,
                            href,
                            style: current,
                            display,
                        });
                        items.push(Item::Positioned(marker, current.inline));
                    } else {
                        self.emit(items, inherited, containing_x, containing_width);
                        self.flush_pending_margin();
                        let static_y = self.y;
                        self.positioned_element(
                            id,
                            href,
                            current,
                            display,
                            (containing_x, static_y, containing_width),
                            None,
                        );
                    }
                    return;
                }

                if display == Display::Inline {
                    current.inline.boxes = if self.is_replaced(id, tag)
                        && (self.images.contains_key(&id)
                            || attribute(element, "alt").is_none_or(str::is_empty))
                    {
                        inherited.inline.boxes
                    } else {
                        resolve_inline_box_style(id, None, current, containing_width)
                            .map(|mut box_style| {
                                if let Some(computed) = self.computed_styles.style_for(id) {
                                    box_style.background_currentcolor =
                                        computed.background_depends_on_currentcolor();
                                    box_style.border_currentcolor =
                                        computed.border_depends_on_currentcolor();
                                }
                                if current.position == Position::Relative {
                                    box_style.paint_key = Some(self.paint_group(id, current));
                                    let (dx, dy) = relative_position_offset(
                                        current,
                                        containing_width,
                                        self.flow_height_stack.last().copied().flatten(),
                                    );
                                    box_style.offset_x = dx;
                                    box_style.offset_y = dy;
                                }
                                self.inline_boxes.push(box_style, inherited.inline.boxes)
                            })
                            .or(inherited.inline.boxes)
                    };
                }

                if current.float_side != FloatSide::None
                    && display != Display::Contents
                    && !self.is_replaced(id, tag)
                {
                    let side = current.float_side;
                    self.emit(items, inherited, containing_x, containing_width);
                    let output_start = self.output_start();
                    let dx = current.inline_ancestor_dx;
                    let dy = current.inline_ancestor_dy;
                    current.inline_ancestor_dx = 0;
                    current.inline_ancestor_dy = 0;
                    let anchor = self.float_inline_anchor;
                    if let Some(ancestor) = self
                        .inline_boxes
                        .positioned_ancestor(inherited.inline.boxes)
                    {
                        self.float_inline_anchor = Some((ancestor, self.positioning_stack.len()));
                    }
                    // A float leaves normal flow and does not split the enclosing
                    // inline. Keep its padding fragment even if it is otherwise empty.
                    let epoch = self.block_epoch;
                    self.float_block(id, href, current, containing_x, containing_width, side);
                    self.block_epoch = epoch;
                    self.float_inline_anchor = anchor;
                    self.translate_outputs_since(output_start, dx, dy);
                    return;
                }

                // Native single-line controls are atomic so CSS width/height
                // and size hints no longer depend on text or synthetic spaces.
                if element.is_dropdown() && !is_block_level_display(display) {
                    let atomic =
                        self.text_input_atomic(id, element, current, containing_width, false);
                    items.push(Item::Atomic(atomic, current.inline, current.vertical_align));
                    return;
                }
                if tag == "input" {
                    let kind = attribute(element, "type").unwrap_or("text");
                    if !element.is_checkable()
                        && !matches!(
                            kind,
                            "text" | "search" | "email" | "url" | "tel" | "password" | "number"
                        )
                    {
                        return;
                    }
                    let atomic =
                        self.text_input_atomic(id, element, current, containing_width, false);
                    items.push(Item::Atomic(atomic, current.inline, current.vertical_align));
                    return;
                }

                // Textarea is an atomic multi-row control. Explicit lines may
                // scroll independently without changing document flow geometry.
                if tag == "textarea" {
                    let atomic = self.textarea_atomic(id, element, current, containing_width);
                    items.push(Item::Atomic(atomic, current.inline, current.vertical_align));
                    return;
                }

                if matches!(display, Display::InlineBlock | Display::InlineGrid)
                    && !self.svg_geometry.contains_key(&id)
                {
                    current.inline.boxes = inherited.inline.boxes;
                    let mut atomic = self.inline_block_atomic(id, current, containing_width);
                    if let Some(href) = href {
                        inherit_atomic_href(&mut atomic, href);
                    }
                    items.push(Item::Atomic(atomic, current.inline, current.vertical_align));
                } else if display == Display::InlineFlex {
                    current.inline.boxes = inherited.inline.boxes;
                    let mut atomic = self.inline_flex_atomic(id, current, containing_width);
                    if let Some(href) = href {
                        inherit_atomic_href(&mut atomic, href);
                    }
                    items.push(Item::Atomic(atomic, current.inline, current.vertical_align));
                } else if display == Display::InlineTable {
                    current.inline.boxes = inherited.inline.boxes;
                    let mut atomic = self.inline_table_atomic(id, current, containing_width);
                    if let Some(href) = href {
                        inherit_atomic_href(&mut atomic, href);
                    }
                    items.push(Item::Atomic(atomic, current.inline, current.vertical_align));
                } else if display == Display::Table {
                    self.emit(items, inherited, containing_x, containing_width);
                    self.table(id, current, containing_x, containing_width);
                } else if self.is_replaced(id, tag) {
                    if is_block_level_display(display) {
                        self.emit(items, inherited, containing_x, containing_width);
                        let image = self.images.get(&id).cloned();
                        if image.is_some() || attribute(element, "alt").is_none_or(str::is_empty) {
                            self.block_image(
                                (id, None),
                                href,
                                current,
                                image.as_ref(),
                                (containing_x, containing_width),
                            );
                            return;
                        }
                        self.block(
                            BlockContent::ImageAlt(id),
                            href,
                            current,
                            containing_x,
                            containing_width,
                        );
                    } else {
                        self.collect_image(id, element, href, current, containing_width, items);
                    }
                } else if tag == "br" {
                    if is_block_level_display(display) {
                        self.emit(items, inherited, containing_x, containing_width);
                        let mut line = vec![Item::Break];
                        self.emit(&mut line, current, containing_x, containing_width);
                    } else {
                        items.push(Item::Break);
                    }
                } else if is_block_level_display(display) || is_table_internal_display(display) {
                    let active_inline = inherited.inline.boxes;
                    if let Some(active_inline) = active_inline {
                        let fragment_has_visible_content = inline_fragment_has_visible_content(
                            items,
                            &self.inline_boxes,
                            active_inline,
                        );
                        let needs_empty_fragment = !fragment_has_visible_content;
                        self.inline_boxes
                            .split(Some(active_inline), fragment_has_visible_content);
                        if needs_empty_fragment
                            && (self.inline_boxes.horizontal(Some(active_inline)) != 0
                                || (self.inline_boxes.is_continuation(active_inline)
                                    && !self
                                        .inline_boxes
                                        .had_visible_content_before(active_inline)
                                    && self
                                        .inline_boxes
                                        .style(active_inline)
                                        .reserves_empty_fragment()))
                        {
                            let mut fragment = inherited.inline;
                            fragment.boxes = Some(active_inline);
                            items.push(Item::EmptyInline(fragment));
                        }
                    }
                    self.emit(items, inherited, containing_x, containing_width);
                    let output_start = self.output_start();
                    let dx = current.inline_ancestor_dx;
                    let dy = current.inline_ancestor_dy;
                    current.inline_ancestor_dx = 0;
                    current.inline_ancestor_dy = 0;
                    self.block(
                        BlockContent::Element(id),
                        href,
                        current,
                        containing_x,
                        containing_width,
                    );
                    self.translate_outputs_since(output_start, dx, dy);
                } else {
                    let initial_len = items.len();
                    let initial_epoch = self.block_epoch;
                    self.collect_generated(
                        id,
                        PseudoElement::Before,
                        href,
                        current,
                        (containing_x, containing_width),
                        items,
                    );
                    self.collect_children(
                        id,
                        self.document.rendered_children(id),
                        href,
                        current,
                        (containing_x, containing_width),
                        items,
                    );
                    self.collect_generated(
                        id,
                        PseudoElement::After,
                        href,
                        current,
                        (containing_x, containing_width),
                        items,
                    );
                    let latest_box = self.inline_boxes.current(current.inline.boxes);
                    if self.block_epoch != initial_epoch
                        && latest_box != current.inline.boxes
                        && latest_box.is_some_and(|box_id| {
                            !inline_fragment_has_visible_content(items, &self.inline_boxes, box_id)
                        })
                        && self.inline_boxes.horizontal(latest_box) != 0
                    {
                        let mut fragment = current.inline;
                        fragment.boxes = latest_box;
                        items.push(Item::EmptyInline(fragment));
                    } else if self.block_epoch == initial_epoch
                        && current.inline.boxes.is_some_and(|box_id| {
                            let box_style = self.inline_boxes.style(box_id);
                            box_style.node == id
                                && box_style.pseudo.is_none()
                                && box_style.reserves_empty_fragment()
                        })
                        && items.get(initial_len..).is_some_and(|collected| {
                            collected.iter().all(|item| matches!(item,
                                Item::Char(ch)
                                    if matches!(ch.ch, ' ' | '\t' | '\n' | '\r' | '\u{c}')
                                        && matches!(ch.style.white_space, WhiteSpace::Normal | WhiteSpace::NoWrap)
                            ))
                        })
                    {
                        items.push(Item::EmptyInline(current.inline));
                    }
                }
            }
            NodeKind::Document => {
                self.collect_children(
                    id,
                    &node.children,
                    href,
                    inherited,
                    (containing_x, containing_width),
                    items,
                );
            }
            NodeKind::Comment(_) | NodeKind::DocumentType(_) => {}
        }
    }

    fn apply_first_letter_style(&self, host: NodeId, items: &mut [Item<'a>]) {
        let Some(pseudo) = self
            .computed_styles
            .pseudo_style_for(host, PseudoElement::FirstLetter)
        else {
            return;
        };

        let Some(start) = items
            .iter()
            .position(|item| matches!(item, Item::Char(ch) if !ch.ch.is_whitespace()))
        else {
            return;
        };

        let mut source = String::new();
        for item in &items[start..] {
            let Item::Char(ch) = item else {
                break;
            };
            source.push(ch.ch);
        }
        let Some(grapheme) = source.graphemes(true).next() else {
            return;
        };
        let mut remaining = grapheme.chars().count();
        let pseudo_inline = computed_style(pseudo.style).inline;
        let properties = pseudo.fragment_properties;

        for item in &mut items[start..] {
            if remaining == 0 {
                break;
            }
            let Item::Char(ch) = item else {
                break;
            };
            let current = ch.style;
            ch.style = InlineStyle {
                font_size: if properties.font_size {
                    pseudo_inline.font_size
                } else {
                    current.font_size
                },
                line_height: if properties.line_height || properties.font_size {
                    pseudo_inline.line_height
                } else {
                    current.line_height
                },
                weight: if properties.font_weight {
                    pseudo_inline.weight
                } else {
                    current.weight
                },
                font_style: if properties.font_style {
                    pseudo_inline.font_style
                } else {
                    current.font_style
                },
                decoration: if properties.text_decoration {
                    pseudo_inline.decoration
                } else {
                    current.decoration
                },
                white_space: if properties.white_space {
                    pseudo_inline.white_space
                } else {
                    current.white_space
                },
                letter_spacing: if properties.letter_spacing {
                    pseudo_inline.letter_spacing
                } else {
                    current.letter_spacing
                },
                word_spacing: if properties.word_spacing {
                    pseudo_inline.word_spacing
                } else {
                    current.word_spacing
                },
                text_transform: if properties.text_transform {
                    pseudo_inline.text_transform
                } else {
                    current.text_transform
                },
                color: if properties.color {
                    pseudo_inline.color
                } else {
                    current.color
                },
                visible: current.visible,
                boxes: current.boxes,
            };
            remaining -= 1;
        }
    }

    fn collect_generated(
        &mut self,
        id: NodeId,
        pseudo: PseudoElement,
        href: Option<&'a str>,
        host_style: Style,
        containing: (i32, i32),
        items: &mut Vec<Item<'a>>,
    ) {
        let (containing_x, containing_width) = containing;
        let Some(generated) = self.computed_styles.pseudo_style_for(id, pseudo) else {
            return;
        };
        if generated.style.display == Display::None {
            return;
        }

        if generated.is_mask_icon() {
            if let Some((atomic, align)) = self.inline_mask_icon(id, pseudo, href, containing_width)
            {
                items.push(Item::Atomic(atomic, host_style.inline, align));
            }
            return;
        }
        let mut style = computed_style(generated.style);
        if generated.replaced_image && is_block_level_display(generated.style.display) {
            let image = self.generated_images.content.get(&(id, pseudo, 0)).cloned();
            self.emit(items, host_style, containing_x, containing_width);
            self.block_image((id, Some(pseudo)), href, style, image.as_ref(), containing);
            return;
        }
        if is_block_level_display(generated.style.display) {
            self.emit(items, host_style, containing_x, containing_width);
            self.block(
                BlockContent::Generated(id, pseudo),
                href,
                style,
                containing_x,
                containing_width,
            );
            return;
        }
        let own_box = resolve_inline_box_style(id, Some(pseudo), style, containing_width);
        let reserves_empty_fragment = own_box.is_some_and(InlineBoxStyle::reserves_empty_fragment);
        style.inline.boxes = own_box
            .map(|box_style| self.inline_boxes.push(box_style, host_style.inline.boxes))
            .or(host_style.inline.boxes);
        if generated.items.is_empty() {
            if reserves_empty_fragment {
                items.push(Item::EmptyInline(style.inline));
            }
            return;
        }
        let initial_len = items.len();
        self.collect_generated_items((id, pseudo), href, style, containing_width, items);
        if items.len() == initial_len && reserves_empty_fragment {
            items.push(Item::EmptyInline(style.inline));
        }
    }

    fn collect_generated_items(
        &self,
        target: (NodeId, PseudoElement),
        href: Option<&'a str>,
        style: Style,
        containing_width: i32,
        items: &mut Vec<Item<'a>>,
    ) {
        let Some(generated) = self.computed_styles.pseudo_style_for(target.0, target.1) else {
            return;
        };
        for (index, item) in generated.items.iter().enumerate() {
            match item {
                op_css::GeneratedContentItem::Text(text) => items.extend(text.chars().map(|ch| {
                    Item::Char(InlineChar {
                        ch,
                        href,
                        origin: None,
                        style: style.inline,
                    })
                })),
                op_css::GeneratedContentItem::Image { .. } => {
                    let image = self
                        .generated_images
                        .content
                        .get(&(target.0, target.1, index));
                    if image.is_some() || generated.replaced_image {
                        let mut image_style = style.inline;
                        let mut own_box = None;
                        let sizing = if generated.replaced_image
                            && generated.style.display == Display::Inline
                        {
                            own_box = resolve_inline_box_style(
                                target.0,
                                Some(target.1),
                                style,
                                containing_width,
                            );
                            if own_box.is_some()
                                && let Some(box_id) = image_style.boxes
                            {
                                image_style.boxes = self.inline_boxes.parent(box_id);
                            }
                            style
                        } else {
                            default_style()
                        };
                        let Some((width, height)) = resolve_image_size(
                            sizing,
                            image.map(|pixels| pixels.intrinsic_size()),
                            own_box,
                            containing_width,
                            containing_width
                                .saturating_sub(self.inline_boxes.horizontal(image_style.boxes)),
                        ) else {
                            continue;
                        };
                        items.push(Item::Image(
                            InlineImage {
                                node: (generated.style.pointer_events
                                    == op_css::PointerEvents::Auto)
                                    .then_some(target.0),
                                width,
                                height,
                                image: image.cloned(),
                                href: href.map(str::to_owned),
                            },
                            image_style,
                            own_box,
                        ));
                    }
                }
            }
        }
    }

    fn collect_image(
        &mut self,
        id: NodeId,
        element: &'a op_dom::ElementData,
        href: Option<&'a str>,
        style: Style,
        available_width: i32,
        items: &mut Vec<Item<'a>>,
    ) {
        let image = self.images.get(&id);
        if image.is_some() || attribute(element, "alt").is_none_or(str::is_empty) {
            let image_style = style.inline;
            let own_box = resolve_inline_box_style(id, None, style, available_width);
            let Some((width, height)) = resolve_image_size(
                style,
                self.image_intrinsic(id),
                own_box,
                available_width,
                available_width.saturating_sub(self.inline_boxes.horizontal(image_style.boxes)),
            ) else {
                return;
            };
            items.push(Item::Image(
                InlineImage {
                    node: Some(id),
                    width,
                    height,
                    image: image.cloned(),
                    href: href.map(str::to_owned),
                },
                image_style,
                own_box,
            ));
        } else {
            if style
                .width
                .is_some_and(|value| resolve_length(value, available_width) == 0)
                || matches!(style.height, Some(LengthPercentage::Px(0.0)))
            {
                return;
            }
            items.extend(
                attribute(element, "alt")
                    .unwrap_or_default()
                    .chars()
                    .map(|ch| {
                        Item::Char(InlineChar {
                            ch,
                            href,
                            origin: None,
                            style: style.inline,
                        })
                    }),
            );
        }
    }

    fn block_image(
        &mut self,
        target: (NodeId, Option<PseudoElement>),
        href: Option<&str>,
        style: Style,
        image: Option<&Arc<RasterImage>>,
        containing: (i32, i32),
    ) {
        self.block_epoch = self.block_epoch.saturating_add(1);
        let (containing_x, containing_width) = containing;
        let box_style = resolve_inline_box_style(target.0, target.1, style, containing_width);
        let left = box_style.map_or(0, InlineBoxStyle::left_extra);
        let right = box_style.map_or(0, InlineBoxStyle::right_extra);
        let top = box_style.map_or(0, InlineBoxStyle::top_extra);
        let bottom = box_style.map_or(0, InlineBoxStyle::bottom_extra);
        let margin_left = resolve_margin(style.margin.left, containing_width);
        let margin_right = resolve_margin(style.margin.right, containing_width);
        let fit_width = containing_width
            .saturating_sub(margin_left.unwrap_or(0))
            .saturating_sub(margin_right.unwrap_or(0));
        let Some((width, height)) = resolve_image_size(
            style,
            if target.1.is_none() {
                self.image_intrinsic(target.0)
            } else {
                image.map(|pixels| pixels.intrinsic_size())
            },
            box_style,
            containing_width,
            fit_width,
        ) else {
            return;
        };
        let outer_width = width.saturating_add(left).saturating_add(right);
        let outer_height = height.saturating_add(top).saturating_add(bottom);
        let remaining = containing_width.saturating_sub(outer_width);
        let used_left = match (margin_left, margin_right) {
            (None, None) => remaining.max(0) / 2,
            (None, Some(right)) => remaining.saturating_sub(right).max(0),
            (Some(left), _) => left,
        };
        self.apply_collapsed_margin(resolve_vertical_margin(style.margin.top, containing_width));
        let x = containing_x.saturating_add(used_left);
        if let Some(box_style) = box_style {
            self.decorations.push(BoxDecoration {
                paint_layer: DecorationPaintLayer::Block,
                paint_key: None,
                x,
                y: self.y,
                width: outer_width,
                height: outer_height,
                background: box_style.background,
                background_image: None,
                border_top: box_style.border_top,
                border_right: box_style.border_right,
                border_bottom: box_style.border_bottom,
                border_left: box_style.border_left,
            });
        }
        if let Some(image) = image {
            self.order.push(LayoutItem::Image(self.images_out.len()));
            let node = target
                .1
                .is_none_or(|pseudo| {
                    self.computed_styles
                        .pseudo_style_for(target.0, pseudo)
                        .is_some_and(|s| s.style.pointer_events == op_css::PointerEvents::Auto)
                })
                .then_some(target.0);
            self.images_out.push(ImageBox {
                node,
                x: x.saturating_add(left),
                y: self.y.saturating_add(top),
                width,
                height,
                image: image.clone(),
                visible: style.inline.visible,
                href: href.map(str::to_owned),
            });
        }
        self.y = self.y.saturating_add(outer_height);
        self.pending_margin = Some(resolve_vertical_margin(
            style.margin.bottom,
            containing_width,
        ));
    }

    fn is_replaced(&self, id: NodeId, tag: &str) -> bool {
        matches!(tag, "img" | "canvas") || (tag == "svg" && self.image_intrinsic(id).is_some())
    }

    fn image_intrinsic(&self, id: NodeId) -> Option<op_image::IntrinsicSize> {
        self.images
            .get(&id)
            .map(|pixels| pixels.intrinsic_size())
            .or_else(|| {
                let svg = self.svg_geometry.get(&id)?;
                Some(op_image::IntrinsicSize {
                    width: None,
                    height: None,
                    ratio: Some(svg.ratio),
                })
            })
    }

    fn element_display(&self, id: NodeId, tag: &str) -> Display {
        self.computed_styles.style_for(id).map_or_else(
            || {
                if self
                    .document
                    .element(id)
                    .is_some_and(|e| attribute(e, "hidden").is_some())
                {
                    Display::None
                } else {
                    fallback_display(tag)
                }
            },
            |style| style.display,
        )
    }

    fn element_style(&self, id: NodeId, tag: &str, inherited: Style) -> Style {
        let mut style = self
            .computed_styles
            .style_for(id)
            .copied()
            .map(computed_style)
            .unwrap_or_else(|| fallback_style(tag, inherited));
        if tag == "svg"
            && let Some(svg) = self.svg_geometry.get(&id)
        {
            style.width = style.width.or(svg.width);
            style.height = style.height.or(svg.height);
        }
        style
    }
}

struct SvgGeometry {
    width: Option<LengthPercentage>,
    height: Option<LengthPercentage>,
    ratio: (u32, u32),
}

// Empty SVGs and static shapes still occupy a replaced box when rasterization
// is unavailable. Leave text, use references and other subtrees to normal flow.
fn static_svg_geometry(
    document: &Document,
    node: NodeId,
    element: &op_dom::ElementData,
) -> Option<SvgGeometry> {
    let view_box = attribute(element, "viewbox").or_else(|| attribute(element, "viewBox"))?;
    if view_box.len() > 128 {
        return None;
    }
    let mut fields = view_box
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|s| !s.is_empty());
    let mut number = || fields.next()?.parse::<f64>().ok().filter(|v| v.is_finite());
    let (_x, _y, width, height) = (number()?, number()?, number()?, number()?);
    if width <= 0.0 || height <= 0.0 || fields.next().is_some() {
        return None;
    }
    fn static_children(doc: &Document, id: NodeId, depth: usize) -> bool {
        depth > 0
            && doc
                .children(id)
                .iter()
                .all(|&child| match doc.node(child).map(|n| &n.kind) {
                    Some(NodeKind::Text(s)) => s.trim().is_empty(),
                    Some(NodeKind::Comment(_)) => true,
                    Some(NodeKind::Element(shape))
                        if matches!(
                            shape.tag_name.as_str(),
                            "g" | "rect"
                                | "path"
                                | "line"
                                | "ellipse"
                                | "circle"
                                | "polygon"
                                | "polyline"
                        ) =>
                    {
                        static_children(doc, child, depth - 1)
                    }
                    _ => false,
                })
    }
    if !static_children(document, node, 8) {
        return None;
    }
    let dimension = |name| {
        let raw = attribute(element, name)?.trim();
        let value = raw
            .strip_suffix('%')
            .or_else(|| raw.strip_suffix("px"))
            .unwrap_or(raw)
            .parse::<f32>()
            .ok()?;
        (value.is_finite() && value >= 0.0).then(|| {
            if raw.ends_with('%') {
                LengthPercentage::Percent(value / 100.0)
            } else {
                LengthPercentage::Px(value)
            }
        })
    };
    let scale = |v: f64| (v * 10_000.0).round().clamp(1.0, f64::from(u32::MAX)) as u32;
    Some(SvgGeometry {
        width: dimension("width"),
        height: dimension("height"),
        ratio: (scale(width), scale(height)),
    })
}

fn resolve_image_size(
    style: Style,
    intrinsic: Option<op_image::IntrinsicSize>,
    box_style: Option<InlineBoxStyle>,
    available_width: i32,
    fit_width: i32,
) -> Option<(i32, i32)> {
    let horizontal_extras = box_style.map_or(0, |value| {
        value.left_extra().saturating_add(value.right_extra())
    });
    let vertical_extras = box_style.map_or(0, |value| {
        value.top_extra().saturating_add(value.bottom_extra())
    });
    let width_value =
        |value| size_to_content_width(value, style.box_sizing, available_width, horizontal_extras);
    let height_value = |value| match value {
        LengthPercentage::Px(_) => Some(size_to_content_width(
            value,
            style.box_sizing,
            0,
            vertical_extras,
        )),
        LengthPercentage::Percent(_) | LengthPercentage::Calc { .. } => None,
    };
    let (width, height) = super::replaced::dimensions(
        intrinsic,
        style.width.map(width_value),
        style.height.and_then(height_value),
        (
            width_value(style.min_width),
            style.max_width.map(width_value),
        ),
        (
            height_value(style.min_height).unwrap_or(0),
            style.max_height.and_then(height_value),
        ),
    );
    let missing = intrinsic.is_none();
    if (!missing && (width == 0 || height == 0))
        || (missing && width == 0 && height == 0 && horizontal_extras == 0 && vertical_extras == 0)
    {
        return None;
    }
    let (mut width, mut height) = (width as u32, height as u32);
    let available_width = fit_width.saturating_sub(horizontal_extras).max(1) as u32;
    let preserves_ratio = intrinsic.is_some_and(|size| size.ratio.is_some());
    if preserves_ratio && width > available_width {
        height = (u64::from(height) * u64::from(available_width) / u64::from(width))
            .max(u64::from(height > 0)) as u32;
        width = available_width;
    }
    if height > op_image::MAX_DIMENSION {
        width = (u64::from(width) * u64::from(op_image::MAX_DIMENSION) / u64::from(height))
            .max(u64::from(width > 0)) as u32;
        height = op_image::MAX_DIMENSION;
    }
    Some((width as i32, height as i32))
}

fn resolve_inline_box_style(
    node: NodeId,
    pseudo: Option<PseudoElement>,
    style: Style,
    containing_width: i32,
) -> Option<InlineBoxStyle> {
    let margin_right = resolve_margin(style.margin.right, containing_width).unwrap_or(0);
    let margin_left = resolve_margin(style.margin.left, containing_width).unwrap_or(0);
    let padding_top = resolve_length(style.padding.top, containing_width).max(0);
    let padding_right = resolve_length(style.padding.right, containing_width).max(0);
    let padding_bottom = resolve_length(style.padding.bottom, containing_width).max(0);
    let padding_left = resolve_length(style.padding.left, containing_width).max(0);
    let border = resolve_border_edges(style.border);
    let visible = style.background.alpha > 0
        || margin_right != 0
        || margin_left != 0
        || padding_top > 0
        || padding_right > 0
        || padding_bottom > 0
        || padding_left > 0
        || border.top.width > 0
        || border.right.width > 0
        || border.bottom.width > 0
        || border.left.width > 0;
    (visible || (pseudo.is_none() && style.position == Position::Relative)).then_some(
        InlineBoxStyle {
            node,
            pseudo,
            direction: style.direction,
            font_size: style.inline.font_size,
            weight: style.inline.weight,
            font_style: style.inline.font_style,
            positioned: pseudo.is_none() && style.position == Position::Relative,
            paint_key: None,
            offset_x: 0,
            offset_y: 0,
            margin_right,
            margin_left,
            padding_top,
            padding_right,
            padding_bottom,
            padding_left,
            background: style.background,
            inherited_color: style.inline.color,
            background_currentcolor: false,
            border_currentcolor: [false; 4],
            border_top: DecorationBorder {
                width: border.top.width,
                color: border.top.color,
            },
            border_right: DecorationBorder {
                width: border.right.width,
                color: border.right.color,
            },
            border_bottom: DecorationBorder {
                width: border.bottom.width,
                color: border.bottom.color,
            },
            border_left: DecorationBorder {
                width: border.left.width,
                color: border.left.color,
            },
        },
    )
}

fn table_span(element: &op_dom::ElementData, name: &str, default: usize, maximum: usize) -> usize {
    element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
        .and_then(|attribute| attribute.value.trim().parse::<usize>().ok())
        .map(|value| value.min(maximum))
        .unwrap_or(default)
}

fn apply_fixed_column_length(
    widths: &mut [Option<i32>],
    cursor: &mut usize,
    span: usize,
    hint: Option<LengthPercentage>,
    basis: i32,
    divide_across_span: bool,
) {
    let divisor = if divide_across_span {
        i32::try_from(span).unwrap_or(i32::MAX).max(1)
    } else {
        1
    };
    let resolved = hint.map(|value| resolve_length(value, basis).max(1) / divisor);
    for _ in 0..span {
        if let Some(slot) = widths.get_mut(*cursor)
            && slot.is_none()
            && let Some(value) = resolved
        {
            *slot = Some(value.max(1));
        }
        *cursor = cursor.saturating_add(1);
    }
}

fn horizontal_box_extras(style: Style, basis: i32) -> i32 {
    let padding_left = resolve_length(style.padding.left, basis).max(0);
    let padding_right = resolve_length(style.padding.right, basis).max(0);
    let border = resolve_border_edges(style.border);
    padding_left
        .saturating_add(padding_right)
        .saturating_add(border.left.width)
        .saturating_add(border.right.width)
}

fn intrinsic_flex_outer_widths(style: Style, row: bool, min: i32, max: i32) -> (i32, i32) {
    let extras = horizontal_box_extras(style, 0);
    let margins = resolve_margin(style.margin.left, 0)
        .unwrap_or(0)
        .saturating_add(resolve_margin(style.margin.right, 0).unwrap_or(0));
    let fixed = |value| match value {
        LengthPercentage::Px(_) => Some(size_to_content_width(value, style.box_sizing, 0, extras)),
        LengthPercentage::Percent(_) | LengthPercentage::Calc { .. } => None,
    };
    let width = style.width.and_then(fixed);
    let lower = fixed(style.min_width).unwrap_or(0);
    let upper = style
        .max_width
        .and_then(fixed)
        .unwrap_or(i32::MAX)
        .max(lower);
    let outer = |content: i32| {
        content
            .clamp(lower, upper)
            .saturating_add(extras)
            .max(1)
            .saturating_add(margins)
            .max(0)
    };
    let basis = if row {
        style.flex_basis.and_then(fixed)
    } else {
        None
    };
    let minimum = if row {
        min.min(width.unwrap_or(i32::MAX))
    } else {
        width.unwrap_or(min)
    };
    let preferred = outer(basis.or(width).unwrap_or(max).max(minimum));
    if row && style.flex_shrink == 0.0 {
        (preferred, preferred)
    } else {
        (outer(minimum), preferred)
    }
}

fn fixed_cell_border_box_width(style: Style, width: LengthPercentage, basis: i32) -> i32 {
    let extras = horizontal_box_extras(style, basis);
    let resolved = resolve_length(width, basis).max(0);
    match style.box_sizing {
        BoxSizing::ContentBox => resolved.saturating_add(extras),
        BoxSizing::BorderBox => resolved.max(extras),
    }
    .max(1)
}

fn apply_fixed_span_width(
    widths: &mut [Option<i32>],
    start: usize,
    span: usize,
    required_width: i32,
    spacing: i32,
) {
    let end = start.saturating_add(span).min(widths.len());
    if start >= end {
        return;
    }

    let range = &mut widths[start..end];
    let known = range
        .iter()
        .filter_map(|width| *width)
        .fold(0i32, i32::saturating_add);
    let unresolved = range.iter().filter(|width| width.is_none()).count();
    if unresolved == 0 {
        return;
    }

    let internal_spacing = spacing.saturating_mul(range.len().saturating_sub(1) as i32);
    let remaining = required_width
        .saturating_sub(internal_spacing)
        .saturating_sub(known)
        .max(unresolved as i32);
    let each = remaining / unresolved as i32;
    let mut remainder = remaining % unresolved as i32;
    for width in range {
        if width.is_some() {
            continue;
        }
        let extra = i32::from(remainder > 0);
        remainder = remainder.saturating_sub(extra);
        *width = Some(each.saturating_add(extra).max(1));
    }
}

fn resolve_fixed_track_widths(widths: Vec<Option<i32>>, usable: i32) -> Vec<i32> {
    if widths.is_empty() {
        return Vec::new();
    }

    let columns = widths.len();
    let minimum_usable = usable.max(columns as i32);
    let known_sum = widths
        .iter()
        .filter_map(|width| *width)
        .fold(0i32, i32::saturating_add);
    let unresolved = widths.iter().filter(|width| width.is_none()).count();

    if unresolved > 0 && known_sum < minimum_usable {
        let remaining = minimum_usable.saturating_sub(known_sum);
        let each = remaining / unresolved as i32;
        let mut remainder = remaining % unresolved as i32;
        return widths
            .into_iter()
            .map(|width| {
                width.unwrap_or_else(|| {
                    let extra = i32::from(remainder > 0);
                    remainder = remainder.saturating_sub(extra);
                    each.saturating_add(extra).max(1)
                })
            })
            .collect();
    }

    let mut resolved: Vec<i32> = widths
        .into_iter()
        .map(|width| width.unwrap_or(1).max(1))
        .collect();
    let current = resolved.iter().copied().fold(0i32, i32::saturating_add);
    if current < minimum_usable {
        let weights = resolved.clone();
        distribute_table_width(
            &mut resolved,
            &weights,
            minimum_usable.saturating_sub(current),
        );
    } else if current > minimum_usable {
        let mut squeezed = vec![1; columns];
        let weights: Vec<i32> = resolved
            .iter()
            .map(|width| width.saturating_sub(1).max(0))
            .collect();
        distribute_table_width(
            &mut squeezed,
            &weights,
            minimum_usable.saturating_sub(columns as i32),
        );
        resolved = squeezed;
    }
    resolved
}

fn apply_column_length_hint(
    columns: &mut [TableColumnIntrinsic],
    cursor: &mut usize,
    span: usize,
    hint: Option<LengthPercentage>,
    basis: i32,
    divide_across_span: bool,
) {
    let divisor = if divide_across_span {
        i32::try_from(span).unwrap_or(i32::MAX).max(1) as f32
    } else {
        1.0
    };

    for _ in 0..span {
        if let Some(column) = columns.get_mut(*cursor)
            && let Some(hint) = hint
        {
            match hint {
                LengthPercentage::Px(value) => {
                    let hint = bounded_round(value / divisor).max(1);
                    column.min = column.min.max(hint);
                    column.max = column.max.max(hint).max(column.min);
                }
                LengthPercentage::Calc { .. } => {
                    let hint = bounded_round(resolve_length(hint, basis) as f32 / divisor).max(1);
                    column.max = column.max.max(hint).max(column.min);
                }
                LengthPercentage::Percent(value) => {
                    let percent = (value / divisor).max(0.0);
                    column.percent = column.percent.max(percent);
                    let resolved = bounded_round(percent * basis.max(0) as f32).max(1);
                    column.max = column.max.max(resolved).max(column.min);
                }
            }
        }
        *cursor = cursor.saturating_add(1);
    }
}

fn grow_percent_span(columns: &mut [TableColumnIntrinsic], required: f32) {
    if columns.is_empty() || required <= 0.0 {
        return;
    }
    let current: f32 = columns.iter().map(|column| column.percent.max(0.0)).sum();
    let deficit = (required - current).max(0.0);
    if deficit <= f32::EPSILON {
        return;
    }
    let each = deficit / columns.len() as f32;
    for column in columns {
        column.percent = (column.percent + each).max(0.0);
    }
}

fn grow_intrinsic_span(columns: &mut [TableColumnIntrinsic], required_min: i32, required_max: i32) {
    if columns.is_empty() {
        return;
    }

    let current_min = columns
        .iter()
        .map(|column| column.min)
        .fold(0i32, i32::saturating_add);
    let min_deficit = required_min.saturating_sub(current_min).max(0);
    distribute_intrinsic_deficit(columns, min_deficit, true);

    for column in columns.iter_mut() {
        column.max = column.max.max(column.min);
    }

    let current_max = columns
        .iter()
        .map(|column| column.max)
        .fold(0i32, i32::saturating_add);
    let max_deficit = required_max
        .max(required_min)
        .saturating_sub(current_max)
        .max(0);
    distribute_intrinsic_deficit(columns, max_deficit, false);
}

fn distribute_intrinsic_deficit(columns: &mut [TableColumnIntrinsic], amount: i32, minimum: bool) {
    if columns.is_empty() || amount <= 0 {
        return;
    }

    let count = i32::try_from(columns.len()).unwrap_or(i32::MAX).max(1);
    let each = amount / count;
    let mut remainder = amount % count;
    for column in columns {
        let extra = each.saturating_add(i32::from(remainder > 0));
        remainder = remainder.saturating_sub(1).max(0);
        if minimum {
            column.min = column.min.saturating_add(extra);
            column.max = column.max.max(column.min);
        } else {
            column.max = column.max.saturating_add(extra).max(column.min);
        }
    }
}

fn collapse_intrinsic_whitespace(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut pending_space = false;
    for ch in text.chars() {
        if matches!(ch, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
            pending_space = !output.is_empty();
            continue;
        }
        if pending_space {
            output.push(' ');
            pending_space = false;
        }
        output.push(ch);
    }
    output
}

fn transform_intrinsic_text(text: &str, transform: TextTransform) -> String {
    let mut output = String::new();
    let mut capitalize_next = true;
    for ch in text.chars() {
        match transform {
            TextTransform::None => output.push(ch),
            TextTransform::Uppercase => output.extend(ch.to_uppercase()),
            TextTransform::Lowercase => output.extend(ch.to_lowercase()),
            TextTransform::Capitalize if capitalize_next && ch.is_alphabetic() => {
                output.extend(ch.to_uppercase());
            }
            TextTransform::Capitalize => output.push(ch),
        }
        capitalize_next = ch.is_whitespace();
    }
    output
}

fn measure_intrinsic_text_run(
    measurer: &mut dyn TextMeasurer,
    text: &str,
    style: InlineStyle,
) -> i32 {
    if text.is_empty() {
        return 0;
    }

    let text = transform_intrinsic_text(text, style.text_transform);
    let base = measurer
        .measure(&text, style.font_size, style.weight, style.font_style)
        .width;
    let gaps = text.chars().count().saturating_sub(1) as i32;
    let spaces = text.chars().filter(|ch| *ch == ' ').count() as i32;
    base.saturating_add(style.letter_spacing.saturating_mul(gaps))
        .saturating_add(style.word_spacing.saturating_mul(spaces))
        .max(0)
}

fn append_atomic(target: &mut InlineAtomic, mut child: InlineAtomic, x: i32, y: i32) {
    child.translate(x, y);
    target.overflow.append(
        child.overflow,
        target.decorations.len(),
        target.text_boxes.len(),
        target.image_boxes.len(),
        target.hit_regions.len(),
    );
    let text_offset = target.text_boxes.len();
    let image_offset = target.image_boxes.len();
    target.order.extend(
        child
            .order
            .into_iter()
            .map(|item| item.offset(text_offset, image_offset)),
    );
    target.decorations.extend(child.decorations);
    target.text_boxes.extend(child.text_boxes);
    target.image_boxes.extend(child.image_boxes);
    target.hit_regions.extend(child.hit_regions);
}

fn inherit_atomic_href(atomic: &mut InlineAtomic, href: &str) {
    for text in &mut atomic.text_boxes {
        if text.links.is_empty() && !text.text.is_empty() {
            text.links.push(LinkSpan {
                start: 0,
                end: text.text.len(),
                href: href.to_owned(),
            });
        }
    }
    for image in &mut atomic.image_boxes {
        if image.href.is_none() {
            image.href = Some(href.to_owned());
        }
    }
}

fn table_horizontal_extras(style: Style, basis: i32) -> i32 {
    let border = resolve_border_edges(style.border);
    resolve_length(style.padding.left, basis)
        .max(0)
        .saturating_add(resolve_length(style.padding.right, basis).max(0))
        .saturating_add(border.left.width)
        .saturating_add(border.right.width)
}

fn used_table_spacing(style: Style) -> (i32, i32) {
    if style.border_collapse == BorderCollapse::Collapse {
        return (0, 0);
    }

    (
        style
            .border_spacing
            .horizontal_px
            .round()
            .clamp(0.0, 1_000_000.0) as i32,
        style
            .border_spacing
            .vertical_px
            .round()
            .clamp(0.0, 1_000_000.0) as i32,
    )
}

fn table_column_widths(
    content_width: i32,
    intrinsic: &[TableColumnIntrinsic],
    spacing: i32,
) -> Vec<i32> {
    if intrinsic.is_empty() {
        return Vec::new();
    }

    let columns = intrinsic.len();
    let total_spacing = spacing.saturating_mul(columns.saturating_add(1) as i32);
    let usable = content_width
        .saturating_sub(total_spacing)
        .max(columns as i32);

    let minimums: Vec<i32> = intrinsic
        .iter()
        .map(|column| {
            let percentage = bounded_round(column.percent.max(0.0) * usable as f32).max(0);
            column.min.max(percentage).max(1)
        })
        .collect();
    let min_sum = minimums.iter().copied().fold(0i32, i32::saturating_add);

    if usable <= min_sum {
        let mut widths = vec![1; columns];
        let weights: Vec<i32> = minimums
            .iter()
            .map(|width| width.saturating_sub(1).max(0))
            .collect();
        distribute_table_width(&mut widths, &weights, usable.saturating_sub(columns as i32));
        return widths;
    }

    let preferred: Vec<i32> = intrinsic
        .iter()
        .zip(&minimums)
        .map(|(column, minimum)| column.max.max(*minimum).max(1))
        .collect();
    let preferred_sum = preferred.iter().copied().fold(0i32, i32::saturating_add);

    if usable < preferred_sum {
        let mut widths = minimums;
        let weights: Vec<i32> = preferred
            .iter()
            .zip(&widths)
            .map(|(preferred, minimum)| preferred.saturating_sub(*minimum).max(0))
            .collect();
        distribute_table_width(&mut widths, &weights, usable.saturating_sub(min_sum));
        return widths;
    }

    let mut widths = preferred;
    let has_auto_columns = intrinsic.iter().any(|column| column.percent <= 0.0);
    let weights: Vec<i32> = widths
        .iter()
        .zip(intrinsic)
        .map(|(width, column)| {
            if has_auto_columns && column.percent > 0.0 {
                0
            } else {
                (*width).max(1)
            }
        })
        .collect();
    distribute_table_width(&mut widths, &weights, usable.saturating_sub(preferred_sum));
    widths
}

fn distribute_table_width(widths: &mut [i32], weights: &[i32], amount: i32) {
    if widths.is_empty() || amount <= 0 {
        return;
    }

    let weight_sum: i64 = weights
        .iter()
        .map(|weight| i64::from((*weight).max(0)))
        .sum();
    let even = weight_sum == 0;
    let denominator = if even {
        widths.len() as i64
    } else {
        weight_sum
    }
    .max(1);

    let mut assigned = 0i32;
    for (index, width) in widths.iter_mut().enumerate() {
        let weight = if even {
            1i64
        } else {
            i64::from(weights.get(index).copied().unwrap_or(0).max(0))
        };
        let extra =
            ((i64::from(amount) * weight) / denominator).clamp(0, i64::from(i32::MAX)) as i32;
        *width = width.saturating_add(extra);
        assigned = assigned.saturating_add(extra);
    }

    let mut remainder = amount.saturating_sub(assigned);
    let mut index = 0usize;
    while remainder > 0 && !widths.is_empty() {
        widths[index] = widths[index].saturating_add(1);
        remainder -= 1;
        index = (index + 1) % widths.len();
    }
}

fn table_column_offsets(content_x: i32, widths: &[i32], spacing: i32) -> Vec<i32> {
    let mut offsets = Vec::with_capacity(widths.len());
    let mut x = content_x.saturating_add(spacing);
    for width in widths {
        offsets.push(x);
        x = x.saturating_add(*width).saturating_add(spacing);
    }
    offsets
}

fn table_cell_slot_width(widths: &[i32], column: usize, colspan: usize, spacing: i32) -> i32 {
    let end = column.saturating_add(colspan).min(widths.len());
    widths[column.min(widths.len())..end]
        .iter()
        .copied()
        .fold(0i32, i32::saturating_add)
        .saturating_add(spacing.saturating_mul(end.saturating_sub(column + 1) as i32))
        .max(1)
}

// Auto margins on flex items are zero during sizing and only absorb
// remaining line space after flexible lengths have been resolved.
fn flex_item_zero_auto_margins(mut style: Style) -> Style {
    if style.margin.left == MarginValue::Auto {
        style.margin.left = MarginValue::ZERO;
    }
    if style.margin.right == MarginValue::Auto {
        style.margin.right = MarginValue::ZERO;
    }
    style
}

fn resolve_block_horizontal(style: Style, containing_width: i32) -> UsedBlockHorizontal {
    let containing_width = containing_width.max(1);
    let padding = Edges {
        top: resolve_length(style.padding.top, containing_width).max(0),
        right: resolve_length(style.padding.right, containing_width).max(0),
        bottom: resolve_length(style.padding.bottom, containing_width).max(0),
        left: resolve_length(style.padding.left, containing_width).max(0),
    };
    let border = resolve_border_edges(style.border);
    let horizontal_extras = padding
        .left
        .saturating_add(padding.right)
        .saturating_add(border.left.width)
        .saturating_add(border.right.width);

    let margin_left = resolve_margin(style.margin.left, containing_width);
    let margin_right = resolve_margin(style.margin.right, containing_width);
    let specified_width = style.width.map(|value| {
        size_to_content_width(value, style.box_sizing, containing_width, horizontal_extras)
    });

    let mut content_width = specified_width.unwrap_or_else(|| {
        containing_width
            .saturating_sub(margin_left.unwrap_or(0))
            .saturating_sub(margin_right.unwrap_or(0))
            .saturating_sub(horizontal_extras)
    });
    let min_width = size_to_content_width(
        style.min_width,
        style.box_sizing,
        containing_width,
        horizontal_extras,
    );
    content_width = content_width.max(min_width);
    if let Some(max_width) = style.max_width {
        let max_width = size_to_content_width(
            max_width,
            style.box_sizing,
            containing_width,
            horizontal_extras,
        );
        content_width = content_width.min(max_width.max(0));
    }
    content_width = content_width.max(0);

    let border_width = content_width.saturating_add(horizontal_extras).max(1);
    let (margin_left, margin_right) = if specified_width.is_none() {
        (margin_left.unwrap_or(0), margin_right.unwrap_or(0))
    } else {
        distribute_auto_margins(
            margin_left,
            margin_right,
            containing_width.saturating_sub(border_width),
        )
    };

    UsedBlockHorizontal {
        margin_left,
        margin_right,
        padding,
        border,
        content_width,
        border_width,
    }
}

fn distribute_auto_margins(
    left: Option<i32>,
    right: Option<i32>,
    available_for_margins: i32,
) -> (i32, i32) {
    match (left, right) {
        (None, None) => {
            let left = available_for_margins / 2;
            (left, available_for_margins - left)
        }
        (None, Some(right)) => (available_for_margins.saturating_sub(right), right),
        (Some(left), None) => (left, available_for_margins.saturating_sub(left)),
        (Some(left), Some(right)) => (left, right),
    }
}

fn resolve_margin(value: MarginValue, basis: i32) -> Option<i32> {
    match value {
        MarginValue::Auto => None,
        MarginValue::Length(value) => Some(resolve_length(value, basis)),
    }
}

fn resolve_vertical_margin(value: MarginValue, basis: i32) -> i32 {
    resolve_margin(value, basis).unwrap_or(0)
}

fn resolve_length(value: LengthPercentage, basis: i32) -> i32 {
    match value {
        LengthPercentage::Px(value) => bounded_round(value),
        LengthPercentage::Percent(value) => bounded_round(value * basis as f32),
        LengthPercentage::Calc { px, percent } => bounded_round(px + percent * basis as f32),
    }
}

fn resolve_position_inset(value: LengthPercentage, basis: Option<i32>) -> Option<i32> {
    match value {
        LengthPercentage::Px(value) => Some(bounded_round(value)),
        LengthPercentage::Percent(_) | LengthPercentage::Calc { .. } => {
            basis.map(|basis| resolve_length(value, basis))
        }
    }
}

fn relative_position_offset(
    style: Style,
    containing_width: i32,
    containing_height: Option<i32>,
) -> (i32, i32) {
    let dx = if let Some(left) = style.inset.left {
        resolve_length(left, containing_width)
    } else if let Some(right) = style.inset.right {
        -resolve_length(right, containing_width)
    } else {
        0
    };
    let dy = if let Some(top) = style
        .inset
        .top
        .and_then(|value| resolve_position_inset(value, containing_height))
    {
        top
    } else if let Some(bottom) = style
        .inset
        .bottom
        .and_then(|value| resolve_position_inset(value, containing_height))
    {
        -bottom
    } else {
        0
    };
    (dx, dy)
}

fn bounded_round(value: f32) -> i32 {
    value.round().clamp(-1_000_000.0, 1_000_000.0) as i32
}

pub(super) fn collapse_margins(first: i32, second: i32) -> i32 {
    let positive = first.max(second).max(0);
    let negative = first.min(second).min(0);
    positive.saturating_add(negative)
}

fn size_to_content_width(
    value: LengthPercentage,
    box_sizing: BoxSizing,
    basis: i32,
    horizontal_extras: i32,
) -> i32 {
    let resolved = resolve_length(value, basis).max(0);
    match box_sizing {
        BoxSizing::ContentBox => resolved,
        BoxSizing::BorderBox => resolved.saturating_sub(horizontal_extras).max(0),
    }
}

fn stretch_auto_positioned_width(style: &mut Style, basis: i32, left: i32, right: i32) {
    if style.width.is_some() {
        return;
    }
    let margin_left = resolve_margin(style.margin.left, basis).unwrap_or(0);
    let margin_right = resolve_margin(style.margin.right, basis).unwrap_or(0);
    if matches!(style.margin.left, MarginValue::Auto) {
        style.margin.left = MarginValue::Length(LengthPercentage::ZERO);
    }
    if matches!(style.margin.right, MarginValue::Auto) {
        style.margin.right = MarginValue::Length(LengthPercentage::ZERO);
    }
    let padding = Edges {
        top: resolve_length(style.padding.top, basis).max(0),
        right: resolve_length(style.padding.right, basis).max(0),
        bottom: resolve_length(style.padding.bottom, basis).max(0),
        left: resolve_length(style.padding.left, basis).max(0),
    };
    let border = resolve_border_edges(style.border);
    let horizontal_extras = padding
        .left
        .saturating_add(padding.right)
        .saturating_add(border.left.width)
        .saturating_add(border.right.width);
    let border_width = basis
        .saturating_sub(left)
        .saturating_sub(right)
        .saturating_sub(margin_left)
        .saturating_sub(margin_right)
        .max(0);
    let property_width = match style.box_sizing {
        BoxSizing::ContentBox => border_width.saturating_sub(horizontal_extras).max(0),
        BoxSizing::BorderBox => border_width,
    };
    style.width = Some(LengthPercentage::Px(property_width as f32));
}

fn stretch_auto_positioned_height(
    style: &mut Style,
    width_basis: i32,
    height_basis: i32,
    top: i32,
    bottom: i32,
) {
    if style.height.is_some() {
        return;
    }
    let margin_top = resolve_vertical_margin(style.margin.top, width_basis);
    let margin_bottom = resolve_vertical_margin(style.margin.bottom, width_basis);
    let padding_top = resolve_length(style.padding.top, width_basis).max(0);
    let padding_bottom = resolve_length(style.padding.bottom, width_basis).max(0);
    let border = resolve_border_edges(style.border);
    let vertical_extras = padding_top
        .saturating_add(padding_bottom)
        .saturating_add(border.top.width)
        .saturating_add(border.bottom.width);
    let border_height = height_basis
        .saturating_sub(top)
        .saturating_sub(bottom)
        .saturating_sub(margin_top)
        .saturating_sub(margin_bottom)
        .max(0);
    let property_height = match style.box_sizing {
        BoxSizing::ContentBox => border_height.saturating_sub(vertical_extras).max(0),
        BoxSizing::BorderBox => border_height,
    };
    style.height = Some(LengthPercentage::Px(property_height as f32));
}

fn empty_used_border_side() -> UsedBorderSide {
    UsedBorderSide {
        width: 0,
        color: TextColor {
            red: 0,
            green: 0,
            blue: 0,
            alpha: 0,
        },
    }
}

fn choose_collapsed_border(current: &mut UsedBorderSide, candidate: UsedBorderSide) {
    if candidate.width > current.width
        || (candidate.width == current.width
            && candidate.width > 0
            && current.color.alpha == 0
            && candidate.color.alpha > 0)
    {
        *current = candidate;
    }
}

fn resolve_border_edges(border: BorderEdges) -> UsedBorderEdges {
    UsedBorderEdges {
        top: resolve_border_side(border.top),
        right: resolve_border_side(border.right),
        bottom: resolve_border_side(border.bottom),
        left: resolve_border_side(border.left),
    }
}

fn resolve_border_side(border: op_css::ComputedBorder) -> UsedBorderSide {
    UsedBorderSide {
        width: if border.style == BorderStyle::Solid {
            bounded_round(border.width_px).clamp(0, 4096)
        } else {
            0
        },
        color: border.color.into(),
    }
}

fn resolve_block_content_height(
    style: Style,
    natural_height: i32,
    padding_top: i32,
    padding_bottom: i32,
    border: UsedBorderEdges,
    containing_height: Option<i32>,
) -> i32 {
    ContentHeight::resolve(
        style,
        containing_height,
        padding_top,
        padding_bottom,
        border,
    )
    .used(natural_height)
}

/// Keep an explicit content height separate from bounds on automatic height.
/// A minimum or maximum alone does not resolve percentage descendants.
#[derive(Clone, Copy)]
struct ContentHeight {
    definite: Option<i32>,
    minimum: i32,
    maximum: i32,
}

impl ContentHeight {
    fn resolve(
        style: Style,
        containing_height: Option<i32>,
        padding_top: i32,
        padding_bottom: i32,
        border: UsedBorderEdges,
    ) -> Self {
        let vertical_extras = padding_top
            .saturating_add(padding_bottom)
            .saturating_add(border.top.width)
            .saturating_add(border.bottom.width);
        let to_content = |value| {
            size_to_content_height(value, style.box_sizing, containing_height, vertical_extras)
        };
        let minimum = to_content(style.min_height).unwrap_or(0);
        let maximum = style
            .max_height
            .and_then(to_content)
            .unwrap_or(i32::MAX)
            .max(minimum);
        let definite = style
            .height
            .and_then(to_content)
            .map(|height| height.clamp(minimum, maximum));
        Self {
            definite,
            minimum,
            maximum,
        }
    }

    fn used(self, natural: i32) -> i32 {
        self.definite
            .unwrap_or_else(|| natural.clamp(self.minimum, self.maximum))
    }
}

fn size_to_content_height(
    value: LengthPercentage,
    box_sizing: BoxSizing,
    basis: Option<i32>,
    vertical_extras: i32,
) -> Option<i32> {
    let resolved = resolve_position_inset(value, basis)?.max(0);
    Some(match box_sizing {
        BoxSizing::ContentBox => resolved,
        BoxSizing::BorderBox => resolved.saturating_sub(vertical_extras).max(0),
    })
}

fn computed_style(style: ComputedStyle) -> Style {
    let font_size = style.font_size_px.round().clamp(1.0, 4096.0) as i32;
    let hidden = style.visibility == Visibility::Hidden;
    let mut text_color: TextColor = style.color.into();
    let mut background: TextColor = style.background_color.into();
    let mut border = style.border;
    if hidden {
        text_color.alpha = 0;
        background.alpha = 0;
        border.top.color.alpha = 0;
        border.right.color.alpha = 0;
        border.bottom.color.alpha = 0;
        border.left.color.alpha = 0;
    }

    Style {
        flex_wrap: style.flex_wrap,
        flex_direction: style.flex_direction,
        flex_gap: style.flex_gap,
        margin_trim: style.margin_trim,
        justify_content: style.justify_content,
        align_items: style.align_items,
        align_content: style.align_content,
        align_self: style.align_self,
        order: style.order,
        flex_grow: style.flex_grow,
        flex_shrink: style.flex_shrink,
        flex_basis: style.flex_basis,
        inline: InlineStyle {
            font_size,
            line_height: used_line_height(style.line_height, font_size),
            weight: match style.font_weight {
                ComputedFontWeight::Normal => FontWeight::Normal,
                ComputedFontWeight::Bold => FontWeight::Bold,
            },
            font_style: match style.font_style {
                CssFontStyle::Normal => FontStyle::Normal,
                CssFontStyle::Italic | CssFontStyle::Oblique => FontStyle::Italic,
            },
            decoration: TextDecoration {
                underline: style.text_decoration_line.underline,
                line_through: style.text_decoration_line.line_through,
            },
            white_space: style.white_space,
            letter_spacing: style.letter_spacing_px.round().clamp(-4096.0, 4096.0) as i32,
            word_spacing: style.word_spacing_px.round().clamp(-4096.0, 4096.0) as i32,
            text_transform: style.text_transform,
            color: text_color,
            visible: !hidden,
            boxes: None,
        },
        inline_ancestor_dx: 0,
        inline_ancestor_dy: 0,
        direction: style.direction,
        text_align: style.text_align,
        vertical_align: style.vertical_align,
        position: style.position,
        z_index: style.z_index,
        inset: style.inset,
        float_side: style.float_side,
        clear: style.clear,
        margin: style.margin,
        padding: style.padding,
        background,
        opacity: style.opacity,
        invert_filter: style.invert_filter,
        border,
        width: style.width,
        min_width: style.min_width.unwrap_or(LengthPercentage::ZERO),
        max_width: style.max_width,
        height: style.height,
        min_height: style.min_height.unwrap_or(LengthPercentage::ZERO),
        max_height: style.max_height,
        box_sizing: style.box_sizing,
        border_collapse: style.border_collapse,
        border_spacing: style.border_spacing,
        table_layout: style.table_layout,
        caption_side: style.caption_side,
        overflow_x: style.overflow_x,
        overflow_y: style.overflow_y,
    }
}

fn used_line_height(value: ComputedLineHeight, font_size: i32) -> i32 {
    let value = match value {
        ComputedLineHeight::Normal => font_size as f32 * 1.35,
        ComputedLineHeight::Number(multiplier) => font_size as f32 * multiplier,
        ComputedLineHeight::Px(value) => value,
    };
    value.round().clamp(0.0, 100_000.0) as i32
}

fn fallback_inline_style(tag: &str, inherited: InlineStyle) -> InlineStyle {
    match tag {
        "h1" => InlineStyle {
            font_size: 34,
            weight: FontWeight::Bold,
            ..inherited
        },
        "h2" => InlineStyle {
            font_size: 28,
            weight: FontWeight::Bold,
            ..inherited
        },
        "h3" => InlineStyle {
            font_size: 23,
            weight: FontWeight::Bold,
            ..inherited
        },
        "h4" | "h5" | "h6" => InlineStyle {
            font_size: 18,
            weight: FontWeight::Bold,
            ..inherited
        },
        _ => inherited,
    }
}

fn is_block_level_display(display: Display) -> bool {
    matches!(
        display,
        Display::Block
            | Display::FlowRoot
            | Display::ListItem
            | Display::FlowRootListItem
            | Display::Flex
            | Display::Grid
    )
}

fn is_table_internal_display(display: Display) -> bool {
    matches!(
        display,
        Display::TableCaption
            | Display::TableColumnGroup
            | Display::TableColumn
            | Display::TableHeaderGroup
            | Display::TableRowGroup
            | Display::TableFooterGroup
            | Display::TableRow
            | Display::TableCell
    )
}

fn fallback_display(tag: &str) -> Display {
    if hidden_tag(tag) {
        return Display::None;
    }

    match tag {
        "table" => Display::Table,
        "caption" => Display::TableCaption,
        "colgroup" => Display::TableColumnGroup,
        "col" => Display::TableColumn,
        "thead" => Display::TableHeaderGroup,
        "tbody" => Display::TableRowGroup,
        "tfoot" => Display::TableFooterGroup,
        "tr" => Display::TableRow,
        "td" | "th" => Display::TableCell,
        _ if is_block(tag) => Display::Block,
        _ => Display::Inline,
    }
}

fn anonymous_table_style(parent: Style) -> Style {
    let mut style = default_style();
    style.inline = InlineStyle {
        boxes: None,
        ..parent.inline
    };
    style.text_align = parent.text_align;
    style.border_collapse = parent.border_collapse;
    style.border_spacing = parent.border_spacing;
    style
}

fn anonymous_table_cell_style(parent: Style) -> Style {
    let mut style = default_style();
    style.inline = InlineStyle {
        boxes: None,
        ..parent.inline
    };
    style.text_align = parent.text_align;
    style.border_collapse = parent.border_collapse;
    style.border_spacing = parent.border_spacing;
    style
}

fn default_style() -> Style {
    Style {
        flex_wrap: FlexWrap::NoWrap,
        flex_direction: FlexDirection::Row,
        flex_gap: FlexGap::ZERO,
        margin_trim: op_css::MarginTrim::NONE,
        justify_content: JustifyContent::Start,
        align_items: AlignItems::Stretch,
        align_content: AlignContent::Stretch,
        align_self: None,
        order: 0,
        flex_grow: 0.0,
        flex_shrink: 1.0,
        flex_basis: None,
        inline: InlineStyle {
            font_size: 18,
            line_height: 24,
            weight: FontWeight::Normal,
            font_style: FontStyle::Normal,
            decoration: TextDecoration::NONE,
            white_space: WhiteSpace::Normal,
            letter_spacing: 0,
            word_spacing: 0,
            text_transform: TextTransform::None,
            color: TextColor {
                red: 0,
                green: 0,
                blue: 0,
                alpha: 255,
            },
            visible: true,
            boxes: None,
        },
        inline_ancestor_dx: 0,
        inline_ancestor_dy: 0,
        direction: Direction::Ltr,
        text_align: TextAlign::Start,
        vertical_align: VerticalAlign::Baseline,
        position: Position::Static,
        z_index: None,
        inset: InsetEdges::AUTO,
        float_side: FloatSide::None,
        clear: Clear::None,
        margin: MarginEdges::ZERO,
        padding: PaddingEdges::ZERO,
        background: TextColor {
            red: 0,
            green: 0,
            blue: 0,
            alpha: 0,
        },
        opacity: 1.0,
        invert_filter: 0.0,
        border: BorderEdges::NONE,
        width: None,
        min_width: LengthPercentage::ZERO,
        max_width: None,
        height: None,
        min_height: LengthPercentage::ZERO,
        max_height: None,
        box_sizing: BoxSizing::ContentBox,
        border_collapse: BorderCollapse::Separate,
        border_spacing: BorderSpacing::ZERO,
        table_layout: TableLayout::Auto,
        caption_side: CaptionSide::Top,
        overflow_x: Overflow::Visible,
        overflow_y: Overflow::Visible,
    }
}

fn fallback_style(tag: &str, inherited: Style) -> Style {
    let (top, bottom) = match tag {
        "h1" => (8, 16),
        "h2" => (8, 14),
        "h3" => (6, 12),
        "h4" | "h5" | "h6" => (6, 12),
        "p" | "li" => (0, 12),
        _ => (0, 0),
    };
    Style {
        flex_wrap: FlexWrap::NoWrap,
        flex_direction: FlexDirection::Row,
        flex_gap: FlexGap::ZERO,
        margin_trim: op_css::MarginTrim::NONE,
        justify_content: JustifyContent::Start,
        align_items: AlignItems::Stretch,
        align_content: AlignContent::Stretch,
        align_self: None,
        order: 0,
        flex_grow: 0.0,
        flex_shrink: 1.0,
        flex_basis: None,
        inline: fallback_inline_style(tag, inherited.inline),
        inline_ancestor_dx: inherited.inline_ancestor_dx,
        inline_ancestor_dy: inherited.inline_ancestor_dy,
        direction: inherited.direction,
        text_align: inherited.text_align,
        vertical_align: VerticalAlign::Baseline,
        position: Position::Static,
        z_index: None,
        inset: InsetEdges::AUTO,
        float_side: FloatSide::None,
        clear: Clear::None,
        margin: MarginEdges {
            top: MarginValue::Length(LengthPercentage::Px(top as f32)),
            right: MarginValue::ZERO,
            bottom: MarginValue::Length(LengthPercentage::Px(bottom as f32)),
            left: MarginValue::ZERO,
        },
        padding: PaddingEdges::ZERO,
        background: default_style().background,
        opacity: 1.0,
        invert_filter: 0.0,
        border: BorderEdges::NONE,
        width: None,
        min_width: LengthPercentage::ZERO,
        max_width: None,
        height: None,
        min_height: LengthPercentage::ZERO,
        max_height: None,
        box_sizing: BoxSizing::ContentBox,
        border_collapse: inherited.border_collapse,
        table_layout: TableLayout::Auto,
        caption_side: inherited.caption_side,
        overflow_x: Overflow::Visible,
        overflow_y: Overflow::Visible,
        border_spacing: if tag == "table" {
            BorderSpacing {
                horizontal_px: 2.0,
                vertical_px: 2.0,
            }
        } else {
            inherited.border_spacing
        },
    }
}

fn attribute<'a>(element: &'a op_dom::ElementData, name: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|a| a.name == name)
        .map(|a| a.value.as_str())
}

fn hidden_tag(tag: &str) -> bool {
    matches!(
        tag,
        "head" | "title" | "style" | "script" | "meta" | "link" | "template"
    )
}

fn is_block(tag: &str) -> bool {
    matches!(
        tag,
        "html"
            | "body"
            | "div"
            | "main"
            | "article"
            | "section"
            | "nav"
            | "header"
            | "footer"
            | "aside"
            | "ul"
            | "ol"
            | "blockquote"
            | "p"
            | "li"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "pre"
            | "address"
            | "dl"
            | "dt"
            | "dd"
            | "figure"
            | "figcaption"
    )
}
