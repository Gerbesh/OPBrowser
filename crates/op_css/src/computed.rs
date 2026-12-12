mod grid;
mod margins;

pub use margins::MarginTrim;

pub use grid::GridTrack;

use crate::color::{
    lab_to_srgb, oklab_to_srgb_gamut_mapped, predefined_to_srgb, srgb_to_lab, system_color_rgba,
};
use crate::custom::{contains_var, resolve_custom_values, substitute_vars};
use crate::{MatchedDeclaration, PseudoElement, Specificity, StyleMap, StyleSource, TokenKind};
use op_dom::{Document, ElementData, NodeId};
use std::collections::HashMap;
use std::sync::Arc;

pub(crate) const INITIAL_FONT_SIZE_PX: f32 = 16.0;

pub type CustomPropertyMap = HashMap<String, Vec<TokenKind>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    Inline,
    InlineBlock,
    Block,
    FlowRoot,
    ListItem,
    FlowRootListItem,
    InlineTable,
    Flex,
    InlineFlex,
    InlineGrid,
    Grid,
    Table,
    TableCaption,
    TableColumnGroup,
    TableColumn,
    TableHeaderGroup,
    TableRowGroup,
    TableFooterGroup,
    TableRow,
    TableCell,
    Contents,
    None,
}

/// Main-axis directions for flex formatting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexDirection {
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

/// Bounded first step toward a multi-line flex formatting context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexWrap {
    NoWrap,
    Wrap,
    WrapReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JustifyContent {
    Start,
    End,
    InlineStart,
    InlineEnd,
    Left,
    Right,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

/// Supported distribution of flex lines across the cross axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignContent {
    Stretch,
    Start,
    End,
    PhysicalStart,
    PhysicalEnd,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

/// Supported alignment values for flex and grid items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignItems {
    Stretch,
    Start,
    End,
    PhysicalStart,
    PhysicalEnd,
    Center,
    Baseline,
    LastBaseline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Static,
    Relative,
    Absolute,
    Fixed,
    Sticky,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatSide {
    None,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clear {
    None,
    Left,
    Right,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputedFontWeight {
    Normal,
    Bold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontStyle {
    Normal,
    Italic,
    Oblique,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Ltr,
    Rtl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Start,
    End,
    Left,
    Right,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalAlign {
    Baseline,
    Top,
    Middle,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhiteSpace {
    Normal,
    NoWrap,
    Pre,
    PreWrap,
    PreLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Visible,
    Hidden,
}

/// HTML hit-testing pointer behavior; inherits through the CSS cascade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerEvents {
    Auto,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextTransform {
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextDecorationLine {
    pub underline: bool,
    pub line_through: bool,
}

impl TextDecorationLine {
    pub const NONE: Self = Self {
        underline: false,
        line_through: false,
    };
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ComputedLineHeight {
    Normal,
    Number(f32),
    Px(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CssColor {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
}

impl CssColor {
    pub const BLACK: Self = Self {
        red: 0,
        green: 0,
        blue: 0,
        alpha: 255,
    };
    pub const WHITE: Self = Self {
        red: 255,
        green: 255,
        blue: 255,
        alpha: 255,
    };
    pub const RED: Self = Self {
        red: 255,
        green: 0,
        blue: 0,
        alpha: 255,
    };
    pub const GREEN: Self = Self {
        red: 0,
        green: 128,
        blue: 0,
        alpha: 255,
    };
    pub const BLUE: Self = Self {
        red: 0,
        green: 0,
        blue: 255,
        alpha: 255,
    };
    pub const LINK: Self = Self {
        red: 0,
        green: 70,
        blue: 190,
        alpha: 255,
    };
    pub const TRANSPARENT: Self = Self {
        red: 0,
        green: 0,
        blue: 0,
        alpha: 0,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColorInterpolationSpace {
    Srgb,
    Lch,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ColorSource {
    Absolute(CssColor),
    CurrentColor,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum RelativeCurrentColor {
    Identity,
    HslHue(f32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ComputedColorValue {
    Absolute(CssColor),
    CurrentColor,
    Mix {
        space: ColorInterpolationSpace,
        left: ColorSource,
        right: ColorSource,
        left_weight: f32,
        right_weight: f32,
        alpha_multiplier: f32,
    },
    RelativeCurrent(RelativeCurrentColor),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LengthPercentage {
    Px(f32),
    Percent(f32),
    /// A signed sum resolved at used-value time, after the containing box is known.
    Calc {
        px: f32,
        percent: f32,
    },
}

impl LengthPercentage {
    pub const ZERO: Self = Self::Px(0.0);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InsetEdges {
    pub top: Option<LengthPercentage>,
    pub right: Option<LengthPercentage>,
    pub bottom: Option<LengthPercentage>,
    pub left: Option<LengthPercentage>,
}

impl InsetEdges {
    pub const AUTO: Self = Self {
        top: None,
        right: None,
        bottom: None,
        left: None,
    };
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MarginValue {
    Auto,
    Length(LengthPercentage),
}

impl MarginValue {
    pub const ZERO: Self = Self::Length(LengthPercentage::ZERO);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarginEdges {
    pub top: MarginValue,
    pub right: MarginValue,
    pub bottom: MarginValue,
    pub left: MarginValue,
}

impl MarginEdges {
    pub const ZERO: Self = Self {
        top: MarginValue::ZERO,
        right: MarginValue::ZERO,
        bottom: MarginValue::ZERO,
        left: MarginValue::ZERO,
    };
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaddingEdges {
    pub top: LengthPercentage,
    pub right: LengthPercentage,
    pub bottom: LengthPercentage,
    pub left: LengthPercentage,
}

impl PaddingEdges {
    pub const ZERO: Self = Self {
        top: LengthPercentage::ZERO,
        right: LengthPercentage::ZERO,
        bottom: LengthPercentage::ZERO,
        left: LengthPercentage::ZERO,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderStyle {
    None,
    Solid,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComputedBorder {
    pub width_px: f32,
    pub color: CssColor,
    pub style: BorderStyle,
}

impl ComputedBorder {
    pub const NONE: Self = Self {
        // CSS border-width starts at `medium`; border-style:none keeps it invisible.
        width_px: 3.0,
        color: CssColor::BLACK,
        style: BorderStyle::None,
    };
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BorderEdges {
    pub top: ComputedBorder,
    pub right: ComputedBorder,
    pub bottom: ComputedBorder,
    pub left: ComputedBorder,
}

impl BorderEdges {
    pub const NONE: Self = Self {
        top: ComputedBorder::NONE,
        right: ComputedBorder::NONE,
        bottom: ComputedBorder::NONE,
        left: ComputedBorder::NONE,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxSizing {
    ContentBox,
    BorderBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderCollapse {
    Separate,
    Collapse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableLayout {
    Auto,
    Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptionSide {
    Top,
    Bottom,
}

/// Clipping behavior of a block's descendants. Scrolling offsets are a
/// separate R1 milestone; clip/hidden already suppress out-of-bounds ink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overflow {
    Visible,
    Hidden,
    Clip,
    Scroll,
    Auto,
}

impl Overflow {
    pub fn clips(self) -> bool {
        // R1.1 supplies layout-owned scroll offsets. A scrollable box
        // clips even when no scrollbars are painted yet.
        self != Self::Visible
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BorderSpacing {
    pub horizontal_px: f32,
    pub vertical_px: f32,
}

impl BorderSpacing {
    pub const ZERO: Self = Self {
        horizontal_px: 0.0,
        vertical_px: 0.0,
    };
}

/// Keep percentages relative until layout knows the flex container's content size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlexGap {
    pub row: LengthPercentage,
    pub column: LengthPercentage,
}

impl FlexGap {
    pub const ZERO: Self = Self {
        row: LengthPercentage::ZERO,
        column: LengthPercentage::ZERO,
    };
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComputedStyle {
    pub display: Display,
    pub flex_wrap: FlexWrap,
    pub flex_direction: FlexDirection,
    pub flex_gap: FlexGap,
    pub margin_trim: MarginTrim,
    pub justify_content: JustifyContent,
    pub justify_items: AlignItems,
    /// None represents justify-self:auto.
    pub justify_self: Option<AlignItems>,
    /// True for a grid item spanning from the first to the last explicit line.
    pub grid_full_row: bool,
    pub align_items: AlignItems,
    pub align_content: AlignContent,
    /// None represents align-self:auto.
    pub align_self: Option<AlignItems>,
    /// Flex/grid item ordering; ties retain tree order.
    pub order: i32,
    /// Positive unitless flex growth factor for this element as a flex item.
    pub flex_grow: f32,
    /// CSS initial shrink factor is 1, applied to the item's flex basis.
    pub flex_shrink: f32,
    /// None means flex-basis:auto; percentages use the flex container width.
    pub flex_basis: Option<LengthPercentage>,
    pub position: Position,
    /// `auto` is None; integer stacking levels are only effective on positioned boxes.
    pub z_index: Option<i32>,
    pub float_side: FloatSide,
    pub clear: Clear,
    pub inset: InsetEdges,
    pub color: CssColor,
    pub font_size_px: f32,
    pub font_weight: ComputedFontWeight,
    pub font_style: FontStyle,
    pub line_height: ComputedLineHeight,
    pub direction: Direction,
    pub text_align: TextAlign,
    pub vertical_align: VerticalAlign,
    pub white_space: WhiteSpace,
    pub visibility: Visibility,
    pub pointer_events: PointerEvents,
    pub overflow: Overflow,
    pub overflow_x: Overflow,
    pub overflow_y: Overflow,
    pub text_decoration_line: TextDecorationLine,
    pub letter_spacing_px: f32,
    pub word_spacing_px: f32,
    pub text_transform: TextTransform,
    pub background_color: CssColor,
    background_color_value: ComputedColorValue,
    border_currentcolor: [bool; 4],
    pub opacity: f32,
    pub invert_filter: f32,
    pub margin: MarginEdges,
    pub padding: PaddingEdges,
    pub border: BorderEdges,
    pub width: Option<LengthPercentage>,
    /// None preserves the automatic minimum for layout.
    pub min_width: Option<LengthPercentage>,
    pub max_width: Option<LengthPercentage>,
    pub height: Option<LengthPercentage>,
    /// None preserves the automatic minimum for layout.
    pub min_height: Option<LengthPercentage>,
    pub max_height: Option<LengthPercentage>,
    pub box_sizing: BoxSizing,
    pub border_collapse: BorderCollapse,
    pub border_spacing: BorderSpacing,
    pub table_layout: TableLayout,
    pub caption_side: CaptionSide,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FragmentPseudoProperties {
    pub color: bool,
    pub font_size: bool,
    pub font_weight: bool,
    pub font_style: bool,
    pub line_height: bool,
    pub white_space: bool,
    pub text_decoration: bool,
    pub letter_spacing: bool,
    pub word_spacing: bool,
    pub text_transform: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum MaskSize {
    #[default]
    Auto,
    Cover,
    Contain,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct MaskProperties {
    image: Option<(String, NodeId)>,
    size: MaskSize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComputedPseudoStyle {
    pub style: ComputedStyle,
    /// Concatenated textual content for inspection; layout consumes ordered items.
    pub content: String,
    pub items: Vec<GeneratedContentItem>,
    pub replaced_image: bool,
    /// A single mask URL and the stylesheet node that supplied its declaration.
    pub mask_image: Option<(String, NodeId)>,
    pub mask_size: MaskSize,
    pub quotes: ComputedQuotes,
    /// Only meaningful for fragment pseudos such as ::first-letter.
    pub fragment_properties: FragmentPseudoProperties,
}

impl ComputedPseudoStyle {
    /// Generated mask icons may use an empty string or a zero-width space.
    pub fn is_mask_icon(&self) -> bool {
        self.mask_image.is_some()
            && self.items.iter().all(|item| {
                matches!(item, GeneratedContentItem::Text(text)
                if text.chars().all(|c| c.is_whitespace() || c == '\u{200b}'))
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeneratedContentItem {
    Text(String),
    Image { url: String, style_node: NodeId },
}

/// Inherited quotation pairs. `Auto` currently uses deterministic English pairs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ComputedQuotes {
    #[default]
    Auto,
    None,
    Pairs(Vec<(String, String)>),
}

impl ComputedQuotes {
    fn mark(&self, depth: usize, opening: bool) -> &str {
        let pair = match self {
            Self::Auto => {
                return match (depth == 0, opening) {
                    (true, true) => "“",
                    (true, false) => "”",
                    (false, true) => "‘",
                    (false, false) => "’",
                };
            }
            Self::None => return "",
            Self::Pairs(pairs) => pairs.get(depth).or_else(|| pairs.last()),
        };
        pair.map(|(open, close)| {
            if opening {
                open.as_str()
            } else {
                close.as_str()
            }
        })
        .unwrap_or_default()
    }
}

impl ComputedStyle {
    /// Preserve currentcolor dependencies until first-line fragment painting.
    pub fn background_depends_on_currentcolor(self) -> bool {
        matches!(
            self.background_color_value,
            ComputedColorValue::CurrentColor
        )
    }

    pub fn border_depends_on_currentcolor(self) -> [bool; 4] {
        self.border_currentcolor
    }

    pub fn initial() -> Self {
        Self {
            display: Display::Inline,
            flex_wrap: FlexWrap::NoWrap,
            flex_direction: FlexDirection::Row,
            flex_gap: FlexGap::ZERO,
            margin_trim: MarginTrim::NONE,
            justify_content: JustifyContent::Start,
            justify_items: AlignItems::Stretch,
            justify_self: None,
            grid_full_row: false,
            align_items: AlignItems::Stretch,
            align_content: AlignContent::Stretch,
            align_self: None,
            order: 0,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: None,
            position: Position::Static,
            z_index: None,
            float_side: FloatSide::None,
            clear: Clear::None,
            inset: InsetEdges::AUTO,
            color: CssColor::BLACK,
            font_size_px: INITIAL_FONT_SIZE_PX,
            font_weight: ComputedFontWeight::Normal,
            font_style: FontStyle::Normal,
            line_height: ComputedLineHeight::Normal,
            direction: Direction::Ltr,
            text_align: TextAlign::Start,
            vertical_align: VerticalAlign::Baseline,
            white_space: WhiteSpace::Normal,
            visibility: Visibility::Visible,
            pointer_events: PointerEvents::Auto,
            overflow: Overflow::Visible,
            overflow_x: Overflow::Visible,
            overflow_y: Overflow::Visible,
            text_decoration_line: TextDecorationLine::NONE,
            letter_spacing_px: 0.0,
            word_spacing_px: 0.0,
            text_transform: TextTransform::None,
            background_color: CssColor::TRANSPARENT,
            background_color_value: ComputedColorValue::Absolute(CssColor::TRANSPARENT),
            border_currentcolor: [true; 4],
            opacity: 1.0,
            invert_filter: 0.0,
            margin: MarginEdges::ZERO,
            padding: PaddingEdges::ZERO,
            border: BorderEdges::NONE,
            width: None,
            min_width: None,
            max_width: None,
            height: None,
            min_height: None,
            max_height: None,
            box_sizing: BoxSizing::ContentBox,
            border_collapse: BorderCollapse::Separate,
            border_spacing: BorderSpacing::ZERO,
            table_layout: TableLayout::Auto,
            caption_side: CaptionSide::Top,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ComputedStyleMap {
    entries: HashMap<NodeId, ComputedStyle>,
    body_margins: Option<(NodeId, [bool; 4])>,
    suppressed_template_roots: Vec<NodeId>,
    grid_templates: HashMap<NodeId, grid::Template>,
    pseudo_entries: HashMap<(NodeId, PseudoElement), ComputedPseudoStyle>,
    custom_properties: HashMap<NodeId, Arc<CustomPropertyMap>>,
    pseudo_custom_properties: HashMap<(NodeId, PseudoElement), Arc<CustomPropertyMap>>,
    quotes: HashMap<NodeId, ComputedQuotes>,
    background_images: HashMap<NodeId, (String, NodeId)>,
    // Generated boxes can explicitly inherit a mask from their originating element.
    element_masks: HashMap<NodeId, MaskProperties>,
}

impl ComputedStyleMap {
    /// Static components inside a display:none ancestor can become visible
    /// on reflow without another resource discovery pass.
    pub fn suppressed_template_roots(&self) -> &[NodeId] {
        &self.suppressed_template_roots
    }

    /// Physical body edges (top, right, bottom, left) explicitly supplied by CSS.
    /// This distinguishes margin:0 from the fallback page spacing.
    pub fn body_margins(&self, node: NodeId) -> [bool; 4] {
        self.body_margins
            .filter(|(id, _)| *id == node)
            .map_or([false; 4], |(_, sides)| sides)
    }

    /// Explicit columns after repeat() expansion, for supported row auto-placement.
    pub fn grid_columns_for(&self, node: NodeId) -> Option<&[GridTrack]> {
        self.grid_templates.get(&node)?.columns()
    }

    pub fn background_image_for(&self, node: NodeId) -> Option<(&str, NodeId)> {
        self.background_images
            .get(&node)
            .map(|(url, source)| (url.as_str(), *source))
    }

    pub fn quotes_for(&self, node: NodeId) -> Option<&ComputedQuotes> {
        self.quotes.get(&node)
    }

    pub fn style_for(&self, node: NodeId) -> Option<&ComputedStyle> {
        self.entries.get(&node)
    }

    pub fn pseudo_style_for(
        &self,
        node: NodeId,
        pseudo: PseudoElement,
    ) -> Option<&ComputedPseudoStyle> {
        self.pseudo_entries.get(&(node, pseudo))
    }

    pub fn custom_properties_for(&self, node: NodeId) -> Option<&CustomPropertyMap> {
        self.custom_properties.get(&node).map(Arc::as_ref)
    }

    pub fn pseudo_custom_properties_for(
        &self,
        node: NodeId,
        pseudo: PseudoElement,
    ) -> Option<&CustomPropertyMap> {
        self.pseudo_custom_properties
            .get(&(node, pseudo))
            .map(Arc::as_ref)
    }

    pub fn len(&self) -> usize {
        self.entries.len().saturating_add(self.pseudo_entries.len())
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.pseudo_entries.is_empty()
    }
}

#[derive(Debug, Default)]
struct CounterContext {
    stacks: HashMap<String, Vec<i32>>,
}

impl CounterContext {
    fn snapshot_lengths(&self) -> HashMap<String, usize> {
        self.stacks
            .iter()
            .map(|(name, stack)| (name.clone(), stack.len()))
            .collect()
    }

    fn restore_lengths(&mut self, snapshot: &HashMap<String, usize>) {
        self.stacks.retain(|name, stack| {
            let Some(length) = snapshot.get(name).copied() else {
                return false;
            };
            stack.truncate(length);
            true
        });
    }

    fn reset(&mut self, name: &str, value: i32) {
        self.stacks.entry(name.to_owned()).or_default().push(value);
    }

    fn set(&mut self, name: &str, value: i32) {
        let stack = self.stacks.entry(name.to_owned()).or_default();
        if let Some(current) = stack.last_mut() {
            *current = value;
        } else {
            stack.push(value);
        }
    }

    fn increment(&mut self, name: &str, amount: i32) {
        let stack = self.stacks.entry(name.to_owned()).or_default();
        if stack.is_empty() {
            stack.push(0);
        }
        if let Some(current) = stack.last_mut() {
            *current = current.saturating_add(amount);
        }
    }

    fn current(&self, name: &str) -> i32 {
        self.stacks
            .get(name)
            .and_then(|stack| stack.last())
            .copied()
            .unwrap_or(0)
    }

    fn values(&self, name: &str) -> Vec<i32> {
        self.stacks.get(name).cloned().unwrap_or_else(|| vec![0])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CounterOperation {
    name: String,
    value: i32,
}

#[derive(Debug, Default)]
struct GeneratedContext {
    counters: CounterContext,
    quote_depth: usize,
    suppressed: bool,
}

pub fn compute_styles(document: &Document, author_styles: &StyleMap) -> ComputedStyleMap {
    let mut computed = ComputedStyleMap::default();
    let mut generated = GeneratedContext::default();
    let initial_custom = Arc::default();
    for child in document.children(document.root()) {
        compute_subtree(
            document,
            *child,
            None,
            &initial_custom,
            author_styles,
            &mut generated,
            &mut computed,
        );
    }
    computed
}

fn compute_subtree(
    document: &Document,
    node: NodeId,
    parent_style: Option<ComputedStyle>,
    parent_custom: &Arc<CustomPropertyMap>,
    author_styles: &StyleMap,
    generated: &mut GeneratedContext,
    computed: &mut ComputedStyleMap,
) {
    let was_suppressed = generated.suppressed;
    let current = document.element(node).map(|element| {
        let declarations = author_styles.declarations_for(node);
        let custom = compute_custom_properties(parent_custom, declarations);
        let resolved = substitute_declarations(declarations, &custom);
        let mut style = inherited_base(parent_style);
        apply_ua_defaults(&mut style, element);
        apply_author_declarations(&mut style, parent_style, &resolved);
        if element.tag_name == "body" && computed.body_margins.is_none() {
            computed.body_margins = Some((
                node,
                BOX_SIDES.map(|side| {
                    winning_margin_side(&resolved, side, style.font_size_px, style.direction)
                        .is_some()
                }),
            ));
        }
        if element.tag_name == "template" && author_styles.rendered_templates.contains(&node) {
            style.display = Display::Contents;
            if was_suppressed {
                computed.suppressed_template_roots.push(node);
            }
        }
        if resolved
            .iter()
            .any(|d| d.declaration.name.starts_with("grid-"))
        {
            let parent = document
                .node(node)
                .and_then(|n| n.parent)
                .and_then(|parent| computed.grid_templates.get(&parent));
            let template = grid::Template::compute(&resolved, style.font_size_px, parent);
            if template != grid::Template::default() {
                computed.grid_templates.insert(node, template);
            }
        }
        // A hidden input never generates a form control, even under an
        // author display rule. The global hidden attribute is overridable.
        if element.tag_name == "input"
            && element
                .attributes
                .iter()
                .any(|a| a.name == "type" && a.value.eq_ignore_ascii_case("hidden"))
        {
            style.display = Display::None;
        }
        generated.suppressed |= style.display == Display::None;
        if !generated.suppressed {
            apply_counter_declarations(&mut generated.counters, &resolved);
        }
        let parent_quotes = document
            .node(node)
            .and_then(|node| node.parent)
            .and_then(|parent| computed.quotes_for(parent));
        let quotes = compute_quotes(parent_quotes, &resolved);
        if let Some((matched, specified)) = winning_background_image(&resolved) {
            let inherited = document
                .node(node)
                .and_then(|n| n.parent)
                .and_then(|parent| computed.background_images.get(&parent))
                .cloned();
            match specified {
                Specified::Value(Some(url)) => {
                    computed
                        .background_images
                        .insert(node, (url, matched.style_node));
                }
                Specified::Inherit => {
                    if let Some(inherited) = inherited {
                        computed.background_images.insert(node, inherited);
                    }
                }
                Specified::Value(None) | Specified::Initial | Specified::Unset => {}
            }
        }
        if resolved
            .iter()
            .any(|d| matches!(d.declaration.name.as_str(), "mask-image" | "mask-size"))
        {
            let parent_mask = document
                .node(node)
                .and_then(|n| n.parent)
                .and_then(|parent| computed.element_masks.get(&parent));
            let mask = compute_mask(&resolved, parent_mask);
            if mask.image.is_some() || mask.size != MaskSize::Auto {
                computed.element_masks.insert(node, mask);
            }
        }
        computed.entries.insert(node, style);
        computed.custom_properties.insert(node, Arc::clone(&custom));
        computed.quotes.insert(node, quotes.clone());
        compute_pseudo_style(
            node,
            PseudoElement::Before,
            PseudoHost {
                element,
                style,
                custom: &custom,
                quotes: &quotes,
            },
            author_styles,
            generated,
            computed,
        );
        compute_fragment_pseudo_style(
            node,
            PseudoElement::FirstLetter,
            PseudoHost {
                element,
                style,
                custom: &custom,
                quotes: &quotes,
            },
            author_styles,
            generated,
            computed,
        );
        compute_fragment_pseudo_style(
            node,
            PseudoElement::FirstLine,
            PseudoHost {
                element,
                style,
                custom: &custom,
                quotes: &quotes,
            },
            author_styles,
            generated,
            computed,
        );
        (style, custom)
    });

    let inherited_style = current.as_ref().map(|(style, _)| *style).or(parent_style);
    let inherited_custom = current.as_ref().map_or(parent_custom, |(_, custom)| custom);

    let child_scope = generated.counters.snapshot_lengths();
    for child in document.children(node) {
        compute_subtree(
            document,
            *child,
            inherited_style,
            inherited_custom,
            author_styles,
            generated,
            computed,
        );
    }
    generated.counters.restore_lengths(&child_scope);

    if let Some((style, custom)) = current.as_ref()
        && let Some(element) = document.element(node)
    {
        compute_pseudo_style(
            node,
            PseudoElement::After,
            PseudoHost {
                element,
                style: *style,
                custom,
                quotes: computed.quotes_for(node).cloned().as_ref().unwrap(),
            },
            author_styles,
            generated,
            computed,
        );
    }
    generated.suppressed = was_suppressed;
}

struct PseudoHost<'a> {
    element: &'a ElementData,
    style: ComputedStyle,
    custom: &'a Arc<CustomPropertyMap>,
    quotes: &'a ComputedQuotes,
}

fn fragment_pseudo_properties(declarations: &[MatchedDeclaration]) -> FragmentPseudoProperties {
    let mut properties = FragmentPseudoProperties::default();
    for matched in declarations {
        match matched.declaration.name.as_str() {
            "color" => properties.color = true,
            "font-size" => properties.font_size = true,
            "font-weight" => properties.font_weight = true,
            "font-style" => properties.font_style = true,
            "line-height" => properties.line_height = true,
            "white-space" => properties.white_space = true,
            "text-decoration" | "text-decoration-line" => properties.text_decoration = true,
            "letter-spacing" => properties.letter_spacing = true,
            "word-spacing" => properties.word_spacing = true,
            "text-transform" => properties.text_transform = true,
            _ => {}
        }
    }
    properties
}

fn compute_fragment_pseudo_style(
    node: NodeId,
    pseudo: PseudoElement,
    host: PseudoHost<'_>,
    author_styles: &StyleMap,
    generated: &GeneratedContext,
    computed: &mut ComputedStyleMap,
) {
    if generated.suppressed || matches!(host.element.tag_name.as_str(), "img" | "br") {
        return;
    }
    let declarations = author_styles.declarations_for_pseudo(node, pseudo);
    if declarations.is_empty() {
        return;
    }

    let custom = compute_custom_properties(host.custom, declarations);
    let resolved = substitute_declarations(declarations, &custom);
    let mut style = inherited_base(Some(host.style));
    apply_author_declarations(&mut style, Some(host.style), &resolved);
    let fragment_properties = fragment_pseudo_properties(&resolved);

    computed.pseudo_entries.insert(
        (node, pseudo),
        ComputedPseudoStyle {
            style,
            content: String::new(),
            items: Vec::new(),
            replaced_image: false,
            mask_image: None,
            mask_size: MaskSize::Auto,
            quotes: host.quotes.clone(),
            fragment_properties,
        },
    );
    computed
        .pseudo_custom_properties
        .insert((node, pseudo), custom);
}

fn compute_pseudo_style(
    node: NodeId,
    pseudo: PseudoElement,
    host: PseudoHost<'_>,
    author_styles: &StyleMap,
    generated: &mut GeneratedContext,
    computed: &mut ComputedStyleMap,
) {
    if generated.suppressed || matches!(host.element.tag_name.as_str(), "img" | "br") {
        return;
    }
    let declarations = author_styles.declarations_for_pseudo(node, pseudo);
    // Quotes have built-in generated content even without a matching author rule.
    if host.element.tag_name != "q" && !declarations.iter().any(|d| d.declaration.name == "content")
    {
        return;
    }
    let custom = compute_custom_properties(host.custom, declarations);
    let resolved = substitute_declarations(declarations, &custom);

    let mut style = inherited_base(Some(host.style));
    apply_author_declarations(&mut style, Some(host.style), &resolved);
    if style.display == Display::None {
        return;
    }
    let quotes = compute_quotes(Some(host.quotes), &resolved);
    // Validate candidates without mutating document-order quote or counter state.
    let winner = winning_generated_content(&resolved, host.element, &generated.counters);
    let ua_content = [TokenKind::Ident(
        match pseudo {
            PseudoElement::Before => "open-quote",
            PseudoElement::After => "close-quote",
            PseudoElement::FirstLetter | PseudoElement::FirstLine => return,
        }
        .to_owned(),
    )];
    let tokens = match winner {
        Some(matched) => matched.declaration.value.as_slice(),
        None if host.element.tag_name == "q" => &ua_content,
        None => return,
    };
    if !matches!(
        parse_generated_content(tokens, host.element, &generated.counters),
        Some(Some(_))
    ) {
        return;
    }
    let pseudo_scope = generated.counters.snapshot_lengths();
    apply_counter_declarations(&mut generated.counters, &resolved);
    let pieces = parse_generated_content(tokens, host.element, &generated.counters)
        .flatten()
        .expect("validated generated content");
    generated.counters.restore_lengths(&pseudo_scope);
    let replaced_image = matches!(pieces.as_slice(), [ContentPiece::Image(_)]);
    let mask = compute_mask(&resolved, computed.element_masks.get(&node));
    let (content, items) = render_generated_content(
        pieces,
        &quotes,
        &mut generated.quote_depth,
        winner.map_or(node, |matched| matched.style_node),
    );
    computed.pseudo_entries.insert(
        (node, pseudo),
        ComputedPseudoStyle {
            style,
            content,
            items,
            replaced_image,
            mask_image: mask.image,
            mask_size: mask.size,
            quotes,
            fragment_properties: FragmentPseudoProperties::default(),
        },
    );
    computed
        .pseudo_custom_properties
        .insert((node, pseudo), custom);
}

fn compute_quotes(
    parent: Option<&ComputedQuotes>,
    declarations: &[MatchedDeclaration],
) -> ComputedQuotes {
    let inherited = parent.cloned().unwrap_or_default();
    declarations
        .iter()
        .filter(|matched| matched.declaration.name == "quotes")
        .filter_map(|matched| {
            parse_quotes(&matched.declaration.value, &inherited)
                .or_else(|| matched.value_from_var.then(|| inherited.clone()))
                .map(|value| (matched, value))
        })
        .max_by(|(left, _), (right, _)| cascade_key(left).cmp(&cascade_key(right)))
        .map(|(_, value)| value)
        .unwrap_or(inherited)
}

fn parse_quotes(tokens: &[TokenKind], inherited: &ComputedQuotes) -> Option<ComputedQuotes> {
    if let Some(keyword) = single_ident(tokens) {
        return match keyword.to_ascii_lowercase().as_str() {
            "auto" | "initial" => Some(ComputedQuotes::Auto),
            "none" => Some(ComputedQuotes::None),
            "inherit" | "unset" => Some(inherited.clone()),
            _ => None,
        };
    }
    let strings = significant_tokens(tokens)
        .map(|token| match token {
            TokenKind::String(value) => Some(value.clone()),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    if strings.is_empty() || strings.len() % 2 != 0 {
        return None;
    }
    Some(ComputedQuotes::Pairs(
        strings
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| (pair[0].clone(), pair[1].clone()))
            .collect(),
    ))
}

fn apply_counter_declarations(counters: &mut CounterContext, declarations: &[MatchedDeclaration]) {
    if let Some(operations) = winning_counter_operations(declarations, "counter-reset", 0) {
        for operation in operations {
            counters.reset(&operation.name, operation.value);
        }
    }
    if let Some(operations) = winning_counter_operations(declarations, "counter-set", 0) {
        for operation in operations {
            counters.set(&operation.name, operation.value);
        }
    }
    if let Some(operations) = winning_counter_operations(declarations, "counter-increment", 1) {
        for operation in operations {
            counters.increment(&operation.name, operation.value);
        }
    }
}

fn winning_counter_operations(
    declarations: &[MatchedDeclaration],
    property: &str,
    default_value: i32,
) -> Option<Vec<CounterOperation>> {
    declarations
        .iter()
        .filter(|matched| matched.declaration.name == property)
        .filter_map(|matched| {
            parse_counter_operations(&matched.declaration.value, default_value)
                .or_else(|| matched.value_from_var.then(Vec::new))
                .map(|value| (matched, value))
        })
        .max_by(|(left, _), (right, _)| cascade_key(left).cmp(&cascade_key(right)))
        .map(|(_, value)| value)
}

fn parse_counter_operations(
    tokens: &[TokenKind],
    default_value: i32,
) -> Option<Vec<CounterOperation>> {
    if let Some(keyword) = single_ident(tokens) {
        if matches!(
            keyword.to_ascii_lowercase().as_str(),
            "none" | "initial" | "unset"
        ) {
            return Some(Vec::new());
        }
        if keyword.eq_ignore_ascii_case("inherit") {
            return None;
        }
    }

    let tokens: Vec<&TokenKind> = significant_tokens(tokens).collect();
    let mut operations = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let TokenKind::Ident(name) = tokens[index] else {
            return None;
        };
        if is_reserved_counter_name(name) {
            return None;
        }
        index += 1;

        let value = if let Some(TokenKind::Number(number)) = tokens.get(index).copied() {
            index += 1;
            parse_counter_integer(number)?
        } else {
            default_value
        };
        operations.push(CounterOperation {
            name: name.clone(),
            value,
        });
    }
    (!operations.is_empty()).then_some(operations)
}

fn parse_counter_integer(number: &str) -> Option<i32> {
    let value = number.parse::<i64>().ok()?;
    i32::try_from(value).ok()
}

fn is_reserved_counter_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "none" | "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    )
}

fn compute_custom_properties(
    parent: &Arc<CustomPropertyMap>,
    declarations: &[MatchedDeclaration],
) -> Arc<CustomPropertyMap> {
    let mut winners: HashMap<&str, &MatchedDeclaration> = HashMap::new();
    for matched in declarations
        .iter()
        .filter(|matched| matched.declaration.name.starts_with("--"))
    {
        winners
            .entry(matched.declaration.name.as_str())
            .and_modify(|winner| {
                if cascade_key(matched) > cascade_key(winner) {
                    *winner = matched;
                }
            })
            .or_insert(matched);
    }

    // Inherited values are already resolved in their defining scope. Only
    // materialize a new map and dependency graph for a local change.
    let mut raw = None;
    for (name, winner) in winners {
        match custom_property_keyword(&winner.declaration.value) {
            Some(CustomPropertyKeyword::Inherit) => {}
            Some(CustomPropertyKeyword::Initial) => {
                if parent.contains_key(name) {
                    raw.get_or_insert_with(|| parent.as_ref().clone())
                        .remove(name);
                }
            }
            None => {
                raw.get_or_insert_with(|| parent.as_ref().clone())
                    .insert(name.to_owned(), winner.declaration.value.clone());
            }
        }
    }

    match raw {
        Some(raw) => Arc::new(resolve_custom_values(&raw)),
        None => Arc::clone(parent),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CustomPropertyKeyword {
    Initial,
    Inherit,
}

fn custom_property_keyword(tokens: &[TokenKind]) -> Option<CustomPropertyKeyword> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "initial" => Some(CustomPropertyKeyword::Initial),
        "inherit" | "unset" => Some(CustomPropertyKeyword::Inherit),
        _ => None,
    }
}

fn substitute_declarations(
    declarations: &[MatchedDeclaration],
    custom: &CustomPropertyMap,
) -> Vec<MatchedDeclaration> {
    declarations
        .iter()
        .filter(|matched| !matched.declaration.name.starts_with("--"))
        .filter_map(|matched| {
            let from_var = contains_var(&matched.declaration.value);
            let value = substitute_vars(&matched.declaration.value, |name| {
                custom.get(name).map(Vec::as_slice)
            });
            if value.is_none() && !from_var {
                return None;
            }
            let mut resolved = matched.clone();
            // Empty normal-property tokens represent failed substitution. The property
            // parser converts their retained candidate to unset, preserving cascade priority.
            resolved.declaration.value = value.unwrap_or_default();
            resolved.value_from_var = from_var;
            Some(resolved)
        })
        .collect()
}

fn trim_token_whitespace(mut tokens: &[TokenKind]) -> &[TokenKind] {
    while matches!(tokens.first(), Some(TokenKind::Whitespace)) {
        tokens = &tokens[1..];
    }
    while matches!(tokens.last(), Some(TokenKind::Whitespace)) {
        tokens = &tokens[..tokens.len() - 1];
    }
    tokens
}

fn winning_generated_content<'a>(
    declarations: &'a [MatchedDeclaration],
    element: &ElementData,
    counters: &CounterContext,
) -> Option<&'a MatchedDeclaration> {
    declarations
        .iter()
        .filter(|matched| matched.declaration.name == "content")
        .filter_map(|matched| {
            parse_generated_content(&matched.declaration.value, element, counters)
                .or_else(|| matched.value_from_var.then_some(None))
                .map(|value| (matched, value))
        })
        .max_by(|(left, _), (right, _)| cascade_key(left).cmp(&cascade_key(right)))
        .map(|(matched, _)| matched)
}

#[derive(Debug)]
enum ContentPiece {
    Text(String),
    Image(String),
    Quote(QuoteAction),
}

#[derive(Debug, Clone, Copy)]
enum QuoteAction {
    Open,
    Close,
    NoOpen,
    NoClose,
}

fn render_generated_content(
    pieces: Vec<ContentPiece>,
    quotes: &ComputedQuotes,
    depth: &mut usize,
    style_node: NodeId,
) -> (String, Vec<GeneratedContentItem>) {
    let mut text = String::new();
    let mut pending = String::new();
    let mut items = Vec::new();
    for piece in pieces {
        match piece {
            ContentPiece::Text(value) => pending.push_str(&value),
            ContentPiece::Image(url) => {
                if !pending.is_empty() {
                    text.push_str(&pending);
                    items.push(GeneratedContentItem::Text(std::mem::take(&mut pending)));
                }
                items.push(GeneratedContentItem::Image { url, style_node });
            }
            ContentPiece::Quote(QuoteAction::Open) => {
                pending.push_str(quotes.mark(*depth, true));
                *depth = depth.saturating_add(1);
            }
            ContentPiece::Quote(QuoteAction::NoOpen) => *depth = depth.saturating_add(1),
            ContentPiece::Quote(QuoteAction::Close) if *depth > 0 => {
                *depth -= 1;
                pending.push_str(quotes.mark(*depth, false));
            }
            ContentPiece::Quote(QuoteAction::NoClose) => *depth = depth.saturating_sub(1),
            ContentPiece::Quote(QuoteAction::Close) => {}
        }
    }
    if !pending.is_empty() {
        text.push_str(&pending);
        items.push(GeneratedContentItem::Text(pending));
    }
    (text, items)
}

fn parse_generated_content(
    tokens: &[TokenKind],
    element: &ElementData,
    counters: &CounterContext,
) -> Option<Option<Vec<ContentPiece>>> {
    if let Some(ident) = single_ident(tokens)
        && matches!(
            ident.to_ascii_lowercase().as_str(),
            "none" | "normal" | "inherit" | "initial" | "unset"
        )
    {
        return Some(None);
    }

    let mut content = Vec::new();
    let mut saw_piece = false;
    let mut index = 0;
    while index < tokens.len() {
        if matches!(tokens[index], TokenKind::Whitespace) {
            index += 1;
            continue;
        }

        match &tokens[index] {
            TokenKind::Url(value) => {
                content.push(ContentPiece::Image(value.clone()));
                saw_piece = true;
                index += 1;
            }
            TokenKind::String(value) => {
                content.push(ContentPiece::Text(value.clone()));
                saw_piece = true;
                index += 1;
            }
            // A trailing alternative describes the generated content. Only the
            // pieces before the slash contribute visible text or images.
            TokenKind::Delim('/') if saw_piece => {
                let TokenKind::String(_) = single_significant_token(&tokens[index + 1..])? else {
                    return None;
                };
                break;
            }
            TokenKind::Function(name) => {
                let end = find_function_end(tokens, index)?;
                let arguments = &tokens[index + 1..end];
                let piece = match name.to_ascii_lowercase().as_str() {
                    "url" => {
                        let [TokenKind::String(value)] = trim_token_whitespace(arguments) else {
                            return None;
                        };
                        ContentPiece::Image(value.clone())
                    }
                    "attr" => ContentPiece::Text(generated_attr(arguments, element)?),
                    "counter" => ContentPiece::Text(generated_counter(arguments, counters)?),
                    "counters" => ContentPiece::Text(generated_counters(arguments, counters)?),
                    _ => return None,
                };
                content.push(piece);
                saw_piece = true;
                index = end + 1;
            }
            TokenKind::Ident(name) => {
                let action = match name.to_ascii_lowercase().as_str() {
                    "open-quote" => QuoteAction::Open,
                    "close-quote" => QuoteAction::Close,
                    "no-open-quote" => QuoteAction::NoOpen,
                    "no-close-quote" => QuoteAction::NoClose,
                    _ => return None,
                };
                content.push(ContentPiece::Quote(action));
                saw_piece = true;
                index += 1;
            }
            _ => return None,
        }
    }

    saw_piece.then_some(Some(content))
}

fn find_function_end(tokens: &[TokenKind], start: usize) -> Option<usize> {
    let mut depth = 1_u32;
    for (index, token) in tokens.iter().enumerate().skip(start + 1) {
        match token {
            TokenKind::Function(_) | TokenKind::OpenParen => depth = depth.saturating_add(1),
            TokenKind::CloseParen => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn generated_attr(tokens: &[TokenKind], element: &ElementData) -> Option<String> {
    let tokens = trim_token_whitespace(tokens);
    let [TokenKind::Ident(name)] = tokens else {
        return None;
    };
    Some(
        element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
            .map(|attribute| attribute.value.clone())
            .unwrap_or_default(),
    )
}

fn generated_counter(tokens: &[TokenKind], counters: &CounterContext) -> Option<String> {
    let arguments = split_function_arguments(tokens)?;
    if !(1..=2).contains(&arguments.len()) {
        return None;
    }
    let name = single_argument_ident(arguments[0])?;
    if is_reserved_counter_name(name) {
        return None;
    }
    let style = if arguments.len() == 2 {
        parse_counter_style(single_argument_ident(arguments[1])?)?
    } else {
        CounterStyle::Decimal
    };
    Some(format_counter(counters.current(name), style))
}

fn generated_counters(tokens: &[TokenKind], counters: &CounterContext) -> Option<String> {
    let arguments = split_function_arguments(tokens)?;
    if !(2..=3).contains(&arguments.len()) {
        return None;
    }
    let name = single_argument_ident(arguments[0])?;
    if is_reserved_counter_name(name) {
        return None;
    }
    let separator_tokens = trim_token_whitespace(arguments[1]);
    let [TokenKind::String(separator)] = separator_tokens else {
        return None;
    };
    let style = if arguments.len() == 3 {
        parse_counter_style(single_argument_ident(arguments[2])?)?
    } else {
        CounterStyle::Decimal
    };
    Some(
        counters
            .values(name)
            .into_iter()
            .map(|value| format_counter(value, style))
            .collect::<Vec<_>>()
            .join(separator),
    )
}

fn split_function_arguments(tokens: &[TokenKind]) -> Option<Vec<&[TokenKind]>> {
    let mut arguments = Vec::new();
    let mut start = 0;
    let mut depth = 0_u32;
    for (index, token) in tokens.iter().enumerate() {
        match token {
            TokenKind::Function(_) | TokenKind::OpenParen => depth = depth.saturating_add(1),
            TokenKind::CloseParen => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
            }
            TokenKind::Comma if depth == 0 => {
                let argument = trim_token_whitespace(&tokens[start..index]);
                if argument.is_empty() {
                    return None;
                }
                arguments.push(argument);
                start = index + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    let final_argument = trim_token_whitespace(&tokens[start..]);
    if final_argument.is_empty() {
        return None;
    }
    arguments.push(final_argument);
    Some(arguments)
}

fn single_argument_ident(tokens: &[TokenKind]) -> Option<&str> {
    let [TokenKind::Ident(value)] = trim_token_whitespace(tokens) else {
        return None;
    };
    Some(value)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CounterStyle {
    Decimal,
    DecimalLeadingZero,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
}

fn parse_counter_style(name: &str) -> Option<CounterStyle> {
    match name.to_ascii_lowercase().as_str() {
        "decimal" => Some(CounterStyle::Decimal),
        "decimal-leading-zero" => Some(CounterStyle::DecimalLeadingZero),
        "lower-alpha" | "lower-latin" => Some(CounterStyle::LowerAlpha),
        "upper-alpha" | "upper-latin" => Some(CounterStyle::UpperAlpha),
        "lower-roman" => Some(CounterStyle::LowerRoman),
        "upper-roman" => Some(CounterStyle::UpperRoman),
        _ => None,
    }
}

fn format_counter(value: i32, style: CounterStyle) -> String {
    match style {
        CounterStyle::Decimal => value.to_string(),
        CounterStyle::DecimalLeadingZero => {
            if (0..=9).contains(&value) {
                format!("0{value}")
            } else if (-9..=-1).contains(&value) {
                format!("-0{}", value.unsigned_abs())
            } else {
                value.to_string()
            }
        }
        CounterStyle::LowerAlpha => format_alpha_counter(value, false),
        CounterStyle::UpperAlpha => format_alpha_counter(value, true),
        CounterStyle::LowerRoman => format_roman_counter(value, false),
        CounterStyle::UpperRoman => format_roman_counter(value, true),
    }
}

fn format_alpha_counter(value: i32, uppercase: bool) -> String {
    if value <= 0 {
        return value.to_string();
    }

    let mut value = i64::from(value);
    let mut chars = Vec::new();
    while value > 0 {
        value -= 1;
        let ch = (b'a' + (value % 26) as u8) as char;
        chars.push(if uppercase {
            ch.to_ascii_uppercase()
        } else {
            ch
        });
        value /= 26;
    }
    chars.into_iter().rev().collect()
}

fn format_roman_counter(value: i32, uppercase: bool) -> String {
    if !(1..=3999).contains(&value) {
        return value.to_string();
    }

    const ROMAN: &[(i32, &str)] = &[
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut remaining = value;
    let mut output = String::new();
    for &(amount, numeral) in ROMAN {
        while remaining >= amount {
            remaining -= amount;
            output.push_str(numeral);
        }
    }
    if uppercase {
        output
    } else {
        output.to_ascii_lowercase()
    }
}

fn inherited_base(parent: Option<ComputedStyle>) -> ComputedStyle {
    let initial = ComputedStyle::initial();
    match parent {
        Some(parent) => ComputedStyle {
            display: initial.display,
            flex_wrap: initial.flex_wrap,
            flex_direction: initial.flex_direction,
            flex_gap: initial.flex_gap,
            margin_trim: initial.margin_trim,
            justify_content: initial.justify_content,
            justify_items: initial.justify_items,
            justify_self: initial.justify_self,
            grid_full_row: initial.grid_full_row,
            align_items: initial.align_items,
            align_content: initial.align_content,
            align_self: initial.align_self,
            order: initial.order,
            flex_grow: initial.flex_grow,
            flex_shrink: initial.flex_shrink,
            flex_basis: initial.flex_basis,
            position: initial.position,
            z_index: initial.z_index,
            float_side: initial.float_side,
            clear: initial.clear,
            inset: initial.inset,
            color: parent.color,
            font_size_px: parent.font_size_px,
            font_weight: parent.font_weight,
            font_style: parent.font_style,
            line_height: parent.line_height,
            direction: parent.direction,
            text_align: parent.text_align,
            vertical_align: initial.vertical_align,
            white_space: parent.white_space,
            visibility: parent.visibility,
            pointer_events: parent.pointer_events,
            overflow: initial.overflow,
            overflow_x: initial.overflow_x,
            overflow_y: initial.overflow_y,
            text_decoration_line: parent.text_decoration_line,
            letter_spacing_px: parent.letter_spacing_px,
            word_spacing_px: parent.word_spacing_px,
            text_transform: parent.text_transform,
            background_color: initial.background_color,
            background_color_value: initial.background_color_value,
            border_currentcolor: initial.border_currentcolor,
            opacity: initial.opacity,
            invert_filter: initial.invert_filter,
            margin: initial.margin,
            padding: initial.padding,
            border: initial.border,
            width: initial.width,
            min_width: initial.min_width,
            max_width: initial.max_width,
            height: initial.height,
            min_height: initial.min_height,
            max_height: initial.max_height,
            box_sizing: initial.box_sizing,
            border_collapse: parent.border_collapse,
            border_spacing: parent.border_spacing,
            table_layout: initial.table_layout,
            caption_side: parent.caption_side,
        },
        None => initial,
    }
}

fn apply_ua_defaults(style: &mut ComputedStyle, element: &ElementData) {
    let tag = element.tag_name.as_str();
    let hidden = element.namespace_uri.as_deref() == Some("http://www.w3.org/1999/xhtml")
        && element.attributes.iter().any(|a| a.name == "hidden");
    style.display = if hidden || hidden_tag(tag) {
        Display::None
    } else {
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
            _ if block_tag(tag) => Display::Block,
            _ => Display::Inline,
        }
    };

    match tag {
        "table" => {
            style.box_sizing = BoxSizing::BorderBox;
            style.border_spacing = BorderSpacing {
                horizontal_px: 2.0,
                vertical_px: 2.0,
            };
        }
        "td" | "th" => {
            let one = LengthPercentage::Px(1.0);
            style.padding = PaddingEdges {
                top: one,
                right: one,
                bottom: one,
                left: one,
            };
            if tag == "th" {
                style.font_weight = ComputedFontWeight::Bold;
            }
        }
        "caption" => {
            style.text_align = TextAlign::Center;
        }
        "img" => {
            let dimension = |name: &str| {
                element
                    .attributes
                    .iter()
                    .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
                    .and_then(|attribute| attribute.value.trim().parse::<u32>().ok())
                    .filter(|value| *value <= 4096)
                    .map(|value| LengthPercentage::Px(value as f32))
            };
            style.width = dimension("width");
            style.height = dimension("height");
        }
        "a" if element
            .attributes
            .iter()
            .any(|attribute| attribute.name.eq_ignore_ascii_case("href")) =>
        {
            style.color = CssColor::LINK;
            style.text_decoration_line.underline = true;
        }
        "h1" => {
            style.font_size_px = 34.0;
            style.font_weight = ComputedFontWeight::Bold;
            style.margin.top = MarginValue::Length(LengthPercentage::Px(8.0));
            style.margin.bottom = MarginValue::Length(LengthPercentage::Px(16.0));
        }
        "h2" => {
            style.font_size_px = 28.0;
            style.font_weight = ComputedFontWeight::Bold;
            style.margin.top = MarginValue::Length(LengthPercentage::Px(8.0));
            style.margin.bottom = MarginValue::Length(LengthPercentage::Px(14.0));
        }
        "h3" => {
            style.font_size_px = 23.0;
            style.font_weight = ComputedFontWeight::Bold;
            style.margin.top = MarginValue::Length(LengthPercentage::Px(6.0));
            style.margin.bottom = MarginValue::Length(LengthPercentage::Px(12.0));
        }
        "h4" | "h5" | "h6" => {
            style.font_size_px = 18.0;
            style.font_weight = ComputedFontWeight::Bold;
            style.margin.top = MarginValue::Length(LengthPercentage::Px(6.0));
            style.margin.bottom = MarginValue::Length(LengthPercentage::Px(12.0));
        }
        "p" | "li" => {
            style.margin.bottom = MarginValue::Length(LengthPercentage::Px(12.0));
        }
        "b" | "strong" => style.font_weight = ComputedFontWeight::Bold,
        "i" | "em" => style.font_style = FontStyle::Italic,
        "u" => style.text_decoration_line.underline = true,
        "s" | "strike" | "del" => style.text_decoration_line.line_through = true,
        "pre" => style.white_space = WhiteSpace::Pre,
        _ => {}
    }
}

fn hidden_tag(tag: &str) -> bool {
    matches!(
        tag,
        "head" | "title" | "style" | "script" | "meta" | "link" | "template"
    )
}

fn block_tag(tag: &str) -> bool {
    matches!(
        tag,
        "html"
            | "body"
            | "div"
            | "main"
            | "article"
            | "section"
            | "form"
            | "details"
            | "summary"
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

fn apply_author_declarations(
    style: &mut ComputedStyle,
    parent_style: Option<ComputedStyle>,
    declarations: &[MatchedDeclaration],
) {
    if let Some((_, value)) = winning_value(declarations, "display", parse_display) {
        style.display = resolve_display(value, parent_style);
    }
    if let Some((_, value)) = winning_value(declarations, "flex-direction", parse_flex_direction) {
        style.flex_direction = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.flex_direction),
            FlexDirection::Row,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "flex-wrap", parse_flex_wrap) {
        style.flex_wrap = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.flex_wrap),
            FlexWrap::NoWrap,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "justify-content", parse_justify_content)
    {
        style.justify_content = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.justify_content),
            JustifyContent::Start,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "justify-items", parse_align_items) {
        style.justify_items = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.justify_items),
            AlignItems::Stretch,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "justify-self", parse_align_self) {
        style.justify_self =
            resolve_non_inherited(value, parent_style.map(|parent| parent.justify_self), None);
    }
    if let Some((_, value)) = winning_value(declarations, "grid-column", grid::parse_column) {
        style.grid_full_row = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.grid_full_row),
            false,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "align-items", parse_align_items) {
        style.align_items = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.align_items),
            AlignItems::Stretch,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "align-content", parse_align_content) {
        style.align_content = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.align_content),
            AlignContent::Stretch,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "align-self", parse_align_self) {
        style.align_self =
            resolve_non_inherited(value, parent_style.map(|parent| parent.align_self), None);
    }
    if let Some((_, value)) = winning_value(declarations, "order", parse_order) {
        style.order = resolve_non_inherited(value, parent_style.map(|parent| parent.order), 0);
    }
    let shorthand = winning_value(declarations, "flex", |tokens| {
        parse_flex_shorthand(tokens, style.font_size_px)
    });
    if let Some((_, value)) = shorthand {
        let parent_flex = parent_style.map(|parent| FlexShorthand {
            grow: parent.flex_grow,
            shrink: parent.flex_shrink,
            basis: parent.flex_basis,
        });
        let resolved = resolve_non_inherited(value, parent_flex, FlexShorthand::INITIAL);
        style.flex_grow = resolved.grow;
        style.flex_shrink = resolved.shrink;
        style.flex_basis = resolved.basis;
    }
    // Each longhand participates in the same cascade as the shorthand.
    // A weaker longhand must not override a stronger shorthand rule.
    let wins_shorthand = |matched: &MatchedDeclaration| {
        shorthand.is_some_and(|(short, _)| cascade_key(short) > cascade_key(matched))
    };
    if let Some((matched, value)) = winning_value(declarations, "flex-grow", parse_flex_grow)
        && !wins_shorthand(matched)
    {
        style.flex_grow =
            resolve_non_inherited(value, parent_style.map(|parent| parent.flex_grow), 0.0);
    }
    if let Some((matched, value)) = winning_value(declarations, "flex-shrink", parse_flex_grow)
        && !wins_shorthand(matched)
    {
        style.flex_shrink =
            resolve_non_inherited(value, parent_style.map(|parent| parent.flex_shrink), 1.0);
    }
    if let Some((matched, value)) = winning_value(declarations, "flex-basis", |tokens| {
        parse_flex_basis(tokens, style.font_size_px)
    }) && !wins_shorthand(matched)
    {
        style.flex_basis =
            resolve_non_inherited(value, parent_style.map(|parent| parent.flex_basis), None);
    }
    if let Some((_, value)) = winning_value(declarations, "position", parse_position) {
        style.position = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.position),
            Position::Static,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "z-index", parse_z_index) {
        style.z_index =
            resolve_non_inherited(value, parent_style.map(|parent| parent.z_index), None);
    }
    if let Some((_, value)) = winning_value(declarations, "float", parse_float) {
        style.float_side = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.float_side),
            FloatSide::None,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "clear", parse_clear) {
        style.clear =
            resolve_non_inherited(value, parent_style.map(|parent| parent.clear), Clear::None);
    }
    let inherited_color = parent_style.map_or(CssColor::BLACK, |parent| parent.color);
    if let Some((_, value)) = winning_value(declarations, "color", parse_color) {
        style.color = resolve_color_property(value, inherited_color);
    }

    let parent_font_size = parent_style
        .map(|parent| parent.font_size_px)
        .unwrap_or(ComputedStyle::initial().font_size_px);
    if let Some((_, value)) = winning_value(declarations, "font-size", |tokens| {
        parse_font_size(tokens, parent_font_size)
    }) {
        style.font_size_px = resolve_inherited(
            value,
            parent_style.map(|parent| parent.font_size_px),
            ComputedStyle::initial().font_size_px,
        );
    }
    style.flex_gap = resolve_flex_gap(
        declarations,
        parent_style.map(|parent| parent.flex_gap),
        style.font_size_px,
    );
    if let Some((_, value)) = winning_value(declarations, "top", |tokens| {
        parse_inset(tokens, style.font_size_px, true)
    }) {
        style.inset.top =
            resolve_non_inherited(value, parent_style.map(|parent| parent.inset.top), None);
    }
    if let Some((_, value)) = winning_value(declarations, "right", |tokens| {
        parse_inset(tokens, style.font_size_px, true)
    }) {
        style.inset.right =
            resolve_non_inherited(value, parent_style.map(|parent| parent.inset.right), None);
    }
    if let Some((_, value)) = winning_value(declarations, "bottom", |tokens| {
        parse_inset(tokens, style.font_size_px, true)
    }) {
        style.inset.bottom =
            resolve_non_inherited(value, parent_style.map(|parent| parent.inset.bottom), None);
    }
    if let Some((_, value)) = winning_value(declarations, "left", |tokens| {
        parse_inset(tokens, style.font_size_px, true)
    }) {
        style.inset.left =
            resolve_non_inherited(value, parent_style.map(|parent| parent.inset.left), None);
    }
    if let Some((_, value)) = winning_value(declarations, "font-weight", parse_font_weight) {
        style.font_weight = resolve_inherited(
            value,
            parent_style.map(|parent| parent.font_weight),
            ComputedFontWeight::Normal,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "font-style", parse_font_style) {
        style.font_style = resolve_inherited(
            value,
            parent_style.map(|parent| parent.font_style),
            FontStyle::Normal,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "line-height", |tokens| {
        parse_line_height(tokens, style.font_size_px)
    }) {
        style.line_height = resolve_inherited(
            value,
            parent_style.map(|parent| parent.line_height),
            ComputedLineHeight::Normal,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "direction", parse_direction) {
        style.direction = resolve_inherited(
            value,
            parent_style.map(|parent| parent.direction),
            Direction::Ltr,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "text-align", parse_text_align) {
        style.text_align = resolve_inherited(
            value,
            parent_style.map(|parent| parent.text_align),
            TextAlign::Start,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "vertical-align", parse_vertical_align) {
        style.vertical_align = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.vertical_align),
            VerticalAlign::Baseline,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "white-space", parse_white_space) {
        style.white_space = resolve_inherited(
            value,
            parent_style.map(|parent| parent.white_space),
            WhiteSpace::Normal,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "visibility", parse_visibility) {
        style.visibility = resolve_inherited(
            value,
            parent_style.map(|parent| parent.visibility),
            Visibility::Visible,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "pointer-events", parse_pointer_events) {
        style.pointer_events = resolve_inherited(
            value,
            parent_style.map(|parent| parent.pointer_events),
            PointerEvents::Auto,
        );
    }
    let shorthand_overflow = winning_value(declarations, "overflow", parse_overflow);
    if let Some((_, value)) = shorthand_overflow {
        style.overflow = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.overflow),
            Overflow::Visible,
        );
    }
    for (axis, target) in [
        ("overflow-x", &mut style.overflow_x),
        ("overflow-y", &mut style.overflow_y),
    ] {
        let longhand = winning_value(declarations, axis, parse_overflow);
        let winner = match (shorthand_overflow, longhand) {
            (Some(short), Some(long)) => Some(if cascade_key(long.0) >= cascade_key(short.0) {
                long
            } else {
                short
            }),
            (Some(short), None) => Some(short),
            (None, Some(long)) => Some(long),
            (None, None) => None,
        };
        if let Some((_, value)) = winner {
            *target = resolve_non_inherited(
                value,
                parent_style.map(|parent| {
                    if axis == "overflow-x" {
                        parent.overflow_x
                    } else {
                        parent.overflow_y
                    }
                }),
                Overflow::Visible,
            );
        }
    }
    if let Some((_, value)) = winning_text_decoration(declarations) {
        style.text_decoration_line = resolve_inherited(
            value,
            parent_style.map(|parent| parent.text_decoration_line),
            TextDecorationLine::NONE,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "letter-spacing", |tokens| {
        parse_spacing(tokens, style.font_size_px, false)
    }) {
        style.letter_spacing_px = resolve_inherited(
            value,
            parent_style.map(|parent| parent.letter_spacing_px),
            0.0,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "word-spacing", |tokens| {
        parse_spacing(tokens, style.font_size_px, true)
    }) {
        style.word_spacing_px = resolve_inherited(
            value,
            parent_style.map(|parent| parent.word_spacing_px),
            0.0,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "text-transform", parse_text_transform) {
        style.text_transform = resolve_inherited(
            value,
            parent_style.map(|parent| parent.text_transform),
            TextTransform::None,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "opacity", parse_opacity) {
        style.opacity = resolve_non_inherited(value, parent_style.map(|p| p.opacity), 1.0);
    }
    if let Some((_, value)) = winning_value(declarations, "filter", parse_invert_filter) {
        style.invert_filter =
            resolve_non_inherited(value, parent_style.map(|p| p.invert_filter), 0.0);
    }
    if let Some((_, value)) = winning_background_color(declarations) {
        style.background_color_value = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.background_color_value),
            ComputedColorValue::Absolute(CssColor::TRANSPARENT),
        );
        style.background_color = resolve_computed_color(style.background_color_value, style.color);
    }

    if let Some((_, value)) = winning_value(declarations, "box-sizing", parse_box_sizing) {
        style.box_sizing = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.box_sizing),
            BoxSizing::ContentBox,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "border-collapse", parse_border_collapse)
    {
        style.border_collapse = resolve_inherited(
            value,
            parent_style.map(|parent| parent.border_collapse),
            BorderCollapse::Separate,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "border-spacing", |tokens| {
        parse_border_spacing(tokens, style.font_size_px)
    }) {
        style.border_spacing = resolve_inherited(
            value,
            parent_style.map(|parent| parent.border_spacing),
            BorderSpacing::ZERO,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "table-layout", parse_table_layout) {
        style.table_layout = resolve_non_inherited(
            value,
            parent_style.map(|parent| parent.table_layout),
            TableLayout::Auto,
        );
    }
    if let Some((_, value)) = winning_value(declarations, "caption-side", parse_caption_side) {
        style.caption_side = resolve_inherited(
            value,
            parent_style.map(|parent| parent.caption_side),
            CaptionSide::Top,
        );
    }

    apply_margin_declarations(style, parent_style, declarations);
    apply_padding_declarations(style, parent_style, declarations);
    apply_border_declarations(style, parent_style, declarations);

    if let Some((_, value)) = winning_value(declarations, "width", |tokens| {
        parse_optional_size(tokens, style.font_size_px, true)
    }) {
        style.width = resolve_non_inherited(value, parent_style.map(|parent| parent.width), None);
    }
    style.min_width = resolve_optional_size_property(
        declarations,
        "min-width",
        style.font_size_px,
        parent_style.map(|parent| parent.min_width),
        None,
        true,
    );
    style.max_width = resolve_optional_size_property(
        declarations,
        "max-width",
        style.font_size_px,
        parent_style.map(|parent| parent.max_width),
        None,
        false,
    );
    if let Some((_, value)) = winning_value(declarations, "height", |tokens| {
        parse_optional_size(tokens, style.font_size_px, true)
    }) {
        style.height = resolve_non_inherited(value, parent_style.map(|parent| parent.height), None);
    }
    style.min_height = resolve_optional_size_property(
        declarations,
        "min-height",
        style.font_size_px,
        parent_style.map(|parent| parent.min_height),
        None,
        true,
    );
    style.max_height = resolve_optional_size_property(
        declarations,
        "max-height",
        style.font_size_px,
        parent_style.map(|parent| parent.max_height),
        None,
        false,
    );
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Specified<T> {
    Value(T),
    Inherit,
    Initial,
    Unset,
}

fn parsed_or_unset<T>(
    matched: &MatchedDeclaration,
    parsed: Option<Specified<T>>,
) -> Option<Specified<T>> {
    parsed.or_else(|| matched.value_from_var.then_some(Specified::Unset))
}

fn winning_value<'a, T, F>(
    declarations: &'a [MatchedDeclaration],
    property: &str,
    parse: F,
) -> Option<(&'a MatchedDeclaration, Specified<T>)>
where
    F: Fn(&[TokenKind]) -> Option<Specified<T>>,
{
    declarations
        .iter()
        .filter(|matched| matched.declaration.name == property)
        .filter_map(|matched| {
            parsed_or_unset(matched, parse(&matched.declaration.value))
                .map(|value| (matched, value))
        })
        .max_by(|(left, _), (right, _)| cascade_key(left).cmp(&cascade_key(right)))
}

fn cascade_key(matched: &MatchedDeclaration) -> (bool, bool, Specificity, usize) {
    (
        matched.declaration.important,
        matched.source == StyleSource::Inline,
        matched.specificity,
        matched.source_order,
    )
}

fn resolve_display(value: Specified<Display>, parent: Option<ComputedStyle>) -> Display {
    match value {
        Specified::Value(value) => value,
        Specified::Inherit => parent.map_or(Display::Inline, |parent| parent.display),
        Specified::Initial | Specified::Unset => Display::Inline,
    }
}

fn resolve_inherited<T: Copy>(value: Specified<T>, parent: Option<T>, initial: T) -> T {
    match value {
        Specified::Value(value) => value,
        Specified::Inherit | Specified::Unset => parent.unwrap_or(initial),
        Specified::Initial => initial,
    }
}

fn resolve_non_inherited<T: Copy>(value: Specified<T>, parent: Option<T>, initial: T) -> T {
    match value {
        Specified::Value(value) => value,
        Specified::Inherit => parent.unwrap_or(initial),
        Specified::Initial | Specified::Unset => initial,
    }
}

fn parse_display(tokens: &[TokenKind]) -> Option<Specified<Display>> {
    let values = significant_tokens(tokens)
        .map(|token| match token {
            TokenKind::Ident(value) => Some(value.to_ascii_lowercase()),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;

    if values.len() == 2 {
        if values.iter().any(|value| value == "block") && values.iter().any(|value| value == "grid")
        {
            return Some(Specified::Value(Display::Grid));
        }
        if values.iter().any(|v| v == "inline") && values.iter().any(|v| v == "grid") {
            return Some(Specified::Value(Display::InlineGrid));
        }
        let has_flow_root = values.iter().any(|value| value == "flow-root");
        let has_list_item = values.iter().any(|value| value == "list-item");
        if has_flow_root && has_list_item {
            return Some(Specified::Value(Display::FlowRootListItem));
        }
        return None;
    }

    let [value] = values.as_slice() else {
        return None;
    };
    match value.as_str() {
        "inline" => Some(Specified::Value(Display::Inline)),
        "inline-block" => Some(Specified::Value(Display::InlineBlock)),
        "block" => Some(Specified::Value(Display::Block)),
        "flow-root" => Some(Specified::Value(Display::FlowRoot)),
        "list-item" => Some(Specified::Value(Display::ListItem)),
        "inline-table" => Some(Specified::Value(Display::InlineTable)),
        "flex" => Some(Specified::Value(Display::Flex)),
        "inline-flex" => Some(Specified::Value(Display::InlineFlex)),
        "grid" => Some(Specified::Value(Display::Grid)),
        "inline-grid" => Some(Specified::Value(Display::InlineGrid)),
        "table" => Some(Specified::Value(Display::Table)),
        "table-caption" => Some(Specified::Value(Display::TableCaption)),
        "table-column-group" => Some(Specified::Value(Display::TableColumnGroup)),
        "table-column" => Some(Specified::Value(Display::TableColumn)),
        "table-header-group" => Some(Specified::Value(Display::TableHeaderGroup)),
        "table-row-group" => Some(Specified::Value(Display::TableRowGroup)),
        "table-footer-group" => Some(Specified::Value(Display::TableFooterGroup)),
        "table-row" => Some(Specified::Value(Display::TableRow)),
        "table-cell" => Some(Specified::Value(Display::TableCell)),
        "contents" => Some(Specified::Value(Display::Contents)),
        "none" => Some(Specified::Value(Display::None)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_position(tokens: &[TokenKind]) -> Option<Specified<Position>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "static" => Some(Specified::Value(Position::Static)),
        "relative" => Some(Specified::Value(Position::Relative)),
        "absolute" => Some(Specified::Value(Position::Absolute)),
        "fixed" => Some(Specified::Value(Position::Fixed)),
        "sticky" => Some(Specified::Value(Position::Sticky)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_order(tokens: &[TokenKind]) -> Option<Specified<i32>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| 0));
    }
    let TokenKind::Number(value) = single_significant_token(tokens)? else {
        return None;
    };
    Some(Specified::Value(value.parse::<i32>().ok()?))
}

fn parse_z_index(tokens: &[TokenKind]) -> Option<Specified<Option<i32>>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| None));
    }
    if single_ident(tokens).is_some_and(|word| word.eq_ignore_ascii_case("auto")) {
        return Some(Specified::Value(None));
    }
    let TokenKind::Number(value) = single_significant_token(tokens)? else {
        return None;
    };
    Some(Specified::Value(Some(value.parse::<i32>().ok()?)))
}

fn parse_float(tokens: &[TokenKind]) -> Option<Specified<FloatSide>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "none" => Some(Specified::Value(FloatSide::None)),
        "left" => Some(Specified::Value(FloatSide::Left)),
        "right" => Some(Specified::Value(FloatSide::Right)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_clear(tokens: &[TokenKind]) -> Option<Specified<Clear>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "none" => Some(Specified::Value(Clear::None)),
        "left" => Some(Specified::Value(Clear::Left)),
        "right" => Some(Specified::Value(Clear::Right)),
        "both" => Some(Specified::Value(Clear::Both)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_inset(
    tokens: &[TokenKind],
    font_px: f32,
    allow_percent: bool,
) -> Option<Specified<Option<LengthPercentage>>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| None));
    }
    if single_ident(tokens).is_some_and(|value| value.eq_ignore_ascii_case("auto")) {
        return Some(Specified::Value(None));
    }
    if let Some(value) = crate::calc::computed_length(tokens, font_px) {
        if !allow_percent && !matches!(value, LengthPercentage::Px(_)) {
            return None;
        }
        return Some(Specified::Value(Some(value)));
    }
    let value = parse_length_percentage_token(
        single_significant_token(tokens)?,
        font_px,
        true,
        allow_percent,
    )?;
    Some(Specified::Value(Some(value)))
}

fn parse_font_style(tokens: &[TokenKind]) -> Option<Specified<FontStyle>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "normal" => Some(Specified::Value(FontStyle::Normal)),
        "italic" => Some(Specified::Value(FontStyle::Italic)),
        "oblique" => Some(Specified::Value(FontStyle::Oblique)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_font_weight(tokens: &[TokenKind]) -> Option<Specified<ComputedFontWeight>> {
    if let Some(ident) = single_ident(tokens) {
        return match ident.to_ascii_lowercase().as_str() {
            "normal" => Some(Specified::Value(ComputedFontWeight::Normal)),
            "bold" => Some(Specified::Value(ComputedFontWeight::Bold)),
            "bolder" => Some(Specified::Value(ComputedFontWeight::Bold)),
            "lighter" => Some(Specified::Value(ComputedFontWeight::Normal)),
            "inherit" => Some(Specified::Inherit),
            "initial" => Some(Specified::Initial),
            "unset" => Some(Specified::Unset),
            _ => None,
        };
    }

    let TokenKind::Number(number) = single_significant_token(tokens)? else {
        return None;
    };
    let value = parse_number(number)?;
    if value.fract() != 0.0 || !(1.0..=1000.0).contains(&value) {
        return None;
    }
    let weight = if value < 550.0 {
        ComputedFontWeight::Normal
    } else {
        ComputedFontWeight::Bold
    };
    Some(Specified::Value(weight))
}

fn parse_white_space(tokens: &[TokenKind]) -> Option<Specified<WhiteSpace>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "normal" => Some(Specified::Value(WhiteSpace::Normal)),
        "nowrap" => Some(Specified::Value(WhiteSpace::NoWrap)),
        "pre" => Some(Specified::Value(WhiteSpace::Pre)),
        "pre-wrap" => Some(Specified::Value(WhiteSpace::PreWrap)),
        "pre-line" => Some(Specified::Value(WhiteSpace::PreLine)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_flex_direction(tokens: &[TokenKind]) -> Option<Specified<FlexDirection>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "row" => Some(Specified::Value(FlexDirection::Row)),
        "row-reverse" => Some(Specified::Value(FlexDirection::RowReverse)),
        "column" => Some(Specified::Value(FlexDirection::Column)),
        "column-reverse" => Some(Specified::Value(FlexDirection::ColumnReverse)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_flex_wrap(tokens: &[TokenKind]) -> Option<Specified<FlexWrap>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "nowrap" => Some(Specified::Value(FlexWrap::NoWrap)),
        "wrap" => Some(Specified::Value(FlexWrap::Wrap)),
        "wrap-reverse" => Some(Specified::Value(FlexWrap::WrapReverse)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_justify_content(tokens: &[TokenKind]) -> Option<Specified<JustifyContent>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "flex-start" | "normal" => Some(Specified::Value(JustifyContent::Start)),
        "flex-end" => Some(Specified::Value(JustifyContent::End)),
        "start" => Some(Specified::Value(JustifyContent::InlineStart)),
        "end" => Some(Specified::Value(JustifyContent::InlineEnd)),
        "left" => Some(Specified::Value(JustifyContent::Left)),
        "right" => Some(Specified::Value(JustifyContent::Right)),
        "center" => Some(Specified::Value(JustifyContent::Center)),
        "space-between" => Some(Specified::Value(JustifyContent::SpaceBetween)),
        "space-around" => Some(Specified::Value(JustifyContent::SpaceAround)),
        "space-evenly" => Some(Specified::Value(JustifyContent::SpaceEvenly)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_align_content(tokens: &[TokenKind]) -> Option<Specified<AlignContent>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "stretch" | "normal" => Some(Specified::Value(AlignContent::Stretch)),
        "flex-start" => Some(Specified::Value(AlignContent::Start)),
        "flex-end" => Some(Specified::Value(AlignContent::End)),
        "start" => Some(Specified::Value(AlignContent::PhysicalStart)),
        "end" => Some(Specified::Value(AlignContent::PhysicalEnd)),
        "center" => Some(Specified::Value(AlignContent::Center)),
        "space-between" => Some(Specified::Value(AlignContent::SpaceBetween)),
        "space-around" => Some(Specified::Value(AlignContent::SpaceAround)),
        "space-evenly" => Some(Specified::Value(AlignContent::SpaceEvenly)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_align_items(tokens: &[TokenKind]) -> Option<Specified<AlignItems>> {
    let mut values = significant_tokens(tokens);
    let TokenKind::Ident(first) = values.next()? else {
        return None;
    };
    if let Some(second) = values.next() {
        if !matches!(second, TokenKind::Ident(word) if word.eq_ignore_ascii_case("baseline"))
            || values.next().is_some()
        {
            return None;
        }
        return match first.to_ascii_lowercase().as_str() {
            "first" => Some(Specified::Value(AlignItems::Baseline)),
            "last" => Some(Specified::Value(AlignItems::LastBaseline)),
            _ => None,
        };
    }
    match first.to_ascii_lowercase().as_str() {
        "stretch" | "normal" => Some(Specified::Value(AlignItems::Stretch)),
        "flex-start" => Some(Specified::Value(AlignItems::Start)),
        "flex-end" => Some(Specified::Value(AlignItems::End)),
        "start" | "self-start" => Some(Specified::Value(AlignItems::PhysicalStart)),
        "end" | "self-end" => Some(Specified::Value(AlignItems::PhysicalEnd)),
        "center" => Some(Specified::Value(AlignItems::Center)),
        "baseline" => Some(Specified::Value(AlignItems::Baseline)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_align_self(tokens: &[TokenKind]) -> Option<Specified<Option<AlignItems>>> {
    if single_ident(tokens).is_some_and(|word| word.eq_ignore_ascii_case("auto")) {
        return Some(Specified::Value(None));
    }
    parse_align_items(tokens).map(|value| value.map(Some))
}

fn parse_flex_grow(tokens: &[TokenKind]) -> Option<Specified<f32>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| 0.0));
    }
    let TokenKind::Number(value) = single_significant_token(tokens)? else {
        return None;
    };
    let factor = parse_number(value)?;
    (factor.is_finite() && (0.0..=4096.0).contains(&factor)).then_some(Specified::Value(factor))
}

/// A bounded row-direction flex basis: auto, pixels/font-relative lengths,
/// or percentages resolved against the flex container's content width.
fn parse_flex_basis(
    tokens: &[TokenKind],
    font_px: f32,
) -> Option<Specified<Option<LengthPercentage>>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| None));
    }
    if single_ident(tokens).is_some_and(|value| value.eq_ignore_ascii_case("auto")) {
        return Some(Specified::Value(None));
    }
    let value =
        parse_length_percentage_token(single_significant_token(tokens)?, font_px, false, true)?;
    match value {
        LengthPercentage::Px(px) if px.is_finite() && (0.0..=100_000.0).contains(&px) => {}
        LengthPercentage::Percent(pct) if pct.is_finite() && (0.0..=100.0).contains(&pct) => {}
        _ => return None,
    }
    Some(Specified::Value(Some(value)))
}

/// Row-flex shorthand represented as its three independently cascaded
/// longhand values. `flex:1` has a 0% basis, unlike `flex:auto`.
#[derive(Debug, Clone, Copy)]
struct FlexShorthand {
    grow: f32,
    shrink: f32,
    basis: Option<LengthPercentage>,
}

impl FlexShorthand {
    const INITIAL: Self = Self {
        grow: 0.0,
        shrink: 1.0,
        basis: None,
    };
}

fn parse_flex_shorthand(tokens: &[TokenKind], font_px: f32) -> Option<Specified<FlexShorthand>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| FlexShorthand::INITIAL));
    }
    if let Some(ident) = single_ident(tokens) {
        return match ident.to_ascii_lowercase().as_str() {
            "none" => Some(Specified::Value(FlexShorthand {
                grow: 0.0,
                shrink: 0.0,
                basis: None,
            })),
            "auto" => Some(Specified::Value(FlexShorthand {
                grow: 1.0,
                shrink: 1.0,
                basis: None,
            })),
            _ => None,
        };
    }
    let values: Vec<&TokenKind> = significant_tokens(tokens).collect();
    if values.is_empty() || values.len() > 3 {
        return None;
    }
    let mut grow: Option<f32> = None;
    let mut shrink: Option<f32> = None;
    let mut basis: Option<Option<LengthPercentage>> = None;
    for token in values {
        if let TokenKind::Number(number) = token {
            let factor = parse_number(number)?;
            if !factor.is_finite() || !(0.0..=4096.0).contains(&factor) {
                return None;
            }
            if grow.is_none() {
                grow = Some(factor);
            } else if shrink.is_none() {
                shrink = Some(factor);
            } else {
                return None;
            }
        } else {
            let Some(Specified::Value(parsed)) =
                parse_flex_basis(std::slice::from_ref(token), font_px)
            else {
                return None;
            };
            if basis.replace(parsed).is_some() {
                return None;
            }
        }
    }
    let numeric = grow.is_some();
    if !numeric && basis.is_none() {
        return None;
    }
    Some(Specified::Value(FlexShorthand {
        grow: grow.unwrap_or(1.0),
        shrink: shrink.unwrap_or(1.0),
        basis: basis.unwrap_or(if numeric {
            Some(LengthPercentage::Percent(0.0))
        } else {
            None
        }),
    }))
}

fn resolve_flex_gap(
    declarations: &[MatchedDeclaration],
    parent: Option<FlexGap>,
    font_px: f32,
) -> FlexGap {
    let shorthand = winning_value(declarations, "gap", |tokens| {
        parse_flex_gap(tokens, font_px)
    });
    let axis = |property, component: fn(FlexGap) -> LengthPercentage| {
        let longhand = winning_value(declarations, property, |tokens| {
            if let Some(keyword) = global_keyword(tokens) {
                return Some(keyword.map(|()| LengthPercentage::ZERO));
            }
            parse_gap_token(single_significant_token(tokens)?, font_px).map(Specified::Value)
        });
        let value = shorthand
            .map(|(rule, gap)| (rule, gap.map(component)))
            .into_iter()
            .chain(longhand)
            .max_by_key(|(rule, _)| cascade_key(rule));
        value.map_or(LengthPercentage::ZERO, |(_, value)| {
            resolve_non_inherited(value, parent.map(component), LengthPercentage::ZERO)
        })
    };
    FlexGap {
        row: axis("row-gap", |gap| gap.row),
        column: axis("column-gap", |gap| gap.column),
    }
}

fn parse_gap_token(token: &TokenKind, font_px: f32) -> Option<LengthPercentage> {
    if matches!(token, TokenKind::Ident(word) if word.eq_ignore_ascii_case("normal")) {
        return Some(LengthPercentage::ZERO);
    }
    match parse_length_percentage_token(token, font_px, false, true)? {
        LengthPercentage::Px(px) if px > 4096.0 => None,
        value => Some(value),
    }
}

/// CSS gap shorthand: first length is row gap, optional second is column gap.
fn parse_flex_gap(tokens: &[TokenKind], font_px: f32) -> Option<Specified<FlexGap>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| FlexGap::ZERO));
    }
    let mut values = significant_tokens(tokens);
    let row = parse_gap_token(values.next()?, font_px)?;
    let column = match values.next() {
        Some(token) => parse_gap_token(token, font_px)?,
        None => row,
    };
    if values.next().is_some() {
        return None;
    }
    Some(Specified::Value(FlexGap { row, column }))
}

fn parse_overflow(tokens: &[TokenKind]) -> Option<Specified<Overflow>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "visible" => Some(Specified::Value(Overflow::Visible)),
        "hidden" => Some(Specified::Value(Overflow::Hidden)),
        "clip" => Some(Specified::Value(Overflow::Clip)),
        "scroll" => Some(Specified::Value(Overflow::Scroll)),
        "auto" => Some(Specified::Value(Overflow::Auto)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_pointer_events(tokens: &[TokenKind]) -> Option<Specified<PointerEvents>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "auto" => Some(Specified::Value(PointerEvents::Auto)),
        "none" => Some(Specified::Value(PointerEvents::None)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_visibility(tokens: &[TokenKind]) -> Option<Specified<Visibility>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "visible" => Some(Specified::Value(Visibility::Visible)),
        "hidden" => Some(Specified::Value(Visibility::Hidden)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn winning_text_decoration(
    declarations: &[MatchedDeclaration],
) -> Option<(&MatchedDeclaration, Specified<TextDecorationLine>)> {
    declarations
        .iter()
        .filter_map(|matched| {
            if !matches!(
                matched.declaration.name.as_str(),
                "text-decoration" | "text-decoration-line"
            ) {
                return None;
            }
            parsed_or_unset(
                matched,
                parse_text_decoration_line(&matched.declaration.value),
            )
            .map(|value| (matched, value))
        })
        .max_by(|(left, _), (right, _)| cascade_key(left).cmp(&cascade_key(right)))
}

fn parse_text_decoration_line(tokens: &[TokenKind]) -> Option<Specified<TextDecorationLine>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| TextDecorationLine::NONE));
    }
    if single_ident(tokens).is_some_and(|value| value.eq_ignore_ascii_case("none")) {
        return Some(Specified::Value(TextDecorationLine::NONE));
    }

    let mut decoration = TextDecorationLine::NONE;
    let mut saw_value = false;
    for token in significant_tokens(tokens) {
        let TokenKind::Ident(value) = token else {
            return None;
        };
        match value.to_ascii_lowercase().as_str() {
            "underline" if !decoration.underline => decoration.underline = true,
            "line-through" if !decoration.line_through => decoration.line_through = true,
            _ => return None,
        }
        saw_value = true;
    }
    saw_value.then_some(Specified::Value(decoration))
}

fn parse_text_transform(tokens: &[TokenKind]) -> Option<Specified<TextTransform>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "none" => Some(Specified::Value(TextTransform::None)),
        "uppercase" => Some(Specified::Value(TextTransform::Uppercase)),
        "lowercase" => Some(Specified::Value(TextTransform::Lowercase)),
        "capitalize" => Some(Specified::Value(TextTransform::Capitalize)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_spacing(
    tokens: &[TokenKind],
    font_px: f32,
    allow_percent: bool,
) -> Option<Specified<f32>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| 0.0));
    }
    if single_ident(tokens).is_some_and(|value| value.eq_ignore_ascii_case("normal")) {
        return Some(Specified::Value(0.0));
    }
    let value = match single_significant_token(tokens)? {
        TokenKind::Number(number) if parse_number(number).is_some_and(|value| value == 0.0) => 0.0,
        TokenKind::Percentage(number) if allow_percent => font_px * parse_number(number)? / 100.0,
        TokenKind::Dimension { number, unit } => {
            absolute_or_font_relative_px(parse_number(number)?, unit, font_px)?
        }
        _ => return None,
    };
    (value.is_finite() && (-4096.0..=4096.0).contains(&value)).then_some(Specified::Value(value))
}

fn parse_direction(tokens: &[TokenKind]) -> Option<Specified<Direction>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "ltr" => Some(Specified::Value(Direction::Ltr)),
        "rtl" => Some(Specified::Value(Direction::Rtl)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_text_align(tokens: &[TokenKind]) -> Option<Specified<TextAlign>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "start" => Some(Specified::Value(TextAlign::Start)),
        "end" => Some(Specified::Value(TextAlign::End)),
        "left" => Some(Specified::Value(TextAlign::Left)),
        "right" => Some(Specified::Value(TextAlign::Right)),
        "center" => Some(Specified::Value(TextAlign::Center)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_vertical_align(tokens: &[TokenKind]) -> Option<Specified<VerticalAlign>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "baseline" => Some(Specified::Value(VerticalAlign::Baseline)),
        "top" => Some(Specified::Value(VerticalAlign::Top)),
        "middle" => Some(Specified::Value(VerticalAlign::Middle)),
        "bottom" => Some(Specified::Value(VerticalAlign::Bottom)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_line_height(tokens: &[TokenKind], font_px: f32) -> Option<Specified<ComputedLineHeight>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| ComputedLineHeight::Normal));
    }
    if single_ident(tokens).is_some_and(|ident| ident.eq_ignore_ascii_case("normal")) {
        return Some(Specified::Value(ComputedLineHeight::Normal));
    }

    let value = match single_significant_token(tokens)? {
        TokenKind::Number(number) => {
            let value = parse_number(number)?;
            if !(0.0..=100.0).contains(&value) {
                return None;
            }
            ComputedLineHeight::Number(value)
        }
        TokenKind::Percentage(number) => {
            let value = font_px * parse_number(number)? / 100.0;
            if !value.is_finite() || !(0.0..=100_000.0).contains(&value) {
                return None;
            }
            ComputedLineHeight::Px(value)
        }
        TokenKind::Dimension { number, unit } => {
            let value = absolute_or_font_relative_px(parse_number(number)?, unit, font_px)?;
            if !value.is_finite() || !(0.0..=100_000.0).contains(&value) {
                return None;
            }
            ComputedLineHeight::Px(value)
        }
        _ => return None,
    };
    Some(Specified::Value(value))
}

fn parse_font_size(tokens: &[TokenKind], parent_px: f32) -> Option<Specified<f32>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| parent_px));
    }
    if let Some(ident) = single_ident(tokens) {
        let value = match ident.to_ascii_lowercase().as_str() {
            "xx-small" => 10.0,
            "x-small" => 12.0,
            "small" => 14.0,
            "medium" => 18.0,
            "large" => 21.0,
            "x-large" => 24.0,
            "xx-large" => 32.0,
            "smaller" => parent_px * 0.8,
            "larger" => parent_px * 1.2,
            _ => return None,
        };
        return bounded_font_size(value).map(Specified::Value);
    }

    let value = match single_significant_token(tokens)? {
        TokenKind::Percentage(number) => parent_px * parse_number(number)? / 100.0,
        TokenKind::Dimension { number, unit } => {
            absolute_or_font_relative_px(parse_number(number)?, unit, parent_px)?
        }
        _ => return None,
    };
    bounded_font_size(value).map(Specified::Value)
}

fn bounded_font_size(value: f32) -> Option<f32> {
    (value.is_finite() && (1.0..=4096.0).contains(&value)).then_some(value)
}

fn parse_box_sizing(tokens: &[TokenKind]) -> Option<Specified<BoxSizing>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "content-box" => Some(Specified::Value(BoxSizing::ContentBox)),
        "border-box" => Some(Specified::Value(BoxSizing::BorderBox)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_border_collapse(tokens: &[TokenKind]) -> Option<Specified<BorderCollapse>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "separate" => Some(Specified::Value(BorderCollapse::Separate)),
        "collapse" => Some(Specified::Value(BorderCollapse::Collapse)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_table_layout(tokens: &[TokenKind]) -> Option<Specified<TableLayout>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "auto" => Some(Specified::Value(TableLayout::Auto)),
        "fixed" => Some(Specified::Value(TableLayout::Fixed)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_caption_side(tokens: &[TokenKind]) -> Option<Specified<CaptionSide>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "top" => Some(Specified::Value(CaptionSide::Top)),
        "bottom" => Some(Specified::Value(CaptionSide::Bottom)),
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

fn parse_border_spacing(tokens: &[TokenKind], font_px: f32) -> Option<Specified<BorderSpacing>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| BorderSpacing::ZERO));
    }

    let values: Vec<&TokenKind> = significant_tokens(tokens).collect();
    if !(1..=2).contains(&values.len()) {
        return None;
    }

    let parse = |token: &TokenKind| -> Option<f32> {
        match parse_length_percentage_token(token, font_px, false, false)? {
            LengthPercentage::Px(value) if value.is_finite() && value <= 1_000_000.0 => Some(value),
            LengthPercentage::Percent(_) => None,
            _ => None,
        }
    };

    let horizontal_px = parse(values[0])?;
    let vertical_px = if values.len() == 2 {
        parse(values[1])?
    } else {
        horizontal_px
    };
    Some(Specified::Value(BorderSpacing {
        horizontal_px,
        vertical_px,
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BoxSide {
    Top,
    Right,
    Bottom,
    Left,
}

const BOX_SIDES: [BoxSide; 4] = [BoxSide::Top, BoxSide::Right, BoxSide::Bottom, BoxSide::Left];

fn apply_margin_declarations(
    style: &mut ComputedStyle,
    parent: Option<ComputedStyle>,
    declarations: &[MatchedDeclaration],
) {
    if let Some((_, value)) = winning_value(declarations, "margin-trim", margins::parse_trim) {
        style.margin_trim = resolve_non_inherited(
            value,
            parent.map(|parent| parent.margin_trim),
            MarginTrim::NONE,
        );
    }
    for side in BOX_SIDES {
        let Some((_, value)) =
            winning_margin_side(declarations, side, style.font_size_px, style.direction)
        else {
            continue;
        };
        let parent_value = parent.map(|parent| margin_side(parent.margin, side));
        let resolved = resolve_non_inherited(value, parent_value, MarginValue::ZERO);
        set_margin_side(&mut style.margin, side, resolved);
    }
}

fn apply_padding_declarations(
    style: &mut ComputedStyle,
    parent: Option<ComputedStyle>,
    declarations: &[MatchedDeclaration],
) {
    for side in BOX_SIDES {
        let Some((_, value)) = winning_padding_side(declarations, side, style.font_size_px) else {
            continue;
        };
        let parent_value = parent.map(|parent| padding_side(parent.padding, side));
        let resolved = resolve_non_inherited(value, parent_value, LengthPercentage::ZERO);
        set_padding_side(&mut style.padding, side, resolved);
    }
}

fn apply_border_declarations(
    style: &mut ComputedStyle,
    parent: Option<ComputedStyle>,
    declarations: &[MatchedDeclaration],
) {
    for side in BOX_SIDES {
        let mut current = border_side(style.border, side);
        let parent_border = parent.map(|parent| border_side(parent.border, side));

        if let Some((_, value)) =
            winning_border_width(declarations, side, style.font_size_px, style.color)
        {
            current.width_px =
                resolve_non_inherited(value, parent_border.map(|border| border.width_px), 3.0);
        }
        if let Some((_, value)) =
            winning_border_style(declarations, side, style.font_size_px, style.color)
        {
            current.style = resolve_non_inherited(
                value,
                parent_border.map(|border| border.style),
                BorderStyle::None,
            );
        }
        if let Some((matched, value)) =
            winning_border_color(declarations, side, style.font_size_px, style.color)
        {
            current.color =
                resolve_non_inherited(value, parent_border.map(|border| border.color), style.color);
            let explicitly_relative = matched.declaration.value.iter().any(|token| {
                matches!(token, TokenKind::Ident(name)
                    if name.eq_ignore_ascii_case("currentcolor"))
            });
            style.border_currentcolor[side_index(side)] = match value {
                Specified::Inherit => {
                    parent.is_some_and(|p| p.border_currentcolor[side_index(side)])
                }
                Specified::Value(_) => explicitly_relative,
                Specified::Initial | Specified::Unset => true,
            };
        }

        set_border_side(&mut style.border, side, current);
    }
}

fn winning_margin_side(
    declarations: &[MatchedDeclaration],
    side: BoxSide,
    font_px: f32,
    direction: Direction,
) -> Option<(&MatchedDeclaration, Specified<MarginValue>)> {
    let (logical_pair, logical_side, start) = margins::logical_names(side, direction);
    declarations
        .iter()
        .filter_map(|matched| {
            let value = if matched.declaration.name == "margin" {
                parse_margin_shorthand(&matched.declaration.value, font_px)
                    .map(|value| value.map(|edges| edges[side_index(side)]))
            } else if matched.declaration.name == logical_pair {
                parse_margin_pair(&matched.declaration.value, font_px)
                    .map(|value| value.map(|[first, last]| if start { first } else { last }))
            } else if matched.declaration.name == margin_longhand(side)
                || matched.declaration.name == logical_side
            {
                parse_margin_value(&matched.declaration.value, font_px)
            } else {
                return None;
            };
            let value = parsed_or_unset(matched, value)?;
            Some((matched, value))
        })
        .max_by(|(left, _), (right, _)| cascade_key(left).cmp(&cascade_key(right)))
}

fn winning_padding_side(
    declarations: &[MatchedDeclaration],
    side: BoxSide,
    font_px: f32,
) -> Option<(&MatchedDeclaration, Specified<LengthPercentage>)> {
    declarations
        .iter()
        .filter_map(|matched| {
            let value = if matched.declaration.name == "padding" {
                parse_padding_shorthand(&matched.declaration.value, font_px)
                    .map(|value| value.map(|edges| edges[side_index(side)]))
            } else if matched.declaration.name == padding_longhand(side) {
                parse_padding_value(&matched.declaration.value, font_px)
            } else {
                return None;
            };
            let value = parsed_or_unset(matched, value)?;
            Some((matched, value))
        })
        .max_by(|(left, _), (right, _)| cascade_key(left).cmp(&cascade_key(right)))
}

fn parse_margin_shorthand(
    tokens: &[TokenKind],
    font_px: f32,
) -> Option<Specified<[MarginValue; 4]>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| [MarginValue::ZERO; 4]));
    }
    let values = significant_tokens(tokens)
        .map(|token| parse_margin_token(token, font_px))
        .collect::<Option<Vec<_>>>()?;
    expand_four(&values).map(Specified::Value)
}

fn parse_margin_pair(tokens: &[TokenKind], font_px: f32) -> Option<Specified<[MarginValue; 2]>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| [MarginValue::ZERO; 2]));
    }
    let mut values = significant_tokens(tokens);
    let start = parse_margin_token(values.next()?, font_px)?;
    let end = match values.next() {
        Some(token) => parse_margin_token(token, font_px)?,
        None => start,
    };
    values
        .next()
        .is_none()
        .then_some(Specified::Value([start, end]))
}

fn parse_padding_shorthand(
    tokens: &[TokenKind],
    font_px: f32,
) -> Option<Specified<[LengthPercentage; 4]>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| [LengthPercentage::ZERO; 4]));
    }
    let values = significant_tokens(tokens)
        .map(|token| parse_length_percentage_token(token, font_px, false, true))
        .collect::<Option<Vec<_>>>()?;
    expand_four(&values).map(Specified::Value)
}

fn parse_margin_value(tokens: &[TokenKind], font_px: f32) -> Option<Specified<MarginValue>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| MarginValue::ZERO));
    }
    parse_margin_token(single_significant_token(tokens)?, font_px).map(Specified::Value)
}

fn parse_padding_value(tokens: &[TokenKind], font_px: f32) -> Option<Specified<LengthPercentage>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| LengthPercentage::ZERO));
    }
    parse_length_percentage_token(single_significant_token(tokens)?, font_px, false, true)
        .map(Specified::Value)
}

fn parse_margin_token(token: &TokenKind, font_px: f32) -> Option<MarginValue> {
    if matches!(token, TokenKind::Ident(value) if value.eq_ignore_ascii_case("auto")) {
        return Some(MarginValue::Auto);
    }
    parse_length_percentage_token(token, font_px, true, true).map(MarginValue::Length)
}

fn expand_four<T: Copy>(values: &[T]) -> Option<[T; 4]> {
    match values {
        [all] => Some([*all; 4]),
        [vertical, horizontal] => Some([*vertical, *horizontal, *vertical, *horizontal]),
        [top, horizontal, bottom] => Some([*top, *horizontal, *bottom, *horizontal]),
        [top, right, bottom, left] => Some([*top, *right, *bottom, *left]),
        _ => None,
    }
}

fn resolve_optional_size_property(
    declarations: &[MatchedDeclaration],
    property: &str,
    font_px: f32,
    parent: Option<Option<LengthPercentage>>,
    initial: Option<LengthPercentage>,
    auto_keyword: bool,
) -> Option<LengthPercentage> {
    let Some((_, value)) = winning_value(declarations, property, |tokens| {
        parse_optional_size(tokens, font_px, auto_keyword)
    }) else {
        return initial;
    };
    resolve_non_inherited(value, parent, initial)
}

fn parse_optional_size(
    tokens: &[TokenKind],
    font_px: f32,
    auto_keyword: bool,
) -> Option<Specified<Option<LengthPercentage>>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| None));
    }
    if let Some(ident) = single_ident(tokens) {
        let expected = if auto_keyword { "auto" } else { "none" };
        if ident.eq_ignore_ascii_case(expected) {
            return Some(Specified::Value(None));
        }
        return None;
    }
    if let Some(size) = crate::calc::computed_length(tokens, font_px) {
        return Some(Specified::Value(Some(size)));
    }
    parse_length_percentage_token(single_significant_token(tokens)?, font_px, false, true)
        .map(|value| Specified::Value(Some(value)))
}

fn winning_border_width(
    declarations: &[MatchedDeclaration],
    side: BoxSide,
    font_px: f32,
    current_color: CssColor,
) -> Option<(&MatchedDeclaration, Specified<f32>)> {
    declarations
        .iter()
        .filter_map(|matched| {
            let value = border_component_value(
                matched,
                side,
                font_px,
                current_color,
                BorderComponent::Width,
            )?;
            Some((matched, value.width?))
        })
        .max_by(|(left, _), (right, _)| cascade_key(left).cmp(&cascade_key(right)))
}

fn winning_border_style(
    declarations: &[MatchedDeclaration],
    side: BoxSide,
    font_px: f32,
    current_color: CssColor,
) -> Option<(&MatchedDeclaration, Specified<BorderStyle>)> {
    declarations
        .iter()
        .filter_map(|matched| {
            let value = border_component_value(
                matched,
                side,
                font_px,
                current_color,
                BorderComponent::Style,
            )?;
            Some((matched, value.style?))
        })
        .max_by(|(left, _), (right, _)| cascade_key(left).cmp(&cascade_key(right)))
}

fn winning_border_color(
    declarations: &[MatchedDeclaration],
    side: BoxSide,
    font_px: f32,
    current_color: CssColor,
) -> Option<(&MatchedDeclaration, Specified<CssColor>)> {
    declarations
        .iter()
        .filter_map(|matched| {
            let value = border_component_value(
                matched,
                side,
                font_px,
                current_color,
                BorderComponent::Color,
            )?;
            Some((matched, value.color?))
        })
        .max_by(|(left, _), (right, _)| cascade_key(left).cmp(&cascade_key(right)))
}

#[derive(Clone, Copy)]
enum BorderComponent {
    Width,
    Style,
    Color,
}

struct BorderCandidate {
    width: Option<Specified<f32>>,
    style: Option<Specified<BorderStyle>>,
    color: Option<Specified<CssColor>>,
}

fn border_component_value(
    matched: &MatchedDeclaration,
    side: BoxSide,
    font_px: f32,
    current_color: CssColor,
    component: BorderComponent,
) -> Option<BorderCandidate> {
    let name = matched.declaration.name.as_str();
    let tokens = &matched.declaration.value;

    if name == "border" || name == border_side_shorthand(side) {
        let border = parsed_or_unset(
            matched,
            parse_border_shorthand(tokens, font_px, current_color),
        )?;
        return Some(BorderCandidate {
            width: matches!(component, BorderComponent::Width)
                .then(|| border.map(|border| border.width_px)),
            style: matches!(component, BorderComponent::Style)
                .then(|| border.map(|border| border.style)),
            color: matches!(component, BorderComponent::Color)
                .then(|| border.map(|border| border.color)),
        });
    }

    match component {
        BorderComponent::Width if name == "border-width" || name == border_width_longhand(side) => {
            let value = if name == "border-width" {
                parse_border_width_list(tokens, font_px)
                    .map(|value| value.map(|values| values[side_index(side)]))
            } else {
                parse_border_width_value(tokens, font_px)
            };
            let value = parsed_or_unset(matched, value)?;
            Some(BorderCandidate {
                width: Some(value),
                style: None,
                color: None,
            })
        }
        BorderComponent::Style if name == "border-style" || name == border_style_longhand(side) => {
            let value = if name == "border-style" {
                parse_border_style_list(tokens)
                    .map(|value| value.map(|values| values[side_index(side)]))
            } else {
                parse_border_style_value(tokens)
            };
            let value = parsed_or_unset(matched, value)?;
            Some(BorderCandidate {
                width: None,
                style: Some(value),
                color: None,
            })
        }
        BorderComponent::Color if name == "border-color" || name == border_color_longhand(side) => {
            let value = if name == "border-color" {
                parse_border_color_list(tokens, current_color)
                    .map(|value| value.map(|values| values[side_index(side)]))
            } else {
                parse_border_color_value(tokens, current_color)
            };
            let value = parsed_or_unset(matched, value)?;
            Some(BorderCandidate {
                width: None,
                style: None,
                color: Some(value),
            })
        }
        _ => None,
    }
}

fn parse_border_shorthand(
    tokens: &[TokenKind],
    font_px: f32,
    current_color: CssColor,
) -> Option<Specified<ComputedBorder>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| ComputedBorder::NONE));
    }

    let mut width = None;
    let mut style = None;
    let mut color = None;
    let components = top_level_components(tokens)?;
    if components.is_empty() {
        return None;
    }
    for component in components {
        if width.is_none()
            && component.len() == 1
            && let Some(value) = parse_border_width_token(&component[0], font_px)
        {
            width = Some(value);
            continue;
        }
        if style.is_none()
            && component.len() == 1
            && let Some(value) = parse_border_style_token(&component[0])
        {
            style = Some(value);
            continue;
        }
        if color.is_none()
            && let Some(value) = parse_border_color_component(component, current_color)
        {
            color = Some(value);
            continue;
        }
        return None;
    }

    Some(Specified::Value(ComputedBorder {
        width_px: width.unwrap_or(3.0),
        color: color.unwrap_or(current_color),
        style: style.unwrap_or(BorderStyle::None),
    }))
}

fn parse_border_width_list(tokens: &[TokenKind], font_px: f32) -> Option<Specified<[f32; 4]>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| [3.0; 4]));
    }
    let values = significant_tokens(tokens)
        .map(|token| parse_border_width_token(token, font_px))
        .collect::<Option<Vec<_>>>()?;
    expand_four(&values).map(Specified::Value)
}

fn parse_border_style_list(tokens: &[TokenKind]) -> Option<Specified<[BorderStyle; 4]>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| [BorderStyle::None; 4]));
    }
    let values = significant_tokens(tokens)
        .map(parse_border_style_token)
        .collect::<Option<Vec<_>>>()?;
    expand_four(&values).map(Specified::Value)
}

fn parse_border_color_list(
    tokens: &[TokenKind],
    current_color: CssColor,
) -> Option<Specified<[CssColor; 4]>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| [current_color; 4]));
    }
    let values = top_level_components(tokens)?
        .into_iter()
        .map(|component| parse_border_color_component(component, current_color))
        .collect::<Option<Vec<_>>>()?;
    expand_four(&values).map(Specified::Value)
}

fn parse_border_width_value(tokens: &[TokenKind], font_px: f32) -> Option<Specified<f32>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| 3.0));
    }
    parse_border_width_token(single_significant_token(tokens)?, font_px).map(Specified::Value)
}

fn parse_border_style_value(tokens: &[TokenKind]) -> Option<Specified<BorderStyle>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| BorderStyle::None));
    }
    parse_border_style_token(single_significant_token(tokens)?).map(Specified::Value)
}

fn parse_border_color_value(
    tokens: &[TokenKind],
    current_color: CssColor,
) -> Option<Specified<CssColor>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| current_color));
    }
    parse_border_color_component(tokens, current_color).map(Specified::Value)
}

fn parse_border_width_token(token: &TokenKind, font_px: f32) -> Option<f32> {
    if let TokenKind::Ident(value) = token {
        return match value.to_ascii_lowercase().as_str() {
            "thin" => Some(1.0),
            "medium" => Some(3.0),
            "thick" => Some(5.0),
            _ => None,
        };
    }
    match parse_length_percentage_token(token, font_px, false, false)? {
        LengthPercentage::Px(value) => Some(value),
        LengthPercentage::Percent(_) | LengthPercentage::Calc { .. } => None,
    }
}

fn parse_border_style_token(token: &TokenKind) -> Option<BorderStyle> {
    let TokenKind::Ident(value) = token else {
        return None;
    };
    match value.to_ascii_lowercase().as_str() {
        "none" => Some(BorderStyle::None),
        "solid" => Some(BorderStyle::Solid),
        _ => None,
    }
}

fn parse_border_color_component(tokens: &[TokenKind], current_color: CssColor) -> Option<CssColor> {
    if single_ident(tokens).is_some_and(|value| value.eq_ignore_ascii_case("currentcolor")) {
        Some(current_color)
    } else {
        parse_css_color(tokens)
    }
}

fn parse_length_percentage_token(
    token: &TokenKind,
    font_px: f32,
    allow_negative: bool,
    allow_percent: bool,
) -> Option<LengthPercentage> {
    let value = match token {
        TokenKind::Number(number) if parse_number(number).is_some_and(|value| value == 0.0) => {
            LengthPercentage::ZERO
        }
        TokenKind::Percentage(number) if allow_percent => {
            LengthPercentage::Percent(parse_number(number)? / 100.0)
        }
        TokenKind::Dimension { number, unit } => LengthPercentage::Px(
            absolute_or_font_relative_px(parse_number(number)?, unit, font_px)?,
        ),
        _ => return None,
    };

    let scalar = match value {
        LengthPercentage::Px(value) | LengthPercentage::Percent(value) => value,
        LengthPercentage::Calc { .. } => return None,
    };
    if !scalar.is_finite() {
        return None;
    }
    if !allow_negative && scalar < 0.0 {
        return None;
    }
    Some(value)
}

fn absolute_or_font_relative_px(value: f32, unit: &str, font_px: f32) -> Option<f32> {
    let factor = match unit.to_ascii_lowercase().as_str() {
        "px" => 1.0,
        "em" => font_px,
        "rem" => INITIAL_FONT_SIZE_PX,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        "q" => 96.0 / 101.6,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        _ => return None,
    };
    let result = value * factor;
    result.is_finite().then_some(result)
}

fn parse_invert_filter(tokens: &[TokenKind]) -> Option<Specified<f32>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| 0.0));
    }
    if single_ident(tokens).is_some_and(|name| name.eq_ignore_ascii_case("none")) {
        return Some(Specified::Value(0.0));
    }
    let parts: Vec<_> = significant_tokens(tokens).collect();
    let [TokenKind::Function(name), amount, TokenKind::CloseParen] = parts.as_slice() else {
        return None;
    };
    if !name.eq_ignore_ascii_case("invert") {
        return None;
    }
    let value = match amount {
        TokenKind::Number(number) => parse_number(number)?,
        TokenKind::Percentage(number) => parse_number(number)? / 100.0,
        _ => return None,
    };
    Some(Specified::Value(value.clamp(0.0, 1.0)))
}

fn parse_opacity(tokens: &[TokenKind]) -> Option<Specified<f32>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| 1.0));
    }
    let value = match single_significant_token(tokens)? {
        TokenKind::Number(number) => parse_number(number)?,
        TokenKind::Percentage(number) => parse_number(number)? / 100.0,
        _ => return None,
    };
    Some(Specified::Value(value.clamp(0.0, 1.0)))
}

fn parse_number(value: &str) -> Option<f32> {
    value.parse::<f32>().ok().filter(|value| value.is_finite())
}

fn significant_tokens(tokens: &[TokenKind]) -> impl Iterator<Item = &TokenKind> {
    tokens
        .iter()
        .filter(|token| !matches!(token, TokenKind::Whitespace))
}

fn margin_side(edges: MarginEdges, side: BoxSide) -> MarginValue {
    match side {
        BoxSide::Top => edges.top,
        BoxSide::Right => edges.right,
        BoxSide::Bottom => edges.bottom,
        BoxSide::Left => edges.left,
    }
}

fn set_margin_side(edges: &mut MarginEdges, side: BoxSide, value: MarginValue) {
    match side {
        BoxSide::Top => edges.top = value,
        BoxSide::Right => edges.right = value,
        BoxSide::Bottom => edges.bottom = value,
        BoxSide::Left => edges.left = value,
    }
}

fn padding_side(edges: PaddingEdges, side: BoxSide) -> LengthPercentage {
    match side {
        BoxSide::Top => edges.top,
        BoxSide::Right => edges.right,
        BoxSide::Bottom => edges.bottom,
        BoxSide::Left => edges.left,
    }
}

fn set_padding_side(edges: &mut PaddingEdges, side: BoxSide, value: LengthPercentage) {
    match side {
        BoxSide::Top => edges.top = value,
        BoxSide::Right => edges.right = value,
        BoxSide::Bottom => edges.bottom = value,
        BoxSide::Left => edges.left = value,
    }
}

fn border_side(edges: BorderEdges, side: BoxSide) -> ComputedBorder {
    match side {
        BoxSide::Top => edges.top,
        BoxSide::Right => edges.right,
        BoxSide::Bottom => edges.bottom,
        BoxSide::Left => edges.left,
    }
}

fn set_border_side(edges: &mut BorderEdges, side: BoxSide, value: ComputedBorder) {
    match side {
        BoxSide::Top => edges.top = value,
        BoxSide::Right => edges.right = value,
        BoxSide::Bottom => edges.bottom = value,
        BoxSide::Left => edges.left = value,
    }
}

fn side_index(side: BoxSide) -> usize {
    match side {
        BoxSide::Top => 0,
        BoxSide::Right => 1,
        BoxSide::Bottom => 2,
        BoxSide::Left => 3,
    }
}

fn margin_longhand(side: BoxSide) -> &'static str {
    match side {
        BoxSide::Top => "margin-top",
        BoxSide::Right => "margin-right",
        BoxSide::Bottom => "margin-bottom",
        BoxSide::Left => "margin-left",
    }
}

fn padding_longhand(side: BoxSide) -> &'static str {
    match side {
        BoxSide::Top => "padding-top",
        BoxSide::Right => "padding-right",
        BoxSide::Bottom => "padding-bottom",
        BoxSide::Left => "padding-left",
    }
}

fn border_side_shorthand(side: BoxSide) -> &'static str {
    match side {
        BoxSide::Top => "border-top",
        BoxSide::Right => "border-right",
        BoxSide::Bottom => "border-bottom",
        BoxSide::Left => "border-left",
    }
}

fn border_width_longhand(side: BoxSide) -> &'static str {
    match side {
        BoxSide::Top => "border-top-width",
        BoxSide::Right => "border-right-width",
        BoxSide::Bottom => "border-bottom-width",
        BoxSide::Left => "border-left-width",
    }
}

fn border_style_longhand(side: BoxSide) -> &'static str {
    match side {
        BoxSide::Top => "border-top-style",
        BoxSide::Right => "border-right-style",
        BoxSide::Bottom => "border-bottom-style",
        BoxSide::Left => "border-left-style",
    }
}

fn border_color_longhand(side: BoxSide) -> &'static str {
    match side {
        BoxSide::Top => "border-top-color",
        BoxSide::Right => "border-right-color",
        BoxSide::Bottom => "border-bottom-color",
        BoxSide::Left => "border-left-color",
    }
}

fn global_keyword(tokens: &[TokenKind]) -> Option<Specified<()>> {
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "inherit" => Some(Specified::Inherit),
        "initial" => Some(Specified::Initial),
        "unset" => Some(Specified::Unset),
        _ => None,
    }
}

impl<T> Specified<T> {
    fn map<U>(self, value: impl FnOnce(T) -> U) -> Specified<U> {
        match self {
            Specified::Value(inner) => Specified::Value(value(inner)),
            Specified::Inherit => Specified::Inherit,
            Specified::Initial => Specified::Initial,
            Specified::Unset => Specified::Unset,
        }
    }
}

fn top_level_components(tokens: &[TokenKind]) -> Option<Vec<&[TokenKind]>> {
    let mut components = Vec::new();
    let mut index = 0usize;
    while index < tokens.len() {
        while index < tokens.len() && matches!(tokens[index], TokenKind::Whitespace) {
            index += 1;
        }
        if index == tokens.len() {
            break;
        }

        let start = index;
        if matches!(tokens[index], TokenKind::Function(_)) {
            let mut depth = 1usize;
            index += 1;
            while index < tokens.len() && depth > 0 {
                match tokens[index] {
                    TokenKind::Function(_) | TokenKind::OpenParen => depth += 1,
                    TokenKind::CloseParen => depth -= 1,
                    _ => {}
                }
                index += 1;
            }
            if depth != 0 {
                return None;
            }
        } else {
            index += 1;
        }
        components.push(&tokens[start..index]);
    }
    Some(components)
}

fn resolve_color_property(value: Specified<ComputedColorValue>, inherited: CssColor) -> CssColor {
    match value {
        Specified::Value(value) => resolve_computed_color(value, inherited),
        Specified::Inherit | Specified::Unset => inherited,
        Specified::Initial => CssColor::BLACK,
    }
}

fn resolve_computed_color(value: ComputedColorValue, current_color: CssColor) -> CssColor {
    match value {
        ComputedColorValue::Absolute(color) => color,
        ComputedColorValue::CurrentColor => current_color,
        ComputedColorValue::RelativeCurrent(relative) => match relative {
            RelativeCurrentColor::Identity => current_color,
            RelativeCurrentColor::HslHue(hue) => {
                let [_, saturation, lightness] = css_color_to_hsl(current_color);
                let channels = hsl_channels(hue, saturation, lightness);
                CssColor {
                    red: fraction_byte(channels[0]),
                    green: fraction_byte(channels[1]),
                    blue: fraction_byte(channels[2]),
                    alpha: current_color.alpha,
                }
            }
        },
        ComputedColorValue::Mix {
            space,
            left,
            right,
            left_weight,
            right_weight,
            alpha_multiplier,
        } => {
            let left = resolve_color_source(left, current_color);
            let right = resolve_color_source(right, current_color);
            mix_colors(
                space,
                left,
                right,
                left_weight,
                right_weight,
                alpha_multiplier,
            )
        }
    }
}

fn resolve_color_source(source: ColorSource, current_color: CssColor) -> CssColor {
    match source {
        ColorSource::Absolute(color) => color,
        ColorSource::CurrentColor => current_color,
    }
}

fn mix_colors(
    space: ColorInterpolationSpace,
    left: CssColor,
    right: CssColor,
    left_weight: f32,
    right_weight: f32,
    alpha_multiplier: f32,
) -> CssColor {
    let left_alpha = f32::from(left.alpha) / 255.0;
    let right_alpha = f32::from(right.alpha) / 255.0;
    let mixed_alpha = left_alpha * left_weight + right_alpha * right_weight;
    let final_alpha = (mixed_alpha * alpha_multiplier).clamp(0.0, 1.0);

    let srgb = match space {
        ColorInterpolationSpace::Srgb => {
            if mixed_alpha <= f32::EPSILON {
                [0.0; 3]
            } else {
                [
                    ((f32::from(left.red) / 255.0) * left_alpha * left_weight
                        + (f32::from(right.red) / 255.0) * right_alpha * right_weight)
                        / mixed_alpha,
                    ((f32::from(left.green) / 255.0) * left_alpha * left_weight
                        + (f32::from(right.green) / 255.0) * right_alpha * right_weight)
                        / mixed_alpha,
                    ((f32::from(left.blue) / 255.0) * left_alpha * left_weight
                        + (f32::from(right.blue) / 255.0) * right_alpha * right_weight)
                        / mixed_alpha,
                ]
            }
        }
        ColorInterpolationSpace::Lch => {
            let left_lab = srgb_to_lab([
                f64::from(left.red) / 255.0,
                f64::from(left.green) / 255.0,
                f64::from(left.blue) / 255.0,
            ]);
            let right_lab = srgb_to_lab([
                f64::from(right.red) / 255.0,
                f64::from(right.green) / 255.0,
                f64::from(right.blue) / 255.0,
            ]);
            let left_lch = lab_to_lch(left_lab);
            let right_lch = lab_to_lch(right_lab);
            let hue_delta = (right_lch[2] - left_lch[2] + 540.0).rem_euclid(360.0) - 180.0;
            let lch = [
                left_lch[0] * f64::from(left_weight) + right_lch[0] * f64::from(right_weight),
                left_lch[1] * f64::from(left_weight) + right_lch[1] * f64::from(right_weight),
                (left_lch[2] + hue_delta * f64::from(right_weight)).rem_euclid(360.0),
            ];
            let hue = lch[2].to_radians();
            let converted = lab_to_srgb([lch[0], lch[1] * hue.cos(), lch[1] * hue.sin()]);
            [
                converted[0] as f32,
                converted[1] as f32,
                converted[2] as f32,
            ]
        }
    };

    CssColor {
        red: fraction_byte(srgb[0]),
        green: fraction_byte(srgb[1]),
        blue: fraction_byte(srgb[2]),
        alpha: fraction_byte(final_alpha),
    }
}

fn lab_to_lch(lab: [f64; 3]) -> [f64; 3] {
    [
        lab[0],
        lab[1].hypot(lab[2]),
        lab[2].atan2(lab[1]).to_degrees().rem_euclid(360.0),
    ]
}

fn css_color_to_hsl(color: CssColor) -> [f32; 3] {
    let red = f32::from(color.red) / 255.0;
    let green = f32::from(color.green) / 255.0;
    let blue = f32::from(color.blue) / 255.0;
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let delta = max - min;
    let lightness = (max + min) / 2.0;
    if delta <= f32::EPSILON {
        return [0.0, 0.0, lightness];
    }
    let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs());
    let hue = if max == red {
        60.0 * ((green - blue) / delta).rem_euclid(6.0)
    } else if max == green {
        60.0 * ((blue - red) / delta + 2.0)
    } else {
        60.0 * ((red - green) / delta + 4.0)
    };
    [hue, saturation, lightness]
}

fn winning_background_image(
    declarations: &[MatchedDeclaration],
) -> Option<(&MatchedDeclaration, Specified<Option<String>>)> {
    declarations
        .iter()
        .filter(|matched| {
            matches!(
                matched.declaration.name.as_str(),
                "background" | "background-image"
            )
        })
        .filter_map(|matched| {
            let value = parse_background_image_url(&matched.declaration.value)
                .or_else(|| matched.value_from_var.then_some(Specified::Unset))?;
            Some((matched, value))
        })
        .max_by(|(a, _), (b, _)| cascade_key(a).cmp(&cascade_key(b)))
}

fn compute_mask(
    declarations: &[MatchedDeclaration],
    parent: Option<&MaskProperties>,
) -> MaskProperties {
    let image = winning_value(declarations, "mask-image", parse_single_image_url).and_then(
        |(matched, value)| match value {
            Specified::Value(Some(url)) => Some((url, matched.style_node)),
            Specified::Inherit => parent.and_then(|mask| mask.image.clone()),
            Specified::Value(None) | Specified::Initial | Specified::Unset => None,
        },
    );
    let size = winning_value(declarations, "mask-size", parse_mask_size)
        .map_or(MaskSize::Auto, |(_, value)| {
            resolve_non_inherited(value, parent.map(|mask| mask.size), MaskSize::Auto)
        });
    MaskProperties { image, size }
}

fn parse_mask_size(tokens: &[TokenKind]) -> Option<Specified<MaskSize>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| MaskSize::Auto));
    }
    match single_ident(tokens)?.to_ascii_lowercase().as_str() {
        "auto" => Some(Specified::Value(MaskSize::Auto)),
        "cover" => Some(Specified::Value(MaskSize::Cover)),
        "contain" => Some(Specified::Value(MaskSize::Contain)),
        _ => None,
    }
}

fn parse_background_image_url(tokens: &[TokenKind]) -> Option<Specified<Option<String>>> {
    parse_single_image_url(tokens)
        .or_else(|| parse_computed_color(tokens).map(|_| Specified::Value(None)))
}

/// Keep the URL relative to the stylesheet that won the cascade.
fn parse_single_image_url(tokens: &[TokenKind]) -> Option<Specified<Option<String>>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| None));
    }
    if single_ident(tokens).is_some_and(|v| v.eq_ignore_ascii_case("none")) {
        return Some(Specified::Value(None));
    }
    let significant: Vec<_> = significant_tokens(tokens).collect();
    match significant.as_slice() {
        [TokenKind::Url(url)] => Some(Specified::Value(Some(url.clone()))),
        [
            TokenKind::Function(name),
            TokenKind::String(url),
            TokenKind::CloseParen,
        ] if name.eq_ignore_ascii_case("url") => Some(Specified::Value(Some(url.clone()))),
        _ => None,
    }
}

fn winning_background_color(
    declarations: &[MatchedDeclaration],
) -> Option<(&MatchedDeclaration, Specified<ComputedColorValue>)> {
    declarations
        .iter()
        .filter_map(|matched| {
            let value = match matched.declaration.name.as_str() {
                "background-color" | "background" => {
                    parse_background_color(&matched.declaration.value)
                }
                _ => return None,
            };
            let value = parsed_or_unset(matched, value)?;
            Some((matched, value))
        })
        .max_by(|(left, _), (right, _)| cascade_key(left).cmp(&cascade_key(right)))
}

fn parse_background_color(tokens: &[TokenKind]) -> Option<Specified<ComputedColorValue>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| ComputedColorValue::Absolute(CssColor::TRANSPARENT)));
    }
    if single_ident(tokens).is_some_and(|value| value.eq_ignore_ascii_case("none")) {
        return Some(Specified::Value(ComputedColorValue::Absolute(
            CssColor::TRANSPARENT,
        )));
    }
    if parse_background_image_url(tokens)
        .is_some_and(|specified| matches!(specified, Specified::Value(Some(_))))
    {
        return Some(Specified::Value(ComputedColorValue::Absolute(
            CssColor::TRANSPARENT,
        )));
    }
    parse_computed_color(tokens).map(Specified::Value)
}

fn parse_color(tokens: &[TokenKind]) -> Option<Specified<ComputedColorValue>> {
    if let Some(keyword) = global_keyword(tokens) {
        return Some(keyword.map(|()| ComputedColorValue::Absolute(CssColor::BLACK)));
    }
    parse_computed_color(tokens).map(Specified::Value)
}

pub(crate) fn supports_declaration_value(property: &str, tokens: &[TokenKind]) -> bool {
    match property.to_ascii_lowercase().as_str() {
        "color" => parse_color(tokens).is_some(),
        "background-color" => parse_background_color(tokens).is_some(),
        _ => false,
    }
}

fn parse_computed_color(tokens: &[TokenKind]) -> Option<ComputedColorValue> {
    if single_ident(tokens).is_some_and(|value| value.eq_ignore_ascii_case("currentcolor")) {
        return Some(ComputedColorValue::CurrentColor);
    }
    if let Some(color) = parse_css_color(tokens) {
        return Some(ComputedColorValue::Absolute(color));
    }

    let significant: Vec<&TokenKind> = significant_tokens(tokens).collect();
    let TokenKind::Function(name) = significant.first()? else {
        return None;
    };
    if !matches!(significant.last(), Some(TokenKind::CloseParen)) {
        return None;
    }
    let arguments = &significant[1..significant.len() - 1];
    match name.to_ascii_lowercase().as_str() {
        "color-mix" => parse_color_mix_function(arguments),
        "rgb" | "hsl" | "lab" | "oklab" | "color" => parse_relative_current_color(name, arguments),
        _ => None,
    }
}

fn parse_color_mix_function(tokens: &[&TokenKind]) -> Option<ComputedColorValue> {
    let groups = split_top_level_comma_groups(tokens)?;
    if groups.len() != 3 {
        return None;
    }
    let header = groups[0].as_slice();
    let [TokenKind::Ident(in_keyword), TokenKind::Ident(space)] = header else {
        return None;
    };
    if !in_keyword.eq_ignore_ascii_case("in") {
        return None;
    }
    let space = match space.to_ascii_lowercase().as_str() {
        "srgb" => ColorInterpolationSpace::Srgb,
        "lch" => ColorInterpolationSpace::Lch,
        _ => return None,
    };

    let (left, left_percentage) = parse_color_mix_stop(&groups[1])?;
    let (right, right_percentage) = parse_color_mix_stop(&groups[2])?;
    let (left_weight, right_weight, alpha_multiplier) =
        normalize_mix_percentages(left_percentage, right_percentage)?;

    Some(ComputedColorValue::Mix {
        space,
        left,
        right,
        left_weight,
        right_weight,
        alpha_multiplier,
    })
}

fn split_top_level_comma_groups<'a>(tokens: &[&'a TokenKind]) -> Option<Vec<Vec<&'a TokenKind>>> {
    let mut groups = vec![Vec::new()];
    let mut depth = 0usize;
    for token in tokens {
        match token {
            TokenKind::Function(_) | TokenKind::OpenParen => {
                depth = depth.checked_add(1)?;
                groups.last_mut()?.push(*token);
            }
            TokenKind::CloseParen => {
                depth = depth.checked_sub(1)?;
                groups.last_mut()?.push(*token);
            }
            TokenKind::Comma if depth == 0 => {
                if groups.last().is_none_or(Vec::is_empty) {
                    return None;
                }
                groups.push(Vec::new());
            }
            _ => groups.last_mut()?.push(*token),
        }
    }
    (depth == 0 && groups.last().is_some_and(|group| !group.is_empty())).then_some(groups)
}

fn parse_color_mix_stop(tokens: &[&TokenKind]) -> Option<(ColorSource, Option<f32>)> {
    let (color_tokens, percentage) = match tokens.last() {
        Some(TokenKind::Percentage(number)) if tokens.len() > 1 => {
            let percentage = parse_number(number)? / 100.0;
            if percentage < 0.0 {
                return None;
            }
            (&tokens[..tokens.len() - 1], Some(percentage))
        }
        _ => (tokens, None),
    };
    Some((parse_color_source(color_tokens)?, percentage))
}

fn parse_color_source(tokens: &[&TokenKind]) -> Option<ColorSource> {
    if let [TokenKind::Ident(value)] = tokens
        && value.eq_ignore_ascii_case("currentcolor")
    {
        return Some(ColorSource::CurrentColor);
    }
    let owned: Vec<TokenKind> = tokens.iter().map(|token| (*token).clone()).collect();
    parse_css_color(&owned).map(ColorSource::Absolute)
}

fn normalize_mix_percentages(left: Option<f32>, right: Option<f32>) -> Option<(f32, f32, f32)> {
    let (left, right) = match (left, right) {
        (None, None) => (0.5, 0.5),
        (Some(left), None) if left <= 1.0 => (left, 1.0 - left),
        (None, Some(right)) if right <= 1.0 => (1.0 - right, right),
        (Some(left), Some(right)) => (left, right),
        _ => return None,
    };
    let total = left + right;
    if total <= f32::EPSILON {
        return None;
    }
    let alpha_multiplier = total.min(1.0);
    Some((left / total, right / total, alpha_multiplier))
}

fn parse_relative_current_color(
    function: &str,
    tokens: &[&TokenKind],
) -> Option<ComputedColorValue> {
    if !matches!(
        tokens.first(),
        Some(TokenKind::Ident(value)) if value.eq_ignore_ascii_case("from")
    ) || !matches!(
        tokens.get(1),
        Some(TokenKind::Ident(value)) if value.eq_ignore_ascii_case("currentcolor")
    ) {
        return None;
    }

    let identity = || {
        Some(ComputedColorValue::RelativeCurrent(
            RelativeCurrentColor::Identity,
        ))
    };
    match function.to_ascii_lowercase().as_str() {
        "rgb" if matches_relative_channels(&tokens[2..], &["r", "g", "b"]) => identity(),
        "lab" if matches_relative_channels(&tokens[2..], &["l", "a", "b"]) => identity(),
        "oklab" if matches_relative_channels(&tokens[2..], &["l", "a", "b"]) => identity(),
        "hsl" if tokens.len() == 5 => {
            if matches_relative_channels(&tokens[2..], &["h", "s", "l"]) {
                return identity();
            }
            if !token_ident_eq(tokens[3], "s") || !token_ident_eq(tokens[4], "l") {
                return None;
            }
            let hue = parse_hue(tokens[2])?;
            Some(ComputedColorValue::RelativeCurrent(
                RelativeCurrentColor::HslHue(hue),
            ))
        }
        "color" if tokens.len() == 6 => {
            let TokenKind::Ident(space) = tokens[2] else {
                return None;
            };
            let channels = match space.to_ascii_lowercase().as_str() {
                "xyz" | "xyz-d50" | "xyz-d65" => ["x", "y", "z"],
                "srgb" | "srgb-linear" | "display-p3" | "display-p3-linear" | "a98-rgb"
                | "prophoto-rgb" | "rec2020" => ["r", "g", "b"],
                _ => return None,
            };
            matches_relative_channels(&tokens[3..], &channels).then_some(
                ComputedColorValue::RelativeCurrent(RelativeCurrentColor::Identity),
            )
        }
        _ => None,
    }
}

fn matches_relative_channels(tokens: &[&TokenKind], expected: &[&str; 3]) -> bool {
    tokens.len() == 3
        && tokens
            .iter()
            .zip(expected)
            .all(|(token, expected)| token_ident_eq(token, expected))
}

fn token_ident_eq(token: &TokenKind, expected: &str) -> bool {
    matches!(token, TokenKind::Ident(value) if value.eq_ignore_ascii_case(expected))
}

fn parse_css_color(tokens: &[TokenKind]) -> Option<CssColor> {
    if let Some(token) = single_significant_token(tokens) {
        return parse_color_token(token);
    }

    let significant: Vec<&TokenKind> = significant_tokens(tokens).collect();
    let TokenKind::Function(name) = significant.first()? else {
        return None;
    };
    if !matches!(significant.last(), Some(TokenKind::CloseParen)) {
        return None;
    }
    let arguments = &significant[1..significant.len() - 1];
    match name.to_ascii_lowercase().as_str() {
        "rgb" | "rgba" => parse_rgb_function(arguments),
        "hsl" | "hsla" => parse_hsl_function(arguments),
        "hwb" => parse_hwb_function(arguments),
        "lab" => parse_lab_function(arguments),
        "lch" => parse_lch_function(arguments),
        "oklab" => parse_oklab_function(arguments),
        "oklch" => parse_oklch_function(arguments),
        "color" => parse_predefined_color_function(arguments),
        _ => None,
    }
}

fn parse_color_token(token: &TokenKind) -> Option<CssColor> {
    match token {
        TokenKind::Ident(value) => named_color(value),
        TokenKind::Hash { value, .. } => parse_hex_color(value),
        _ => None,
    }
}

fn named_color(value: &str) -> Option<CssColor> {
    if value.eq_ignore_ascii_case("transparent") {
        return Some(CssColor {
            red: 0,
            green: 0,
            blue: 0,
            alpha: 0,
        });
    }
    if let Some([red, green, blue, alpha]) = system_color_rgba(value) {
        return Some(CssColor {
            red,
            green,
            blue,
            alpha,
        });
    }
    crate::named::lookup(value)
}

fn parse_rgb_function(tokens: &[&TokenKind]) -> Option<CssColor> {
    let (channels, alpha) = if tokens.iter().any(|token| matches!(token, TokenKind::Comma)) {
        let groups = split_comma_groups(tokens)?;
        if !(3..=4).contains(&groups.len()) || groups.iter().any(|group| group.len() != 1) {
            return None;
        }
        let percentages = matches!(groups[0][0], TokenKind::Percentage(_));
        if !groups[..3].iter().all(|group| {
            if percentages {
                matches!(group[0], TokenKind::Percentage(_))
            } else {
                matches!(group[0], TokenKind::Number(_))
            }
        }) {
            return None;
        }
        let alpha = if groups.len() == 4 {
            Some(parse_alpha(groups[3][0])?)
        } else {
            None
        };
        (
            [
                parse_rgb_channel(groups[0][0])?,
                parse_rgb_channel(groups[1][0])?,
                parse_rgb_channel(groups[2][0])?,
            ],
            alpha,
        )
    } else {
        let (components, alpha) = modern_color_components(tokens)?;
        let channel = |token| {
            if missing_color_component(token) {
                Some(0)
            } else {
                parse_rgb_channel(token)
            }
        };
        (
            [
                channel(components[0])?,
                channel(components[1])?,
                channel(components[2])?,
            ],
            Some(alpha),
        )
    };

    Some(CssColor {
        red: channels[0],
        green: channels[1],
        blue: channels[2],
        alpha: alpha.unwrap_or(255),
    })
}

fn parse_hsl_function(tokens: &[&TokenKind]) -> Option<CssColor> {
    let (hue, saturation, lightness, alpha) =
        if tokens.iter().any(|token| matches!(token, TokenKind::Comma)) {
            let groups = split_comma_groups(tokens)?;
            if !(3..=4).contains(&groups.len()) || groups.iter().any(|group| group.len() != 1) {
                return None;
            }
            (
                parse_hue(groups[0][0])?,
                parse_percentage_fraction(groups[1][0])?,
                parse_percentage_fraction(groups[2][0])?,
                if groups.len() == 4 {
                    Some(parse_alpha(groups[3][0])?)
                } else {
                    None
                },
            )
        } else {
            let (components, alpha) = modern_color_components(tokens)?;
            (
                if missing_color_component(components[0]) {
                    0.0
                } else {
                    parse_hue(components[0])?
                },
                parse_modern_percentage_fraction(components[1])?,
                parse_modern_percentage_fraction(components[2])?,
                Some(alpha),
            )
        };

    let [red, green, blue] = hsl_channels(hue, saturation, lightness);
    Some(CssColor {
        red: fraction_byte(red),
        green: fraction_byte(green),
        blue: fraction_byte(blue),
        alpha: alpha.unwrap_or(255),
    })
}

fn hsl_channels(hue: f32, saturation: f32, lightness: f32) -> [f32; 3] {
    let hue = hue.rem_euclid(360.0) / 60.0;
    let saturation = saturation.clamp(0.0, 1.0);
    let lightness = lightness.clamp(0.0, 1.0);
    let chroma = (1.0_f32 - (2.0_f32 * lightness - 1.0_f32).abs()) * saturation;
    let x = chroma * (1.0 - (hue.rem_euclid(2.0) - 1.0).abs());
    let (r1, g1, b1) = match hue {
        value if value < 1.0 => (chroma, x, 0.0),
        value if value < 2.0 => (x, chroma, 0.0),
        value if value < 3.0 => (0.0, chroma, x),
        value if value < 4.0 => (0.0, x, chroma),
        value if value < 5.0 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;

    [r1 + m, g1 + m, b1 + m]
}

fn parse_hwb_function(tokens: &[&TokenKind]) -> Option<CssColor> {
    let (components, alpha) = modern_color_components(tokens)?;
    let hue = if missing_color_component(components[0]) {
        0.0
    } else {
        parse_hue(components[0])?
    };
    let white_black = |token: &TokenKind| match token {
        TokenKind::Percentage(number) | TokenKind::Number(number) => {
            Some(parse_number(number)?.max(0.0) / 100.0)
        }
        _ if missing_color_component(token) => Some(0.0),
        _ => None,
    };
    let white = white_black(components[1])?;
    let black = white_black(components[2])?;
    let channels = if white + black >= 1.0 {
        [white / (white + black); 3]
    } else {
        hsl_channels(hue, 1.0, 0.5).map(|channel| channel * (1.0 - white - black) + white)
    };
    Some(CssColor {
        red: fraction_byte(channels[0]),
        green: fraction_byte(channels[1]),
        blue: fraction_byte(channels[2]),
        alpha,
    })
}

fn modern_color_components<'a>(tokens: &[&'a TokenKind]) -> Option<([&'a TokenKind; 3], u8)> {
    match tokens {
        [first, second, third] => Some(([*first, *second, *third], 255)),
        [first, second, third, TokenKind::Delim('/'), alpha] => Some((
            [*first, *second, *third],
            if missing_color_component(alpha) {
                0
            } else {
                parse_alpha(alpha)?
            },
        )),
        _ => None,
    }
}

fn css_color_from_srgb(channels: [f64; 3], alpha: u8) -> CssColor {
    CssColor {
        red: fraction_byte(channels[0] as f32),
        green: fraction_byte(channels[1] as f32),
        blue: fraction_byte(channels[2] as f32),
        alpha,
    }
}

fn parse_lab_lightness(token: &TokenKind) -> Option<f64> {
    let value = match token {
        TokenKind::Number(number) => f64::from(parse_number(number)?),
        TokenKind::Percentage(number) => f64::from(parse_number(number)?),
        _ if missing_color_component(token) => 0.0,
        _ => return None,
    };
    Some(value.clamp(0.0, 100.0))
}

fn parse_lab_axis(token: &TokenKind) -> Option<f64> {
    match token {
        TokenKind::Number(number) => Some(f64::from(parse_number(number)?)),
        TokenKind::Percentage(number) => Some(f64::from(parse_number(number)?) * 1.25),
        _ if missing_color_component(token) => Some(0.0),
        _ => None,
    }
}

fn parse_lch_chroma(token: &TokenKind) -> Option<f64> {
    let value = match token {
        TokenKind::Number(number) => f64::from(parse_number(number)?),
        TokenKind::Percentage(number) => f64::from(parse_number(number)?) * 1.5,
        _ if missing_color_component(token) => 0.0,
        _ => return None,
    };
    Some(value.max(0.0))
}

fn parse_ok_lightness(token: &TokenKind) -> Option<f64> {
    let value = match token {
        TokenKind::Number(number) => f64::from(parse_number(number)?),
        TokenKind::Percentage(number) => f64::from(parse_number(number)?) / 100.0,
        _ if missing_color_component(token) => 0.0,
        _ => return None,
    };
    Some(value.clamp(0.0, 1.0))
}

fn parse_ok_axis(token: &TokenKind) -> Option<f64> {
    match token {
        TokenKind::Number(number) => Some(f64::from(parse_number(number)?)),
        TokenKind::Percentage(number) => Some(f64::from(parse_number(number)?) * 0.004),
        _ if missing_color_component(token) => Some(0.0),
        _ => None,
    }
}

fn parse_ok_chroma(token: &TokenKind) -> Option<f64> {
    let value = match token {
        TokenKind::Number(number) => f64::from(parse_number(number)?),
        TokenKind::Percentage(number) => f64::from(parse_number(number)?) * 0.004,
        _ if missing_color_component(token) => 0.0,
        _ => return None,
    };
    Some(value.max(0.0))
}

fn parse_polar_hue(token: &TokenKind) -> Option<f64> {
    if missing_color_component(token) {
        Some(0.0)
    } else {
        Some(f64::from(parse_hue(token)?))
    }
}

fn parse_lab_function(tokens: &[&TokenKind]) -> Option<CssColor> {
    let (components, alpha) = modern_color_components(tokens)?;
    let lightness = parse_lab_lightness(components[0])?;
    if lightness <= 0.0 {
        return Some(css_color_from_srgb([0.0; 3], alpha));
    }
    if lightness >= 100.0 {
        return Some(css_color_from_srgb([1.0; 3], alpha));
    }
    let lab = [
        lightness,
        parse_lab_axis(components[1])?,
        parse_lab_axis(components[2])?,
    ];
    Some(css_color_from_srgb(lab_to_srgb(lab), alpha))
}

fn parse_lch_function(tokens: &[&TokenKind]) -> Option<CssColor> {
    let (components, alpha) = modern_color_components(tokens)?;
    let lightness = parse_lab_lightness(components[0])?;
    if lightness <= 0.0 {
        return Some(css_color_from_srgb([0.0; 3], alpha));
    }
    if lightness >= 100.0 {
        return Some(css_color_from_srgb([1.0; 3], alpha));
    }
    let chroma = parse_lch_chroma(components[1])?;
    let hue = parse_polar_hue(components[2])?.to_radians();
    let lab = [lightness, chroma * hue.cos(), chroma * hue.sin()];
    Some(css_color_from_srgb(lab_to_srgb(lab), alpha))
}

fn parse_oklab_function(tokens: &[&TokenKind]) -> Option<CssColor> {
    let (components, alpha) = modern_color_components(tokens)?;
    let lightness = parse_ok_lightness(components[0])?;
    if lightness <= 0.0 {
        return Some(css_color_from_srgb([0.0; 3], alpha));
    }
    if lightness >= 1.0 {
        return Some(css_color_from_srgb([1.0; 3], alpha));
    }
    let oklab = [
        lightness,
        parse_ok_axis(components[1])?,
        parse_ok_axis(components[2])?,
    ];
    Some(css_color_from_srgb(
        oklab_to_srgb_gamut_mapped(oklab),
        alpha,
    ))
}

fn parse_oklch_function(tokens: &[&TokenKind]) -> Option<CssColor> {
    let (components, alpha) = modern_color_components(tokens)?;
    let lightness = parse_ok_lightness(components[0])?;
    if lightness <= 0.0 {
        return Some(css_color_from_srgb([0.0; 3], alpha));
    }
    if lightness >= 1.0 {
        return Some(css_color_from_srgb([1.0; 3], alpha));
    }
    let chroma = parse_ok_chroma(components[1])?;
    let hue = parse_polar_hue(components[2])?.to_radians();
    let oklab = [lightness, chroma * hue.cos(), chroma * hue.sin()];
    Some(css_color_from_srgb(
        oklab_to_srgb_gamut_mapped(oklab),
        alpha,
    ))
}

fn parse_predefined_color_function(tokens: &[&TokenKind]) -> Option<CssColor> {
    let (space, arguments) = tokens.split_first()?;
    let TokenKind::Ident(space) = space else {
        return None;
    };
    let (components, alpha) = modern_color_components(arguments)?;
    let component = |token: &TokenKind| match token {
        TokenKind::Number(number) => Some(f64::from(parse_number(number)?)),
        TokenKind::Percentage(number) => Some(f64::from(parse_number(number)?) / 100.0),
        _ if missing_color_component(token) => Some(0.0),
        _ => None,
    };
    let srgb = predefined_to_srgb(
        space,
        [
            component(components[0])?,
            component(components[1])?,
            component(components[2])?,
        ],
    )?;
    Some(css_color_from_srgb(srgb, alpha))
}

fn missing_color_component(token: &TokenKind) -> bool {
    matches!(token, TokenKind::Ident(value) if value.eq_ignore_ascii_case("none"))
}

fn split_comma_groups<'a>(tokens: &'a [&'a TokenKind]) -> Option<Vec<Vec<&'a TokenKind>>> {
    let mut groups = vec![Vec::new()];
    for token in tokens {
        if matches!(token, TokenKind::Comma) {
            if groups.last().is_none_or(Vec::is_empty) {
                return None;
            }
            groups.push(Vec::new());
        } else {
            groups.last_mut()?.push(*token);
        }
    }
    (!groups.last()?.is_empty()).then_some(groups)
}

fn parse_rgb_channel(token: &TokenKind) -> Option<u8> {
    let value = match token {
        TokenKind::Number(number) => parse_number(number)?.clamp(0.0, 255.0),
        TokenKind::Percentage(number) => parse_number(number)?.clamp(0.0, 100.0) * 2.55,
        _ => return None,
    };
    Some(value.round().clamp(0.0, 255.0) as u8)
}

fn parse_alpha(token: &TokenKind) -> Option<u8> {
    let fraction = match token {
        TokenKind::Number(number) => parse_number(number)?.clamp(0.0, 1.0),
        TokenKind::Percentage(number) => parse_number(number)?.clamp(0.0, 100.0) / 100.0,
        _ => return None,
    };
    Some(fraction_byte(fraction))
}

fn parse_percentage_fraction(token: &TokenKind) -> Option<f32> {
    let TokenKind::Percentage(number) = token else {
        return None;
    };
    Some((parse_number(number)? / 100.0).clamp(0.0, 1.0))
}

fn parse_modern_percentage_fraction(token: &TokenKind) -> Option<f32> {
    match token {
        TokenKind::Number(number) => Some(parse_number(number)?.clamp(0.0, 100.0) / 100.0),
        _ if missing_color_component(token) => Some(0.0),
        _ => parse_percentage_fraction(token),
    }
}

fn parse_hue(token: &TokenKind) -> Option<f32> {
    let degrees = match token {
        TokenKind::Number(number) => f64::from(parse_number(number)?),
        TokenKind::Dimension { number, unit } => {
            let value = f64::from(parse_number(number)?);
            match unit.to_ascii_lowercase().as_str() {
                "deg" => value,
                "grad" => value.rem_euclid(400.0) * 0.9,
                "rad" => value.rem_euclid(std::f64::consts::TAU) * 180.0 / std::f64::consts::PI,
                "turn" => value.rem_euclid(1.0) * 360.0,
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(degrees.rem_euclid(360.0) as f32)
}

fn fraction_byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn parse_hex_color(hex: &str) -> Option<CssColor> {
    fn nibble(ch: u8) -> Option<u8> {
        (ch as char).to_digit(16).map(|digit| digit as u8)
    }
    fn byte(pair: &[u8]) -> Option<u8> {
        Some(nibble(pair[0])? * 16 + nibble(pair[1])?)
    }

    let bytes = hex.as_bytes();
    match bytes.len() {
        3 | 4 => {
            let red = nibble(bytes[0])? * 17;
            let green = nibble(bytes[1])? * 17;
            let blue = nibble(bytes[2])? * 17;
            let alpha = if bytes.len() == 4 {
                nibble(bytes[3])? * 17
            } else {
                255
            };
            Some(CssColor {
                red,
                green,
                blue,
                alpha,
            })
        }
        6 | 8 => Some(CssColor {
            red: byte(&bytes[0..2])?,
            green: byte(&bytes[2..4])?,
            blue: byte(&bytes[4..6])?,
            alpha: if bytes.len() == 8 {
                byte(&bytes[6..8])?
            } else {
                255
            },
        }),
        _ => None,
    }
}

fn single_ident(tokens: &[TokenKind]) -> Option<&str> {
    let TokenKind::Ident(value) = single_significant_token(tokens)? else {
        return None;
    };
    Some(value)
}

fn single_significant_token(tokens: &[TokenKind]) -> Option<&TokenKind> {
    let mut tokens = tokens
        .iter()
        .filter(|token| !matches!(token, TokenKind::Whitespace));
    let first = tokens.next()?;
    tokens.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect_author_styles;
    use op_html::parse_document;

    fn find_by_id(document: &Document, id: &str) -> NodeId {
        fn find(document: &Document, node: NodeId, id: &str) -> Option<NodeId> {
            if document.element(node).is_some_and(|element| {
                element
                    .attributes
                    .iter()
                    .any(|attribute| attribute.name == "id" && attribute.value == id)
            }) {
                return Some(node);
            }
            document
                .children(node)
                .iter()
                .find_map(|child| find(document, *child, id))
        }

        find(document, document.root(), id).expect("expected id")
    }

    #[test]
    fn grid_tracks_expand_after_substitution_and_share_gap_and_alignment_values() {
        use GridTrack::{Auto, Fr, Length, MaxContent, MinContent, MinMax};
        use LengthPercentage::{Percent, Px};

        let document = parse_document(
            "<div id='host' style='display:block grid; --cols:repeat(2,minmax(0,1fr) 2FR);
                grid-template-columns:2em 25% var(--cols) min-content max-content auto minmax(1rem,.5fr);
                font-size:12px;gap:3px 4px;column-gap:5px;align-items:center;justify-items:start'>
             <i id='child' style='display:grid;--span:1 / -1;grid-column:var(--span);
                grid-template-columns:inherit;align-items:start;justify-self:center'></i>
             <i id='one' style='display:inline-grid'></i>
             <i id='two' style='display:inline grid'></i>
             <i id='unsupported' style='display:block;display:inline-grid block;display:inline inline'></i>
             </div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let id = |name| find_by_id(&document, name);
        let host = computed.style_for(id("host")).unwrap();
        assert_eq!(host.display, Display::Grid);
        assert_eq!(host.flex_gap.row, Px(3.0));
        assert_eq!(host.flex_gap.column, Px(5.0));
        assert_eq!(host.align_items, AlignItems::Center);
        assert_eq!(host.justify_items, AlignItems::PhysicalStart);
        let expected = [
            Length(Px(24.0)),
            Length(Percent(0.25)),
            MinMax(Px(0.0), 1.0),
            Fr(2.0),
            MinMax(Px(0.0), 1.0),
            Fr(2.0),
            MinContent,
            MaxContent,
            Auto,
            MinMax(Px(16.0), 0.5),
        ];
        assert_eq!(
            computed.grid_columns_for(id("host")),
            Some(expected.as_slice())
        );
        assert_eq!(
            computed.grid_columns_for(id("child")),
            Some(expected.as_slice())
        );
        let child = computed.style_for(id("child")).unwrap();
        assert_eq!(child.display, Display::Grid);
        assert_eq!(child.align_items, AlignItems::PhysicalStart);
        assert_eq!(child.justify_self, Some(AlignItems::Center));
        assert!(child.grid_full_row);
        for name in ["one", "two"] {
            assert_eq!(
                computed.style_for(id(name)).unwrap().display,
                Display::InlineGrid
            );
        }
        assert_eq!(
            computed.style_for(id("unsupported")).unwrap().display,
            Display::Block
        );
    }

    #[test]
    fn grid_cascade_preserves_priority_and_discarded_or_unresolved_values() {
        let document = parse_document(
            "<style>#host {grid-template-columns:2fr!important;justify-items:center!important;
                justify-self:end;grid-column:1/-1!important}</style>
             <div id='host' style='grid-template-columns:none;justify-items:end;grid-column:auto'>
                <i id='plain'></i>
                <i id='inherit' style='justify-items:inherit;justify-self:inherit;grid-column:inherit'></i>
                <i id='invalid' style='grid-template-columns:auto;grid-template-columns:2fr -1px;
                    grid-column:1/-1;grid-column:0/2;justify-items:start;justify-items:auto'></i>
                <i id='missing' style='grid-template-columns:auto;grid-template-columns:var(--missing);
                    grid-column:1/-1;grid-column:var(--missing);justify-self:start;justify-self:var(--missing)'></i>
                <i id='reset' style='grid-template-columns:inherit;grid-template-columns:none;
                    grid-column:1/-1;grid-column:auto;justify-self:end;justify-self:auto;justify-items:center;justify-items:unset'></i>
             </div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let columns = |name| computed.grid_columns_for(find_by_id(&document, name));
        let style = |name| computed.style_for(find_by_id(&document, name)).unwrap();
        assert_eq!(columns("host").unwrap(), &[GridTrack::Fr(2.0)]);
        assert_eq!(style("host").justify_items, AlignItems::Center);
        assert!(style("host").grid_full_row);
        assert!(style("inherit").grid_full_row);
        assert_eq!(style("inherit").justify_items, AlignItems::Center);
        assert_eq!(style("inherit").justify_self, Some(AlignItems::PhysicalEnd));
        assert_eq!(columns("invalid").unwrap(), &[GridTrack::Auto]);
        assert!(style("invalid").grid_full_row);
        assert_eq!(style("invalid").justify_items, AlignItems::PhysicalStart);
        for name in ["plain", "missing", "reset"] {
            assert_eq!(columns(name), None);
            assert!(!style(name).grid_full_row);
            assert_eq!(style(name).justify_self, None);
            assert_eq!(style(name).justify_items, AlignItems::Stretch);
        }
    }

    #[test]
    fn grid_unsupported_placement_uses_fallback_without_losing_inheritable_columns() {
        let document = parse_document(
            "<style>div,i { display:grid; grid-template-columns:1fr 2fr }</style>
             <div id='parent' style='grid-template-rows:auto 1fr'>
               <i id='child' style='grid-template-columns:inherit'></i>
               <i id='rows' style='grid-template-rows:inherit'></i>
               <i id='area' style='grid-template-areas:&quot;nav main&quot;'></i>
               <i id='column' style='grid-auto-flow:column!important;grid-auto-flow:row'></i>
               <i id='dense' style='grid-auto-flow:row dense'></i>
               <i id='reset' style='grid-template-rows:auto;grid-template-rows:none;grid-auto-flow:column;
                   grid-auto-flow:row;grid-template-areas:&quot;. .&quot;'></i>
               <i id='global' style='grid-template-rows:1fr;grid-template-rows:initial;
                   grid-auto-flow:dense;grid-auto-flow:unset;grid-template-areas:none'></i>
             </div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let columns = |name| computed.grid_columns_for(find_by_id(&document, name));
        for name in ["parent", "rows", "area", "column", "dense"] {
            assert_eq!(columns(name), None, "{name}");
        }
        for name in ["child", "reset", "global"] {
            assert_eq!(
                columns(name).unwrap(),
                &[GridTrack::Fr(1.0), GridTrack::Fr(2.0)],
                "{name}"
            );
        }
    }

    #[test]
    fn r2c_flex_shorthand_basis_and_longhands_obey_cascade() {
        let document = parse_document(
            "<div id='host' style='flex:2 0 40px'>\
               <i id='default'></i>\
               <i id='one' style='flex:1'></i>\
               <i id='none' style='flex:none'></i>\
               <i id='auto' style='flex:auto'></i>\
               <i id='three' style='flex:3 0 25%'></i>\
               <i id='basis' style='flex:80px'></i>\
               <i id='shorthand_wins' style='flex-grow:3;flex:1 0 10px'></i>\
               <i id='longhand_wins' style='flex:1 0 10px;flex-grow:3'></i>\
               <i id='inherited' style='flex:inherit'></i>\
               <i id='unset' style='flex:unset'></i>\
               <i id='invalid' style='flex:-1;flex-shrink:-4'></i>\
               <i id='important' style='flex:1 1 5px!important;flex-grow:7'></i>\
             </div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let assert_flex = |id: &str, grow, shrink, basis| {
            let value = *computed.style_for(find_by_id(&document, id)).unwrap();
            assert_eq!(value.flex_grow, grow, "{id} grow");
            assert_eq!(value.flex_shrink, shrink, "{id} shrink");
            assert_eq!(value.flex_basis, basis, "{id} basis");
        };
        assert_flex("host", 2.0, 0.0, Some(LengthPercentage::Px(40.0)));
        assert_flex("default", 0.0, 1.0, None);
        assert_flex("one", 1.0, 1.0, Some(LengthPercentage::Percent(0.0)));
        assert_flex("none", 0.0, 0.0, None);
        assert_flex("auto", 1.0, 1.0, None);
        assert_flex("three", 3.0, 0.0, Some(LengthPercentage::Percent(0.25)));
        assert_flex("basis", 1.0, 1.0, Some(LengthPercentage::Px(80.0)));
        assert_flex("shorthand_wins", 1.0, 0.0, Some(LengthPercentage::Px(10.0)));
        assert_flex("longhand_wins", 3.0, 0.0, Some(LengthPercentage::Px(10.0)));
        assert_flex("inherited", 2.0, 0.0, Some(LengthPercentage::Px(40.0)));
        assert_flex("unset", 0.0, 1.0, None);
        assert_flex("invalid", 0.0, 1.0, None);
        assert_flex("important", 1.0, 1.0, Some(LengthPercentage::Px(5.0)));
    }

    #[test]
    fn flex_row_direction_cascades_and_justify_keeps_distinct_edges() {
        let document = parse_document(
            "<div id='parent' style='flex-direction:row-reverse;justify-content:start'>\
            <div id='child' style='flex-direction:inherit;justify-content:flex-start'></div>\
            <div id='initial' style='flex-direction:unset;justify-content:right'></div></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let style = |id| *computed.style_for(find_by_id(&document, id)).unwrap();
        assert_eq!(style("parent").flex_direction, FlexDirection::RowReverse);
        assert_eq!(style("parent").justify_content, JustifyContent::InlineStart);
        assert_eq!(style("child").flex_direction, FlexDirection::RowReverse);
        assert_eq!(style("child").justify_content, JustifyContent::Start);
        assert_eq!(style("initial").flex_direction, FlexDirection::Row);
        assert_eq!(style("initial").justify_content, JustifyContent::Right);
    }

    #[test]
    fn flex_column_direction_cascades_and_rejects_invalid_values() {
        let document = parse_document(
            "<div id='parent' style='flex-direction:CoLuMn-ReVeRsE'>\
             <i id='plain'></i><i id='inherit' style='flex-direction:inherit'></i>\
             <i id='initial' style='flex-direction:column;flex-direction:initial'></i>\
             <i id='unset' style='flex-direction:unset'></i>\
             <i id='invalid' style='flex-direction:column;flex-direction:columns;flex-direction:column reverse'></i>\
             <i id='priority' style='flex-direction:column!important;flex-direction:row'></i></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let direction = |id| {
            computed
                .style_for(find_by_id(&document, id))
                .unwrap()
                .flex_direction
        };
        assert_eq!(direction("parent"), FlexDirection::ColumnReverse);
        assert_eq!(direction("plain"), FlexDirection::Row);
        assert_eq!(direction("inherit"), FlexDirection::ColumnReverse);
        assert_eq!(direction("initial"), FlexDirection::Row);
        assert_eq!(direction("unset"), FlexDirection::Row);
        assert_eq!(direction("invalid"), FlexDirection::Column);
        assert_eq!(direction("priority"), FlexDirection::Column);
    }

    #[test]
    fn flex_gap_longhands_compete_with_shorthand_per_axis() {
        let document = parse_document(
            "<div id='parent' style='gap:6px 9px'>\
             <i id='plain'></i>\
             <i id='after' style='gap:1px 2px;row-gap:3px'></i>\
             <i id='before' style='column-gap:5px;gap:4px'></i>\
             <i id='priority' style='column-gap:7px!important;gap:2px 3px'></i>\
             <i id='both' style='gap:3px 4px!important;row-gap:5px;column-gap:6px!important'></i>\
             <i id='inherit' style='row-gap:inherit;column-gap:inherit'></i>\
             <i id='reset' style='gap:inherit;row-gap:initial;column-gap:unset'></i>\
             <i id='mixed' style='gap:normal 8px'></i>\
             <i id='normal' style='gap:5px;column-gap:normal'></i>\
             <i id='units' style='row-gap:1.5em;column-gap:3pt;font-size:12px'></i>\
             <i id='invalid' style='gap:3px 7px;row-gap:-1px;column-gap:4px 2px;gap:1px 2px 3px'></i></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let assert_gap_px = |id, row, column| {
            let gap = computed
                .style_for(find_by_id(&document, id))
                .unwrap()
                .flex_gap;
            assert_eq!(gap.row, LengthPercentage::Px(row), "{id} row");
            assert_eq!(gap.column, LengthPercentage::Px(column), "{id} column");
        };
        assert_gap_px("parent", 6.0, 9.0);
        assert_gap_px("plain", 0.0, 0.0);
        assert_gap_px("after", 3.0, 2.0);
        assert_gap_px("before", 4.0, 4.0);
        assert_gap_px("priority", 2.0, 7.0);
        assert_gap_px("both", 3.0, 6.0);
        assert_gap_px("inherit", 6.0, 9.0);
        assert_gap_px("reset", 0.0, 0.0);
        assert_gap_px("mixed", 0.0, 8.0);
        assert_gap_px("normal", 5.0, 0.0);
        assert_gap_px("units", 18.0, 4.0);
        assert_gap_px("invalid", 3.0, 7.0);
    }

    #[test]
    fn flex_gap_preserves_percentages_until_layout() {
        use LengthPercentage::{Percent, Px};

        let document = parse_document(
            "<div id='parent' style='gap:12.5% 25%'>\
             <i id='single' style='gap:150%'></i>\
             <i id='mixed' style='gap:2em 5%;font-size:10px'></i>\
             <i id='priority' style='row-gap:30%!important;gap:4px;column-gap:0%'></i>\
             <i id='inherit' style='gap:inherit;column-gap:normal'></i>\
             <i id='axes' style='row-gap:initial;column-gap:inherit'></i>\
             <i id='reset' style='gap:10%;gap:unset'></i>\
             <i id='invalid' style='gap:4% 2px;gap:10% -3%;row-gap:-8%;column-gap:1e90%;row-gap:4097px'></i></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let gap = |id| {
            let gap = computed
                .style_for(find_by_id(&document, id))
                .unwrap()
                .flex_gap;
            (gap.row, gap.column)
        };
        assert_eq!(gap("parent"), (Percent(0.125), Percent(0.25)));
        assert_eq!(gap("single"), (Percent(1.5), Percent(1.5)));
        assert_eq!(gap("mixed"), (Px(20.0), Percent(0.05)));
        assert_eq!(gap("priority"), (Percent(0.3), Percent(0.0)));
        assert_eq!(gap("inherit"), (Percent(0.125), Px(0.0)));
        assert_eq!(gap("axes"), (Px(0.0), Percent(0.25)));
        assert_eq!(gap("reset"), (Px(0.0), Px(0.0)));
        assert_eq!(gap("invalid"), (Percent(0.04), Px(2.0)));
    }

    #[test]
    fn flex_order_cascade_validates_integer_and_global_keywords() {
        let document = parse_document(
            "<div id='parent' style='order:-2'><i id='plain'></i>\
             <i id='inherit' style='order:inherit'></i><i id='unset' style='order:unset'></i>\
             <i id='invalid' style='order:1.5'></i><i id='priority' style='order:3!important;order:-4'></i></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let order = |id| computed.style_for(find_by_id(&document, id)).unwrap().order;
        assert_eq!(order("parent"), -2);
        assert_eq!(order("plain"), 0);
        assert_eq!(order("inherit"), -2);
        assert_eq!(order("unset"), 0);
        assert_eq!(order("invalid"), 0);
        assert_eq!(order("priority"), 3);
    }

    #[test]
    fn flex_wrap_reverse_and_start_keywords_preserve_alignment_semantics() {
        let document = parse_document(
            "<div id='parent' style='flex-wrap:wrap-reverse;align-content:start;align-items:start'>\
             <div id='child' style='flex-wrap:inherit;align-content:flex-start;align-self:flex-start'></div></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let parent = computed.style_for(find_by_id(&document, "parent")).unwrap();
        let child = computed.style_for(find_by_id(&document, "child")).unwrap();
        assert_eq!(parent.flex_wrap, FlexWrap::WrapReverse);
        assert_eq!(child.flex_wrap, FlexWrap::WrapReverse);
        assert_eq!(parent.align_items, AlignItems::PhysicalStart);
        assert_eq!(parent.align_content, AlignContent::PhysicalStart);
        assert_eq!(child.align_content, AlignContent::Start);
        assert_eq!(child.align_self, Some(AlignItems::Start));
    }

    #[test]
    fn flex_align_content_cascades_with_correct_initial_and_inheritance() {
        let document = parse_document(
            "<div id='parent' style='align-content:space-around'>\
             <div id='initial'></div><div id='inherit' style='align-content:inherit'></div>\
             <div id='unset' style='align-content:unset'></div>\
             <div id='priority' style='align-content:flex-end!important;align-content:center'></div>\
             <div id='invalid' style='align-content:bogus'></div></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let style = |id| *computed.style_for(find_by_id(&document, id)).unwrap();
        assert_eq!(style("parent").align_content, AlignContent::SpaceAround);
        assert_eq!(style("initial").align_content, AlignContent::Stretch);
        assert_eq!(style("inherit").align_content, AlignContent::SpaceAround);
        assert_eq!(style("unset").align_content, AlignContent::Stretch);
        assert_eq!(style("priority").align_content, AlignContent::End);
        assert_eq!(style("invalid").align_content, AlignContent::Stretch);
    }

    #[test]
    fn flex_cross_alignment_cascades_and_resolves_global_values() {
        let document = parse_document(
            "<div id='parent' style='align-items:center;align-self:end'>\
             <div id='plain'></div><div id='inherit' style='align-items:inherit;align-self:inherit'></div>\
             <div id='unset' style='align-items:unset;align-self:unset'></div>\
             <div id='priority' style='align-items:flex-end!important;align-items:center;align-self:flex-start'></div>\
             <div id='invalid' style='align-items:bogus;align-self:bogus'></div></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let style = |id| *computed.style_for(find_by_id(&document, id)).unwrap();
        assert_eq!(style("parent").align_items, AlignItems::Center);
        assert_eq!(style("parent").align_self, Some(AlignItems::PhysicalEnd));
        assert_eq!(style("plain").align_items, AlignItems::Stretch);
        assert_eq!(style("plain").align_self, None);
        assert_eq!(style("inherit").align_items, AlignItems::Center);
        assert_eq!(style("inherit").align_self, Some(AlignItems::PhysicalEnd));
        assert_eq!(style("unset").align_items, AlignItems::Stretch);
        assert_eq!(style("unset").align_self, None);
        assert_eq!(style("priority").align_items, AlignItems::End);
        assert_eq!(style("priority").align_self, Some(AlignItems::Start));
        assert_eq!(style("invalid").align_items, AlignItems::Stretch);
        assert_eq!(style("invalid").align_self, None);
    }

    #[test]
    fn flex_baseline_alignment_handles_both_edges_and_cascade() {
        let document = parse_document(
            "<div id='parent' style='align-items:baseline;align-self:Last BASELINE'>\
             <i id='explicit' style='align-items:first baseline;align-self:baseline'></i>\
             <i id='other' style='align-items:last baseline;align-self:first baseline'></i>\
             <i id='inherit' style='align-items:inherit;align-self:inherit'></i>\
             <i id='reset' style='align-items:baseline;align-items:unset;align-self:last baseline;align-self:initial'></i>\
             <i id='priority' style='align-items:last baseline!important;align-items:center;align-self:baseline;align-self:auto'></i>\
             <i id='invalid' style='align-items:end;align-items:last;align-items:baseline first;\
                align-self:center;align-self:first stretch;align-self:last baseline extra'></i></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let alignment = |id| {
            let style = computed.style_for(find_by_id(&document, id)).unwrap();
            (style.align_items, style.align_self)
        };
        use AlignItems::{Baseline, Center, LastBaseline, PhysicalEnd, Stretch};
        assert_eq!(alignment("parent"), (Baseline, Some(LastBaseline)));
        assert_eq!(alignment("explicit"), (Baseline, Some(Baseline)));
        assert_eq!(alignment("other"), (LastBaseline, Some(Baseline)));
        assert_eq!(alignment("inherit"), (Baseline, Some(LastBaseline)));
        assert_eq!(alignment("reset"), (Stretch, None));
        assert_eq!(alignment("priority"), (LastBaseline, None));
        assert_eq!(alignment("invalid"), (PhysicalEnd, Some(Center)));
    }

    #[test]
    fn r2b_flex_properties_are_noninherited_and_validate_values() {
        let document = parse_document(
            "<div id='host' style='display:flex;justify-content:space-around;flex-grow:2'>\
             <span id='plain'>A</span>\
             <span id='inherited' style='justify-content:inherit;flex-grow:inherit'>B</span>\
             <span id='bad' style='justify-content:invalid;flex-grow:-1'>C</span>\
             <span id='reset' style='justify-content:initial;flex-grow:unset'>D</span>\
             </div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let style = |id| *computed.style_for(find_by_id(&document, id)).unwrap();
        assert_eq!(style("host").justify_content, JustifyContent::SpaceAround);
        assert_eq!(style("host").flex_grow, 2.0);
        assert_eq!(style("plain").justify_content, JustifyContent::Start);
        assert_eq!(style("plain").flex_grow, 0.0);
        assert_eq!(
            style("inherited").justify_content,
            JustifyContent::SpaceAround
        );
        assert_eq!(style("inherited").flex_grow, 2.0);
        assert_eq!(style("bad").justify_content, JustifyContent::Start);
        assert_eq!(style("bad").flex_grow, 0.0);
        assert_eq!(style("reset").justify_content, JustifyContent::Start);
        assert_eq!(style("reset").flex_grow, 0.0);
    }

    #[test]
    fn r10_overflow_cascade_is_non_inherited_and_preserves_global_keywords() {
        let document = parse_document(
            "<style>             #parent{overflow:hidden}             #inherit{overflow:inherit}             #unset{overflow:unset}             #auto{overflow:auto}             #clip{overflow:clip}             #priority{overflow:hidden!important;overflow:visible}             #invalid{overflow:bogus}             </style>             <div id='parent'><div id='inherit'></div><div id='unset'></div></div>             <div id='auto'></div><div id='clip'></div>             <div id='priority'></div><div id='invalid'></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let value = |id| {
            computed
                .style_for(find_by_id(&document, id))
                .unwrap()
                .overflow
        };
        assert_eq!(value("parent"), Overflow::Hidden);
        assert_eq!(value("inherit"), Overflow::Hidden);
        assert_eq!(value("unset"), Overflow::Visible);
        assert_eq!(value("auto"), Overflow::Auto);
        assert_eq!(value("clip"), Overflow::Clip);
        assert_eq!(value("priority"), Overflow::Hidden);
        assert_eq!(value("invalid"), Overflow::Visible);
    }

    #[test]
    fn r12e_overflow_axes_cascade_independently_against_shorthand() {
        let document = parse_document(concat!(
            "<div id='a' style='overflow:hidden;overflow-x:auto'></div>",
            "<div id='b' style='overflow-x:scroll;overflow:hidden'></div>",
            "<div id='c' style='overflow:hidden!important;overflow-x:auto'></div>",
            "<div id='d' style='overflow-x:scroll;overflow-y:clip'></div>",
            "<div id='parent' style='overflow-x:scroll'>",
            "<div id='inherit' style='overflow-x:inherit'></div>",
            "<div id='plain'></div></div>"
        ));
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let style = |id| *computed.style_for(find_by_id(&document, id)).unwrap();
        assert_eq!(
            (style("a").overflow_x, style("a").overflow_y),
            (Overflow::Auto, Overflow::Hidden)
        );
        assert_eq!(
            (style("b").overflow_x, style("b").overflow_y),
            (Overflow::Hidden, Overflow::Hidden)
        );
        assert_eq!(
            (style("c").overflow_x, style("c").overflow_y),
            (Overflow::Hidden, Overflow::Hidden)
        );
        assert_eq!(
            (style("d").overflow_x, style("d").overflow_y),
            (Overflow::Scroll, Overflow::Clip)
        );
        assert_eq!(style("inherit").overflow_x, Overflow::Scroll);
        assert_eq!(style("plain").overflow_x, Overflow::Visible);
    }

    #[test]
    fn opacity_and_invert_filter_compute_with_css_cascade_and_non_inheritance() {
        let document = parse_document(
            "<style>
                #parent { opacity: 50%; filter: invert(100%) }
                #child { opacity: inherit; filter: inherit }
                #plain { }
                #zero { opacity: -2; filter: invert(-25%) }
                #max { opacity: 5; filter: invert(200%) }
                #invalid { opacity: 30%; filter: invert(40%) blur(2px) }
                #initial { opacity: initial; filter: none }
              </style>
              <div id='parent'>
                <div id='child'></div><div id='plain'></div>
              </div>
              <div id='zero'></div><div id='max'></div>
              <div id='invalid'></div><div id='initial'></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let style = |id| *computed.style_for(find_by_id(&document, id)).unwrap();
        assert_eq!(
            (style("parent").opacity, style("parent").invert_filter),
            (0.5, 1.0)
        );
        assert_eq!(
            (style("child").opacity, style("child").invert_filter),
            (0.5, 1.0)
        );
        assert_eq!(
            (style("plain").opacity, style("plain").invert_filter),
            (1.0, 0.0)
        );
        assert_eq!(
            (style("zero").opacity, style("zero").invert_filter),
            (0.0, 0.0)
        );
        assert_eq!(
            (style("max").opacity, style("max").invert_filter),
            (1.0, 1.0)
        );
        assert_eq!(
            (style("invalid").opacity, style("invalid").invert_filter),
            (0.3, 0.0)
        );
        assert_eq!(
            (style("initial").opacity, style("initial").invert_filter),
            (1.0, 0.0)
        );
    }

    #[test]
    fn background_image_url_cascade_resets_and_explicitly_inherits() {
        let document = parse_document(
            "<style>
              #parent { background-image:url('a.png') }
              #child { background-image:inherit }
              #plain { }
              #reset { background-image:url('b.png'); background:none }
              #important { background-image:url('keep.png') !important; background:url('lose.png') }
              #shorthand { background-color:red; background:url('tile.png') }
             </style>
             <div id='parent'><span id='child'></span><span id='plain'></span></div>
             <div id='reset'></div><div id='important'></div><div id='shorthand'></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let background = |id| {
            computed
                .background_image_for(find_by_id(&document, id))
                .map(|(url, _)| url.to_owned())
        };
        assert_eq!(background("parent").as_deref(), Some("a.png"));
        assert_eq!(background("child").as_deref(), Some("a.png"));
        assert_eq!(background("plain"), None);
        assert_eq!(background("reset"), None);
        assert_eq!(background("important").as_deref(), Some("keep.png"));
        assert_eq!(background("shorthand").as_deref(), Some("tile.png"));
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "shorthand"))
                .unwrap()
                .background_color,
            CssColor::TRANSPARENT
        );
    }

    #[test]
    fn first_letter_computes_as_a_non_generated_fragment_pseudo() {
        let document = parse_document(
            "<style>
               #host { color:#123456; font-size:20px }
               #host::first-letter { color:red; font-size:2em }
             </style>
             <p id='host'>Body</p>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let first = computed
            .pseudo_style_for(find_by_id(&document, "host"), PseudoElement::FirstLetter)
            .unwrap();

        assert_eq!(first.style.font_size_px, 40.0);
        assert_eq!(
            first.style.color,
            CssColor {
                red: 255,
                green: 0,
                blue: 0,
                alpha: 255,
            }
        );
        assert!(first.content.is_empty());
        assert!(first.items.is_empty());
        assert!(!first.replaced_image);
    }

    #[test]
    fn generated_image_replacement_distinguishes_empty_text_and_quote_commands() {
        for (content, replaced) in [
            ("url(icon.png)", true),
            ("url('icon.png')", true),
            ("'' url(icon.png)", false),
            ("no-open-quote url(icon.png)", false),
            ("url(icon.png) url(other.png)", false),
        ] {
            let document = parse_document(&format!(
                "<style>p::before {{ content:{content} }}</style><p id=host>Body</p>"
            ));
            let computed = compute_styles(&document, &collect_author_styles(&document).styles);
            assert_eq!(
                computed
                    .pseudo_style_for(find_by_id(&document, "host"), PseudoElement::Before)
                    .unwrap()
                    .replaced_image,
                replaced,
                "{content}"
            );
        }
    }

    #[test]
    fn image_size_attributes_enter_before_author_cascade_and_reset_keywords() {
        let document = parse_document(
            "<style>#css { width:100px; height:auto } #reset { width:initial; height:unset } #variable { width:var(--missing) } #invalid { width:bad }</style><img id='hint' width=' 120 ' height=60><img id='css' width=300 height=30><img id='reset' width=200 height=100><img id='variable' width=200><img id='invalid' width=80><img id='large' width=5000><img id='zero' width=0>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        for (id, width, height) in [
            ("hint", Some(120.0), Some(60.0)),
            ("css", Some(100.0), None),
            ("reset", None, None),
            ("variable", None, None),
            ("invalid", Some(80.0), None),
            ("large", None, None),
            ("zero", Some(0.0), None),
        ] {
            let style = computed.style_for(find_by_id(&document, id)).unwrap();
            assert_eq!(style.width, width.map(LengthPercentage::Px), "{id}");
            assert_eq!(style.height, height.map(LengthPercentage::Px), "{id}");
        }
    }

    #[test]
    fn generated_mask_icons_preserve_consumer_source_empty_boxes_and_visual_content() {
        let document = parse_document(
            r#"<style>p { --icon:url(../icons/link.svg); --size:cover }</style>
               <link rel="stylesheet" id="sheet">
               <style>#host::after { mask-image:none; mask-size:contain }</style>
               <p id="host">Body</p>"#,
        );
        let sheet = find_by_id(&document, "sheet");
        let linked = HashMap::from([(
            sheet,
            r#"p::before {
                content:""; mask-image:url("inline.svg"); mask-size:contain
            }
            p::after {
                content:"\200b" " (external)"; content:"\200b"/" (external)";
                mask-image:var(--icon)!important; mask-size:var(--size)!important;
                margin-inline:.25rem
            }"#
            .to_owned(),
        )]);
        let author = crate::collect_author_styles_with_linked(&document, &linked);
        assert!(author.errors.is_empty(), "{:?}", author.errors);
        let computed = compute_styles(&document, &author.styles);
        let node = find_by_id(&document, "host");
        let before = computed
            .pseudo_style_for(node, PseudoElement::Before)
            .unwrap();
        assert!(before.items.is_empty() && before.content.is_empty());
        assert_eq!(before.mask_image, Some(("inline.svg".into(), sheet)));
        assert_eq!(before.mask_size, MaskSize::Contain);
        assert!(before.is_mask_icon());
        let after = computed
            .pseudo_style_for(node, PseudoElement::After)
            .unwrap();
        assert_eq!(after.items, [GeneratedContentItem::Text("\u{200b}".into())]);
        assert_eq!(after.content, "\u{200b}");
        assert_eq!(after.mask_image, Some(("../icons/link.svg".into(), sheet)));
        assert_eq!(after.mask_size, MaskSize::Cover);
        assert!(after.is_mask_icon());
        assert_eq!(
            after.style.margin.left,
            MarginValue::Length(LengthPercentage::Px(4.0))
        );
        assert_eq!(after.style.margin.right, after.style.margin.left);
    }

    #[test]
    fn generated_mask_cascade_handles_invalid_values_resets_and_explicit_inheritance() {
        let document = parse_document(
            "<style id='source'>p{mask-image:url(host.svg);mask-size:cover}</style>
             <style id='rules'>
             p::before,p::after { content:' '; mask-image:url(icon.svg); mask-size:contain }
             #a::before { mask-image:inherit; mask-size:inherit }
             #a::after { mask-image:none; mask-size:initial }
             #b::before { mask-image:var(--missing); mask-size:unset }
             #b::after { mask-image:red; mask-image:url(a),url(b); mask-size:cover contain }
             </style><p id='a'>A</p><p id='b'>B</p>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let pseudo = |id, side| {
            computed
                .pseudo_style_for(find_by_id(&document, id), side)
                .unwrap()
        };
        let inherited = pseudo("a", PseudoElement::Before);
        assert_eq!(
            inherited.mask_image,
            Some(("host.svg".into(), find_by_id(&document, "source")))
        );
        assert_eq!(inherited.mask_size, MaskSize::Cover);
        assert!(inherited.is_mask_icon());
        for reset in [
            pseudo("a", PseudoElement::After),
            pseudo("b", PseudoElement::Before),
        ] {
            assert_eq!(reset.mask_image, None);
            assert_eq!(reset.mask_size, MaskSize::Auto);
            assert!(!reset.is_mask_icon());
        }
        let valid = pseudo("b", PseudoElement::After);
        assert_eq!(
            valid.mask_image,
            Some(("icon.svg".into(), find_by_id(&document, "rules")))
        );
        assert_eq!(valid.mask_size, MaskSize::Contain);
    }

    #[test]
    fn generated_content_rejects_malformed_alternatives_and_preserves_non_icon_items() {
        let document = parse_document(
            r#"<style>
                p::before,p::after { mask-image:url(icon.svg) }
                p::before { content:"text" / "alt"; content: / "alt"; content:"bad" / ;
                    content:"bad" / "alt" / "extra"; content:"bad" / url(x) }
                p::after { content:url(photo.png) / "photo" }
            </style><p id="host">Body</p>"#,
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let node = find_by_id(&document, "host");
        let before = computed
            .pseudo_style_for(node, PseudoElement::Before)
            .unwrap();
        assert_eq!(before.content, "text");
        assert!(!before.is_mask_icon());
        let after = computed
            .pseudo_style_for(node, PseudoElement::After)
            .unwrap();
        assert!(after.replaced_image && after.content.is_empty());
        assert!(!after.is_mask_icon());
    }

    #[test]
    fn logical_margin_edges_join_the_cascade_and_trim_is_not_inherited() {
        let document = parse_document(
            "<div id='parent' style='margin-trim:inline block-start;direction:rtl'>
             <i id='child' style='margin:2px;margin-block:-5px 7px;margin-bottom:3px;
                 margin-left:6px!important;margin-inline-end:9px;margin-inline-start:auto'></i>
             <i id='explicit' style='margin-trim:inherit'></i>
             <i id='invalid' style='margin-trim:block-end;margin-trim:block block-start;
                 margin-trim:unset block;margin-trim:left;margin-trim:inline-end inline-end'></i>
             <i id='all' style='margin-trim:BLOCK inline'></i>
             <i id='default' style='margin-trim:block;margin-trim:none'></i></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let style = |name| computed.style_for(find_by_id(&document, name)).unwrap();
        let child = style("child");
        let px = |v| MarginValue::Length(LengthPercentage::Px(v));
        assert_eq!(child.margin.top, px(-5.0));
        assert_eq!(child.margin.bottom, px(3.0));
        assert_eq!(child.margin.left, px(6.0));
        assert_eq!(child.margin.right, MarginValue::Auto);
        let all = MarginTrim {
            inline_start: true,
            inline_end: true,
            block_start: true,
            block_end: true,
        };
        assert_eq!(child.margin_trim, MarginTrim::NONE);
        assert_eq!(style("all").margin_trim, all);
        assert_eq!(
            style("explicit").margin_trim,
            MarginTrim {
                block_end: false,
                ..all
            }
        );
        assert_eq!(
            style("invalid").margin_trim,
            MarginTrim {
                block_end: true,
                ..MarginTrim::NONE
            }
        );
        assert_eq!(style("default").margin_trim, MarginTrim::NONE);
    }

    #[test]
    fn margin_inline_participates_in_the_physical_cascade_using_computed_direction() {
        let document = parse_document(
            "<div id='parent' style='margin:5px;margin-inline:2px 3px;margin-left:4px'>
                <i id='rtl' style='margin-inline:auto -2px;direction:rtl'></i>
                <i id='priority' style='margin-left:7px!important;margin-inline:1px 2px;margin-inline:1px 2px 3px'></i>
                <i id='inherit' style='margin-inline:inherit'></i>
                <i id='reset' style='margin:5px;margin-inline:unset'></i>
             </div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let margin = |id| {
            computed
                .style_for(find_by_id(&document, id))
                .unwrap()
                .margin
        };
        let px = |value| MarginValue::Length(LengthPercentage::Px(value));
        assert_eq!(margin("parent").top, px(5.0));
        assert_eq!(margin("parent").left, px(4.0));
        assert_eq!(margin("parent").right, px(3.0));
        assert_eq!(margin("rtl").left, px(-2.0));
        assert_eq!(margin("rtl").right, MarginValue::Auto);
        assert_eq!(margin("priority").left, px(7.0));
        assert_eq!(margin("priority").right, px(2.0));
        assert_eq!(margin("inherit").left, px(4.0));
        assert_eq!(margin("inherit").right, px(3.0));
        assert_eq!(margin("reset").left, MarginValue::ZERO);
        assert_eq!(margin("reset").bottom, px(5.0));
    }

    #[test]
    fn generated_url_items_preserve_text_order_quotes_and_consumer_provenance() {
        let document = parse_document(
            "<style id='vars'>p { --icon:url(icon.png) }</style><style id='consumer'>p::before { content:open-quote 'A' var(--icon) 'B' url('other.png') close-quote; quotes:'[' ']' }</style><p id='host'>Body</p>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let before = computed
            .pseudo_style_for(find_by_id(&document, "host"), PseudoElement::Before)
            .unwrap();
        let source = find_by_id(&document, "consumer");
        assert_eq!(before.content, "[AB]");
        assert_eq!(
            before.items,
            [
                GeneratedContentItem::Text("[A".into()),
                GeneratedContentItem::Image {
                    url: "icon.png".into(),
                    style_node: source
                },
                GeneratedContentItem::Text("B".into()),
                GeneratedContentItem::Image {
                    url: "other.png".into(),
                    style_node: source
                },
                GeneratedContentItem::Text("]".into()),
            ]
        );
        for invalid in ["url('a' 'b')", "url('a', 'b')", "url('a' unknown)"] {
            let document = parse_document(&format!(
                "<style>p::before {{ content:'fallback'; content:{invalid} }}</style><p id='host'>Body</p>"
            ));
            let computed = compute_styles(&document, &collect_author_styles(&document).styles);
            assert_eq!(
                computed
                    .pseudo_style_for(find_by_id(&document, "host"), PseudoElement::Before)
                    .unwrap()
                    .content,
                "fallback"
            );
        }
    }

    #[test]
    fn link_presentation_is_a_ua_default_overridable_by_author_styles() {
        let document = parse_document(
            "<style>p { color:green } #styled { color:red; text-decoration:none }
             #inherited { color:inherit; text-decoration:none }</style><p>
             <a id='default' href='next.html'><span id='child'>Default</span></a>
             <a id='styled' href='next.html'>Styled</a>
             <a id='inherited' href='next.html'>Inherited</a><a id='plain'>Plain</a></p>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        for id in ["default", "child"] {
            let style = computed.style_for(find_by_id(&document, id)).unwrap();
            assert_eq!(style.color, CssColor::LINK);
            assert!(style.text_decoration_line.underline);
        }
        for (id, color) in [
            ("styled", CssColor::RED),
            ("inherited", CssColor::GREEN),
            ("plain", CssColor::GREEN),
        ] {
            let style = computed.style_for(find_by_id(&document, id)).unwrap();
            assert_eq!(style.color, color);
            assert!(!style.text_decoration_line.underline);
        }
    }

    #[test]
    fn cascade_orders_importance_inline_specificity_and_source_order() {
        let document = parse_document(
            "<style>
                .card { color: red; font-size: 19px }
                #hero { color: blue; font-size: 20px }
                #hero { font-size: 21px }
                div { color: green !important }
             </style>
             <div id='hero' class='card' style='color: white; font-weight: bold'>x</div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let hero = computed.style_for(find_by_id(&document, "hero")).unwrap();

        assert_eq!(hero.color, CssColor::GREEN);
        assert_eq!(hero.font_size_px, 21.0);
        assert_eq!(hero.font_weight, ComputedFontWeight::Bold);
    }

    #[test]
    fn inline_important_beats_stylesheet_important() {
        let document = parse_document(
            "<style>#hero { color: red !important }</style>
             <div id='hero' style='color: #123456 !important'>x</div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let hero = computed.style_for(find_by_id(&document, "hero")).unwrap();

        assert_eq!(
            hero.color,
            CssColor {
                red: 0x12,
                green: 0x34,
                blue: 0x56,
                alpha: 255,
            }
        );
    }

    #[test]
    fn unchanged_custom_properties_share_storage_until_a_local_override() {
        let document = parse_document(
            "<style>
             #root { --ink: blue; --label: 'Shared'; --frozen: var(--ink) }
             #left { --ink: red; --ink: inherit; --label: unset; --missing: initial }
             #left::before { content: var(--label) }
             #left::first-line { color: var(--ink) }
             #right { --ink: red; --label: initial }
             #right::after { --ink: green; content: 'Local' }
             </style><div id='root'><p id='left'>A</p><p id='right'><b id='inner'>B</b></p>
             <q id='last'>C</q></div>",
        );
        let author = collect_author_styles(&document);
        let styles = compute_styles(&document, &author.styles);
        let vars = |id| {
            styles
                .custom_properties_for(find_by_id(&document, id))
                .unwrap()
        };
        let pseudo = |id, kind| {
            styles
                .pseudo_custom_properties_for(find_by_id(&document, id), kind)
                .unwrap()
        };
        let root = vars("root");
        for inherited in [
            vars("left"),
            vars("last"),
            pseudo("left", PseudoElement::Before),
            pseudo("left", PseudoElement::FirstLine),
            pseudo("last", PseudoElement::After),
        ] {
            assert!(std::ptr::eq(root, inherited));
        }
        let right = vars("right");
        let after = pseudo("right", PseudoElement::After);
        assert!(std::ptr::eq(right, vars("inner")));
        assert!(!std::ptr::eq(root, right));
        assert!(!std::ptr::eq(right, after));
        assert_ne!(root["--ink"], right["--ink"]);
        assert_ne!(after["--ink"], right["--ink"]);
        assert_eq!(right["--frozen"], root["--ink"]);
        assert!(root.contains_key("--label"));
        assert!(!right.contains_key("--label"));
    }

    #[test]
    fn inherited_custom_map_is_reused_along_a_wide_branch() {
        let names = (0..256)
            .map(|i| format!("--v{i}:{i}px;"))
            .collect::<String>();
        let document = parse_document(&format!(
            "<style>main{{{names}}}span{{width:var(--v255)}}</style><main id='root'>{}</main>",
            "<span>x</span>".repeat(512)
        ));
        let author = collect_author_styles(&document);
        let styles = compute_styles(&document, &author.styles);
        let root = find_by_id(&document, "root");
        let vars = styles.custom_properties_for(root).unwrap();
        assert_eq!(vars.len(), 256);
        assert_eq!(document.children(root).len(), 512);
        for child in document.children(root) {
            assert!(std::ptr::eq(
                vars,
                styles.custom_properties_for(*child).unwrap()
            ));
            assert_eq!(
                styles.style_for(*child).unwrap().width,
                Some(LengthPercentage::Px(255.0))
            );
        }
    }

    #[test]
    fn custom_properties_cascade_inherit_and_substitute_before_value_parsing() {
        let document = parse_document(
            "<style>
               #scope { --accent:#123456; --gap:3px 7px; --frozen:var(--accent); --weight:400 }
               .card { --priority:red !important }
               #parent { --accent:blue; --weight:700; color:var(--frozen); padding:var(--gap); font-weight:var(--weight) }
               #child { --accent:green; --priority:blue; color:var(--frozen); background:var(--accent); margin-left:var(--missing, 12px); width:var(--w, 50%) }
             </style>
             <div id='scope'><div id='parent'><span id='child' class='card'>x</span></div></div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let parent_id = find_by_id(&document, "parent");
        let child_id = find_by_id(&document, "child");
        let parent = computed.style_for(parent_id).unwrap();
        let child = computed.style_for(child_id).unwrap();

        let frozen = CssColor {
            red: 0x12,
            green: 0x34,
            blue: 0x56,
            alpha: 255,
        };
        assert_eq!(parent.color, frozen);
        assert_eq!(child.color, frozen);
        assert_eq!(parent.font_weight, ComputedFontWeight::Bold);
        assert_eq!(parent.padding.top, LengthPercentage::Px(3.0));
        assert_eq!(parent.padding.right, LengthPercentage::Px(7.0));
        assert_eq!(child.background_color, CssColor::GREEN);
        assert_eq!(
            child.margin.left,
            MarginValue::Length(LengthPercentage::Px(12.0))
        );
        assert_eq!(child.width, Some(LengthPercentage::Percent(0.5)));

        let custom = computed.custom_properties_for(child_id).unwrap();
        assert!(custom.contains_key("--frozen"));
        assert_eq!(
            custom.get("--priority"),
            Some(&vec![TokenKind::Ident("red".into())])
        );
    }

    #[test]
    fn custom_property_cycles_become_invalid_and_nested_var_fallbacks_apply() {
        let document = parse_document(
            "<style>
               #cycle {
                 --a:var(--b);
                 --b:var(--a);
                 --fallback:#123456;
                 color:var(--a, var(--fallback, blue));
                 background:var(--missing-bg, rgb(238 242 255));
                 border:var(--missing-border, 2px solid #4338ca);
               }
             </style><div id='cycle'>x</div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let id = find_by_id(&document, "cycle");
        let style = computed.style_for(id).unwrap();
        let custom = computed.custom_properties_for(id).unwrap();

        assert!(!custom.contains_key("--a"));
        assert!(!custom.contains_key("--b"));
        assert_eq!(
            style.color,
            CssColor {
                red: 0x12,
                green: 0x34,
                blue: 0x56,
                alpha: 255,
            }
        );
        assert_eq!(
            style.background_color,
            CssColor {
                red: 238,
                green: 242,
                blue: 255,
                alpha: 255,
            }
        );
        assert_eq!(style.border.left.width_px, 2.0);
        assert_eq!(
            style.border.left.color,
            CssColor {
                red: 0x43,
                green: 0x38,
                blue: 0xca,
                alpha: 255,
            }
        );
    }

    #[test]
    fn pseudo_elements_inherit_custom_properties_and_can_override_them() {
        let document = parse_document(
            "<style>
               #note { --label:'[VAR] '; --tone:#b42318; }
               #note::before {
                 --pad:2px 4px;
                 content:var(--label);
                 color:var(--tone);
                 padding:var(--pad);
               }
             </style><p id='note'>Body</p>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let note = find_by_id(&document, "note");
        let before = computed
            .pseudo_style_for(note, PseudoElement::Before)
            .expect("before should be generated");
        let custom = computed
            .pseudo_custom_properties_for(note, PseudoElement::Before)
            .expect("pseudo custom properties should be retained");

        assert_eq!(before.content, "[VAR] ");
        assert_eq!(
            before.style.color,
            CssColor {
                red: 180,
                green: 35,
                blue: 24,
                alpha: 255,
            }
        );
        assert_eq!(before.style.padding.top, LengthPercentage::Px(2.0));
        assert_eq!(before.style.padding.right, LengthPercentage::Px(4.0));
        assert!(custom.contains_key("--label"));
        assert!(custom.contains_key("--tone"));
        assert!(custom.contains_key("--pad"));
    }

    #[test]
    fn cyclic_overrides_are_invalid_while_inherited_values_stay_frozen_and_empty_is_valid() {
        let document = parse_document(
            "<style>
             #parent { --a:red; --b:var(--a); --empty:; --priority: !important; }
             #child { --a:var(--b); color:var(--a); --self:var(--self,blue);
                 background:var(--self,green); --bad:initial; }
             #child::before { --self:var(--self, 'BAD'); content:var(--self,'GOOD') var(--empty,'BAD'); }
             </style><div id='parent'><span id='child'>x</span></div>",
        );
        let collected = collect_author_styles(&document);
        assert!(collected.errors.is_empty());
        let computed = compute_styles(&document, &collected.styles);
        let child = find_by_id(&document, "child");
        let custom = computed.custom_properties_for(child).unwrap();
        assert!(!custom.contains_key("--self"));
        assert!(!custom.contains_key("--bad"));
        assert_eq!(custom["--empty"], Vec::<TokenKind>::new());
        assert_eq!(custom["--priority"], Vec::<TokenKind>::new());
        assert_eq!(computed.style_for(child).unwrap().color, CssColor::RED);
        assert_eq!(
            computed.style_for(child).unwrap().background_color,
            CssColor::GREEN
        );
        assert_eq!(
            computed
                .pseudo_style_for(child, PseudoElement::Before)
                .unwrap()
                .content,
            "GOOD"
        );
    }

    #[test]
    fn invalid_computed_var_winners_unset_instead_of_revealing_older_values() {
        let document = parse_document(
            "<style>#parent { color:#123456; font-size:24px; font-weight:bold; quotes:'A' 'Z' }
             #child { --bad:banana; --empty:; color:red; color:var(--missing);
                 font-size:40px; font-size:var(--bad); font-weight:normal; font-weight:var(--empty);
                 background:red; background:var(--bad); display:block; display:var(--missing);
                 width:80px; width:var(--bad); letter-spacing:3px; letter-spacing:var(--missing);
                 quotes:none; quotes:var(--bad); }
             #child::before { content:'BAD'; content:var(--missing); counter-increment:n 99 }
             #next::before { content:counter(n) }
             </style><div id='parent'><span id='child'>x</span><span id='next'>y</span></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let child = find_by_id(&document, "child");
        let parent = find_by_id(&document, "parent");
        let style = computed.style_for(child).unwrap();
        assert_eq!(style.color, computed.style_for(parent).unwrap().color);
        assert_eq!(style.font_size_px, 24.0);
        assert_eq!(style.font_weight, ComputedFontWeight::Bold);
        assert_eq!(style.background_color, CssColor::TRANSPARENT);
        assert_eq!(style.display, Display::Inline);
        assert_eq!(style.width, None);
        assert_eq!(style.letter_spacing_px, 0.0);
        assert_eq!(computed.quotes_for(child), computed.quotes_for(parent));
        assert!(
            computed
                .pseudo_style_for(child, PseudoElement::Before)
                .is_none()
        );
        assert_eq!(
            computed
                .pseudo_style_for(find_by_id(&document, "next"), PseudoElement::Before)
                .unwrap()
                .content,
            "0"
        );
    }

    #[test]
    fn invalid_var_shorthands_preserve_component_cascade_and_importance() {
        let document = parse_document(
            "<style>#box { --bad:nope; margin:9px; margin:var(--missing); margin-left:7px;
                 padding:9px; padding:var(--bad) !important; padding-left:7px;
                 border:4px solid red; border:var(--missing); border-left:2px solid blue;
                 color:red; color:var(--bad) !important; counter-increment:n 10;
                 counter-increment:var(--bad); }
             #box::before { content:counter(n); color:blue; color:var(--bad) }
             </style><div id='box' style='color:green'>x</div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let box_id = find_by_id(&document, "box");
        let style = computed.style_for(box_id).unwrap();
        assert_eq!(
            style.margin.left,
            MarginValue::Length(LengthPercentage::Px(7.0))
        );
        assert_eq!(style.margin.top, MarginValue::ZERO);
        assert_eq!(style.padding, PaddingEdges::ZERO);
        assert_eq!(style.border.top.style, BorderStyle::None);
        assert_eq!(style.border.left.style, BorderStyle::Solid);
        assert_eq!(style.border.left.width_px, 2.0);
        assert_eq!(style.border.left.color, CssColor::BLUE);
        assert_eq!(style.color, CssColor::BLACK);
        let before = computed
            .pseudo_style_for(box_id, PseudoElement::Before)
            .unwrap();
        assert_eq!(before.content, "0");
        assert_eq!(before.style.color, CssColor::BLACK);
    }

    #[test]
    fn invalid_var_values_match_explicit_unset_for_every_supported_style_property() {
        let properties = [
            ("display", "block"),
            ("color", "red"),
            ("font-size", "40px"),
            ("font-weight", "normal"),
            ("font-style", "italic"),
            ("line-height", "2"),
            ("text-align", "right"),
            ("vertical-align", "middle"),
            ("white-space", "pre"),
            ("text-decoration", "underline"),
            ("text-decoration-line", "line-through"),
            ("text-transform", "uppercase"),
            ("letter-spacing", "4px"),
            ("word-spacing", "6px"),
            ("background", "red"),
            ("background-color", "blue"),
            ("box-sizing", "border-box"),
            ("border-collapse", "collapse"),
            ("border-spacing", "5px 7px"),
            ("table-layout", "fixed"),
            ("caption-side", "bottom"),
            ("width", "100px"),
            ("min-width", "40px"),
            ("max-width", "90px"),
            ("height", "70px"),
            ("min-height", "20px"),
            ("max-height", "50px"),
            ("margin", "20px"),
            ("margin-top", "20px"),
            ("margin-right", "20px"),
            ("margin-bottom", "20px"),
            ("margin-left", "20px"),
            ("padding", "20px"),
            ("padding-top", "20px"),
            ("padding-right", "20px"),
            ("padding-bottom", "20px"),
            ("padding-left", "20px"),
            ("border", "4px solid red"),
            ("border-top", "4px solid red"),
            ("border-right", "4px solid red"),
            ("border-bottom", "4px solid red"),
            ("border-left", "4px solid red"),
            ("border-width", "4px"),
            ("border-style", "solid"),
            ("border-color", "red"),
            ("border-top-width", "4px"),
            ("border-right-width", "4px"),
            ("border-bottom-width", "4px"),
            ("border-left-width", "4px"),
            ("border-top-style", "solid"),
            ("border-right-style", "solid"),
            ("border-bottom-style", "solid"),
            ("border-left-style", "solid"),
            ("border-top-color", "red"),
            ("border-right-color", "red"),
            ("border-bottom-color", "red"),
            ("border-left-color", "red"),
        ];
        for (property, older) in properties {
            for invalid in ["var(--missing)", "var(--bad)", "var(--empty)"] {
                let document = parse_document(&format!(
                    "<div style='color:green;font-size:24px;font-weight:bold;font-style:italic;line-height:1.5;text-align:center'>
                     <span id='actual' style='--bad:!; --empty:; {property}:{older}; {property}:{invalid}'>x</span>
                     <span id='reference' style='{property}:unset'>y</span></div>"
                ));
                let computed = compute_styles(&document, &collect_author_styles(&document).styles);
                assert_eq!(
                    computed.style_for(find_by_id(&document, "actual")),
                    computed.style_for(find_by_id(&document, "reference")),
                    "{property}:{invalid}"
                );
            }
        }
    }

    #[test]
    fn filtered_nth_matching_counts_union_siblings_in_both_directions() {
        let document = parse_document(
            "<style>
             #two { color:red }
             :nth-child(2 of #unmatched, .pick, .pick) { color:blue }
             :nth-child(-n+2 of #scope > .pick) { padding-left:7px }
             :nth-last-child(1 of .pick) { font-weight:bold }
             :nth-last-child(2) { background:green }
             :is(:unsupported, .pick) { font-style:italic }
             :where() { color:red }
             </style><div id='scope'><span id='one' class='pick'>A</span>text
             <em id='skip'>S</em><span id='two' class='pick'>B</span>
             <span id='three' class='pick'>C</span><span id='four'>D</span></div>",
        );
        let collection = collect_author_styles(&document);
        assert!(collection.errors.is_empty());
        let computed = compute_styles(&document, &collection.styles);
        let style = |id| computed.style_for(find_by_id(&document, id)).unwrap();
        assert_eq!(
            style("two").color,
            CssColor::BLUE,
            "maximum filter specificity applies even if that branch did not match"
        );
        assert_eq!(style("one").padding.left, LengthPercentage::Px(7.0));
        assert_eq!(style("two").padding.left, LengthPercentage::Px(7.0));
        assert_eq!(style("three").padding.left, LengthPercentage::ZERO);
        assert_eq!(style("three").font_weight, ComputedFontWeight::Bold);
        assert_eq!(style("three").background_color, CssColor::GREEN);
        assert_eq!(style("one").font_style, FontStyle::Italic);
        assert_eq!(style("four").font_style, FontStyle::Normal);
        assert_eq!(style("four").color, CssColor::BLACK);
    }

    #[test]
    fn filtered_nth_type_lists_and_specificity_match_custom_elements() {
        let document = parse_document(
            "<style>
             :nth-child(odd of webkit, fast) { background-color:lime }
             foo:nth-last-child(n), bar:nth-last-child(n), target:nth-last-child(n) {
                 background-color:red; color:red
             }
             :nth-last-child(3n of foo, bar, target) {
                 background-color:green; color:blue
             }
             foo.target, bar.target, target.target { color:white }
             * { background-color:white; color:black }
             </style>
             <div id=first><webkit id=w1></webkit><p></p><fast id=f1>x</fast><webkit id=w2>Green</webkit><webkit id=w3>White</webkit></div>
             <div id=second><foo id=foo1>x</foo><padding></padding><bar id=bar1>x</bar>
             <more-padding></more-padding><target id=target class=target>Target</target>
             <more-padding></more-padding><foo id=foo2>x</foo><padding></padding><bar id=bar2>x</bar></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let style = |id| computed.style_for(find_by_id(&document, id)).unwrap();

        assert_eq!(style("w1").background_color, named_color("lime").unwrap());
        assert_eq!(style("w2").background_color, named_color("lime").unwrap());
        assert_eq!(style("w3").background_color, CssColor::WHITE);
        assert_eq!(style("foo1").background_color, CssColor::RED);
        assert_eq!(style("bar1").background_color, CssColor::RED);
        assert_eq!(style("target").background_color, CssColor::GREEN);
        assert_eq!(style("target").color, CssColor::WHITE);
        assert_eq!(style("foo2").background_color, CssColor::RED);
        assert_eq!(style("bar2").background_color, CssColor::RED);
    }

    #[test]
    fn typed_structural_matching_ignores_other_element_types_and_text() {
        let document = parse_document(
            "<style>span:first-of-type { color:red } span:last-of-type { background:blue }
             span:nth-of-type(2) { color:blue } span:nth-last-of-type(2) { font-weight:bold }
             em:only-of-type { font-weight:bold } strong:only-of-type { font-style:italic }
             span:only-of-type { padding:99px }
             </style><div><em id='em'>E</em><span id='one'>A</span>text
             <strong id='strong'>S</strong><span id='two'>B</span><span id='three'>C</span><b>Tail</b></div>",
        );
        let collection = collect_author_styles(&document);
        assert!(collection.errors.is_empty());
        let computed = compute_styles(&document, &collection.styles);
        let style = |id| computed.style_for(find_by_id(&document, id)).unwrap();
        assert_eq!(style("one").color, CssColor::RED);
        assert_eq!(style("two").color, CssColor::BLUE);
        assert_eq!(style("two").font_weight, ComputedFontWeight::Bold);
        assert_eq!(style("three").background_color, CssColor::BLUE);
        assert_eq!(style("em").font_weight, ComputedFontWeight::Bold);
        assert_eq!(style("strong").font_style, FontStyle::Italic);
        for id in ["one", "two", "three"] {
            assert_eq!(style(id).padding, PaddingEdges::ZERO);
        }
    }

    #[test]
    fn valid_var_fallbacks_and_literal_invalid_values_keep_their_distinct_cascade_rules() {
        let document = parse_document(
            "<style>#one { --empty:; color:red; color:invalid; padding:5px; padding:var(--missing,2px 4px) }
             #two { color:green; color:var(--empty,red) }
             #three { color:var(--missing); color:blue }
             </style><div id='one'><span id='two'>x</span><span id='three'>y</span></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let one = computed.style_for(find_by_id(&document, "one")).unwrap();
        assert_eq!(one.color, CssColor::RED);
        assert_eq!(one.padding.top, LengthPercentage::Px(2.0));
        assert_eq!(one.padding.left, LengthPercentage::Px(4.0));
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "two"))
                .unwrap()
                .color,
            CssColor::RED
        );
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "three"))
                .unwrap()
                .color,
            CssColor::BLUE
        );
    }

    #[test]
    fn inherited_properties_flow_while_ua_heading_defaults_remain_explicit() {
        let document = parse_document(
            "<div id='parent' style='color:#abc; font-size:22px; font-weight:bold'>
                <span id='child'>x</span>
                <h1 id='heading'>y</h1>
             </div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let child = computed.style_for(find_by_id(&document, "child")).unwrap();
        let heading = computed
            .style_for(find_by_id(&document, "heading"))
            .unwrap();

        assert_eq!(
            child.color,
            CssColor {
                red: 0xaa,
                green: 0xbb,
                blue: 0xcc,
                alpha: 255,
            }
        );
        assert_eq!(child.font_size_px, 22.0);
        assert_eq!(child.font_weight, ComputedFontWeight::Bold);
        assert_eq!(heading.color, child.color);
        assert_eq!(heading.font_size_px, 34.0);
        assert_eq!(heading.font_weight, ComputedFontWeight::Bold);
        assert_eq!(heading.display, Display::Block);
    }

    #[test]
    fn global_keywords_follow_inherited_and_non_inherited_rules() {
        let document = parse_document(
            "<div id='parent' style='color:red; font-size:24px; display:block'>
                <span id='child' style='color:initial; font-size:inherit; font-weight:unset; display:unset'>x</span>
             </div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let child = computed.style_for(find_by_id(&document, "child")).unwrap();

        assert_eq!(child.color, CssColor::BLACK);
        assert_eq!(child.font_size_px, 24.0);
        assert_eq!(child.font_weight, ComputedFontWeight::Normal);
        assert_eq!(child.display, Display::Inline);
    }

    #[test]
    fn computes_initial_block_box_model_values_and_global_keywords() {
        let document = parse_document(
            "<div id='parent' style='background-color:#abc; margin:1px 2px 3px 4px; padding:5px 6px; border:2px solid #123456'>
                <div id='child' style='background-color:inherit; margin:inherit; padding:unset; border:inherit'>x</div>
             </div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let parent = computed.style_for(find_by_id(&document, "parent")).unwrap();
        let child = computed.style_for(find_by_id(&document, "child")).unwrap();

        assert_eq!(
            parent.background_color,
            CssColor {
                red: 0xaa,
                green: 0xbb,
                blue: 0xcc,
                alpha: 255,
            }
        );
        assert_eq!(
            parent.margin,
            MarginEdges {
                top: MarginValue::Length(LengthPercentage::Px(1.0)),
                right: MarginValue::Length(LengthPercentage::Px(2.0)),
                bottom: MarginValue::Length(LengthPercentage::Px(3.0)),
                left: MarginValue::Length(LengthPercentage::Px(4.0)),
            }
        );
        assert_eq!(
            parent.padding,
            PaddingEdges {
                top: LengthPercentage::Px(5.0),
                right: LengthPercentage::Px(6.0),
                bottom: LengthPercentage::Px(5.0),
                left: LengthPercentage::Px(6.0),
            }
        );
        let border = ComputedBorder {
            width_px: 2.0,
            color: CssColor {
                red: 0x12,
                green: 0x34,
                blue: 0x56,
                alpha: 255,
            },
            style: BorderStyle::Solid,
        };
        assert_eq!(
            parent.border,
            BorderEdges {
                top: border,
                right: border,
                bottom: border,
                left: border,
            }
        );
        assert_eq!(child.background_color, parent.background_color);
        assert_eq!(child.margin, parent.margin);
        assert_eq!(child.padding, PaddingEdges::ZERO);
        assert_eq!(child.border, parent.border);
    }

    #[test]
    fn default_medium_font_is_16_css_pixels_and_root_rem_uses_it() {
        let document = parse_document(
            "<div id='root'>base</div><div id='rem' style='padding-left:2rem'>relative</div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let base = computed.style_for(find_by_id(&document, "root")).unwrap();
        let relative = computed.style_for(find_by_id(&document, "rem")).unwrap();
        assert_eq!(base.font_size_px, 16.0);
        assert_eq!(relative.padding.left, LengthPercentage::Px(32.0));
    }

    #[test]
    fn ua_spacing_is_represented_as_computed_margins_and_can_be_overridden() {
        let document =
            parse_document("<p id='default'>a</p><p id='custom' style='margin:4px 5px'>b</p>");
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let default = computed
            .style_for(find_by_id(&document, "default"))
            .unwrap();
        let custom = computed.style_for(find_by_id(&document, "custom")).unwrap();

        assert_eq!(
            default.margin.bottom,
            MarginValue::Length(LengthPercentage::Px(12.0))
        );
        assert_eq!(default.margin.top, MarginValue::ZERO);
        assert_eq!(
            custom.margin,
            MarginEdges {
                top: MarginValue::Length(LengthPercentage::Px(4.0)),
                right: MarginValue::Length(LengthPercentage::Px(5.0)),
                bottom: MarginValue::Length(LengthPercentage::Px(4.0)),
                left: MarginValue::Length(LengthPercentage::Px(5.0)),
            }
        );
    }

    #[test]
    fn longhands_and_shorthands_compete_by_real_cascade_priority() {
        let document = parse_document(
            "<style>
                .card { margin: 1px 2px 3px 4px !important; padding: 2px; border: 1px solid red }
                #hero { margin-left: 99px; padding-right: 3em; border-left: 5px solid blue }
             </style>
             <div id='hero' class='card'>x</div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let hero = computed.style_for(find_by_id(&document, "hero")).unwrap();

        assert_eq!(
            hero.margin.left,
            MarginValue::Length(LengthPercentage::Px(4.0))
        );
        assert_eq!(hero.padding.right, LengthPercentage::Px(48.0));
        assert_eq!(hero.border.left.width_px, 5.0);
        assert_eq!(hero.border.left.style, BorderStyle::Solid);
        assert_eq!(hero.border.left.color, CssColor::BLUE);
        assert_eq!(hero.border.top.width_px, 1.0);
        assert_eq!(hero.border.top.color, CssColor::RED);
    }

    #[test]
    fn automatic_minimum_sizes_remain_distinct_from_explicit_zero() {
        use LengthPercentage::{Percent, Px};

        let document = parse_document(
            "<div id='parent' style='min-width:25%;min-height:12px'>\
             <i id='plain'></i>\
             <i id='zero' style='min-width:0;min-height:0px'></i>\
             <i id='auto' style='min-width:0;min-width:auto;min-height:10%;min-height:AUTO'></i>\
             <i id='inherit' style='min-width:inherit;min-height:inherit'></i>\
             <i id='reset' style='min-width:0;min-width:initial;min-height:0;min-height:unset'></i>\
             <i id='priority' style='min-width:auto!important;min-width:2px;min-height:0%!important;min-height:auto'></i>\
             <i id='invalid' style='min-width:7px;min-width:none;min-height:8px;min-height:-1%;\
                max-width:9px;max-width:auto;max-height:10px;max-height:auto'></i></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let minimum = |id| {
            let style = computed.style_for(find_by_id(&document, id)).unwrap();
            (style.min_width, style.min_height)
        };
        assert_eq!(minimum("plain"), (None, None));
        assert_eq!(minimum("zero"), (Some(Px(0.0)), Some(Px(0.0))));
        assert_eq!(minimum("auto"), (None, None));
        assert_eq!(minimum("inherit"), (Some(Percent(0.25)), Some(Px(12.0))));
        assert_eq!(minimum("reset"), (None, None));
        assert_eq!(minimum("priority"), (None, Some(Percent(0.0))));
        assert_eq!(minimum("invalid"), (Some(Px(7.0)), Some(Px(8.0))));
        let invalid = computed
            .style_for(find_by_id(&document, "invalid"))
            .unwrap();
        assert_eq!(invalid.max_width, Some(Px(9.0)));
        assert_eq!(invalid.max_height, Some(Px(10.0)));
    }

    #[test]
    fn computes_percent_auto_sizes_box_sizing_and_relative_units() {
        let document = parse_document(
            "<div id='box' style='font-size:20px; width:50%; min-width:12em; max-width:40rem; height:120px; min-height:4em; margin:10% auto -1em; padding:5% 1em; box-sizing:border-box; border-width:thin medium thick 4px; border-style:solid; border-color:red green blue #123456'>x</div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let style = computed.style_for(find_by_id(&document, "box")).unwrap();

        assert_eq!(style.width, Some(LengthPercentage::Percent(0.5)));
        assert_eq!(style.min_width, Some(LengthPercentage::Px(240.0)));
        assert_eq!(style.max_width, Some(LengthPercentage::Px(640.0)));
        assert_eq!(style.height, Some(LengthPercentage::Px(120.0)));
        assert_eq!(style.min_height, Some(LengthPercentage::Px(80.0)));
        assert_eq!(style.box_sizing, BoxSizing::BorderBox);
        assert_eq!(
            style.margin.top,
            MarginValue::Length(LengthPercentage::Percent(0.1))
        );
        assert_eq!(style.margin.right, MarginValue::Auto);
        assert_eq!(
            style.margin.bottom,
            MarginValue::Length(LengthPercentage::Px(-20.0))
        );
        assert_eq!(style.margin.left, MarginValue::Auto);
        assert_eq!(style.padding.top, LengthPercentage::Percent(0.05));
        assert_eq!(style.padding.right, LengthPercentage::Px(20.0));
        assert_eq!(style.border.top.width_px, 1.0);
        assert_eq!(style.border.right.width_px, 3.0);
        assert_eq!(style.border.bottom.width_px, 5.0);
        assert_eq!(style.border.left.width_px, 4.0);
        assert_eq!(style.border.top.color, CssColor::RED);
        assert_eq!(style.border.right.color, CssColor::GREEN);
        assert_eq!(style.border.bottom.color, CssColor::BLUE);
        assert_eq!(
            style.border.left.color,
            CssColor {
                red: 0x12,
                green: 0x34,
                blue: 0x56,
                alpha: 255,
            }
        );
    }

    #[test]
    fn forms_generate_blocks_unless_overridden_by_author_styles() {
        let document = parse_document(
            "<form id='a'><p>First</p></form><form id='b' style='display:inline'>Next</form>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let display = |id| {
            computed
                .style_for(find_by_id(&document, id))
                .unwrap()
                .display
        };
        assert_eq!(display("a"), Display::Block);
        assert_eq!(display("b"), Display::Inline);
    }

    #[test]
    fn hidden_is_a_display_default_while_hidden_inputs_remain_boxless() {
        let document = parse_document(
            "<style>#shown {display:flex} input{display:block !important}</style>
             <div id='a' hidden>Private</div><span id='b' hidden='false'>Hidden</span>
             <div id='shown' hidden='hidden'>Shown</div><span id='aria' aria-hidden='true'>Icon</span>
             <input id='token' type='HIDDEN'><input id='editable' hidden>",
        );
        let author = collect_author_styles(&document);
        let map = compute_styles(&document, &author.styles);
        let display = |id| map.style_for(find_by_id(&document, id)).unwrap().display;
        assert_eq!(display("a"), Display::None);
        assert_eq!(display("b"), Display::None);
        assert_eq!(display("shown"), Display::Flex);
        assert_eq!(display("aria"), Display::Inline);
        assert_eq!(display("token"), Display::None);
        assert_eq!(display("editable"), Display::Block);
    }

    #[test]
    fn inset_calculations_use_substituted_tokens_and_local_font_metrics() {
        let document = parse_document(
            "<style>nav { position:absolute; --offset:20em; top:calc(var(--offset)*-1);
                font-size:12px; left:calc(1rem - 1em); bottom:8px; bottom:calc(1px / 0);
                right:calc(1em + 2 * 3px) }</style><nav id='links'>Jump</nav>",
        );
        let author = collect_author_styles(&document);
        let map = compute_styles(&document, &author.styles);
        let edges = map.style_for(find_by_id(&document, "links")).unwrap().inset;
        assert_eq!(edges.top, Some(LengthPercentage::Px(-240.0)));
        assert_eq!(edges.left, Some(LengthPercentage::Px(4.0)));
        assert_eq!(edges.bottom, Some(LengthPercentage::Px(8.0)));
        assert_eq!(edges.right, Some(LengthPercentage::Px(18.0)));
    }

    #[test]
    fn computes_relative_position_and_insets() {
        let document = parse_document(
            "<div id='box' style='font-size:20px; position:relative; top:1em; left:25%; right:4px; bottom:auto'>x</div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let style = computed.style_for(find_by_id(&document, "box")).unwrap();

        assert_eq!(style.position, Position::Relative);
        assert_eq!(style.inset.top, Some(LengthPercentage::Px(20.0)));
        assert_eq!(style.inset.left, Some(LengthPercentage::Percent(0.25)));
        assert_eq!(style.inset.right, Some(LengthPercentage::Px(4.0)));
        assert_eq!(style.inset.bottom, None);
    }

    #[test]
    fn z_index_supports_integers_and_non_inherited_css_wide_keywords() {
        let document = parse_document(
            r#"<div id='parent' style='position:relative;z-index:7'>
                <div id='child'></div>
                <div id='negative' style='position:absolute;z-index:-2'></div>
                <div id='inherited' style='z-index:inherit'></div>
                <div id='initial' style='z-index:initial'></div>
                <div id='unset' style='z-index:unset'></div>
                <div id='auto' style='z-index:auto'></div>
                <div id='decimal' style='z-index:1.5'></div>
                <div id='dimension' style='z-index:3px'></div>
               </div>"#,
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        for (name, expected) in [
            ("parent", Some(7)),
            ("child", None),
            ("negative", Some(-2)),
            ("inherited", Some(7)),
            ("initial", None),
            ("unset", None),
            ("auto", None),
            ("decimal", None),
            ("dimension", None),
        ] {
            assert_eq!(
                computed
                    .style_for(find_by_id(&document, name))
                    .unwrap()
                    .z_index,
                expected,
                "{name}"
            );
        }
    }

    #[test]
    fn direction_inherits_and_large_finite_insets_remain_computed() {
        let document = parse_document(
            "<div id='parent' style='direction:rtl'>
               <span id='child' style='position:absolute; left:-99999999999px'></span>
               <span id='override' style='direction:ltr'></span>
             </div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);

        let parent = computed.style_for(find_by_id(&document, "parent")).unwrap();
        assert_eq!(parent.direction, Direction::Rtl);

        let child = computed.style_for(find_by_id(&document, "child")).unwrap();
        assert_eq!(child.direction, Direction::Rtl);
        assert!(matches!(
            child.inset.left,
            Some(LengthPercentage::Px(value)) if value < -1_000_000.0
        ));

        let override_style = computed
            .style_for(find_by_id(&document, "override"))
            .unwrap();
        assert_eq!(override_style.direction, Direction::Ltr);
    }

    #[test]
    fn computes_absolute_and_fixed_position_keywords() {
        let document = parse_document(
            "<div id='absolute' style='position:absolute; top:12px; right:10%'></div>
             <div id='fixed' style='position:fixed; left:8px; bottom:10%'></div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);

        let absolute = computed
            .style_for(find_by_id(&document, "absolute"))
            .unwrap();
        assert_eq!(absolute.position, Position::Absolute);
        assert_eq!(absolute.inset.top, Some(LengthPercentage::Px(12.0)));
        assert_eq!(absolute.inset.right, Some(LengthPercentage::Percent(0.10)));

        let fixed = computed.style_for(find_by_id(&document, "fixed")).unwrap();
        assert_eq!(fixed.position, Position::Fixed);
        assert_eq!(fixed.inset.left, Some(LengthPercentage::Px(8.0)));
        assert_eq!(fixed.inset.bottom, Some(LengthPercentage::Percent(0.10)));
    }

    #[test]
    fn float_clear_and_visibility_follow_inheritance_rules() {
        let document = parse_document(
            "<div id='parent' style='float:left; clear:both; visibility:hidden'>
               <span id='child'>hidden</span>
               <span id='override' style='float:right; clear:left; visibility:visible'>visible</span>
             </div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);

        let parent = computed.style_for(find_by_id(&document, "parent")).unwrap();
        assert_eq!(parent.float_side, FloatSide::Left);
        assert_eq!(parent.clear, Clear::Both);
        assert_eq!(parent.visibility, Visibility::Hidden);

        let child = computed.style_for(find_by_id(&document, "child")).unwrap();
        assert_eq!(child.float_side, FloatSide::None);
        assert_eq!(child.clear, Clear::None);
        assert_eq!(child.visibility, Visibility::Hidden);

        let override_style = computed
            .style_for(find_by_id(&document, "override"))
            .unwrap();
        assert_eq!(override_style.float_side, FloatSide::Right);
        assert_eq!(override_style.clear, Clear::Left);
        assert_eq!(override_style.visibility, Visibility::Visible);
    }

    #[test]
    fn hwb_resolves_hues_white_black_normalization_alpha_and_missing_components() {
        // Independent expected sRGB values include CSS Color 4 examples and WPT cases.
        for (source, expected) in [
            ("hwb(0 0% 0%)", (255, 0, 0, 255)),
            ("HWB(120 30% 50%)", (77, 128, 77, 255)),
            ("hwb(150 20% 10%)", (51, 230, 140, 255)),
            ("hwb(45 40% 80%)", (85, 85, 85, 255)),
            ("hwb(0 200% 100%)", (170, 170, 170, 255)),
            ("hwb(0 50% 150%)", (64, 64, 64, 255)),
            ("hwb(0 260% 260%)", (128, 128, 128, 255)),
            ("hwb(120 30 50 / 50%)", (77, 128, 77, 128)),
            ("hwb(90 12.5% 50% / .2)", (80, 128, 32, 51)),
            ("hwb(-120deg -20% -30% / 200%)", (0, 0, 255, 255)),
            ("hwb(.5turn 0 0 / -1)", (0, 255, 255, 0)),
            ("hwb(200grad 0 0)", (0, 255, 255, 255)),
            ("hwb(3.14159265359rad 0 0)", (0, 255, 255, 255)),
            ("hwb(none none none)", (255, 0, 0, 255)),
            ("hwb(120 none 50% / none)", (0, 128, 0, 0)),
            ("hwb(1e38turn 0 0)", (255, 0, 0, 255)),
            ("hsl(1e38turn 100% 50%)", (255, 0, 0, 255)),
        ] {
            let tokens = crate::tokenize(source)
                .tokens
                .into_iter()
                .map(|token| token.kind)
                .collect::<Vec<_>>();
            let color = parse_css_color(&tokens).unwrap_or_else(|| panic!("{source}"));
            assert_eq!(
                (color.red, color.green, color.blue, color.alpha),
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn modern_rgb_hsl_resolve_none_mixed_units_numeric_percent_scale_and_alpha() {
        for (source, expected) in [
            ("rgb(none 100% none / 50%)", (0, 255, 0, 128)),
            ("rgba(none none none)", (0, 0, 0, 255)),
            ("rgb(10 none 30 / none)", (10, 0, 30, 0)),
            ("rgb(10 20% 30)", (10, 51, 30, 255)),
            ("hsl(none 100 50)", (255, 0, 0, 255)),
            ("hsl(120 none 50)", (128, 128, 128, 255)),
            ("hsl(120 100 none)", (0, 0, 0, 255)),
            ("hsla(240 100 50 / none)", (0, 0, 255, 0)),
            ("hsl(.5turn 100 50 / .25)", (0, 255, 255, 64)),
            ("hsl(120 150 25)", (0, 128, 0, 255)),
            ("hsl(120 0 150)", (255, 255, 255, 255)),
            ("hsl(120 100 -10)", (0, 0, 0, 255)),
            ("rgba(255,0,0,50%)", (255, 0, 0, 128)),
            ("rgb(100%,0%,0%,.5)", (255, 0, 0, 128)),
        ] {
            let tokens = crate::tokenize(source)
                .tokens
                .into_iter()
                .map(|token| token.kind)
                .collect::<Vec<_>>();
            let color = parse_css_color(&tokens).unwrap_or_else(|| panic!("{source}"));
            assert_eq!(
                (color.red, color.green, color.blue, color.alpha),
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn legacy_color_grammar_rejection_preserves_literal_and_var_cascade_semantics() {
        for invalid in [
            "rgb(255,0%,0)",
            "rgba(100%,0,0%,.5)",
            "rgb(none,0,0)",
            "rgba(255,0,0,none)",
            "hsl(none,100%,50%)",
            "hsl(120,100,50%)",
            "hsl(120,100%,50)",
            "hsla(120,100%,50%,none)",
            "rgb(1 2 3 / .5 .6)",
            "hsl(120 100 50 / .5 / .5)",
        ] {
            let document = parse_document(&format!(
                "<body style='color:blue'><p id=literal style='color:green;color:{invalid}'>X</p><p id=variable style='--value:{invalid};color:green;color:var(--value)'>Y</p></body>"
            ));
            let computed = compute_styles(&document, &collect_author_styles(&document).styles);
            assert_eq!(
                computed
                    .style_for(find_by_id(&document, "literal"))
                    .unwrap()
                    .color,
                named_color("green").unwrap(),
                "{invalid}"
            );
            assert_eq!(
                computed
                    .style_for(find_by_id(&document, "variable"))
                    .unwrap()
                    .color,
                CssColor::BLUE,
                "{invalid}"
            );
        }
    }

    #[test]
    fn predefined_srgb_colors_resolve_reference_channels_and_linear_transfer() {
        for (source, expected) in [
            ("color(srgb 1 .5 .25)", (255, 128, 64, 255)),
            ("COLOR(sRGB 100% 50% 25% / .5)", (255, 128, 64, 128)),
            ("color(srgb -1 1e38 none / none)", (0, 255, 0, 0)),
            ("color(srgb-linear .5 .25 .125)", (188, 137, 99, 255)),
            (
                "color(srgb-linear 50% 25% 12.5% / 50%)",
                (188, 137, 99, 128),
            ),
            ("color(srgb-linear .0031308 .003 .002)", (10, 10, 7, 255)),
            ("color(srgb-linear 1 0 none / 200%)", (255, 0, 0, 255)),
            ("color(srgb-linear -2 1e38 0 / -1)", (0, 255, 0, 0)),
            ("color(srgb .691 .139 .259)", (176, 35, 66, 255)),
            ("color(srgb-linear .435 .017 .055)", (176, 35, 66, 255)),
        ] {
            let tokens = crate::tokenize(source)
                .tokens
                .into_iter()
                .map(|token| token.kind)
                .collect::<Vec<_>>();
            let color = parse_css_color(&tokens).unwrap_or_else(|| panic!("{source}"));
            assert_eq!(
                (color.red, color.green, color.blue, color.alpha),
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn color4_lab_oklab_and_predefined_spaces_reach_computed_srgb() {
        let document = parse_document(
            "<style>             #lab{background:lab(70% -45 0)}             #lch{background:lch(46.2775% 67.9892 134.3912)}             #oklab{background:oklab(50% .05 0)}             #oklch{background:oklch(50% .2 0)}             #p3{background:color(display-p3 .21604 .49418 .13151)}             #xyz{background:color(xyz-d65 .21661 .14602 .59452)}             </style>             <div id=lab></div><div id=lch></div><div id=oklab></div>             <div id=oklch></div><div id=p3></div><div id=xyz></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let background = |id| {
            computed
                .style_for(find_by_id(&document, id))
                .unwrap()
                .background_color
        };
        let rgb = |red, green, blue| CssColor {
            red,
            green,
            blue,
            alpha: 255,
        };

        assert_eq!(background("lab"), rgb(27, 193, 169));
        assert_eq!(background("lch"), rgb(0, 128, 0));
        assert_eq!(background("oklab"), rgb(124, 87, 98));
        assert_eq!(background("oklch"), rgb(180, 6, 95));
        assert_eq!(background("p3"), rgb(0, 128, 0));
        assert_eq!(background("xyz"), rgb(118, 84, 205));
    }

    #[test]
    fn currentcolor_uses_the_same_elements_computed_color() {
        let document = parse_document(
            "<style>             #outer{color:red}             #inner{color:green;background-color:currentColor;border:2px solid currentColor}             #inherited{color:currentColor}             </style>             <div id=outer><div id=inner></div><span id=inherited></span></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let inner = computed.style_for(find_by_id(&document, "inner")).unwrap();
        let inherited = computed
            .style_for(find_by_id(&document, "inherited"))
            .unwrap();

        assert_eq!(inner.color, CssColor::GREEN);
        assert_eq!(inner.background_color, CssColor::GREEN);
        assert_eq!(inner.border.top.color, CssColor::GREEN);
        assert_eq!(inherited.color, CssColor::RED);
    }

    #[test]
    fn deferred_currentcolor_expressions_recompute_after_inheritance() {
        let document = parse_document(
            "<style>
               #parent { color:red; background-color:rgb(from currentColor r g b) }
               #child { color:green; background-color:inherit }
               #hsl-parent { color:hsl(none 100% 25%); background-color:hsl(from currentColor 120 s l) }
               #hsl-child { color:hsl(none 100% 25%); background-color:inherit }
               #mix-a { background:color-mix(in srgb, red 50%, blue 50%) }
               #mix-b { background:color-mix(in srgb, red 70%, blue 70%) }
               #mix-c { background:color-mix(in lch, red 125%, blue 125%) }
               #contents { display:contents }
             </style>
             <div id=parent><div id=child></div></div>
             <div id=hsl-parent><div id=hsl-child></div></div>
             <div id=mix-a></div><div id=mix-b></div><div id=mix-c></div>
             <div id=contents><span>x</span></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let style = |id| computed.style_for(find_by_id(&document, id)).unwrap();

        assert_eq!(style("parent").background_color, CssColor::RED);
        assert_eq!(style("child").background_color, CssColor::GREEN);
        assert_eq!(style("hsl-child").background_color, CssColor::GREEN);
        assert_eq!(
            style("mix-a").background_color,
            style("mix-b").background_color
        );
        assert_eq!(style("contents").display, Display::Contents);
        assert_ne!(style("mix-c").background_color, CssColor::TRANSPARENT);
    }

    #[test]
    fn predefined_colors_use_normal_cascade_and_reject_unsupported_spaces_and_syntax() {
        for invalid in [
            "color(1 0 0)",
            "color(srgb 1 0)",
            "color(srgb,1,0,0)",
            "color(srgb 1 0 0 1)",
            "color(srgb 1 0 0 /)",
            "color(srgb 1px 0 0)",
            "color(srgb 1 0 0 / 1deg)",
            "color(srgb 1 0 0 / .5 / .5)",
            "color(--profile 1 0 0)",
            "color(from red srgb r g b)",
            "color(srgb calc(.5) 0 0)",
        ] {
            let document = parse_document(&format!(
                "<p id=p style='color:red;color:{invalid};background:blue;background:{invalid};border:2px solid green;border-color:{invalid}'>X</p>"
            ));
            let computed = compute_styles(&document, &collect_author_styles(&document).styles);
            let style = computed.style_for(find_by_id(&document, "p")).unwrap();
            assert_eq!(style.color, CssColor::RED, "{invalid}");
            assert_eq!(style.background_color, CssColor::BLUE, "{invalid}");
            assert_eq!(
                style.border.top.color,
                named_color("green").unwrap(),
                "{invalid}"
            );
        }
        let document = parse_document(
            "<style>#p { --red:1;color:color(srgb var(--red) 0 0);background:color(srgb-linear .5 .5 .5);border:2px solid color(srgb 0 0 1) } #p::before { content:'P';color:var(--missing,color(srgb 0 1 0)) }</style><p id=p>X</p>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let node = find_by_id(&document, "p");
        let style = computed.style_for(node).unwrap();
        assert_eq!(style.color, CssColor::RED);
        assert_eq!(
            (
                style.background_color.red,
                style.background_color.green,
                style.background_color.blue
            ),
            (188, 188, 188)
        );
        assert_eq!(style.border.top.color, CssColor::BLUE);
        assert_eq!(
            computed
                .pseudo_style_for(node, PseudoElement::Before)
                .unwrap()
                .style
                .color,
            named_color("lime").unwrap()
        );
    }

    #[test]
    fn all_named_colors_feed_cascade_variables_borders_and_escaped_pseudo_styles() {
        let document = parse_document(
            r"<style>#p { --accent:StEeLbLuE;color:var(--accent);background:PapayaWhip;border:2px solid CornFlowerBlue;border-right-color:currentcolor } #p::before { content:'[';color:dArKsLaTeGrEy } #p::after { content:']';background:TRANSPARENT;color:\72 eBeCcApUrPlE }</style><p id=p><span id=child>Body</span></p><p id=invalid style='color:green;color:steelbluer'>Fallback</p>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let node = find_by_id(&document, "p");
        let style = computed.style_for(node).unwrap();
        let rgb = |red, green, blue| CssColor {
            red,
            green,
            blue,
            alpha: 255,
        };
        assert_eq!(style.color, rgb(70, 130, 180));
        assert_eq!(style.background_color, rgb(255, 239, 213));
        assert_eq!(style.border.top.color, rgb(100, 149, 237));
        assert_eq!(style.border.right.color, style.color);
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "child"))
                .unwrap()
                .color,
            style.color
        );
        assert_eq!(
            computed
                .pseudo_style_for(node, PseudoElement::Before)
                .unwrap()
                .style
                .color,
            rgb(47, 79, 79)
        );
        let after = &computed
            .pseudo_style_for(node, PseudoElement::After)
            .unwrap()
            .style;
        assert_eq!(after.color, rgb(102, 51, 153));
        assert_eq!(after.background_color.alpha, 0);
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "invalid"))
                .unwrap()
                .color,
            rgb(0, 128, 0)
        );
    }

    #[test]
    fn hwb_rejects_invalid_syntax_before_cascade_and_styles_all_color_properties() {
        for invalid in [
            "hwb(0,0%,0%)",
            "hwb(0 0%)",
            "hwb(0 0% 0% .5)",
            "hwb(0 0% 0% /)",
            "hwb(0 0% 0% / .5 / .5)",
            "hwb(20% 0% 0%)",
            "hwb(0px 0 0)",
            "hwb(0 1px 0)",
            "hwb(0 0 0 / 1deg)",
            "hwb(0 calc(10%) 0)",
        ] {
            let document = parse_document(&format!(
                "<p id=p style='color:red;color:{invalid};background:blue;background:{invalid};border:2px solid green;border-color:{invalid}'>X</p>"
            ));
            let computed = compute_styles(&document, &collect_author_styles(&document).styles);
            let style = computed.style_for(find_by_id(&document, "p")).unwrap();
            assert_eq!(style.color, CssColor::RED, "{invalid}");
            assert_eq!(style.background_color, CssColor::BLUE, "{invalid}");
            assert_eq!(
                style.border.top.color,
                named_color("green").unwrap(),
                "{invalid}"
            );
        }
        let tokens = crate::tokenize("hwb(0 0 0) red")
            .tokens
            .into_iter()
            .map(|token| token.kind)
            .collect::<Vec<_>>();
        assert!(parse_css_color(&tokens).is_none());
        let document = parse_document(
            "<style>#p { --hue:120; color:hwb(var(--hue) 30 50 / .5);background:hwb(240 0% 0%);border:2px solid hwb(0 0 0);border-right-color:hwb(45 40% 80%) } #p::before { content:'P';color:hwb(120 none none) }</style><p id=p>X</p>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let node = find_by_id(&document, "p");
        let style = computed.style_for(node).unwrap();
        assert_eq!(
            (
                style.color.red,
                style.color.green,
                style.color.blue,
                style.color.alpha
            ),
            (77, 128, 77, 128)
        );
        assert_eq!(style.background_color, CssColor::BLUE);
        assert_eq!(style.border.top.color, CssColor::RED);
        assert_eq!(
            (
                style.border.right.color.red,
                style.border.right.color.green,
                style.border.right.color.blue
            ),
            (85, 85, 85)
        );
        assert_eq!(
            computed
                .pseudo_style_for(node, PseudoElement::Before)
                .unwrap()
                .style
                .color,
            named_color("lime").unwrap()
        );
    }

    #[test]
    fn parses_legacy_and_modern_rgb_hsl_colors_across_box_properties() {
        let document = parse_document(
            "<div id='modern' style='color:rgb(300 -10 50 / 50%); background-color:hsl(240 100% 50%); border:2px solid rgb(10 20 30); border-right-color:hsla(120,100%,25%,.5)'>x</div>
             <div id='legacy' style='color:rgba(255, 0, 128, .25); background-color:hsl(.5turn, 100%, 50%); border-color:rgb(100%,0%,0%) rebeccapurple hsl(60 100% 50%) cyan'>y</div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let modern = computed.style_for(find_by_id(&document, "modern")).unwrap();
        let legacy = computed.style_for(find_by_id(&document, "legacy")).unwrap();

        assert_eq!(
            modern.color,
            CssColor {
                red: 255,
                green: 0,
                blue: 50,
                alpha: 128,
            }
        );
        assert_eq!(modern.background_color, CssColor::BLUE);
        assert_eq!(
            modern.border.top.color,
            CssColor {
                red: 10,
                green: 20,
                blue: 30,
                alpha: 255,
            }
        );
        assert_eq!(
            modern.border.right.color,
            CssColor {
                red: 0,
                green: 128,
                blue: 0,
                alpha: 128,
            }
        );

        assert_eq!(
            legacy.color,
            CssColor {
                red: 255,
                green: 0,
                blue: 128,
                alpha: 64,
            }
        );
        assert_eq!(
            legacy.background_color,
            CssColor {
                red: 0,
                green: 255,
                blue: 255,
                alpha: 255,
            }
        );
        assert_eq!(legacy.border.top.color, CssColor::RED);
        assert_eq!(
            legacy.border.right.color,
            CssColor {
                red: 102,
                green: 51,
                blue: 153,
                alpha: 255,
            }
        );
        assert_eq!(
            legacy.border.bottom.color,
            CssColor {
                red: 255,
                green: 255,
                blue: 0,
                alpha: 255,
            }
        );
        assert_eq!(
            legacy.border.left.color,
            CssColor {
                red: 0,
                green: 255,
                blue: 255,
                alpha: 255,
            }
        );
    }

    #[test]
    fn background_color_shorthand_competes_with_longhand_in_the_cascade() {
        let document = parse_document(
            "<style>
               #a { background-color:red; background:#00ff00 }
               #b { background:blue; background-color:rgb(180 35 24) }
               #c { background:red !important; background-color:blue }
               #d { background:none }
             </style>
             <div id='a'></div><div id='b'></div><div id='c'></div><div id='d'></div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "a"))
                .unwrap()
                .background_color,
            CssColor {
                red: 0,
                green: 255,
                blue: 0,
                alpha: 255
            }
        );
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "b"))
                .unwrap()
                .background_color,
            CssColor {
                red: 180,
                green: 35,
                blue: 24,
                alpha: 255
            }
        );
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "c"))
                .unwrap()
                .background_color,
            CssColor::RED
        );
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "d"))
                .unwrap()
                .background_color,
            CssColor::TRANSPARENT
        );
    }

    #[test]
    fn computes_generated_pseudo_content_with_host_inheritance_and_own_box_style() {
        let document = parse_document(
            "<style>
               #note { color:#123456; font-size:22px }
               #note::before { content:'[' 'NEW' '] '; color:#b42318; background:#eef2ff; padding:2px 4px; border:1px solid #4338ca }
               #note::after { content:' hidden'; content:none }
             </style><p id='note'>Body</p>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let note = find_by_id(&document, "note");
        let before = computed
            .pseudo_style_for(note, PseudoElement::Before)
            .expect("before should be generated");
        assert_eq!(before.content, "[NEW] ");
        assert_eq!(before.style.font_size_px, 22.0);
        assert_eq!(
            before.style.color,
            CssColor {
                red: 180,
                green: 35,
                blue: 24,
                alpha: 255,
            }
        );
        assert_eq!(
            before.style.background_color,
            CssColor {
                red: 238,
                green: 242,
                blue: 255,
                alpha: 255,
            }
        );
        assert_eq!(before.style.padding.left, LengthPercentage::Px(4.0));
        assert_eq!(before.style.border.left.width_px, 1.0);
        assert!(
            computed
                .pseudo_style_for(note, PseudoElement::After)
                .is_none()
        );
    }

    #[test]
    fn generated_content_reads_originating_element_attributes() {
        let document = parse_document(
            "<style>
               #badge::before { content:'[' attr(data-kind) '] ' attr(title) ' ' attr(missing) }
             </style>
             <p id='badge' data-kind='ready' title='Launch'>Body</p>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let badge = find_by_id(&document, "badge");
        let before = computed
            .pseudo_style_for(badge, PseudoElement::Before)
            .expect("attr() content should generate before text");

        assert_eq!(before.content, "[ready] Launch ");
    }

    #[test]
    fn quotes_inherit_and_nested_q_uses_last_pair_at_deeper_levels() {
        let document = parse_document(
            "<style>div { --marks:'«' '»' '‹' '›'; quotes:var(--marks) }
             #inner::before { quotes:'(' ')' '[' ']'; color:red }
             </style><div><q id='outer'>A<q id='inner'>B<q id='deep'>C</q></q></q>
             <q id='next'>D</q></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let content = |id, pseudo| {
            computed
                .pseudo_style_for(find_by_id(&document, id), pseudo)
                .unwrap()
                .content
                .as_str()
        };
        assert_eq!(content("outer", PseudoElement::Before), "«");
        assert_eq!(content("inner", PseudoElement::Before), "[");
        assert_eq!(content("deep", PseudoElement::Before), "‹");
        assert_eq!(content("deep", PseudoElement::After), "›");
        assert_eq!(content("inner", PseudoElement::After), "›");
        assert_eq!(content("outer", PseudoElement::After), "»");
        assert_eq!(content("next", PseudoElement::Before), "«");
        assert_eq!(
            computed.quotes_for(find_by_id(&document, "inner")),
            computed.quotes_for(find_by_id(&document, "outer"))
        );
    }

    #[test]
    fn quote_commands_follow_document_order_with_none_and_underflow() {
        let document = parse_document(
            "<style>
             div { quotes:'A' 'Z' 'B' 'Y' }
             #underflow::before { content:close-quote no-close-quote open-quote }
             #silent::before { quotes:none; content:open-quote }
             #controls::before { content:no-open-quote close-quote no-close-quote }
             #end::before { content:close-quote close-quote open-quote close-quote }
             </style><div><span id='underflow'></span><span id='silent'></span>
             <span id='controls'></span><span id='end'></span></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let before = |id| {
            computed
                .pseudo_style_for(find_by_id(&document, id), PseudoElement::Before)
                .unwrap()
                .content
                .as_str()
        };
        assert_eq!(before("underflow"), "A");
        assert_eq!(before("silent"), "");
        assert_eq!(before("controls"), "Y");
        assert_eq!(before("end"), "ZAZ");
    }

    #[test]
    fn hidden_and_absent_pseudos_do_not_mutate_quotes_or_counters() {
        let document = parse_document(
            "<style>
             div { quotes:'A' 'Z' 'B' 'Y'; counter-reset:n }
             .hidden { display:none; counter-increment:n 10 }
             .hidden span { display:block; counter-increment:n 10 }
             .hidden span::before { content:open-quote; counter-increment:n 10 }
             #disabled::before { display:none; content:open-quote; counter-increment:n 10 }
             #absent::before { content:none; counter-increment:n 10 }
             img::before, br::before { content:open-quote; counter-increment:n 10 }
             #visible::before { content:open-quote ' ' counter(n) }
             </style><div><span class='hidden'><span id='hidden'>x</span></span>
             <span id='disabled'></span><span id='absent'></span><img><br><span id='visible'>x</span></div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        for id in ["hidden", "disabled", "absent"] {
            assert!(
                computed
                    .pseudo_style_for(find_by_id(&document, id), PseudoElement::Before)
                    .is_none()
            );
        }
        assert_eq!(
            computed
                .pseudo_style_for(find_by_id(&document, "visible"), PseudoElement::Before)
                .unwrap()
                .content,
            "A 0"
        );
    }

    #[test]
    fn quote_cascade_ignores_invalid_values_and_losing_content_has_no_effect() {
        let document = parse_document(
            "<style>
             div { quotes:'A' 'Z' 'B' 'Y' !important; quotes:'bad'; }
             #one::before { content:open-quote; content:'winner' !important; content:open-quote bad; }
             #two::before { content:open-quote; quotes:unset }
             #two::after { content:close-quote; quotes:initial }
             #auto::before { content:open-quote; quotes:auto }
             #auto::after { content:close-quote }
             </style><div><span id='one'></span><span id='two'></span></div><q id='auto'></q>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);
        let content = |id, pseudo| {
            computed
                .pseudo_style_for(find_by_id(&document, id), pseudo)
                .unwrap()
                .content
                .as_str()
        };
        assert_eq!(content("one", PseudoElement::Before), "winner");
        assert_eq!(content("two", PseudoElement::Before), "A");
        assert_eq!(content("two", PseudoElement::After), "”");
        assert_eq!(content("auto", PseudoElement::Before), "“");
        assert_eq!(content("auto", PseudoElement::After), "”");
    }

    #[test]
    fn generated_counters_follow_sibling_and_nested_reset_scopes() {
        let document = parse_document(
            "<style>
               #outline { counter-reset: chapter }
               .item { counter-increment: chapter }
               .item::before { content:attr(data-label) ' ' counter(chapter, upper-roman) ': ' }
               .set { counter-set:chapter 9 }
               .set::before { content:'set=' counter(chapter, decimal-leading-zero) ' ' }
               .nested { counter-reset:chapter }
               .nested .sub { counter-increment:chapter }
               .nested .sub::before { content:counters(chapter, '.') ' ' }
               #outline::after { content:' total=' counter(chapter) }
             </style>
             <div id='outline'>
               <p id='one' class='item' data-label='Chapter'>One</p>
               <p id='two' class='item' data-label='Chapter'>Two</p>
               <p id='set' class='set'>Nine</p>
               <div class='nested'>
                 <p id='sub-one' class='sub'>Nested one</p>
                 <p id='sub-two' class='sub'>Nested two</p>
               </div>
             </div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);

        let before = |id: &str| {
            computed
                .pseudo_style_for(find_by_id(&document, id), PseudoElement::Before)
                .expect("expected generated before content")
                .content
                .clone()
        };

        assert_eq!(before("one"), "Chapter I: ");
        assert_eq!(before("two"), "Chapter II: ");
        assert_eq!(before("set"), "set=09 ");
        assert_eq!(before("sub-one"), "9.1 ");
        assert_eq!(before("sub-two"), "9.2 ");
        assert_eq!(
            computed
                .pseudo_style_for(find_by_id(&document, "outline"), PseudoElement::After)
                .expect("after content should observe completed child counter work")
                .content,
            " total=9"
        );
    }

    #[test]
    fn counter_formatters_cover_alpha_roman_and_leading_zero() {
        assert_eq!(format_counter(0, CounterStyle::DecimalLeadingZero), "00");
        assert_eq!(format_counter(7, CounterStyle::DecimalLeadingZero), "07");
        assert_eq!(format_counter(-3, CounterStyle::DecimalLeadingZero), "-03");
        assert_eq!(format_counter(27, CounterStyle::LowerAlpha), "aa");
        assert_eq!(format_counter(28, CounterStyle::UpperAlpha), "AB");
        assert_eq!(format_counter(9, CounterStyle::UpperRoman), "IX");
        assert_eq!(format_counter(14, CounterStyle::LowerRoman), "xiv");
        assert_eq!(format_counter(4000, CounterStyle::UpperRoman), "4000");
    }

    #[test]
    fn computes_text_alignment_line_height_and_extended_font_weight() {
        let document = parse_document(
            "<div id='parent' style='font-size:20px; line-height:1.5; text-align:center; font-weight:650'>
                <span id='inherited'>x</span>
                <span id='percent' style='font-size:10px; line-height:180%; text-align:end; font-weight:lighter'>y</span>
                <span id='length' style='line-height:2em; font-weight:500'>z</span>
             </div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let parent = computed.style_for(find_by_id(&document, "parent")).unwrap();
        let inherited = computed
            .style_for(find_by_id(&document, "inherited"))
            .unwrap();
        let percent = computed
            .style_for(find_by_id(&document, "percent"))
            .unwrap();
        let length = computed.style_for(find_by_id(&document, "length")).unwrap();

        assert_eq!(parent.text_align, TextAlign::Center);
        assert_eq!(parent.line_height, ComputedLineHeight::Number(1.5));
        assert_eq!(parent.font_weight, ComputedFontWeight::Bold);
        assert_eq!(inherited.text_align, TextAlign::Center);
        assert_eq!(inherited.line_height, ComputedLineHeight::Number(1.5));
        assert_eq!(percent.text_align, TextAlign::End);
        assert_eq!(percent.line_height, ComputedLineHeight::Px(18.0));
        assert_eq!(percent.font_weight, ComputedFontWeight::Normal);
        assert_eq!(length.line_height, ComputedLineHeight::Px(40.0));
        assert_eq!(length.font_weight, ComputedFontWeight::Normal);
    }

    #[test]
    fn computes_font_style_white_space_and_text_decoration_with_ua_defaults() {
        let document = parse_document(
            "<div id='parent' style='font-style:italic; white-space:pre-wrap; text-decoration:underline line-through'>
                <span id='child'>x</span>
                <span id='clear' style='font-style:normal; white-space:nowrap; text-decoration:none'>y</span>
             </div>
             <strong id='strong'>b</strong><em id='em'>i</em><u id='u'>u</u><del id='del'>d</del><pre id='pre'>p</pre>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let parent = computed.style_for(find_by_id(&document, "parent")).unwrap();
        let child = computed.style_for(find_by_id(&document, "child")).unwrap();
        let clear = computed.style_for(find_by_id(&document, "clear")).unwrap();

        assert_eq!(parent.font_style, FontStyle::Italic);
        assert_eq!(parent.white_space, WhiteSpace::PreWrap);
        assert_eq!(
            parent.text_decoration_line,
            TextDecorationLine {
                underline: true,
                line_through: true,
            }
        );
        assert_eq!(child.font_style, FontStyle::Italic);
        assert_eq!(child.white_space, WhiteSpace::PreWrap);
        assert_eq!(child.text_decoration_line, parent.text_decoration_line);
        assert_eq!(clear.font_style, FontStyle::Normal);
        assert_eq!(clear.white_space, WhiteSpace::NoWrap);
        assert_eq!(clear.text_decoration_line, TextDecorationLine::NONE);
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "strong"))
                .unwrap()
                .font_weight,
            ComputedFontWeight::Bold
        );
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "em"))
                .unwrap()
                .font_style,
            FontStyle::Italic
        );
        assert!(
            computed
                .style_for(find_by_id(&document, "u"))
                .unwrap()
                .text_decoration_line
                .underline
        );
        assert!(
            computed
                .style_for(find_by_id(&document, "del"))
                .unwrap()
                .text_decoration_line
                .line_through
        );
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "pre"))
                .unwrap()
                .white_space,
            WhiteSpace::Pre
        );
    }

    #[test]
    fn computes_spacing_and_text_transform_with_inheritance_and_relative_units() {
        let document = parse_document(
            "<div id='parent' style='font-size:20px; letter-spacing:0.1em; word-spacing:25%; text-transform:uppercase'>
                <span id='child'>straße test</span>
                <span id='override' style='font-size:10px; letter-spacing:-1px; word-spacing:2em; text-transform:lowercase'>HELLO WORLD</span>
                <span id='caps' style='text-transform:capitalize'>hello world</span>
             </div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let parent = computed.style_for(find_by_id(&document, "parent")).unwrap();
        let child = computed.style_for(find_by_id(&document, "child")).unwrap();
        let override_style = computed
            .style_for(find_by_id(&document, "override"))
            .unwrap();
        let caps = computed.style_for(find_by_id(&document, "caps")).unwrap();

        assert_eq!(parent.letter_spacing_px, 2.0);
        assert_eq!(parent.word_spacing_px, 5.0);
        assert_eq!(parent.text_transform, TextTransform::Uppercase);
        assert_eq!(child.letter_spacing_px, 2.0);
        assert_eq!(child.word_spacing_px, 5.0);
        assert_eq!(child.text_transform, TextTransform::Uppercase);
        assert_eq!(override_style.letter_spacing_px, -1.0);
        assert_eq!(override_style.word_spacing_px, 20.0);
        assert_eq!(override_style.text_transform, TextTransform::Lowercase);
        assert_eq!(caps.text_transform, TextTransform::Capitalize);
    }

    #[test]
    fn invalid_higher_priority_value_does_not_hide_lower_valid_declaration() {
        let document = parse_document(
            "<style>.card { font-size:20px; color:#0f08 } #hero { font-size:huge; color:not-a-color }</style>
             <div id='hero' class='card'>x</div>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);
        let hero = computed.style_for(find_by_id(&document, "hero")).unwrap();

        assert_eq!(hero.font_size_px, 20.0);
        assert_eq!(
            hero.color,
            CssColor {
                red: 0,
                green: 255,
                blue: 0,
                alpha: 136,
            }
        );
    }

    #[test]
    fn table_ua_defaults_and_display_keywords_use_table_roles() {
        let document = parse_document(
            "<style>
               #custom { display:table-row }
               #inline-table { display:inline-table }
               #inline-block { display:inline-block }
               #flex { display:flex }
               #inline-flex { display:inline-flex }
               #flow-root { display:flow-root }
               #list-item { display:list-item }
               #flow-root-list { display:flow-root list-item }
             </style>
             <table id='table'>
               <caption id='caption'>Cap</caption>
               <colgroup id='colgroup'><col id='col'></colgroup>
               <thead id='thead'><tr id='headrow'><th id='th'>H</th></tr></thead>
               <tbody id='tbody'><tr id='row'><td id='td'>D</td></tr></tbody>
               <tfoot id='tfoot'><tr><td>F</td></tr></tfoot>
             </table>
             <div id='custom'>x</div><div id='inline-table'>i</div>
             <span id='inline-block'>ib</span>
             <div id='flex'>f</div><span id='inline-flex'>if</span>
             <span id='flow-root'>f</span><span id='list-item'>l</span>
             <span id='flow-root-list'>fl</span>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);

        let cases = [
            ("table", Display::Table),
            ("caption", Display::TableCaption),
            ("colgroup", Display::TableColumnGroup),
            ("col", Display::TableColumn),
            ("thead", Display::TableHeaderGroup),
            ("tbody", Display::TableRowGroup),
            ("tfoot", Display::TableFooterGroup),
            ("headrow", Display::TableRow),
            ("row", Display::TableRow),
            ("th", Display::TableCell),
            ("td", Display::TableCell),
            ("custom", Display::TableRow),
            ("inline-table", Display::InlineTable),
            ("inline-block", Display::InlineBlock),
            ("flex", Display::Flex),
            ("inline-flex", Display::InlineFlex),
            ("flow-root", Display::FlowRoot),
            ("list-item", Display::ListItem),
            ("flow-root-list", Display::FlowRootListItem),
        ];
        for (id, expected) in cases {
            assert_eq!(
                computed
                    .style_for(find_by_id(&document, id))
                    .unwrap()
                    .display,
                expected,
                "{id}"
            );
        }

        let caption = computed
            .style_for(find_by_id(&document, "caption"))
            .unwrap();
        assert_eq!(caption.text_align, TextAlign::Center);

        let th = computed.style_for(find_by_id(&document, "th")).unwrap();
        assert_eq!(th.font_weight, ComputedFontWeight::Bold);
        assert_eq!(th.padding.top, LengthPercentage::Px(1.0));

        let td = computed.style_for(find_by_id(&document, "td")).unwrap();
        assert_eq!(td.padding.left, LengthPercentage::Px(1.0));
    }

    #[test]
    fn table_border_spacing_and_collapse_parse_cascade_and_inherit() {
        let document = parse_document(
            "<style>
               #custom { border-collapse:collapse; border-spacing:6px 9px }
               #inherit { border-collapse:inherit; border-spacing:inherit }
             </style>
             <table id='ua'><tr><td>x</td></tr></table>
             <table id='custom'><tr><td id='inherit'>y</td></tr></table>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);

        let ua = computed.style_for(find_by_id(&document, "ua")).unwrap();
        assert_eq!(ua.border_collapse, BorderCollapse::Separate);
        assert_eq!(
            ua.border_spacing,
            BorderSpacing {
                horizontal_px: 2.0,
                vertical_px: 2.0,
            }
        );

        let custom = computed.style_for(find_by_id(&document, "custom")).unwrap();
        assert_eq!(custom.border_collapse, BorderCollapse::Collapse);
        assert_eq!(
            custom.border_spacing,
            BorderSpacing {
                horizontal_px: 6.0,
                vertical_px: 9.0,
            }
        );

        let inherited = computed
            .style_for(find_by_id(&document, "inherit"))
            .unwrap();
        assert_eq!(inherited.border_collapse, BorderCollapse::Collapse);
        assert_eq!(inherited.border_spacing, custom.border_spacing);
    }

    #[test]
    fn table_layout_and_caption_side_parse_and_follow_inheritance_rules() {
        let document = parse_document(
            "<style>
               #table { table-layout:fixed; caption-side:bottom }
               #caption { table-layout:inherit }
               #child { table-layout:inherit; caption-side:inherit }
               #unset { table-layout:unset; caption-side:unset }
             </style>
             <table id='table'>
               <caption id='caption'>cap</caption>
               <tr id='child'><td id='unset'>x</td></tr>
             </table>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);

        let table = computed.style_for(find_by_id(&document, "table")).unwrap();
        assert_eq!(table.table_layout, TableLayout::Fixed);
        assert_eq!(table.caption_side, CaptionSide::Bottom);

        let caption = computed
            .style_for(find_by_id(&document, "caption"))
            .unwrap();
        assert_eq!(caption.table_layout, TableLayout::Fixed);
        assert_eq!(caption.caption_side, CaptionSide::Bottom);

        let child = computed.style_for(find_by_id(&document, "child")).unwrap();
        assert_eq!(child.table_layout, TableLayout::Auto);
        assert_eq!(child.caption_side, CaptionSide::Bottom);

        let unset = computed.style_for(find_by_id(&document, "unset")).unwrap();
        assert_eq!(unset.table_layout, TableLayout::Auto);
        assert_eq!(unset.caption_side, CaptionSide::Bottom);
    }

    #[test]
    fn vertical_align_is_non_inherited_but_explicit_inherit_uses_parent() {
        let document = parse_document(
            "<style>
               #parent { vertical-align:bottom }
               #middle { vertical-align:middle }
               #inherit { vertical-align:inherit }
             </style>
             <div id='parent'>
               <span id='plain'>plain</span>
               <span id='middle'>middle</span>
               <span id='inherit'>inherit</span>
             </div>",
        );
        let computed = compute_styles(&document, &collect_author_styles(&document).styles);

        let parent = computed.style_for(find_by_id(&document, "parent")).unwrap();
        let plain = computed.style_for(find_by_id(&document, "plain")).unwrap();
        let middle = computed.style_for(find_by_id(&document, "middle")).unwrap();
        let inherited = computed
            .style_for(find_by_id(&document, "inherit"))
            .unwrap();

        assert_eq!(parent.vertical_align, VerticalAlign::Bottom);
        assert_eq!(plain.vertical_align, VerticalAlign::Baseline);
        assert_eq!(middle.vertical_align, VerticalAlign::Middle);
        assert_eq!(inherited.vertical_align, VerticalAlign::Bottom);
    }

    #[test]
    fn ua_display_defaults_cover_hidden_block_and_inline_elements() {
        let document = parse_document(
            "<html id='html'><head id='head'><style>x{color:red}</style></head><body><p id='p'><span id='span'>x</span></p></body></html>",
        );
        let author = collect_author_styles(&document);
        let computed = compute_styles(&document, &author.styles);

        assert_eq!(
            computed
                .style_for(find_by_id(&document, "html"))
                .unwrap()
                .display,
            Display::Block
        );
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "head"))
                .unwrap()
                .display,
            Display::None
        );
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "p"))
                .unwrap()
                .display,
            Display::Block
        );
        assert_eq!(
            computed
                .style_for(find_by_id(&document, "span"))
                .unwrap()
                .display,
            Display::Inline
        );
    }
}
