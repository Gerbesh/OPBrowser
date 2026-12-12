use op_css::{
    ComputedStyleMap, PointerEvents, StyleCollection, StyleError, StyleInteractionState, StyleMap,
    collect_author_styles_at_viewport, collect_author_styles_with_linked_at_viewport,
    collect_author_styles_with_linked_at_viewport_with_state, compute_styles,
};
use op_layout::{
    ImageResources, layout_document_with_axis_scrolling,
    layout_document_with_computed_styles_and_viewport_metrics, layout_document_with_form_scrolling,
};
#[cfg(test)]
use op_layout::{layout_document_with_backgrounds_and_resources, layout_document_with_scrolling};
use op_net::{LoadError, LoadedDocument, NetworkContext, resolve_link, resolve_script_source};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

static ACTIVE_NETWORK_WORKERS: AtomicUsize = AtomicUsize::new(0);
const MAX_NETWORK_WORKERS: usize = 16;
const MAX_PAGE_NETWORK_REQUESTS: usize = 8;
const NETWORK_COMPLETION_POLL: Duration = Duration::from_millis(20);
const NETWORK_TEXT_BYTES: usize = 64 * 1024;

#[derive(Debug)]
struct NetworkCompletion {
    generation: u64,
    id: u32,
    include_http_errors: bool,
    result: Result<op_net::LoadedTextResponse, String>,
}

pub use op_js::NativeKeyboardInput;
use op_paint::{Color, DisplayList, PaintCommand, build_display_list};
mod details;
mod forms;
mod images;
use submission::choices;
mod dropdown;
mod scripts;
pub use dropdown::{SelectMenu, SelectOption};
mod styles;
mod submission;
pub use scripts::ScriptReport;
mod text;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineState {
    Created,
    Running,
    ShuttingDown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationEntry {
    pub request: String,
    pub address: String,
    pub mime_type: String,
}

/// Browser-side GC checkpoint durations including native tree and page caches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HostGcCheckpointPhases {
    pub js: Duration,
    pub native: Duration,
    pub metadata: Duration,
    pub resources: Duration,
}

/// Only counts successful idle JS+native GC checkpoints after page callbacks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HostGcCheckpointTelemetry {
    pub samples: usize,
    pub last_pause: Duration,
    pub max_pause: Duration,
    pub worst_phases: HostGcCheckpointPhases,
    pub pauses_over_16ms: usize,
    pub pauses_over_50ms: usize,
}

impl HostGcCheckpointTelemetry {
    fn record(&mut self, elapsed: Duration, phases: HostGcCheckpointPhases) {
        self.samples = self.samples.saturating_add(1);
        self.last_pause = elapsed;
        if elapsed > self.max_pause {
            self.max_pause = elapsed;
            self.worst_phases = phases;
        }
        if elapsed >= Duration::from_millis(16) {
            self.pauses_over_16ms = self.pauses_over_16ms.saturating_add(1);
        }
        if elapsed >= Duration::from_millis(50) {
            self.pauses_over_50ms = self.pauses_over_50ms.saturating_add(1);
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct NavigationState {
    entries: Vec<NavigationEntry>,
    current_index: Option<usize>,
}

impl NavigationState {
    pub fn entries(&self) -> &[NavigationEntry] {
        &self.entries
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current_index
    }

    pub fn current(&self) -> Option<&NavigationEntry> {
        self.current_index.and_then(|index| self.entries.get(index))
    }

    pub fn can_go_back(&self) -> bool {
        self.current_index.is_some_and(|index| index > 0)
    }

    pub fn can_go_forward(&self) -> bool {
        self.current_index
            .is_some_and(|index| index + 1 < self.entries.len())
    }

    fn commit_navigation(&mut self, entry: NavigationEntry) {
        if let Some(index) = self.current_index {
            self.entries.truncate(index + 1);
        } else {
            self.entries.clear();
        }

        self.entries.push(entry);
        self.current_index = Some(self.entries.len() - 1);
    }

    fn back_target(&self) -> Option<(usize, String)> {
        let current = self.current_index?;
        let target = current.checked_sub(1)?;
        Some((target, self.entries.get(target)?.request.clone()))
    }

    fn forward_target(&self) -> Option<(usize, String)> {
        let target = self.current_index?.checked_add(1)?;
        Some((target, self.entries.get(target)?.request.clone()))
    }

    fn current_request(&self) -> Option<String> {
        Some(self.current()?.request.clone())
    }

    fn set_current_index(&mut self, index: usize) {
        debug_assert!(index < self.entries.len());
        self.current_index = Some(index);
    }
}

/// Privacy-preserving, read-only document census for diagnosing blank pages.
/// No page text, attributes, scripts, selectors, or resource URLs are recorded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DomContentDiagnostics {
    pub connected_nodes: usize,
    pub elements: usize,
    pub body_elements: usize,
    pub script_elements: usize,
    pub stylesheet_elements: usize,
    pub external_script_elements: usize,
    pub form_elements: usize,
    pub input_elements: usize,
    pub iframe_elements: usize,
    pub main_elements: usize,
    pub image_elements: usize,
    pub text_nodes: usize,
    pub body_text_nodes: usize,
    pub body_text_chars: usize,
    pub potentially_visible_text_nodes: usize,
    pub css_hidden_text_nodes: usize,
    pub source_text_nodes: usize,
    pub scanned_limit_reached: bool,
}

fn document_content_diagnostics(
    document: &op_dom::Document,
    styles: &ComputedStyleMap,
) -> DomContentDiagnostics {
    const MAX_NODES: usize = 100_000;
    let mut result = DomContentDiagnostics::default();
    // Traverse connected nodes only. Ignored script/head/style text must
    // never be counted as missing paint content.
    let mut stack = vec![(document.root(), false, false, false)];
    while let Some((id, in_body, invisible, nonvisual_source)) = stack.pop() {
        if result.connected_nodes >= MAX_NODES {
            result.scanned_limit_reached = true;
            break;
        }
        let Some(node) = document.node(id) else {
            continue;
        };
        result.connected_nodes += 1;
        let mut body = in_body;
        let mut hidden = invisible;
        let mut source = nonvisual_source;
        match &node.kind {
            op_dom::NodeKind::Element(element) => {
                result.elements += 1;
                let tag = element.tag_name.as_str();
                if tag.eq_ignore_ascii_case("body") {
                    result.body_elements += 1;
                    body = true;
                }
                if matches!(tag, "script" | "noscript" | "style" | "template" | "head") {
                    source = true;
                }
                if tag.eq_ignore_ascii_case("script") {
                    result.script_elements += 1;
                    if element
                        .attributes
                        .iter()
                        .any(|attribute| attribute.name == "src")
                    {
                        result.external_script_elements += 1;
                    }
                }
                if tag.eq_ignore_ascii_case("form") {
                    result.form_elements += 1;
                }
                if tag.eq_ignore_ascii_case("input") {
                    result.input_elements += 1;
                }
                if tag.eq_ignore_ascii_case("iframe") {
                    result.iframe_elements += 1;
                }
                if tag.eq_ignore_ascii_case("main") {
                    result.main_elements += 1;
                }
                if tag.eq_ignore_ascii_case("style") {
                    result.stylesheet_elements += 1;
                }
                if tag.eq_ignore_ascii_case("img") {
                    result.image_elements += 1;
                }
                if let Some(style) = styles.style_for(id) {
                    hidden |= style.display == op_css::Display::None
                        || style.visibility != op_css::Visibility::Visible
                        || style.opacity <= 0.0;
                }
            }
            op_dom::NodeKind::Text(text) if text.chars().any(|c| !c.is_whitespace()) => {
                result.text_nodes += 1;
                if body {
                    result.body_text_nodes += 1;
                    result.body_text_chars =
                        result.body_text_chars.saturating_add(text.chars().count());
                    if source {
                        result.source_text_nodes += 1;
                    } else if hidden {
                        result.css_hidden_text_nodes += 1;
                    } else {
                        result.potentially_visible_text_nodes += 1;
                    }
                }
            }
            _ => {}
        }
        for &child in document.children(id).iter().rev() {
            stack.push((child, body, hidden, source));
        }
    }
    result
}

#[derive(Debug)]
pub struct RenderedPage {
    pub address: String,
    pub mime_type: String,
    pub display_list: DisplayList,
}

#[derive(Debug, Clone, Copy)]
struct TextDrag {
    node: op_dom::NodeId,
    anchor: usize,
    start_x: i32,
    start_y: i32,
    active: bool,
}

#[derive(Debug)]
struct PreparedDocument {
    response_timing: Option<op_net::HttpResponseTiming>,
    address: String,
    mime_type: String,
    document: op_dom::Document,
    images: images::PageImages,
    style_collection: StyleCollection,
    style_viewport: (i32, i32),
    interaction: StyleInteractionState,
    editor: Option<forms::TextEditor>,
    invalid_field: Option<op_dom::NodeId>,
    select_menu: Option<dropdown::PendingSelect>,
    /// Per-textarea visual row offsets survive blur and ordinary repaints.
    textarea_scroll_starts: std::collections::HashMap<usize, usize>,
    text_drag: Option<TextDrag>,
    hit_regions: Vec<op_layout::ClickRegion>,
    computed_styles: ComputedStyleMap,
    stylesheet_addresses: std::collections::HashMap<op_dom::NodeId, String>,
    linked_stylesheet_texts: std::collections::HashMap<op_dom::NodeId, String>,
    color_profiles: Vec<styles::ColorProfile>,
    scripts: ScriptReport,
    runtime: Option<op_js::JsRuntime>,
    script_diagnostics: Vec<String>,
    gc_checkpoint: HostGcCheckpointTelemetry,
    // Native documents without page JavaScript remain scrollable.
    scroll_offsets: std::collections::HashMap<usize, i32>,
    scroll_left_offsets: std::collections::HashMap<usize, i32>,
}

fn order_native_hit_regions(
    layout: &op_layout::LayoutTree,
    document: &op_dom::Document,
) -> Vec<op_layout::ClickRegion> {
    use op_layout::PaintKey;
    use std::collections::HashMap;

    // Mirror the paint compositor's context traversal, rather than
    // comparing z-index values across unrelated stacking contexts.
    let mut parents: HashMap<PaintKey, Option<PaintKey>> = layout
        .paint_groups
        .iter()
        .map(|group| (group.key, group.parent))
        .collect();
    for region in &layout.click_regions {
        if let Some(key) = region.paint_key {
            parents.entry(key).or_insert(None);
        }
    }
    let mut children: HashMap<Option<PaintKey>, Vec<PaintKey>> = HashMap::new();
    for (&key, &parent) in &parents {
        let parent =
            parent.filter(|candidate| *candidate != key && parents.contains_key(candidate));
        children.entry(parent).or_default().push(key);
    }
    for siblings in children.values_mut() {
        siblings.sort_unstable();
    }

    let mut layer_rank = HashMap::new();
    let mut pending = vec![(None, 0u8)];
    let mut next_layer = 0usize;
    while let Some((context, stage)) = pending.pop() {
        match stage {
            0 => {
                if let Some(key) = context {
                    layer_rank.insert(Some(key), next_layer);
                    next_layer += 1;
                }
                pending.push((context, 1));
                if let Some(siblings) = children.get(&context) {
                    for &child in siblings.iter().rev().filter(|key| key.z_index < 0) {
                        pending.push((Some(child), 0));
                    }
                }
            }
            1 => {
                if context.is_none() {
                    layer_rank.insert(None, next_layer);
                    next_layer += 1;
                }
                if let Some(siblings) = children.get(&context) {
                    for &child in siblings.iter().rev().filter(|key| key.z_index >= 0) {
                        pending.push((Some(child), 0));
                    }
                }
            }
            _ => unreachable!(),
        }
    }

    let mut dom_order = HashMap::new();
    let mut stack = vec![document.root()];
    while let Some(node) = stack.pop() {
        let index = dom_order.len();
        if dom_order.insert(node, index).is_some() {
            continue;
        }
        stack.extend(document.children(node).iter().rev().copied());
    }
    let mut regions = layout.click_regions.clone();
    regions.sort_by_key(|region| {
        (
            layer_rank.get(&region.paint_key).copied().unwrap_or(0),
            dom_order.get(&region.node).copied().unwrap_or(0),
        )
    });
    regions
}

impl PreparedDocument {
    fn input_scroll_starts(&self) -> std::collections::HashMap<usize, usize> {
        let mut starts = self.textarea_scroll_starts.clone();
        if let Some(editor) = self.editor.as_ref()
            && self.interaction.focused == Some(editor.node)
        {
            if editor.scroll_start > 0 {
                starts.insert(editor.node.index(), editor.scroll_start);
            } else {
                starts.remove(&editor.node.index());
            }
        }
        starts
    }

    fn current_scroll_offsets(&self) -> &std::collections::HashMap<usize, i32> {
        self.runtime
            .as_ref()
            .map_or(&self.scroll_offsets, |vm| vm.dom_scroll_offsets())
    }

    fn hit_target(&self, x: i32, y: i32) -> Option<op_dom::NodeId> {
        self.hit_regions
            .iter()
            .rfind(|region| {
                region.width > 0
                    && region.height > 0
                    && x >= region.x
                    && x < region.x.saturating_add(region.width)
                    && y >= region.y
                    && y < region.y.saturating_add(region.height)
                    && self.document.node(region.node).is_some()
                    && self
                        .computed_styles
                        .style_for(region.node)
                        .is_some_and(|style| {
                            style.pointer_events == PointerEvents::Auto
                                && style.visibility == op_css::Visibility::Visible
                        })
            })
            .map(|region| region.node)
    }

    /// Shared scalar caret mapping for clicks and captured mouse selection.
    /// Positions outside the control clamp naturally to its first/last row.
    fn text_caret_at(
        &self,
        target: op_dom::NodeId,
        x: i32,
        y: i32,
        regions: &[op_layout::ClickRegion],
    ) -> Option<(usize, String)> {
        let element = self.native_text_control(target, false)?;
        let attr = |name: &str| element.attributes.iter().find(|a| a.name == name);
        let kind = attr("type").map_or("text", |a| a.value.as_str());
        let editable = element.tag_name == "textarea"
            || (element.tag_name == "input"
                && matches!(kind, "text" | "search" | "tel" | "url" | "password"));
        if !editable {
            return None;
        }
        let region = regions
            .iter()
            .filter(|hit| hit.node == target && hit.width > 0 && hit.height > 0)
            .min_by_key(|hit| (hit.y, hit.x))?;
        let initial = if element.tag_name == "textarea" {
            self.document
                .children(target)
                .iter()
                .filter_map(|id| {
                    self.document.node(*id).and_then(|node| match &node.kind {
                        op_dom::NodeKind::Text(text) => Some(text.as_str()),
                        _ => None,
                    })
                })
                .collect::<String>()
        } else {
            String::new()
        };
        let value = attr("value")
            .map_or(initial.as_str(), |a| a.value.as_str())
            .to_owned();
        let size = self.computed_styles.style_for(target).map_or(16, |style| {
            style.font_size_px.round().clamp(8.0, 40.0) as i32
        });
        let mut measurer = text::Measurer::new();
        let scroll_start = if element.tag_name == "input" {
            self.editor
                .as_ref()
                .filter(|editor| editor.node == target)
                .map_or(0, |editor| editor.scroll_start)
        } else {
            0
        };
        let hidden_prefix = if scroll_start == 0 {
            0
        } else {
            let shown = if kind == "password" {
                "•".repeat(scroll_start.min(value.chars().count()))
            } else {
                value.chars().take(scroll_start).collect::<String>()
            };
            op_layout::TextMeasurer::measure(
                &mut measurer,
                &shown,
                size,
                op_layout::FontWeight::Normal,
                op_layout::FontStyle::Normal,
            )
            .width
        };
        let row_offset = if element.tag_name == "textarea" {
            self.editor
                .as_ref()
                .filter(|editor| editor.node == target && self.interaction.focused == Some(target))
                .map_or_else(
                    || {
                        self.textarea_scroll_starts
                            .get(&target.index())
                            .copied()
                            .unwrap_or(0)
                    },
                    |editor| editor.scroll_start,
                )
                .min(4096) as i32
                * size.saturating_add(4)
        } else {
            0
        };
        let measure = |prefix: &str, measurer: &mut text::Measurer| {
            op_layout::TextMeasurer::measure(
                measurer,
                prefix,
                size,
                op_layout::FontWeight::Normal,
                op_layout::FontStyle::Normal,
            )
            .width
        };
        let caret = if element.tag_name == "textarea" {
            let lines = op_layout::textarea_visual_lines(
                &value,
                region.width.saturating_sub(4),
                size,
                &mut measurer,
            );
            forms::wrapped_textarea_caret_at_point(
                &value,
                &lines,
                x.saturating_sub(region.x),
                y.saturating_sub(region.y).saturating_add(row_offset),
                size,
                |text| measure(text, &mut measurer),
            )
        } else {
            forms::caret_at_point(
                &value,
                x.saturating_sub(region.x).saturating_add(hidden_prefix),
                y.saturating_sub(region.y),
                size,
                kind == "password",
                |text| measure(text, &mut measurer),
            )
        };
        Some((caret, value))
    }

    fn textarea_scrollbar_for_hit(
        &self,
        hit: &op_layout::ClickRegion,
    ) -> Option<forms::TextareaScrollbar> {
        let element = self.document.element(hit.node)?;
        if element.tag_name != "textarea" {
            return None;
        }
        let size = self
            .computed_styles
            .style_for(hit.node)
            .map_or(16, |style| {
                style.font_size_px.round().clamp(8.0, 40.0) as i32
            });
        let original: String = self
            .document
            .children(hit.node)
            .iter()
            .filter_map(|id| self.document.node(*id))
            .filter_map(|node| match &node.kind {
                op_dom::NodeKind::Text(value) => Some(value.as_str()),
                _ => None,
            })
            .collect();
        let value = element
            .attributes
            .iter()
            .find(|a| a.name == "value")
            .map_or(original.as_str(), |a| a.value.as_str());
        let rows = op_layout::textarea_visual_lines(
            value,
            hit.width.saturating_sub(4),
            size,
            &mut text::Measurer::new(),
        );
        let visible = (hit.height.max(1) / size.saturating_add(4).max(1)).max(1) as usize;
        let start = self
            .editor
            .as_ref()
            .filter(|e| e.node == hit.node && self.interaction.focused == Some(hit.node))
            .map_or_else(
                || {
                    self.textarea_scroll_starts
                        .get(&hit.node.index())
                        .copied()
                        .unwrap_or(0)
                },
                |e| e.scroll_start,
            );
        forms::textarea_scrollbar(
            hit.x,
            hit.y,
            hit.width,
            hit.height,
            rows.len(),
            visible,
            start,
        )
    }

    /// Track clicks jump between visual rows, without firing DOM click.
    fn click_textarea_scrollbar_at(&mut self, x: i32, y: i32) -> bool {
        let Some(node) = self.hit_target(x, y) else {
            return false;
        };
        let Some(hit) = self.hit_regions.iter().find(|hit| {
            hit.node == node
                && x >= hit.x
                && x < hit.x.saturating_add(hit.width)
                && y >= hit.y
                && y < hit.y.saturating_add(hit.height)
        }) else {
            return false;
        };
        let Some(scrollbar) = self.textarea_scrollbar_for_hit(hit) else {
            return false;
        };
        if x < scrollbar.x
            || x >= scrollbar.x + 7
            || y < scrollbar.y
            || y >= scrollbar.y + scrollbar.height
        {
            return false;
        }
        let next = scrollbar.row_at_track_click(y);
        if next == 0 {
            self.textarea_scroll_starts.remove(&node.index());
        } else {
            self.textarea_scroll_starts.insert(node.index(), next);
        }
        if self.interaction.focused == Some(node)
            && let Some(editor) = self.editor.as_mut().filter(|editor| editor.node == node)
        {
            editor.scroll_start = next;
            editor.manual_scroll_caret = Some(editor.caret);
        }
        true
    }

    /// Wheel scrolling of a textarea under the pointer is independent of the
    /// caret. Return false at its edges to chain to normal page/CSS scrolling.
    fn scroll_textarea_at(&mut self, x: i32, y: i32, delta_y: i32) -> bool {
        let Some(node) = self.hit_target(x, y) else {
            return false;
        };
        let Some(element) = self.document.element(node) else {
            return false;
        };
        if element.tag_name != "textarea" {
            return false;
        }
        let Some(hit) = self.hit_regions.iter().find(|hit| {
            hit.node == node
                && x >= hit.x
                && x < hit.x.saturating_add(hit.width)
                && y >= hit.y
                && y < hit.y.saturating_add(hit.height)
        }) else {
            return false;
        };
        let size = self.computed_styles.style_for(node).map_or(16, |style| {
            style.font_size_px.round().clamp(8.0, 40.0) as i32
        });
        let line_height = size.saturating_add(4).max(1);
        let visible_rows = (hit.height.max(1) / line_height).max(1) as usize;
        let initial = self
            .document
            .children(node)
            .iter()
            .filter_map(|child| self.document.node(*child))
            .filter_map(|child| match &child.kind {
                op_dom::NodeKind::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect::<String>();
        let value = element
            .attributes
            .iter()
            .find(|attr| attr.name == "value")
            .map_or(initial.as_str(), |attr| attr.value.as_str());
        let rows = op_layout::textarea_visual_lines(
            value,
            hit.width.saturating_sub(4),
            size,
            &mut text::Measurer::new(),
        );
        let focused = self.interaction.focused == Some(node);
        let current = self
            .editor
            .as_ref()
            .filter(|editor| focused && editor.node == node)
            .map_or_else(
                || {
                    self.textarea_scroll_starts
                        .get(&node.index())
                        .copied()
                        .unwrap_or(0)
                },
                |editor| editor.scroll_start,
            );
        let Some(next) =
            forms::textarea_wheel_row(current, rows.len(), visible_rows, delta_y, line_height)
        else {
            return false;
        };
        if next == 0 {
            self.textarea_scroll_starts.remove(&node.index());
        } else {
            self.textarea_scroll_starts.insert(node.index(), next);
        }
        if focused && let Some(editor) = self.editor.as_mut().filter(|editor| editor.node == node) {
            editor.scroll_start = next;
            editor.manual_scroll_caret = Some(editor.caret);
        }
        true
    }

    fn has_visible_style(&self, node: op_dom::NodeId) -> bool {
        self.computed_styles.style_for(node).is_some_and(|style| {
            style.display != op_css::Display::None
                && style.visibility == op_css::Visibility::Visible
        })
    }

    /// A focused control can become hidden or detached before the next
    /// native action. Author display rules can also reveal an HTML hidden box.
    fn native_text_control(
        &self,
        node: op_dom::NodeId,
        writing: bool,
    ) -> Option<&op_dom::ElementData> {
        let element = self.document.element(node)?;
        let attr = |name: &str| element.attributes.iter().find(|a| a.name == name);
        if submission::disabled(&self.document, node) || (writing && attr("readonly").is_some()) {
            return None;
        }
        let kind = attr("type").map_or("text", |a| a.value.as_str());
        if element.tag_name != "textarea"
            && (element.tag_name != "input"
                || !matches!(
                    kind,
                    "text" | "search" | "email" | "url" | "tel" | "password" | "number"
                ))
        {
            return None;
        }
        let mut current = node;
        while current != self.document.root() {
            if !self.has_visible_style(current) {
                return None;
            }
            let parent = self.document.node(current)?.parent?;
            if self
                .document
                .element(parent)
                .is_some_and(|el| el.tag_name == "details")
                && !self.document.rendered_children(parent).contains(&current)
            {
                return None;
            }
            current = parent;
        }
        Some(element)
    }

    /// Read the current native/JS form selection for a clipboard operation.
    /// Passwords never disclose their contents to the OS clipboard.
    fn clipboard_selection(&self, cut: bool) -> Option<String> {
        let focused = self.interaction.focused?;
        let element = self.native_text_control(focused, cut)?;
        let attr = |name: &str| element.attributes.iter().find(|a| a.name == name);
        if element.tag_name == "input"
            && attr("type").is_some_and(|a| a.value.eq_ignore_ascii_case("password"))
        {
            return None;
        }
        let initial = if element.tag_name == "textarea" {
            self.document
                .children(focused)
                .iter()
                .filter_map(|id| {
                    self.document.node(*id).and_then(|child| match &child.kind {
                        op_dom::NodeKind::Text(text) => Some(text.as_str()),
                        _ => None,
                    })
                })
                .collect::<String>()
        } else {
            String::new()
        };
        let value = attr("value").map_or(initial.as_str(), |a| a.value.as_str());
        let mut editor = self
            .editor
            .as_ref()
            .filter(|e| e.node == focused)
            .cloned()
            .unwrap_or_else(|| forms::TextEditor::new(focused, value));
        if let Some((start, end, direction)) = self
            .runtime
            .as_ref()
            .and_then(|vm| vm.dom_control_selection(focused.index()))
        {
            editor.set_utf16_selection(value, start, end, direction == 2);
        }
        editor.selected_text(value)
    }

    /// Native paste uses LF internally; single-line inputs strip line breaks.
    fn normalize_clipboard_paste(&self, clipboard: &str) -> Option<String> {
        let focused = self.interaction.focused?;
        let element = self.native_text_control(focused, true)?;
        let tag = element.tag_name.as_str();
        let normalized = clipboard.replace("\r\n", "\n").replace('\r', "\n");
        let normalized = if tag == "input" {
            normalized.replace('\n', "")
        } else {
            normalized
        };
        let normalized = normalized.replace('\0', "");
        (!normalized.is_empty()).then_some(normalized)
    }

    /// Tab order: positive tabindex first (ascending), then natural focusables
    /// and tabindex=0 in connected DOM order. Negative values are skipped.
    fn keyboard_focus_order(&self) -> Vec<op_dom::NodeId> {
        choices::tab_stops(&self.document, self.keyboard_candidates())
    }

    fn keyboard_candidates(&self) -> Vec<op_dom::NodeId> {
        let mut ordered = Vec::new();
        let mut stack = vec![self.document.root()];
        let mut visited = 0usize;
        while let Some(node) = stack.pop() {
            visited += 1;
            if visited > 16_384 {
                break;
            }
            if let Some(element) = self.document.element(node) {
                if !self.has_visible_style(node) {
                    continue;
                }
                let attribute = |key: &str| element.attributes.iter().find(|a| a.name == key);
                let disabled = attribute("disabled").is_some()
                    || (matches!(
                        element.tag_name.as_str(),
                        "input" | "button" | "select" | "textarea"
                    ) && submission::disabled(&self.document, node));
                let hidden_input = element.tag_name == "input"
                    && attribute("type").is_some_and(|a| a.value.eq_ignore_ascii_case("hidden"));
                if !disabled && !hidden_input {
                    let natural = matches!(
                        element.tag_name.as_str(),
                        "button" | "input" | "select" | "textarea"
                    ) || (element.tag_name == "summary"
                        && self.document.summary_owner(node).is_some())
                        || (matches!(element.tag_name.as_str(), "a" | "area")
                            && attribute("href").is_some());
                    let explicit =
                        attribute("tabindex").and_then(|a| a.value.trim().parse::<i32>().ok());
                    if let Some(tabindex) = explicit.or_else(|| natural.then_some(0))
                        && tabindex >= 0
                    {
                        ordered.push((tabindex, ordered.len(), node));
                    }
                }
            }
            stack.extend(self.document.rendered_children(node).iter().rev().copied());
        }
        ordered.sort_by_key(|&(tabindex, order, _)| {
            (if tabindex > 0 { 0 } else { 1 }, tabindex, order)
        });
        ordered.into_iter().map(|(_, _, node)| node).collect()
    }

    fn layout_for_focus(&self, width: i32, height: i32) -> op_layout::LayoutTree {
        layout_document_with_form_scrolling(
            &self.document,
            width,
            height,
            (&self.images.elements, &self.images.backgrounds),
            &self.images.generated,
            (
                &self.computed_styles,
                self.current_scroll_offsets(),
                &self.scroll_left_offsets,
                &self.input_scroll_starts(),
            ),
            &mut text::Measurer::new(),
        )
    }

    /// Scroll scrollable ancestors from innermost outward using unclipped
    /// glyph/block bounds; clipped hit rectangles cannot locate offscreen Tab targets.
    fn reveal_nested_focus(
        &mut self,
        node: op_dom::NodeId,
        width: i32,
        height: i32,
    ) -> Option<(i32, i32)> {
        let mut ancestors = Vec::new();
        let mut parent = self.document.node(node)?.parent;
        while let Some(id) = parent {
            if ancestors.len() >= 128 {
                break;
            }
            ancestors.push(id);
            parent = self.document.node(id).and_then(|n| n.parent);
        }
        for ancestor in ancestors {
            let layout = self.layout_for_focus(width, height);
            let Some(container) = layout.scroll_containers.iter().find(|c| c.node == ancestor)
            else {
                continue;
            };
            let Some(target) = layout
                .focus_regions
                .iter()
                .find(|r| r.node == node && r.width > 0 && r.height > 0)
            else {
                continue;
            };
            let visible = container
                .clip
                .map_or(container.rect, |clip| container.rect.intersect(clip));
            let delta_y = if target.y < visible.y {
                target.y.saturating_sub(visible.y)
            } else if target.y.saturating_add(target.height)
                > visible.y.saturating_add(visible.height)
            {
                target
                    .y
                    .saturating_add(target.height)
                    .saturating_sub(visible.y.saturating_add(visible.height))
            } else {
                0
            };
            let next_y = container
                .scroll_top
                .saturating_add(delta_y)
                .clamp(0, container.max_scroll_top);
            if next_y != container.scroll_top {
                if let Some(vm) = self.runtime.as_mut() {
                    vm.set_dom_scroll_top(ancestor.index(), next_y);
                    vm.take_scroll_dirty();
                } else {
                    self.scroll_offsets.insert(ancestor.index(), next_y);
                }
            }
            let delta_x = if target.x < visible.x {
                target.x.saturating_sub(visible.x)
            } else if target.x.saturating_add(target.width)
                > visible.x.saturating_add(visible.width)
            {
                target
                    .x
                    .saturating_add(target.width)
                    .saturating_sub(visible.x.saturating_add(visible.width))
            } else {
                0
            };
            let next_x = container
                .scroll_left
                .saturating_add(delta_x)
                .clamp(0, container.max_scroll_left);
            if next_x != container.scroll_left {
                self.scroll_left_offsets.insert(ancestor.index(), next_x);
            }
        }
        let layout = self.layout_for_focus(width, height);
        layout
            .focus_regions
            .iter()
            .find(|r| r.node == node && r.height > 0)
            .map(|r| (r.y, r.y.saturating_add(r.height)))
    }

    /// Rebuild author matching and inline styles against the mutated real
    /// DOM, retaining originally loaded linked CSS and color profiles.
    fn refresh_styles(&mut self) {
        self.style_collection = collect_author_styles_with_linked_at_viewport_with_state(
            &self.document,
            &self.linked_stylesheet_texts,
            self.style_viewport.0,
            self.style_viewport.1,
            &self.interaction,
        );
        styles::apply_color_profiles(
            &self.color_profiles,
            &self.document,
            self.style_viewport,
            &mut self.style_collection.styles,
        );
        self.computed_styles = compute_styles(&self.document, &self.style_collection.styles);
    }

    fn finish_gc_checkpoint(&mut self, checkpoint: Option<scripts::GcCheckpointPhases>) {
        let resources_started = Instant::now();
        self.prune_native_resources();
        if let Some(checkpoint) = checkpoint {
            let phases = HostGcCheckpointPhases {
                js: checkpoint.js,
                native: checkpoint.native,
                metadata: checkpoint.metadata,
                resources: resources_started.elapsed(),
            };
            self.gc_checkpoint
                .record(checkpoint.started.elapsed(), phases);
        }
    }

    fn prune_native_resources(&mut self) {
        let document = &self.document;
        self.linked_stylesheet_texts
            .retain(|id, _| document.node(*id).is_some());
        self.stylesheet_addresses
            .retain(|id, _| document.node(*id).is_some());
        self.color_profiles
            .retain(|profile| document.node(profile.sheet).is_some());
        self.images
            .elements
            .retain(|id, _| document.node(*id).is_some());
        self.images
            .backgrounds
            .retain(|id, _| document.node(*id).is_some());
        self.images
            .generated
            .content
            .retain(|(id, _, _), _| document.node(*id).is_some());
        self.images
            .generated
            .masks
            .retain(|(id, _), _| document.node(*id).is_some());
        for target in [
            &mut self.interaction.hovered,
            &mut self.interaction.active,
            &mut self.interaction.focused,
        ] {
            if target.is_some_and(|id| document.node(id).is_none()) {
                *target = None;
            }
        }
        if self.interaction.focused.is_none() {
            self.interaction.focus_visible = false;
        }
        self.scroll_offsets
            .retain(|id, _| document.node_id(*id).is_some());
        self.scroll_left_offsets
            .retain(|id, _| document.node_id(*id).is_some());
        self.textarea_scroll_starts.retain(|id, _| {
            document.node_id(*id).is_some_and(|node| {
                document
                    .element(node)
                    .is_some_and(|element| element.tag_name == "textarea")
            })
        });
    }

    fn render(&mut self, width: i32, height: i32) -> RenderedPage {
        if let Some(runtime) = self.runtime.as_mut()
            && runtime.take_canvas_dirty()
        {
            for frame in runtime.canvas_frames() {
                let Some(id) = self.document.node_id(frame.node) else {
                    continue;
                };
                if !self
                    .document
                    .element(id)
                    .is_some_and(|element| element.tag_name == "canvas")
                {
                    continue;
                }
                if let Ok(image) = op_image::RasterImage::from_premultiplied_bgra(
                    frame.width,
                    frame.height,
                    frame.pixels,
                ) {
                    self.images.elements.insert(id, std::sync::Arc::new(image));
                }
            }
        }
        // Script calls to Element.focus()/blur() already dispatched their DOM
        // events in the VM; synchronize CSS :focus and the native indicator
        // once at the host paint boundary, without firing the events twice.
        if let Some(requested) = self
            .runtime
            .as_mut()
            .and_then(op_js::JsRuntime::take_programmatic_focus_change)
        {
            let focused = requested
                .and_then(|node| self.document.node_id(node))
                .filter(|node| self.document.element(*node).is_some());
            if focused != self.interaction.focused {
                self.interaction.focused = focused;
                if focused.is_none() {
                    self.interaction.focus_visible = false;
                }
                self.refresh_styles();
            }
        }
        // Programmatic selection changes must reach the native editor before
        // the next key, paint or caret movement.
        if let Some(focused) = self.interaction.focused
            && let Some((start, end, direction)) = self
                .runtime
                .as_ref()
                .and_then(|vm| vm.dom_control_selection(focused.index()))
            && let Some(element) = self.document.element(focused)
        {
            let tag = element.tag_name.as_str();
            let initial = if tag == "textarea" {
                self.document
                    .children(focused)
                    .iter()
                    .filter_map(|id| {
                        self.document.node(*id).and_then(|node| match &node.kind {
                            op_dom::NodeKind::Text(text) => Some(text.as_str()),
                            _ => None,
                        })
                    })
                    .collect::<String>()
            } else {
                String::new()
            };
            let value = element
                .attributes
                .iter()
                .find(|a| a.name == "value")
                .map_or(initial.as_str(), |a| a.value.as_str());
            let editor = self
                .editor
                .get_or_insert_with(|| forms::TextEditor::new(focused, value));
            if editor.node != focused {
                *editor = forms::TextEditor::new(focused, value);
            }
            editor.observe_value(value);
            editor.set_utf16_selection(value, start, end, direction == 2);
        }
        if self.style_viewport != (width, height) {
            self.style_viewport = (width, height);
            self.refresh_styles();
        }
        let mut input_starts = self.input_scroll_starts();
        let mut layout = layout_document_with_form_scrolling(
            &self.document,
            width,
            height,
            (&self.images.elements, &self.images.backgrounds),
            &self.images.generated,
            (
                &self.computed_styles,
                self.current_scroll_offsets(),
                &self.scroll_left_offsets,
                &input_starts,
            ),
            &mut text::Measurer::new(),
        );
        // The first layout establishes the actual CSS-sized control box.
        // Reflow only when the focused input/textarea viewport must move.
        if let Some(editor) = self.editor.as_mut()
            && self.interaction.focused == Some(editor.node)
            && let Some(element) = self.document.element(editor.node)
            && matches!(element.tag_name.as_str(), "input" | "textarea")
            && let Some(hit) = layout
                .click_regions
                .iter()
                .find(|hit| hit.node == editor.node && hit.width > 0)
        {
            let initial: String = if element.tag_name == "textarea" {
                self.document
                    .children(editor.node)
                    .iter()
                    .filter_map(|child| {
                        self.document
                            .node(*child)
                            .and_then(|child| match &child.kind {
                                op_dom::NodeKind::Text(value) => Some(value.as_str()),
                                _ => None,
                            })
                    })
                    .collect()
            } else {
                String::new()
            };
            let value = element
                .attributes
                .iter()
                .find(|attr| attr.name == "value")
                .map_or(initial.as_str(), |attr| attr.value.as_str());
            let masked = element
                .attributes
                .iter()
                .any(|a| a.name == "type" && a.value == "password");
            let size = self
                .computed_styles
                .style_for(editor.node)
                .map_or(16, |s| s.font_size_px.round().max(1.0) as i32);
            let mut measurer = text::Measurer::new();
            let next = if element.tag_name == "textarea" {
                let rows = op_layout::textarea_visual_lines(
                    value,
                    hit.width.saturating_sub(4),
                    size,
                    &mut measurer,
                );
                let visible = (hit.height.max(1) / size.saturating_add(4).max(1)).max(1) as usize;
                let max_start = rows.len().saturating_sub(visible);
                if editor.manual_scroll_caret == Some(editor.caret) {
                    editor.scroll_start.min(max_start)
                } else {
                    editor.manual_scroll_caret = None;
                    forms::reveal_textarea_row(
                        &rows,
                        editor.caret,
                        editor.scroll_start,
                        hit.height,
                        size,
                    )
                }
            } else {
                forms::reveal_input_caret(
                    value,
                    editor.caret,
                    editor.scroll_start,
                    hit.width.saturating_sub(4),
                    masked,
                    |text| {
                        op_layout::TextMeasurer::measure(
                            &mut measurer,
                            text,
                            size,
                            op_layout::FontWeight::Normal,
                            op_layout::FontStyle::Normal,
                        )
                        .width
                    },
                )
            };
            if element.tag_name == "textarea" {
                if next == 0 {
                    self.textarea_scroll_starts.remove(&editor.node.index());
                } else {
                    self.textarea_scroll_starts
                        .insert(editor.node.index(), next);
                }
            }
            if editor.scroll_start != next {
                editor.scroll_start = next;
                if next == 0 {
                    input_starts.remove(&editor.node.index());
                } else {
                    input_starts.insert(editor.node.index(), next);
                }
                layout = layout_document_with_form_scrolling(
                    &self.document,
                    width,
                    height,
                    (&self.images.elements, &self.images.backgrounds),
                    &self.images.generated,
                    (
                        &self.computed_styles,
                        self.current_scroll_offsets(),
                        &self.scroll_left_offsets,
                        &input_starts,
                    ),
                    &mut text::Measurer::new(),
                );
            }
        }
        self.hit_regions = order_native_hit_regions(&layout, &self.document);
        let scroll_limits: std::collections::HashMap<usize, i32> = layout
            .scroll_containers
            .iter()
            .map(|region| (region.node.index(), region.max_scroll_top))
            .collect();
        if let Some(vm) = self.runtime.as_mut() {
            vm.sync_dom_scroll_limits(scroll_limits);
        } else {
            self.scroll_offsets.retain(|node, top| {
                *top = (*top).clamp(0, scroll_limits.get(node).copied().unwrap_or(0));
                *top > 0
            });
        }
        let horizontal_limits: std::collections::HashMap<usize, i32> = layout
            .scroll_containers
            .iter()
            .map(|r| (r.node.index(), r.max_scroll_left))
            .collect();
        self.scroll_left_offsets.retain(|node, left| {
            *left = (*left).clamp(0, horizontal_limits.get(node).copied().unwrap_or(0));
            *left > 0
        });
        let mut display_list = build_display_list(&layout, height);
        // Retained DOM form controls share the native glyph geometry. Draw an
        // unmistakable field outline and a focus caret; the actual text is
        // painted by original op_layout/op_paint, not a Windows EDIT control.
        let mut control_rects = std::collections::HashMap::new();
        for hit in &self.hit_regions {
            let Some(element) = self.document.element(hit.node) else {
                continue;
            };
            if !matches!(element.tag_name.as_str(), "input" | "textarea")
                || element.is_checkable()
                || hit.width <= 0
                || hit.height <= 0
            {
                continue;
            }
            let entry = control_rects.entry(hit.node).or_insert((
                hit.x,
                hit.y,
                hit.x.saturating_add(hit.width),
                hit.y.saturating_add(hit.height),
            ));
            entry.0 = entry.0.min(hit.x);
            entry.1 = entry.1.min(hit.y);
            entry.2 = entry.2.max(hit.x.saturating_add(hit.width));
            entry.3 = entry.3.max(hit.y.saturating_add(hit.height));
        }
        for (node, (left, top, right, bottom)) in control_rects {
            let width = right.saturating_sub(left);
            let height = bottom.saturating_sub(top);
            let border = Color {
                r: 125,
                g: 129,
                b: 141,
            };
            for (x, y, w, h) in [
                (left, top, width, 1),
                (left, bottom - 1, width, 1),
                (left, top, 1, height),
                (right - 1, top, 1, height),
            ] {
                display_list.commands.push(PaintCommand::FillRect {
                    x,
                    y,
                    width: w,
                    height: h,
                    color: border,
                });
            }
            if self.interaction.focused != Some(node) {
                continue;
            }
            let Some(element) = self.document.element(node) else {
                continue;
            };
            let initial = if element.tag_name == "textarea" {
                self.document
                    .children(node)
                    .iter()
                    .filter_map(|id| {
                        self.document.node(*id).and_then(|child| match &child.kind {
                            op_dom::NodeKind::Text(text) => Some(text.as_str()),
                            _ => None,
                        })
                    })
                    .collect::<String>()
            } else {
                String::new()
            };
            let raw = element
                .attributes
                .iter()
                .find(|a| a.name == "value")
                .map_or(initial.as_str(), |a| a.value.as_str());
            let position = self
                .editor
                .as_ref()
                .filter(|e| e.node == node)
                .map_or(raw.chars().count(), |e| e.caret);
            let size = self
                .computed_styles
                .style_for(node)
                .map_or(16, |s| s.font_size_px.round().clamp(8.0, 40.0) as i32);
            let visual = (element.tag_name == "textarea").then(|| {
                op_layout::textarea_visual_lines(
                    raw,
                    width.saturating_sub(4),
                    size,
                    &mut text::Measurer::new(),
                )
            });
            let (shown, row) = if let Some(lines) = visual.as_ref() {
                let row = forms::textarea_caret_row(lines, position);
                let start = lines[row].start;
                (
                    raw.chars()
                        .skip(start)
                        .take(position.saturating_sub(start))
                        .collect::<String>(),
                    row,
                )
            } else {
                let prefix = raw.chars().take(position).collect::<String>();
                let last_line = prefix.rsplit('\n').next().unwrap_or("");
                let row = prefix.chars().filter(|ch| *ch == '\n').count();
                let shown = if element
                    .attributes
                    .iter()
                    .any(|a| a.name == "type" && a.value == "password")
                {
                    "•".repeat(last_line.chars().count())
                } else {
                    last_line.to_owned()
                };
                (shown, row)
            };
            let scroll_start = self
                .editor
                .as_ref()
                .filter(|editor| editor.node == node)
                .map_or(0, |editor| editor.scroll_start);
            let row_offset = if element.tag_name == "textarea" {
                (scroll_start.min(4096) as i32).saturating_mul(size.saturating_add(4))
            } else {
                0
            };
            let hidden = if element.tag_name == "input" && scroll_start > 0 {
                let prefix = if element
                    .attributes
                    .iter()
                    .any(|a| a.name == "type" && a.value == "password")
                {
                    "•".repeat(scroll_start.min(raw.chars().count()))
                } else {
                    raw.chars().take(scroll_start).collect::<String>()
                };
                op_layout::TextMeasurer::measure(
                    &mut text::Measurer::new(),
                    &prefix,
                    size,
                    op_layout::FontWeight::Normal,
                    op_layout::FontStyle::Normal,
                )
                .width
            } else {
                0
            };
            if let Some(editor) = self.editor.as_ref().filter(|editor| editor.node == node)
                && editor.caret != editor.anchor
            {
                let masked = element
                    .attributes
                    .iter()
                    .any(|a| a.name == "type" && a.value == "password");
                let mut measurer = text::Measurer::new();
                let clip = op_layout::ClipRect {
                    x: left.saturating_add(1),
                    y: top,
                    width: width.saturating_sub(2).max(0),
                    height,
                };
                let mut measure = |text: &str| {
                    op_layout::TextMeasurer::measure(
                        &mut measurer,
                        text,
                        size,
                        op_layout::FontWeight::Normal,
                        op_layout::FontStyle::Normal,
                    )
                    .width
                };
                let fragments = if let Some(lines) = visual.as_ref() {
                    forms::wrapped_textarea_selection_fragments(
                        raw,
                        lines,
                        editor.caret,
                        editor.anchor,
                        size,
                        &mut measure,
                    )
                } else {
                    forms::selection_fragments(
                        raw,
                        editor.caret,
                        editor.anchor,
                        size,
                        masked,
                        &mut measure,
                    )
                };
                for fragment in fragments {
                    let x = left.saturating_add(fragment.x).saturating_sub(hidden);
                    let y = top.saturating_add(fragment.y).saturating_sub(row_offset);
                    // The selected glyphs are repainted over the highlight;
                    // otherwise a solid FillRect would hide the text entirely.
                    for command in [
                        PaintCommand::FillRect {
                            x,
                            y,
                            width: fragment.width,
                            height: fragment.height,
                            color: Color {
                                r: 26,
                                g: 95,
                                b: 225,
                            },
                        },
                        PaintCommand::Text {
                            x,
                            y,
                            text: fragment.text,
                            font_size: size,
                            bold: false,
                            italic: false,
                            underline: false,
                            line_through: false,
                            letter_spacing: 0,
                            word_spacing: 0,
                            color: Color::WHITE,
                            links: Vec::new(),
                        },
                    ] {
                        display_list.commands.push(PaintCommand::Clipped {
                            rect: clip,
                            command: Box::new(command),
                        });
                    }
                }
                continue;
            }
            let width_to_caret = op_layout::TextMeasurer::measure(
                &mut text::Measurer::new(),
                &shown,
                size,
                op_layout::FontWeight::Normal,
                op_layout::FontStyle::Normal,
            )
            .width;
            let caret_x = left
                .saturating_add(width_to_caret)
                .saturating_sub(hidden)
                .clamp(left + 1, right - 2);
            let caret_y = top
                .saturating_add((row as i32).saturating_mul(size + 4))
                .saturating_sub(row_offset);
            if caret_y >= top && caret_y < bottom {
                display_list.commands.push(PaintCommand::FillRect {
                    x: caret_x,
                    y: caret_y,
                    width: 2,
                    height: size.min(bottom.saturating_sub(caret_y)).max(1),
                    color: Color {
                        r: 26,
                        g: 95,
                        b: 225,
                    },
                });
            }
        }
        // Scrollbar overlay comes after text and selection so neither can
        // paint over its native thumb. Coordinates are document pixels.
        for hit in &self.hit_regions {
            if let Some(scrollbar) = self.textarea_scrollbar_for_hit(hit) {
                display_list.commands.push(PaintCommand::FillRect {
                    x: scrollbar.x,
                    y: scrollbar.y,
                    width: 7,
                    height: scrollbar.height,
                    color: Color {
                        r: 225,
                        g: 230,
                        b: 237,
                    },
                });
                display_list.commands.push(PaintCommand::FillRect {
                    x: scrollbar.x + 1,
                    y: scrollbar.thumb_y,
                    width: 5,
                    height: scrollbar.thumb_height,
                    color: Color {
                        r: 110,
                        g: 119,
                        b: 135,
                    },
                });
            }
        }
        // Author :focus-visible styles also apply via the computed cascade.
        // Provide a native fallback indicator even on pages with no CSS.
        if self.interaction.focus_visible
            && let Some(focused) = self.interaction.focused
            && let Some(region) = self
                .hit_regions
                .iter()
                .find(|r| r.node == focused && r.width > 3 && r.height > 3)
        {
            let x = region.x;
            let y = region.y;
            let width = region.width;
            let height = region.height;
            let ring = Color {
                r: 22,
                g: 105,
                b: 235,
            };
            for (x, y, width, height) in [
                (x, y, width, 2),
                (x, y.saturating_add(height - 2), width, 2),
                (x, y, 2, height),
                (x.saturating_add(width - 2), y, 2, height),
            ] {
                display_list.commands.push(PaintCommand::FillRect {
                    x,
                    y,
                    width,
                    height,
                    color: ring,
                });
            }
        }
        submission::validation::paint(self, &mut display_list.commands, width);
        RenderedPage {
            address: self.address.clone(),
            mime_type: self.mime_type.clone(),
            display_list,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ScrollbarDrag {
    node: usize,
    grab_offset: i32,
}

#[derive(Debug)]
pub struct Engine {
    state: EngineState,
    network: NetworkContext,
    navigation: NavigationState,
    document_address: Option<String>,
    active_document: Option<PreparedDocument>,
    scrollbar_drag: Option<ScrollbarDrag>,
    last_click_default_prevented: bool,
    last_keydown_default_prevented: bool,
    suppress_text_input: bool,
    pending_focus_bounds: Option<(i32, i32)>,
    network_completion_send: mpsc::Sender<NetworkCompletion>,
    network_completion_recv: mpsc::Receiver<NetworkCompletion>,
    generation: u64,
    network_active: usize,
}

impl Engine {
    pub fn new() -> Self {
        let (network_completion_send, network_completion_recv) = mpsc::channel();
        Self {
            network_completion_send,
            network_completion_recv,
            generation: 0,
            network_active: 0,
            state: EngineState::Created,
            network: NetworkContext::default(),
            navigation: NavigationState::default(),
            document_address: None,
            active_document: None,
            scrollbar_drag: None,
            last_click_default_prevented: false,
            last_keydown_default_prevented: false,
            suppress_text_input: false,
            pending_focus_bounds: None,
        }
    }

    pub fn start(&mut self) {
        self.state = EngineState::Running;
    }

    pub fn state(&self) -> EngineState {
        self.state
    }

    pub fn navigation(&self) -> &NavigationState {
        &self.navigation
    }

    pub fn request_filter(&self) -> &op_net::RequestFilter {
        self.network.request_filter()
    }

    pub fn request_filter_mut(&mut self) -> &mut op_net::RequestFilter {
        self.network.request_filter_mut()
    }

    /// First HTML head title in the current DOM. Preserve markup changes but
    /// bound the text handed to native tabs and exclude body / SVG titles.
    pub fn active_title(&self) -> Option<String> {
        let doc = &self.active_document.as_ref()?.document;
        let child = |parent, name: &str| {
            doc.children(parent)
                .iter()
                .copied()
                .find(|&id| doc.element(id).is_some_and(|e| e.tag_name == name))
        };
        let html = child(doc.root(), "html").unwrap_or(doc.root());
        let head = child(html, "head").unwrap_or(html);
        let title = child(head, "title")?;
        let mut result = String::new();
        let mut space = false;
        for &id in doc.children(title) {
            if let Some(op_dom::NodeKind::Text(text)) = doc.node(id).map(|n| &n.kind) {
                for c in text.chars() {
                    if result.len() >= 1024 {
                        break;
                    }
                    if c.is_control() || c.is_ascii_whitespace() {
                        space = !result.is_empty();
                    } else {
                        if space {
                            result.push(' ');
                        }
                        result.push(c);
                        space = false;
                    }
                }
            }
        }
        (!result.is_empty()).then_some(result)
    }

    /// Observed on the final document response, before any resource loads.
    pub fn active_response_timing(&self) -> Option<op_net::HttpResponseTiming> {
        self.active_document.as_ref()?.response_timing
    }

    pub fn active_script_report(&self) -> Option<ScriptReport> {
        Some(self.active_document.as_ref()?.scripts)
    }

    /// Bounded parser and initial JS diagnostics, reset on navigation.
    pub fn active_script_diagnostics(&self) -> Option<&[String]> {
        Some(&self.active_document.as_ref()?.script_diagnostics)
    }

    /// Native DOM arena occupancy, including detached nodes. This is separate
    /// from JS wrappers and VM-side DOM metadata collected by the JS GC.
    pub fn active_document_node_slots(&self) -> Option<usize> {
        Some(self.active_document.as_ref()?.document.reserved_slots())
    }

    /// Read-only and bounded census of connected DOM content.
    /// No page text or attributes are returned.
    pub fn active_dom_content_diagnostics(&self) -> Option<DomContentDiagnostics> {
        let page = self.active_document.as_ref()?;
        Some(document_content_diagnostics(
            &page.document,
            &page.computed_styles,
        ))
    }

    pub fn active_document_gc_telemetry(&self) -> Option<op_dom::DomGcTelemetry> {
        Some(self.active_document.as_ref()?.document.gc_telemetry())
    }

    /// Full browser-owned JS/native GC checkpoints, including page resource pruning.
    /// Parser-internal checkpoints are not included in this per-page counter.
    pub fn active_host_gc_checkpoint_telemetry(&self) -> Option<HostGcCheckpointTelemetry> {
        Some(self.active_document.as_ref()?.gc_checkpoint)
    }

    /// Snapshot of browser-owned JS GC counters and arena occupancy.
    pub fn active_script_gc_telemetry(&self) -> Option<op_js::JsGcTelemetry> {
        Some(
            self.active_document
                .as_ref()?
                .runtime
                .as_ref()?
                .gc_telemetry(),
        )
    }

    /// Conservative, read-only G1 reachability report for an idle page VM.
    /// No objects or environments are freed by this diagnostic.
    pub fn active_script_heap_reachability(
        &self,
    ) -> Option<Result<op_js::JsHeapReachability, op_js::JsError>> {
        let runtime = self.active_document.as_ref()?.runtime.as_ref()?;
        Some(runtime.trace_heap_reachability())
    }

    /// Bounded diagnostics for exceptions thrown by event listeners.
    /// Listener exceptions do not count as top-level script failures.
    pub fn active_event_listener_errors(&self) -> Option<&[String]> {
        Some(
            self.active_document
                .as_ref()?
                .runtime
                .as_ref()?
                .event_listener_errors(),
        )
    }

    pub fn active_styles(&self) -> Option<&StyleMap> {
        Some(&self.active_document.as_ref()?.style_collection.styles)
    }

    pub fn active_style_errors(&self) -> Option<&[StyleError]> {
        Some(&self.active_document.as_ref()?.style_collection.errors)
    }

    pub fn active_computed_styles(&self) -> Option<&ComputedStyleMap> {
        Some(&self.active_document.as_ref()?.computed_styles)
    }

    /// Effective resource base for an active external style/link source node.
    pub fn active_stylesheet_address(&self, style_node: op_dom::NodeId) -> Option<&str> {
        self.active_document
            .as_ref()?
            .stylesheet_addresses
            .get(&style_node)
            .map(String::as_str)
    }

    pub fn render_html(
        &self,
        html: &str,
        viewport_width: i32,
        viewport_height: i32,
    ) -> DisplayList {
        let (document, _script_report, _runtime, _diagnostics) =
            scripts::parse_and_execute(html, None, None, None);
        let style_collection =
            collect_author_styles_at_viewport(&document, viewport_width, viewport_height);
        let computed_styles = compute_styles(&document, &style_collection.styles);
        let layout = layout_document_with_computed_styles_and_viewport_metrics(
            &document,
            viewport_width,
            viewport_height,
            &ImageResources::new(),
            &computed_styles,
            &mut text::Measurer::new(),
        );
        build_display_list(&layout, viewport_height)
    }

    pub fn render_source(
        &self,
        source: &str,
        viewport_width: i32,
        viewport_height: i32,
    ) -> Result<RenderedPage, LoadError> {
        Ok(self
            .prepare_source(source, viewport_width, viewport_height)?
            .render(viewport_width, viewport_height))
    }

    /// Initialize an in-memory page and an empty navigation history for startup.
    pub fn set_html_page(&mut self, html: &str, width: i32, height: i32) -> DisplayList {
        let (document, script_report, runtime, diagnostics) =
            scripts::parse_and_execute(html, None, None, None);
        let style_collection = collect_author_styles_at_viewport(&document, width, height);
        let computed_styles = compute_styles(&document, &style_collection.styles);
        let images = images::load_embedded(&self.network, &document, &computed_styles);
        let mut prepared = PreparedDocument {
            response_timing: None,
            invalid_field: None,
            select_menu: None,
            address: String::new(),
            mime_type: "text/html".into(),
            document,
            images,
            style_collection,
            style_viewport: (width, height),
            interaction: StyleInteractionState::default(),
            editor: None,
            textarea_scroll_starts: std::collections::HashMap::new(),
            text_drag: None,
            hit_regions: Vec::new(),
            computed_styles,
            stylesheet_addresses: std::collections::HashMap::new(),
            linked_stylesheet_texts: std::collections::HashMap::new(),
            color_profiles: Vec::new(),
            scripts: script_report,
            runtime,
            script_diagnostics: diagnostics,
            gc_checkpoint: HostGcCheckpointTelemetry::default(),
            scroll_offsets: std::collections::HashMap::new(),
            scroll_left_offsets: std::collections::HashMap::new(),
        };
        let page = prepared.render(width, height);
        self.generation = self.generation.wrapping_add(1);
        self.network_active = 0;
        self.active_document = Some(prepared);
        self.scrollbar_drag = None;
        self.suppress_text_input = false;
        self.last_keydown_default_prevented = false;
        self.document_address = None;
        self.navigation = NavigationState::default();
        page.display_list
    }

    /// Start a mouse-captured drag only when the pointer hits a native
    /// scrollbar thumb. Coordinates are document pixels, as for click_at.
    pub fn start_scrollbar_drag_at(&mut self, x: i32, y: i32, width: i32, height: i32) -> bool {
        self.scrollbar_drag = None;
        let Some(prepared) = self.active_document.as_ref() else {
            return false;
        };
        let layout = layout_document_with_axis_scrolling(
            &prepared.document,
            width,
            height,
            (&prepared.images.elements, &prepared.images.backgrounds),
            &prepared.images.generated,
            (
                &prepared.computed_styles,
                prepared.current_scroll_offsets(),
                &prepared.scroll_left_offsets,
            ),
            &mut text::Measurer::new(),
        );
        self.scrollbar_drag = layout
            .scroll_containers
            .iter()
            .filter_map(|region| {
                region
                    .thumb_grab_offset(x, y)
                    .map(|grab_offset| (region, grab_offset))
            })
            .min_by_key(|(region, _)| i64::from(region.rect.width) * i64::from(region.rect.height))
            .map(|(region, grab_offset)| ScrollbarDrag {
                node: region.node.index(),
                grab_offset,
            });
        self.scrollbar_drag.is_some()
    }

    /// Move the captured thumb. Cursor may be outside the track/window;
    /// the original layout mapping clamps it to the page's scroll range.
    pub fn move_scrollbar_drag_to(
        &mut self,
        pointer_y: i32,
        width: i32,
        height: i32,
    ) -> Option<RenderedPage> {
        let drag = self.scrollbar_drag?;
        let prepared = self.active_document.as_mut()?;
        let layout = layout_document_with_axis_scrolling(
            &prepared.document,
            width,
            height,
            (&prepared.images.elements, &prepared.images.backgrounds),
            &prepared.images.generated,
            (
                &prepared.computed_styles,
                prepared.current_scroll_offsets(),
                &prepared.scroll_left_offsets,
            ),
            &mut text::Measurer::new(),
        );
        let region = layout
            .scroll_containers
            .iter()
            .find(|region| region.node.index() == drag.node)?;
        let next = region.scroll_top_for_thumb_drag(pointer_y, drag.grab_offset)?;
        if next == region.scroll_top {
            return None;
        }
        if let Some(vm) = prepared.runtime.as_mut() {
            vm.set_dom_scroll_top(drag.node, next);
            vm.take_scroll_dirty();
        } else if next == 0 {
            prepared.scroll_offsets.remove(&drag.node);
        } else {
            prepared.scroll_offsets.insert(drag.node, next);
        }
        Some(prepared.render(width, height))
    }

    pub fn end_scrollbar_drag(&mut self) {
        self.scrollbar_drag = None;
    }

    /// Bounds of the last keyboard-focused item for the OS document viewport.
    /// Consumed once so unrelated paints do not unexpectedly scroll the page.
    pub fn take_focus_scroll_bounds(&mut self) -> Option<(i32, i32)> {
        self.pending_focus_bounds.take()
    }

    /// Advance the native keyboard focus through the page's connected DOM.
    pub fn focus_next(&mut self, backwards: bool, width: i32, height: i32) -> Option<RenderedPage> {
        let page = self.active_document.as_mut()?;
        let order = page.keyboard_focus_order();
        if order.is_empty() {
            return None;
        }
        let next = if let Some(index) = order
            .iter()
            .position(|&id| Some(id) == page.interaction.focused)
        {
            order[(index + if backwards { order.len() - 1 } else { 1 }) % order.len()]
        } else if backwards {
            *order.last()?
        } else {
            order[0]
        };
        choices::focus(page, next, true);
        self.pending_focus_bounds = page.reveal_nested_focus(next, width, height);
        Some(page.render(width, height))
    }

    /// Page-level scrolling must leave editing keys to the focused control.
    pub fn page_scroll_keys_available(&self) -> bool {
        !self.last_keydown_default_prevented
            && self.active_document.as_ref().is_some_and(|page| {
                page.interaction
                    .focused
                    .and_then(|id| page.document.element(id))
                    .is_none_or(|el| {
                        !matches!(
                            el.tag_name.as_str(),
                            "input" | "textarea" | "select" | "button" | "summary"
                        )
                    })
            })
    }

    /// Whether the last trusted keydown was canceled by page JavaScript.
    /// Native clipboard defaults must respect preventDefault().
    pub fn keyboard_default_prevented(&self) -> bool {
        self.last_keydown_default_prevented
    }

    /// A text selection that may be copied (or cut) to the OS clipboard.
    /// This never copies password fields, disabled controls or collapsed ranges.
    pub fn selected_clipboard_text(&self, cut: bool) -> Option<String> {
        self.active_document.as_ref()?.clipboard_selection(cut)
    }

    /// Delete only selected characters after the clipboard write succeeds.
    pub fn cut_selection(&mut self, width: i32, height: i32) -> Option<RenderedPage> {
        self.selected_clipboard_text(true)?;
        self.edit_focused(forms::Edit::DeleteSelection, width, height)
    }

    /// Insert Unicode from the OS clipboard into a focused editable control.
    /// HTML single-line fields remove line breaks; textarea retains LF rows.
    pub fn paste_clipboard_text(
        &mut self,
        clipboard: &str,
        width: i32,
        height: i32,
    ) -> Option<RenderedPage> {
        let text = self
            .active_document
            .as_ref()?
            .normalize_clipboard_paste(clipboard)?;
        self.edit_focused(forms::Edit::Insert(text), width, height)
    }

    /// WM_CHAR commits Unicode text after a cancelable DOM keydown. WM_CHAR is
    /// independent of keydown: it also covers keyboard layouts and dead keys.
    pub fn text_input(&mut self, text: &str, width: i32, height: i32) -> Option<RenderedPage> {
        if std::mem::take(&mut self.suppress_text_input) {
            return None;
        }
        if text.is_empty() || text.chars().any(char::is_control) {
            return None;
        }
        self.edit_focused(forms::Edit::Insert(text.to_owned()), width, height)
    }

    fn edit_focused(
        &mut self,
        action: forms::Edit,
        width: i32,
        height: i32,
    ) -> Option<RenderedPage> {
        let page = self.active_document.as_mut()?;
        let focused = page.interaction.focused?;
        let element = page.native_text_control(focused, true)?;
        let tag = element.tag_name.clone();
        let initial = if tag == "textarea" {
            page.document
                .children(focused)
                .iter()
                .filter_map(|id| {
                    page.document.node(*id).and_then(|node| match &node.kind {
                        op_dom::NodeKind::Text(text) => Some(text.as_str()),
                        _ => None,
                    })
                })
                .collect::<String>()
        } else {
            String::new()
        };
        let value = element
            .attributes
            .iter()
            .find(|a| a.name == "value")
            .map_or(initial.as_str(), |a| a.value.as_str())
            .to_owned();
        let saved = page.editor.clone();
        let editor = page
            .editor
            .get_or_insert_with(|| forms::TextEditor::new(focused, &value));
        if editor.node != focused {
            *editor = forms::TextEditor::new(focused, &value);
        }
        if let Some((start, end, direction)) = page
            .runtime
            .as_ref()
            .and_then(|vm| vm.dom_control_selection(focused.index()))
        {
            editor.set_utf16_selection(&value, start, end, direction == 2);
        }
        let (next, edited) = editor.edit(&value, action);
        let selection = editor.selection_utf16(&next);
        if edited {
            if let Some(vm) = page.runtime.as_mut() {
                let (cancel, mutation, checkpoint) =
                    scripts::dispatch_text_input_event(&mut page.document, vm, focused, true);
                page.scripts.mutations += mutation;
                page.finish_gc_checkpoint(checkpoint);
                if mutation > 0 {
                    page.refresh_styles();
                }
                if cancel || (mutation > 0 && page.native_text_control(focused, true).is_none()) {
                    page.editor = saved;
                    return Some(page.render(width, height));
                }
            }
            page.invalid_field = None;
            if let Some(element) = page.document.element_mut(focused) {
                if let Some(attr) = element.attributes.iter_mut().find(|a| a.name == "value") {
                    attr.value.clone_from(&next);
                } else {
                    element.attributes.push(op_dom::Attribute {
                        name: "value".into(),
                        value: next,
                    });
                }
            }
            if let Some(vm) = page.runtime.as_mut() {
                let attrs = page
                    .document
                    .element(focused)?
                    .attributes
                    .iter()
                    .map(|a| (a.name.clone(), a.value.clone()))
                    .collect();
                vm.sync_dom_attributes(focused.index(), attrs);
                vm.sync_native_control_selection(
                    focused.index(),
                    selection.0,
                    selection.1,
                    selection.2,
                );
                let (_, mutations, checkpoint) =
                    scripts::dispatch_text_input_event(&mut page.document, vm, focused, false);
                page.scripts.mutations += mutations;
                page.finish_gc_checkpoint(checkpoint);
                if mutations > 0 {
                    page.refresh_styles();
                }
            }
        } else if let Some(vm) = page.runtime.as_mut() {
            vm.sync_native_control_selection(
                focused.index(),
                selection.0,
                selection.1,
                selection.2,
            );
        }
        Some(page.render(width, height))
    }

    /// Native keyboard events are cancelable in the original JS DOM. Run
    /// listeners first; Tab and Enter only execute their defaults if allowed.
    pub fn keyboard_event(
        &mut self,
        input: op_js::NativeKeyboardInput<'_>,
        width: i32,
        height: i32,
    ) -> Result<Option<RenderedPage>, LoadError> {
        let mut changed = false;
        let mut canceled = false;
        if let Some(page) = self.active_document.as_mut() {
            let target = page.interaction.focused.or_else(|| {
                // An unfocused HTML document routes keyboard listeners through
                // body, rather than a stale/native non-element root handle.
                let mut stack = vec![page.document.root()];
                let mut visited = 0usize;
                while let Some(node) = stack.pop() {
                    visited += 1;
                    if visited > 8192 {
                        break;
                    }
                    if page
                        .document
                        .element(node)
                        .is_some_and(|el| el.tag_name == "body")
                    {
                        return Some(node);
                    }
                    stack.extend(page.document.children(node).iter().rev().copied());
                }
                None
            });
            if let Some(target) = target
                && let Some(vm) = page.runtime.as_mut()
            {
                let (prevented, mutations, checkpoint) =
                    scripts::dispatch_keyboard_event(&mut page.document, vm, target, input);
                canceled = prevented;
                changed = mutations > 0;
                page.scripts.mutations += mutations;
                page.finish_gc_checkpoint(checkpoint);
                if changed {
                    page.refresh_styles();
                }
            }
        }
        self.last_keydown_default_prevented = input.down && canceled;
        if input.down {
            self.suppress_text_input = canceled || input.ctrl;
        }
        if input.down
            && !canceled
            && !input.ctrl
            && let Some(page) = self.active_document.as_mut()
            && let Some(target) = page.interaction.focused
            && choices::is_choice(&page.document, target)
        {
            let next = match input.key {
                " " if !input.repeat => Some(target),
                "ArrowRight" | "ArrowDown" | "ArrowLeft" | "ArrowUp" => choices::arrow_target(
                    &page.document,
                    target,
                    page.keyboard_candidates(),
                    matches!(input.key, "ArrowLeft" | "ArrowUp"),
                ),
                "Enter" => return Ok(changed.then(|| page.render(width, height))),
                _ => None,
            };
            if let Some(next) = next {
                self.suppress_text_input = true;
                if next != target {
                    choices::focus(page, next, true);
                    self.pending_focus_bounds = page.reveal_nested_focus(next, width, height);
                }
                self.last_click_default_prevented = choices::activate(page, next);
                return Ok(Some(page.render(width, height)));
            }
        }
        if input.down
            && !canceled
            && !input.ctrl
            && let Some(page) = self.active_document.as_mut()
            && let Some(target) = page.interaction.focused
            && dropdown::key(page, target, input.key)
        {
            self.suppress_text_input = true;
            return Ok(Some(page.render(width, height)));
        }
        if input.down && !canceled {
            let edit = if input.ctrl {
                match (input.code, input.shift) {
                    ("KeyA", _) => Some(forms::Edit::SelectAll),
                    ("KeyZ", false) => Some(forms::Edit::Undo),
                    ("KeyZ", true) | ("KeyY", _) => Some(forms::Edit::Redo),
                    _ => None,
                }
            } else {
                match input.key {
                    "Backspace" => Some(forms::Edit::Backspace),
                    "Delete" => Some(forms::Edit::Delete),
                    "ArrowLeft" => Some(forms::Edit::Left { shift: input.shift }),
                    "ArrowRight" => Some(forms::Edit::Right { shift: input.shift }),
                    "Home" => Some(forms::Edit::Home { shift: input.shift }),
                    "End" => Some(forms::Edit::End { shift: input.shift }),
                    "Enter"
                        if self
                            .active_document
                            .as_ref()
                            .and_then(|page| {
                                page.interaction
                                    .focused
                                    .and_then(|id| page.document.element(id))
                            })
                            .is_some_and(|e| e.tag_name == "textarea") =>
                    {
                        Some(forms::Edit::Insert("\n".into()))
                    }
                    _ => None,
                }
            };
            if let Some(edit) = edit
                && let Some(frame) = self.edit_focused(edit, width, height)
            {
                return Ok(Some(frame));
            }
        }
        if input.down && !canceled && !input.ctrl {
            if input.key == "Tab" {
                return Ok(self.focus_next(input.shift, width, height).or_else(|| {
                    if changed {
                        self.active_document
                            .as_mut()
                            .map(|p| p.render(width, height))
                    } else {
                        None
                    }
                }));
            }
            if input.key == "Enter" {
                let activated = self.activate_focused(width, height)?;
                return Ok(activated.or_else(|| {
                    if changed {
                        self.active_document
                            .as_mut()
                            .map(|p| p.render(width, height))
                    } else {
                        None
                    }
                }));
            }
        }
        Ok(if changed {
            self.active_document
                .as_mut()
                .map(|page| page.render(width, height))
        } else {
            None
        })
    }

    /// Enter activates the focused link or control without synthesizing a
    /// pointer event. A cancelable trusted DOM click runs before navigation.
    pub fn activate_focused(
        &mut self,
        width: i32,
        height: i32,
    ) -> Result<Option<RenderedPage>, LoadError> {
        self.last_click_default_prevented = false;
        let Some(page) = self.active_document.as_mut() else {
            return Ok(None);
        };
        let Some(target) = page.interaction.focused else {
            return Ok(None);
        };
        if page.document.element(target).is_none() {
            return Ok(None);
        }
        if submission::control(&page.document, target)
            .is_some_and(|id| submission::disabled(&page.document, id))
        {
            return Ok(None);
        }
        if choices::is_choice(&page.document, target) {
            self.last_click_default_prevented = choices::activate(page, target);
            return Ok(Some(page.render(width, height)));
        }
        let implicit = submission::implicit_input(&page.document, target);
        let summary = details::summary(&page.document, target);
        let activation = submission::activation(&page.document, target, implicit);
        if implicit && activation.is_none() {
            return Ok(None);
        }
        let click_target = if implicit {
            activation.and_then(|a| a.submitter)
        } else {
            Some(target)
        };
        let (handled, canceled, mutations, checkpoint) =
            if let (Some(vm), Some(clicked)) = (page.runtime.as_mut(), click_target) {
                scripts::dispatch_click(&mut page.document, vm, clicked)
            } else {
                (false, false, 0, None)
            };
        self.last_click_default_prevented = canceled;
        page.finish_gc_checkpoint(checkpoint);
        page.scripts.mutations += mutations;
        if mutations > 0 {
            page.refresh_styles();
        }
        if !canceled && let Some(summary) = summary {
            details::activate(page, summary);
            return Ok(Some(page.render(width, height)));
        }
        if !canceled && let Some(action) = activation {
            return match action.dispatch(page)? {
                Some(submission) => self.submit_form(submission, width, height).map(Some),
                None => {
                    if let Some(id) = page.invalid_field {
                        self.pending_focus_bounds = page.reveal_nested_focus(id, width, height);
                    }
                    Ok(Some(page.render(width, height)))
                }
            };
        }
        // Read href from the actual DOM after listeners have run: handlers may
        // change or remove the link before its default action.
        let href = if !canceled {
            page.document.element(target).and_then(|e| {
                if e.tag_name == "a" || e.tag_name == "area" {
                    e.attributes
                        .iter()
                        .find(|attr| attr.name == "href")
                        .map(|attr| attr.value.clone())
                } else {
                    None
                }
            })
        } else {
            None
        };
        if let Some(href) = href {
            self.follow_link(&href, width, height).map(Some)
        } else if handled || canceled || mutations > 0 {
            Ok(self
                .active_document
                .as_mut()
                .map(|page| page.render(width, height)))
        } else {
            Ok(None)
        }
    }

    /// Pointer press uses the last rendered DOM hit map. Store the text
    /// anchor at mouse-down, without firing click handlers before mouse-up.
    pub fn press_at(&mut self, x: i32, y: i32, width: i32, height: i32) -> Option<RenderedPage> {
        let page = self.active_document.as_mut()?;
        let target = page.hit_target(x, y);
        page.text_drag = target.and_then(|node| {
            page.text_caret_at(node, x, y, &page.hit_regions)
                .map(|(anchor, _)| TextDrag {
                    node,
                    anchor,
                    start_x: x,
                    start_y: y,
                    active: false,
                })
        });
        if page.interaction.active == target && page.style_viewport == (width, height) {
            return None;
        }
        page.interaction.active = target;
        page.interaction.hovered = target;
        page.refresh_styles();
        Some(page.render(width, height))
    }

    /// Extend a field selection while Win32 holds mouse capture. The anchor
    /// remains fixed even when the pointer leaves the field or reverses direction.
    pub fn drag_text_selection_at(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Option<RenderedPage> {
        let page = self.active_document.as_mut()?;
        let drag = page.text_drag?;
        if !drag.active && x.abs_diff(drag.start_x) < 3 && y.abs_diff(drag.start_y) < 3 {
            return None;
        }
        let (caret, value) = page.text_caret_at(drag.node, x, y, &page.hit_regions)?;
        page.text_drag = Some(TextDrag {
            active: true,
            ..drag
        });
        let previous_focus = page.interaction.focused;
        let focus_changed = previous_focus != Some(drag.node) || page.interaction.focus_visible;
        page.interaction.focused = Some(drag.node);
        page.interaction.focus_visible = false;
        let focus_mutations = if previous_focus != Some(drag.node) {
            if let Some(runtime) = page.runtime.as_mut() {
                let (changes, checkpoint) = scripts::dispatch_focus_change(
                    &mut page.document,
                    runtime,
                    previous_focus,
                    Some(drag.node),
                );
                page.finish_gc_checkpoint(checkpoint);
                changes
            } else {
                0
            }
        } else {
            0
        };
        if page.document.node(drag.node).is_none() {
            page.text_drag = None;
            return None;
        }
        let editor = page
            .editor
            .get_or_insert_with(|| forms::TextEditor::new(drag.node, &value));
        if editor.node != drag.node {
            *editor = forms::TextEditor::new(drag.node, &value);
        }
        let anchor = drag.anchor.min(value.chars().count());
        let changed = editor.caret != caret || editor.anchor != anchor;
        editor.anchor = anchor;
        editor.caret = caret;
        let (start, end, backward) = editor.selection_utf16(&value);
        let script_changed = if let Some(vm) = page.runtime.as_mut() {
            let previous = vm.dom_control_selection(drag.node.index());
            vm.sync_native_control_selection(drag.node.index(), start, end, backward);
            previous.is_some_and(|(s, e, d)| s != start || e != end || (d == 2) != backward)
        } else {
            false
        };
        page.scripts.mutations += focus_mutations;
        if focus_changed || focus_mutations > 0 {
            page.refresh_styles();
        }
        (changed || script_changed || focus_changed || focus_mutations > 0)
            .then(|| page.render(width, height))
    }

    /// A completed drag is a selection, not a click or link navigation.
    /// Returning None means there was no drag and normal click handling applies.
    pub fn finish_text_drag_at(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Option<RenderedPage> {
        let dragged = self.active_document.as_ref()?.text_drag?.active;
        if !dragged {
            self.active_document.as_mut()?.text_drag = None;
            return None;
        }
        self.drag_text_selection_at(x, y, width, height);
        let page = self.active_document.as_mut()?;
        page.text_drag = None;
        page.interaction.active.take();
        page.refresh_styles();
        Some(page.render(width, height))
    }

    /// Cancel a pointer press when capture is lost or the release misses the page.
    pub fn release_press(&mut self, width: i32, height: i32) -> Option<RenderedPage> {
        let page = self.active_document.as_mut()?;
        page.text_drag = None;
        page.interaction.active.take()?;
        page.refresh_styles();
        Some(page.render(width, height))
    }
    /// Update :hover matching from the last committed native DOM hit map.
    /// No layout work occurs while the pointer stays over the same target.
    /// Coordinates are document pixels; negative values clear the state.
    pub fn hover_at(&mut self, x: i32, y: i32, width: i32, height: i32) -> Option<RenderedPage> {
        let prepared = self.active_document.as_mut()?;
        let target = prepared.hit_target(x, y);
        if prepared.interaction.hovered == target && prepared.style_viewport == (width, height) {
            return None;
        }
        prepared.interaction.hovered = target;
        prepared.refresh_styles();
        Some(prepared.render(width, height))
    }

    /// Dispatch a DOM click to the smallest live native block or inline hit region.
    /// Coordinates are document pixels (already adjusted for toolbar/scroll).
    pub fn click_at(&mut self, x: i32, y: i32, width: i32, height: i32) -> Option<RenderedPage> {
        self.try_click_at(x, y, width, height).ok().flatten()
    }

    /// The window uses the fallible entrypoint to present submission failures.
    pub fn try_click_at(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Result<Option<RenderedPage>, LoadError> {
        self.last_click_default_prevented = false;
        let Some(prepared) = self.active_document.as_mut() else {
            return Ok(None);
        };
        prepared.select_menu = None;
        let had_error = prepared.invalid_field.take().is_some();
        let was_pressed = prepared.interaction.active.take().is_some() || had_error;
        if was_pressed {
            prepared.refresh_styles();
        }
        if prepared.click_textarea_scrollbar_at(x, y) {
            return Ok(Some(prepared.render(width, height)));
        }
        let layout = layout_document_with_form_scrolling(
            &prepared.document,
            width,
            height,
            (&prepared.images.elements, &prepared.images.backgrounds),
            &prepared.images.generated,
            (
                &prepared.computed_styles,
                prepared.current_scroll_offsets(),
                &prepared.scroll_left_offsets,
                &prepared.input_scroll_starts(),
            ),
            &mut text::Measurer::new(),
        );
        // Scrollbars are native page chrome, not DOM click targets. Their
        // overlay takes precedence over a link or event handler underneath.
        if let Some((node, left)) = layout
            .scroll_containers
            .iter()
            .filter_map(|region| {
                region
                    .scroll_left_at_track_point(x, y)
                    .map(|left| (region, left))
            })
            .min_by_key(|(region, _)| i64::from(region.rect.width) * i64::from(region.rect.height))
            .map(|(region, left)| (region.node.index(), left))
        {
            if left == 0 {
                prepared.scroll_left_offsets.remove(&node);
            } else {
                prepared.scroll_left_offsets.insert(node, left);
            }
            return Ok(Some(prepared.render(width, height)));
        }
        if let Some((node, top)) = layout
            .scroll_containers
            .iter()
            .filter_map(|region| {
                region
                    .scroll_top_at_track_point(x, y)
                    .map(|top| (region, top))
            })
            .min_by_key(|(region, _)| i64::from(region.rect.width) * i64::from(region.rect.height))
            .map(|(region, top)| (region.node.index(), top))
        {
            if let Some(runtime) = prepared.runtime.as_mut() {
                runtime.set_dom_scroll_top(node, top);
                runtime.take_scroll_dirty();
            } else if top == 0 {
                prepared.scroll_offsets.remove(&node);
            } else {
                prepared.scroll_offsets.insert(node, top);
            }
            return Ok(Some(prepared.render(width, height)));
        }
        let target = order_native_hit_regions(&layout, &prepared.document)
            .into_iter()
            .rev()
            .find(|region| {
                region.width > 0
                    && region.height > 0
                    && x >= region.x
                    && x < region.x.saturating_add(region.width)
                    && y >= region.y
                    && y < region.y.saturating_add(region.height)
                    && prepared
                        .computed_styles
                        .style_for(region.node)
                        .is_some_and(|style| {
                            style.pointer_events == PointerEvents::Auto
                                && style.visibility == op_css::Visibility::Visible
                        })
            })
            .map(|region| region.node);
        let Some(target) = target else {
            if was_pressed {
                return Ok(Some(prepared.render(width, height)));
            }
            return Ok(None);
        };
        let control = submission::control(&prepared.document, target);
        if control.is_some_and(|id| submission::disabled(&prepared.document, id)) {
            self.last_click_default_prevented = true;
            return Ok(was_pressed.then(|| prepared.render(width, height)));
        }
        let summary = details::summary(&prepared.document, target);
        let focus_target = control.or(summary).unwrap_or(target);
        let focused = prepared.document.element(focus_target).and_then(|element| {
            let tag = element.tag_name.as_str();
            (summary.is_some()
                || matches!(tag, "input" | "button" | "select" | "textarea")
                || (tag == "a" && element.attributes.iter().any(|a| a.name == "href"))
                || element.attributes.iter().any(|a| a.name == "tabindex"))
            .then_some(focus_target)
        });
        let focus_changed = prepared.interaction.focused != focused
            || (focused.is_some() && prepared.interaction.focus_visible);
        let previous_focus = prepared.interaction.focused;
        prepared.interaction.focused = focused;
        prepared.interaction.focus_visible = false;
        // Mouse positioning is a native editing default. Commit the nearest
        // glyph boundary before focus/click handlers so JS sees the live caret.
        let mut caret_changed = false;
        if focused == Some(target)
            && let Some((caret, value)) =
                prepared.text_caret_at(target, x, y, &layout.click_regions)
        {
            let editor = prepared
                .editor
                .get_or_insert_with(|| forms::TextEditor::new(target, &value));
            if editor.node != target {
                *editor = forms::TextEditor::new(target, &value);
            }
            caret_changed = editor.caret != caret || editor.anchor != caret;
            editor.caret = caret;
            editor.anchor = caret;
            if let Some(vm) = prepared.runtime.as_mut() {
                let (start, _, _) = editor.selection_utf16(&value);
                let previous = vm.dom_control_selection(target.index());
                vm.sync_native_control_selection(target.index(), start, start, false);
                caret_changed |= previous.is_some_and(|(s, e, _)| s != start || e != start);
            }
        }
        let focus_mutations = if previous_focus != focused {
            if let Some(runtime) = prepared.runtime.as_mut() {
                let (changes, checkpoint) = scripts::dispatch_focus_change(
                    &mut prepared.document,
                    runtime,
                    previous_focus,
                    focused,
                );
                prepared.finish_gc_checkpoint(checkpoint);
                changes
            } else {
                0
            }
        } else {
            0
        };
        if focus_mutations > 0 {
            prepared.refresh_styles();
        }
        if choices::is_choice(&prepared.document, target) {
            prepared.scripts.mutations += focus_mutations;
            self.last_click_default_prevented = choices::activate(prepared, target);
            return Ok(Some(prepared.render(width, height)));
        }
        let activation = submission::activation(&prepared.document, target, false);
        let (handled, canceled, changes, checkpoint) =
            if let Some(runtime) = prepared.runtime.as_mut() {
                scripts::dispatch_click(&mut prepared.document, runtime, target)
            } else {
                (false, false, 0, None)
            };
        self.last_click_default_prevented = canceled;
        prepared.finish_gc_checkpoint(checkpoint);
        if !canceled && dropdown::open(prepared, target) {
            prepared.scripts.mutations += changes + focus_mutations;
            prepared.refresh_styles();
            return Ok(Some(prepared.render(width, height)));
        }
        if !canceled && let Some(choice) = choices::label_target(&prepared.document, target) {
            prepared.scripts.mutations += changes + focus_mutations;
            choices::focus(prepared, choice, false);
            if !dropdown::open(prepared, choice) {
                self.last_click_default_prevented = choices::activate(prepared, choice);
            }
            return Ok(Some(prepared.render(width, height)));
        }
        if !handled
            && activation.is_none()
            && summary.is_none()
            && changes == 0
            && focus_mutations == 0
            && !focus_changed
            && !caret_changed
            && !was_pressed
        {
            return Ok(None);
        }
        prepared.scripts.mutations += changes + focus_mutations;
        if changes > 0 || focus_changed {
            prepared.refresh_styles();
        }
        if !canceled && let Some(summary) = summary {
            details::activate(prepared, summary);
            return Ok(Some(prepared.render(width, height)));
        }
        if !canceled && let Some(action) = activation {
            // A submit button owns this activation even in malformed markup
            // with an enclosing link. Never run two navigation defaults.
            self.last_click_default_prevented = true;
            if let Some(submission) = action.dispatch(prepared)? {
                return self.submit_form(submission, width, height).map(Some);
            }
            if let Some(id) = prepared.invalid_field {
                self.pending_focus_bounds = prepared.reveal_nested_focus(id, width, height);
            }
        }
        Ok(Some(prepared.render(width, height)))
    }

    /// Wheel-driven nested element scrolling. The caller supplies document
    /// coordinates (the window already subtracts toolbar and page scroll).
    /// Return None when no scrollable element is under the cursor, so the
    /// native window can retain its existing document-scroll fallback.
    pub fn scroll_at(
        &mut self,
        x: i32,
        y: i32,
        delta_y: i32,
        width: i32,
        height: i32,
    ) -> Option<RenderedPage> {
        if delta_y == 0 {
            return None;
        }
        let prepared = self.active_document.as_mut()?;
        if prepared.scroll_textarea_at(x, y, delta_y) {
            return Some(prepared.render(width, height));
        }
        let layout = layout_document_with_axis_scrolling(
            &prepared.document,
            width,
            height,
            (&prepared.images.elements, &prepared.images.backgrounds),
            &prepared.images.generated,
            (
                &prepared.computed_styles,
                prepared.current_scroll_offsets(),
                &prepared.scroll_left_offsets,
            ),
            &mut text::Measurer::new(),
        );
        let region = layout
            .scroll_containers
            .iter()
            .filter(|region| {
                region.wheel_scrollable
                    && region.visible_at(x, y)
                    && region.max_scroll_top > 0
                    && region
                        .scroll_top
                        .saturating_add(delta_y)
                        .clamp(0, region.max_scroll_top)
                        != region.scroll_top
                    && region.rect.width > 0
                    && region.rect.height > 0
                    && x >= region.rect.x
                    && x < region.rect.x.saturating_add(region.rect.width)
                    && y >= region.rect.y
                    && y < region.rect.y.saturating_add(region.rect.height)
            })
            .min_by_key(|region| i64::from(region.rect.width) * i64::from(region.rect.height))?;
        let next = region
            .scroll_top
            .saturating_add(delta_y)
            .clamp(0, region.max_scroll_top);
        if next == region.scroll_top {
            return None;
        }
        if let Some(runtime) = prepared.runtime.as_mut() {
            runtime.set_dom_scroll_top(region.node.index(), next);
            runtime.take_scroll_dirty();
        } else {
            prepared.scroll_offsets.insert(region.node.index(), next);
        }
        Some(prepared.render(width, height))
    }

    /// WM_MOUSEHWHEEL/Shift+wheel scrolling. Horizontal ranges are layout-owned,
    /// independent of vertical scrollTop; nested containers chain at edges.
    pub fn scroll_horizontal_at(
        &mut self,
        x: i32,
        y: i32,
        delta_x: i32,
        width: i32,
        height: i32,
    ) -> Option<RenderedPage> {
        if delta_x == 0 {
            return None;
        }
        let prepared = self.active_document.as_mut()?;
        let layout = layout_document_with_axis_scrolling(
            &prepared.document,
            width,
            height,
            (&prepared.images.elements, &prepared.images.backgrounds),
            &prepared.images.generated,
            (
                &prepared.computed_styles,
                prepared.current_scroll_offsets(),
                &prepared.scroll_left_offsets,
            ),
            &mut text::Measurer::new(),
        );
        let region = layout
            .scroll_containers
            .iter()
            .filter(|region| {
                region.horizontal_scrollable
                    && region.visible_at(x, y)
                    && region.max_scroll_left > 0
                    && x >= region.rect.x
                    && x < region.rect.x.saturating_add(region.rect.width)
                    && y >= region.rect.y
                    && y < region.rect.y.saturating_add(region.rect.height)
                    && region
                        .scroll_left
                        .saturating_add(delta_x)
                        .clamp(0, region.max_scroll_left)
                        != region.scroll_left
            })
            .min_by_key(|region| i64::from(region.rect.width) * i64::from(region.rect.height))?;
        let next = region
            .scroll_left
            .saturating_add(delta_x)
            .clamp(0, region.max_scroll_left);
        let node = region.node.index();
        if next == 0 {
            prepared.scroll_left_offsets.remove(&node);
        } else {
            prepared.scroll_left_offsets.insert(node, next);
        }
        Some(prepared.render(width, height))
    }

    /// How long until the current page's earliest queued JavaScript task.
    /// No task from a previous navigation is retained.
    pub fn next_timer_wait(&self) -> Option<std::time::Duration> {
        let runtime = self.active_document.as_ref()?.runtime.as_ref()?;
        let timer_wait = runtime.next_timer_wait();
        if runtime.has_text_requests() {
            return Some(Duration::ZERO);
        }
        if self.network_active > 0 {
            return Some(
                timer_wait
                    .unwrap_or(NETWORK_COMPLETION_POLL)
                    .min(NETWORK_COMPLETION_POLL),
            );
        }
        timer_wait
    }

    fn dispatch_text_requests(&mut self) {
        let Some(prepared) = self.active_document.as_mut() else {
            return;
        };
        let Some(runtime) = prepared.runtime.as_mut() else {
            return;
        };
        let requests = runtime.take_text_requests();
        for request in requests {
            let base = prepared.address.clone();
            let source =
                resolve_script_source(&base, &request.url).map_err(|error| error.to_string());
            let send = self.network_completion_send.clone();
            let generation = self.generation;
            let id = request.id;
            let include_http_errors = request.include_http_errors;
            let headers = request.request_headers;
            let reject_redirect = request.reject_redirect;
            let source = match source {
                Ok(source) => source,
                Err(error) => {
                    let _ = send.send(NetworkCompletion {
                        generation,
                        id,
                        include_http_errors,
                        result: Err(error),
                    });
                    self.network_active += 1;
                    continue;
                }
            };
            if self.network_active >= MAX_PAGE_NETWORK_REQUESTS
                || ACTIVE_NETWORK_WORKERS
                    .try_update(Ordering::AcqRel, Ordering::Acquire, |active| {
                        (active < MAX_NETWORK_WORKERS).then_some(active + 1)
                    })
                    .is_err()
            {
                let _ = send.send(NetworkCompletion {
                    generation,
                    id,
                    include_http_errors,
                    result: Err("network worker budget exceeded".into()),
                });
                self.network_active += 1;
                continue;
            }
            self.network_active += 1;
            let network = self.network.clone();
            std::thread::spawn(move || {
                let result = network
                    .load_text_response_for_page_with_options(
                        &source,
                        &base,
                        NETWORK_TEXT_BYTES,
                        &headers,
                        reject_redirect,
                    )
                    .map_err(|error| error.to_string());
                let _ = send.send(NetworkCompletion {
                    generation,
                    id,
                    include_http_errors,
                    result,
                });
                ACTIVE_NETWORK_WORKERS.fetch_sub(1, Ordering::AcqRel);
            });
        }
    }

    /// Deliver bounded due timer callbacks on the page-owning engine thread.
    /// Returns a reflow only when a callback actually mutated the DOM.
    pub fn tick_timers(&mut self, width: i32, height: i32) -> Option<RenderedPage> {
        self.dispatch_text_requests();
        let mut network_failed = 0;
        {
            let prepared = self.active_document.as_mut()?;
            let runtime = prepared.runtime.as_mut()?;
            for _ in 0..32 {
                let Ok(completion) = self.network_completion_recv.try_recv() else {
                    break;
                };
                if completion.generation != self.generation {
                    continue;
                }
                self.network_active = self.network_active.saturating_sub(1);
                let result = completion.result.and_then(|response| {
                    if !completion.include_http_errors && !(200..300).contains(&response.status) {
                        Err(format!("server returned HTTP {}", response.status))
                    } else {
                        Ok(op_js::TextResponse {
                            text: response.text,
                            address: response.address,
                            status: response.status,
                            status_text: response.status_text,
                            headers: response.headers,
                            redirected: response.redirected,
                        })
                    }
                });
                network_failed +=
                    usize::from(runtime.complete_text_response_request(completion.id, result));
            }
        }
        let prepared = self.active_document.as_mut()?;
        let runtime = prepared.runtime.as_mut()?;
        let fired = runtime.run_due_timers(16);
        prepared.scripts.failed += fired.failed + network_failed;
        let changes = scripts::apply_dom_operations(&mut prepared.document, runtime);
        // Network/timer callbacks completed and native DOM mutations are
        // committed before the browser-owned automatic GC checkpoint.
        let checkpoint = scripts::collect_at_idle(&mut prepared.document, runtime, false);
        let scroll_changed = runtime.take_scroll_dirty();
        prepared.finish_gc_checkpoint(checkpoint);
        let canvas_changed = prepared
            .runtime
            .as_ref()
            .is_some_and(op_js::JsRuntime::canvas_is_dirty);
        if changes == 0 && !scroll_changed && !canvas_changed {
            return None;
        }
        if changes > 0 {
            prepared.scripts.mutations += changes;
            prepared.refresh_styles();
        }
        Some(prepared.render(width, height))
    }

    /// Rebuild only layout/paint from the current DOM and shared image pixels.
    pub fn reflow(&mut self, width: i32, height: i32) -> Option<RenderedPage> {
        Some(self.active_document.as_mut()?.render(width, height))
    }

    fn load_active(
        &mut self,
        source: &str,
        width: i32,
        height: i32,
    ) -> Result<RenderedPage, LoadError> {
        let prepared = self.prepare_source(source, width, height)?;
        Ok(self.activate_prepared(prepared, width, height))
    }

    fn activate_prepared(
        &mut self,
        mut prepared: PreparedDocument,
        width: i32,
        height: i32,
    ) -> RenderedPage {
        let page = prepared.render(width, height);
        self.generation = self.generation.wrapping_add(1);
        self.network_active = 0;
        self.active_document = Some(prepared);
        self.scrollbar_drag = None;
        self.suppress_text_input = false;
        self.last_keydown_default_prevented = false;
        self.document_address = Some(page.address.clone());
        page
    }

    fn submit_form(
        &mut self,
        submission: submission::Submission,
        width: i32,
        height: i32,
    ) -> Result<RenderedPage, LoadError> {
        let Some(body) = submission.body else {
            return self.navigate(&submission.url, width, height);
        };
        let document = self
            .document_address
            .as_deref()
            .ok_or_else(|| LoadError::Network("form without a document".into()))?;
        let origin = Instant::now();
        let wall_origin = SystemTime::now();
        let loaded = self.network.submit_form(document, &submission.url, &body)?;
        let prepared = self.prepare_loaded(loaded, origin, wall_origin, width, height);
        let page = self.activate_prepared(prepared, width, height);
        // History holds only the target. Back, forward and reload cannot replay a POST.
        self.commit_page(&submission.url, &page);
        Ok(page)
    }

    pub fn navigate(
        &mut self,
        source: &str,
        viewport_width: i32,
        viewport_height: i32,
    ) -> Result<RenderedPage, LoadError> {
        let page = self.load_active(source, viewport_width, viewport_height)?;
        self.commit_page(source, &page);
        Ok(page)
    }

    fn commit_page(&mut self, source: &str, page: &RenderedPage) {
        self.navigation.commit_navigation(NavigationEntry {
            request: source.to_owned(),
            address: page.address.clone(),
            mime_type: page.mime_type.clone(),
        });
    }

    /// Gate a native-painted link rectangle through the authoritative DOM hit
    /// target. A covered link or pointer-events:none anchor must not navigate.
    pub fn visible_link_at(&self, href: &str, x: i32, y: i32) -> bool {
        self.active_document.as_ref().is_some_and(|page| {
            let Some(mut node) = page.hit_target(x, y) else {
                return false;
            };
            let mut hops = 0usize;
            loop {
                if let Some(element) = page.document.element(node)
                    && element.tag_name == "a"
                    && element
                        .attributes
                        .iter()
                        .any(|attr| attr.name == "href" && attr.value == href)
                {
                    return true;
                }
                hops += 1;
                if hops > 2048 {
                    return false;
                }
                let Some(parent) = page.document.node(node).and_then(|item| item.parent) else {
                    return false;
                };
                node = parent;
            }
        })
    }

    /// When another element covers the link, dispatch its ordinary click.
    pub fn activate_link_at(
        &mut self,
        href: &str,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Result<Option<RenderedPage>, LoadError> {
        let is_visible_link = self.visible_link_at(href, x, y);
        // Dispatch the cancelable, bubbling trusted click before its default
        // link activation. Script mutations are retained on both branches.
        let clicked_page = self.try_click_at(x, y, width, height)?;
        if !is_visible_link || self.last_click_default_prevented {
            Ok(clicked_page)
        } else {
            self.follow_link(href, width, height).map(Some)
        }
    }

    pub fn follow_link(
        &mut self,
        href: &str,
        viewport_width: i32,
        viewport_height: i32,
    ) -> Result<RenderedPage, LoadError> {
        let source = resolve_link(self.document_address.as_deref(), href)?;
        self.navigate(&source, viewport_width, viewport_height)
    }

    pub fn go_back(
        &mut self,
        viewport_width: i32,
        viewport_height: i32,
    ) -> Result<Option<RenderedPage>, LoadError> {
        let Some((target_index, request)) = self.navigation.back_target() else {
            return Ok(None);
        };

        let page = self.load_active(&request, viewport_width, viewport_height)?;
        self.navigation.set_current_index(target_index);
        self.document_address = Some(page.address.clone());
        Ok(Some(page))
    }

    pub fn go_forward(
        &mut self,
        viewport_width: i32,
        viewport_height: i32,
    ) -> Result<Option<RenderedPage>, LoadError> {
        let Some((target_index, request)) = self.navigation.forward_target() else {
            return Ok(None);
        };

        let page = self.load_active(&request, viewport_width, viewport_height)?;
        self.navigation.set_current_index(target_index);
        self.document_address = Some(page.address.clone());
        Ok(Some(page))
    }

    pub fn reload(
        &mut self,
        viewport_width: i32,
        viewport_height: i32,
    ) -> Result<Option<RenderedPage>, LoadError> {
        let Some(request) = self.navigation.current_request() else {
            return Ok(None);
        };

        let page = self.load_active(&request, viewport_width, viewport_height)?;
        self.document_address = Some(page.address.clone());
        Ok(Some(page))
    }

    fn prepare_source(
        &self,
        source: &str,
        viewport_width: i32,
        viewport_height: i32,
    ) -> Result<PreparedDocument, LoadError> {
        let origin = Instant::now();
        let wall_origin = SystemTime::now();
        let loaded: LoadedDocument = self.network.load_document(source)?;
        Ok(self.prepare_loaded(loaded, origin, wall_origin, viewport_width, viewport_height))
    }

    fn prepare_loaded(
        &self,
        loaded: LoadedDocument,
        origin: Instant,
        wall_origin: SystemTime,
        viewport_width: i32,
        viewport_height: i32,
    ) -> PreparedDocument {
        let (document, script_report, runtime, diagnostics) = scripts::parse_and_execute(
            &loaded.text,
            Some(&self.network),
            Some(&loaded.address),
            Some(scripts::PageTiming {
                origin,
                wall_origin,
                response: loaded.http_timing,
            }),
        );
        let linked_stylesheets = styles::load(&self.network, &document, &loaded.address);
        let mut style_collection = collect_author_styles_with_linked_at_viewport(
            &document,
            &linked_stylesheets.texts,
            viewport_width,
            viewport_height,
        );
        let profiles = styles::load_color_profiles(
            &self.network,
            &document,
            &loaded.address,
            &linked_stylesheets,
        );
        styles::apply_color_profiles(
            &profiles,
            &document,
            (viewport_width, viewport_height),
            &mut style_collection.styles,
        );
        let computed_styles = compute_styles(&document, &style_collection.styles);
        let images = images::load(
            &self.network,
            &document,
            &loaded.address,
            &computed_styles,
            &linked_stylesheets.addresses,
        );
        PreparedDocument {
            response_timing: loaded.http_timing,
            invalid_field: None,
            select_menu: None,
            address: loaded.address,
            mime_type: loaded.mime_type,
            document,
            images,
            style_collection,
            style_viewport: (viewport_width, viewport_height),
            interaction: StyleInteractionState::default(),
            editor: None,
            textarea_scroll_starts: std::collections::HashMap::new(),
            text_drag: None,
            hit_regions: Vec::new(),
            computed_styles,
            stylesheet_addresses: linked_stylesheets.addresses,
            linked_stylesheet_texts: linked_stylesheets.texts,
            color_profiles: profiles,
            scripts: script_report,
            runtime,
            script_diagnostics: diagnostics,
            gc_checkpoint: HostGcCheckpointTelemetry::default(),
            scroll_offsets: std::collections::HashMap::new(),
            scroll_left_offsets: std::collections::HashMap::new(),
        }
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_paint::PaintCommand;

    #[test]
    fn active_title_uses_first_live_head_title_and_ignores_body_content() {
        let mut engine = Engine::new();
        assert_eq!(engine.active_title(), None);
        engine.set_html_page("<html><head><title id=t>One</title><title>Two</title></head><body><script>document.getElementById('t').textContent='  Первый   заголовок  ';</script></body></html>", 500, 300);
        assert_eq!(engine.active_title().as_deref(), Some("Первый заголовок"));
        engine.set_html_page(
            "<title>  H&amp;M\n   Store </title><body>Hi</body>",
            500,
            300,
        );
        assert_eq!(engine.active_title().as_deref(), Some("H&M Store"));
        engine.set_html_page("<body><svg><title>Icon</title></svg></body>", 500, 300);
        assert_eq!(engine.active_title(), None);
    }

    #[test]
    fn original_canvas_2d_rects_reach_native_image_paint_commands() {
        let mut engine = Engine::new();
        let paint = engine.set_html_page(
            r#"<body><canvas id='draw' width='4' height='2'></canvas>
               <script>
                 var ctx=document.getElementById('draw').getContext('2d');
                 ctx.fillStyle='#0000ff';
                 ctx.fillRect(0,0,4,2);
                 ctx.clearRect(1,0,1,1);
               </script></body>"#,
            320,
            240,
        );
        let found = paint
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::Image { image, .. } if image.width() == 4 && image.height() == 2 => {
                    Some(image)
                }
                _ => None,
            })
            .expect("canvas image must participate in native display list");
        assert_eq!(&found.pixels()[0..4], &[255, 0, 0, 255]);
        assert_eq!(&found.pixels()[4..8], &[0, 0, 0, 0]);
        assert_eq!(&found.pixels()[8..12], &[255, 0, 0, 255]);
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
    }

    #[test]
    fn canvas_timer_draw_triggers_new_native_frame_without_dom_mutations() {
        let mut engine = Engine::new();
        let initial = engine.set_html_page(
            r#"<body><canvas id='draw' width='3' height='2'></canvas>
               <script>
                 var ctx=document.getElementById('draw').getContext('2d');
                 setTimeout(function(){ctx.fillStyle='red';ctx.fillRect(0,0,3,2);},0);
               </script></body>"#,
            320,
            240,
        );
        let old = initial
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::Image { image, .. } if image.width() == 3 => Some(image),
                _ => None,
            })
            .expect("initial transparent canvas paint");
        assert_eq!(&old.pixels()[0..4], &[0, 0, 0, 0]);
        let updated = engine
            .tick_timers(320, 240)
            .expect("timer drawing must repaint");
        let new_pixels = updated
            .display_list
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::Image { image, .. } if image.width() == 3 => Some(image),
                _ => None,
            })
            .expect("updated canvas pixels");
        assert_eq!(&new_pixels.pixels()[0..4], &[0, 0, 255, 255]);
        assert!(engine.tick_timers(320, 240).is_none());
    }

    #[test]
    fn prevented_keydown_suppresses_the_corresponding_native_text_input() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><input id='q' value='До'>\
             <script>document.getElementById('q').addEventListener('keydown',function(e){\
             if(e.code==='KeyA'){e.preventDefault();}});</script></body>",
            500,
            330,
        );
        engine.focus_next(false, 500, 330).unwrap();
        engine
            .keyboard_event(
                op_js::NativeKeyboardInput {
                    key: "ф",
                    code: "KeyA",
                    down: true,
                    shift: false,
                    ctrl: false,
                    repeat: false,
                },
                500,
                330,
            )
            .unwrap();
        assert!(engine.text_input("ф", 500, 330).is_none());
        let node = engine
            .active_document
            .as_ref()
            .unwrap()
            .interaction
            .focused
            .unwrap();
        assert_eq!(
            engine
                .active_document
                .as_ref()
                .unwrap()
                .document
                .element(node)
                .unwrap()
                .attributes
                .iter()
                .find(|a| a.name == "value")
                .unwrap()
                .value,
            "До"
        );
    }

    #[test]
    fn mouse_click_places_input_caret_before_script_click_and_unicode_typing() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><input id='q' value='A😊B'><p id='out'>Idle</p><script>\
             var q=document.getElementById('q');\
             q.addEventListener('click',function(){document.getElementById('out').textContent=\
             'Caret:'+q.selectionStart+'|'+q.selectionEnd;});\
             q.addEventListener('input',function(){document.getElementById('out').textContent=q.value;});\
             </script></body>",
            640, 400,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let (left, top) = {
            let page = engine.active_document.as_ref().unwrap();
            let region = page
                .hit_regions
                .iter()
                .find(|r| {
                    page.document.element(r.node).is_some_and(|element| {
                        element
                            .attributes
                            .iter()
                            .any(|attr| attr.name == "id" && attr.value == "q")
                    })
                })
                .expect("hit");
            (region.x, region.y)
        };
        // A click at the left boundary must replace the earlier end-of-field
        // native caret, and the click listener must see the new UTF-16 offset.
        let frame = engine.click_at(left + 1, top + 3, 640, 400).unwrap();
        assert!(contains_text(&frame.display_list, "Caret:0|0"));
        let frame = engine.text_input("猫", 640, 400).unwrap();
        assert!(contains_text(&frame.display_list, "猫A😊B"));
    }

    #[test]
    fn textarea_scrollbar_track_click_jumps_without_dispatching_dom_click() {
        let mut engine = Engine::new();
        let frame = engine.set_html_page(
            "<body><textarea id='q' style='width:70px;height:40px'>AAA BBB CCC DDD EEE FFF GGG HHH III JJJ</textarea><p id='out'>Idle</p><script>document.getElementById('q').addEventListener('click',function(){document.getElementById('out').textContent='BAD';});</script></body>",
            640, 400,
        );
        let (node, x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let hit = page
                .hit_regions
                .iter()
                .find(|hit| {
                    page.document
                        .element(hit.node)
                        .is_some_and(|element| element.tag_name == "textarea")
                })
                .unwrap();
            let bar = page
                .textarea_scrollbar_for_hit(hit)
                .expect("overflow scrollbar");
            assert!(frame.commands.iter().any(|command| matches!(
                command, PaintCommand::FillRect { x, y, width: 7, .. }
                    if *x == bar.x && *y == bar.y
            )));
            (hit.node, bar.x + 2, bar.y + bar.height - 2)
        };
        let frame = engine
            .click_at(x, y, 640, 400)
            .expect("scrollbar click repaint");
        let page = engine.active_document.as_ref().unwrap();
        assert!(page.textarea_scroll_starts[&node.index()] > 0);
        assert_eq!(page.interaction.focused, None);
        assert!(contains_text(&frame.display_list, "Idle"));
        assert!(!contains_text(&frame.display_list, "BAD"));
    }

    #[test]
    fn textarea_wheel_scrolls_unfocused_field_and_chains_at_edges() {
        let mut engine = Engine::new();
        let markup = "<body><textarea id='q' style='width:70px;height:40px'>AAAA BBBB CCCC DDDD EEEE FFFF GGGG HHHH IIII JJJJ</textarea><p>After</p></body>";
        engine.set_html_page(markup, 640, 400);
        let (node, left, top, initial_count) = {
            let page = engine.active_document.as_ref().unwrap();
            let hit = page
                .hit_regions
                .iter()
                .find(|hit| {
                    page.document
                        .element(hit.node)
                        .is_some_and(|element| element.tag_name == "textarea")
                })
                .unwrap();
            let value = page
                .document
                .children(hit.node)
                .iter()
                .filter_map(|id| {
                    page.document.node(*id).and_then(|node| match &node.kind {
                        op_dom::NodeKind::Text(text) => Some(text.as_str()),
                        _ => None,
                    })
                })
                .collect::<String>();
            let rows = op_layout::textarea_visual_lines(
                &value,
                hit.width - 4,
                16,
                &mut text::Measurer::new(),
            );
            (hit.node, hit.x, hit.y, rows.len())
        };
        assert!(initial_count > 2);
        assert!(engine.scroll_at(left + 4, top + 4, 72, 640, 400).is_some());
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(page.interaction.focused, None);
        let scrolled = page.textarea_scroll_starts[&node.index()];
        assert!(scrolled > 0);
        assert!(page.hit_regions.iter().any(|hit| hit.node == node));
        let mut consumed = 1usize;
        for _ in 0..30 {
            if engine.scroll_at(left + 4, top + 4, 72, 640, 400).is_some() {
                consumed += 1;
            } else {
                break;
            }
        }
        assert!(consumed > 0);
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(
            page.textarea_scroll_starts[&node.index()],
            initial_count - 2
        );
        assert!(engine.scroll_at(left + 4, top + 4, 72, 640, 400).is_none());
        assert!(engine.scroll_at(left + 4, top + 4, -72, 640, 400).is_some());
    }

    #[test]
    fn textarea_wheel_does_not_move_focused_caret_until_keyboard_edit() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><textarea id='q' style='width:70px;height:40px'>AAA BBB CCC DDD EEE FFF GGG HHH III JJJ</textarea><script>var q=document.getElementById('q');q.focus();q.setSelectionRange(0,0);</script></body>",
            640, 400,
        );
        let (x, y, node) = {
            let page = engine.active_document.as_ref().unwrap();
            let editor = page.editor.as_ref().unwrap();
            assert_eq!(editor.caret, 0);
            let hit = page
                .hit_regions
                .iter()
                .find(|hit| hit.node == editor.node)
                .unwrap();
            (hit.x + 5, hit.y + 5, editor.node)
        };
        engine
            .scroll_at(x, y, 72, 640, 400)
            .expect("wheel over textarea");
        let page = engine.active_document.as_ref().unwrap();
        let editor = page.editor.as_ref().unwrap();
        assert_eq!(editor.node, node);
        assert_eq!(editor.caret, 0);
        assert_eq!(editor.anchor, 0);
        assert!(editor.scroll_start > 0);
        assert_eq!(editor.manual_scroll_caret, Some(0));
        let manual = editor.scroll_start;
        engine.hover_at(x, y, 640, 400);
        assert_eq!(
            engine
                .active_document
                .as_ref()
                .unwrap()
                .editor
                .as_ref()
                .unwrap()
                .scroll_start,
            manual,
        );
        engine
            .text_input("猫", 640, 400)
            .expect("typing reveals caret again");
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(page.editor.as_ref().unwrap().scroll_start, 0);
        assert_eq!(page.editor.as_ref().unwrap().manual_scroll_caret, None);
        assert_eq!(
            page.document
                .element(node)
                .unwrap()
                .attributes
                .iter()
                .find(|a| a.name == "value")
                .unwrap()
                .value,
            "猫AAA BBB CCC DDD EEE FFF GGG HHH III JJJ"
        );
    }

    #[test]
    fn textarea_soft_wrap_scroll_click_and_unicode_insert_keep_full_dom_value() {
        let value = "ABCDEFGH猫😊IJKLMNOPQRST";
        let mut engine = Engine::new();
        let html = format!(
            "<body><textarea id='q' style='width:55px;height:40px'>{value}</textarea><script>var q=document.getElementById('q');q.focus();q.setSelectionRange(22,22);</script></body>"
        );
        let _frame = engine.set_html_page(&html, 640, 380);
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let (node, x, y, start, rows) = {
            let page = engine.active_document.as_ref().unwrap();
            let editor = page.editor.as_ref().expect("textarea JS focus");
            let hit = page
                .hit_regions
                .iter()
                .find(|hit| hit.node == editor.node)
                .unwrap();
            let rows = op_layout::textarea_visual_lines(
                value,
                hit.width - 4,
                16,
                &mut text::Measurer::new(),
            );
            assert!(
                rows.len() > 3,
                "single logical line must wrap to visual rows"
            );
            assert!(
                editor.scroll_start > 0,
                "End caret should reveal last visual row"
            );
            assert_eq!(hit.width, 55);
            assert_eq!(hit.height, 40);
            (editor.node, hit.x + 1, hit.y + 2, editor.scroll_start, rows)
        };
        engine
            .click_at(x, y, 640, 380)
            .expect("click inside wrapped row");
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(page.editor.as_ref().unwrap().caret, rows[start].start);
        assert_eq!(page.editor.as_ref().unwrap().scroll_start, start);
        let frame = engine
            .text_input("Ж😊", 640, 380)
            .expect("edit wrapped line");
        let expected = format!(
            "{}Ж😊{}",
            value.chars().take(rows[start].start).collect::<String>(),
            value.chars().skip(rows[start].start).collect::<String>()
        );
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(
            page.document
                .element(node)
                .unwrap()
                .attributes
                .iter()
                .find(|attr| attr.name == "value")
                .unwrap()
                .value,
            expected
        );
        assert!(frame.display_list.commands.iter().any(|command| matches!(
            command, PaintCommand::Text { text, .. } if text.contains("Ж😊")
        )));
    }

    #[test]
    fn textarea_soft_wrap_selection_highlights_separate_visual_rows() {
        let mut engine = Engine::new();
        let frame = engine.set_html_page(
            "<body><textarea id='q' style='width:65px;height:80px'>AB猫😊EFGHIJKL</textarea><script>var q=document.getElementById('q');q.focus();q.setSelectionRange(1,10);</script></body>",
            640, 380,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let rows: Vec<(i32, String)> = frame
            .commands
            .iter()
            .filter_map(|cmd| {
                if let PaintCommand::Clipped { command, .. } = cmd
                    && let PaintCommand::Text { y, text, color, .. } = command.as_ref()
                    && *color == Color::WHITE
                {
                    return Some((*y, text.clone()));
                }
                None
            })
            .collect();
        assert!(
            rows.len() >= 2,
            "selected range must span multiple wrapped rows: {rows:?}"
        );
        assert!(rows.windows(2).all(|pair| pair[1].0 > pair[0].0));
        assert_eq!(
            rows.iter()
                .map(|(_, line)| line.as_str())
                .collect::<String>(),
            "B猫😊EFGHI"
        );
    }

    #[test]
    fn textarea_atomic_viewport_follows_caret_and_click_maps_to_scrolled_row() {
        let mut engine = Engine::new();
        let frame = engine.set_html_page(
            "<body><textarea id='q' rows='2' cols='12'>one\ntwo\nthree\nfour</textarea>             <script>var q=document.getElementById('q');q.focus();             q.setSelectionRange(18,18);</script></body>",
            640, 400,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let page = engine.active_document.as_ref().unwrap();
        let editor = page.editor.as_ref().expect("JS textarea focus");
        assert_eq!(editor.scroll_start, 2);
        assert!(contains_text(&frame, "four"));
        assert!(!contains_text(&frame, "one"));
        let (left, top, node, full) = {
            let region = page
                .hit_regions
                .iter()
                .find(|region| region.node == editor.node)
                .unwrap();
            let value = page
                .document
                .element(editor.node)
                .unwrap()
                .attributes
                .iter()
                .find(|attr| attr.name == "value");
            (
                region.x,
                region.y,
                editor.node,
                value.map(|a| a.value.clone()),
            )
        };
        assert_eq!(
            full.as_deref().unwrap_or("one\ntwo\nthree\nfour"),
            "one\ntwo\nthree\nfour"
        );
        engine
            .click_at(left + 1, top + 2, 640, 400)
            .expect("click row 3");
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(page.editor.as_ref().unwrap().caret, 8);
        assert_eq!(page.editor.as_ref().unwrap().scroll_start, 2);
        engine
            .text_input("猫😊", 640, 400)
            .expect("Unicode insertion");
        let page = engine.active_document.as_ref().unwrap();
        let value = page
            .document
            .element(node)
            .unwrap()
            .attributes
            .iter()
            .find(|attr| attr.name == "value")
            .unwrap()
            .value
            .as_str();
        assert_eq!(value, "one\ntwo\n猫😊three\nfour");
        assert_eq!(page.editor.as_ref().unwrap().scroll_start, 2);
    }

    #[test]
    fn mouse_click_uses_newline_row_when_placing_textarea_caret() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><textarea id='q'>ab\n😊Z</textarea><p id='out'>Idle</p><script>\
             var q=document.getElementById('q');\
             q.addEventListener('click',function(){document.getElementById('out').textContent=\
             'Caret:'+q.selectionStart;});\
             q.addEventListener('input',function(){document.getElementById('out').textContent=q.value;});\
             </script></body>",
            640, 400,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let (left, top) = {
            let page = engine.active_document.as_ref().unwrap();
            let region = page
                .hit_regions
                .iter()
                .find(|r| {
                    page.document.element(r.node).is_some_and(|element| {
                        element
                            .attributes
                            .iter()
                            .any(|attr| attr.name == "id" && attr.value == "q")
                    })
                })
                .expect("hit");
            (region.x, region.y)
        };
        let frame = engine.click_at(left + 1, top + 23, 640, 400).unwrap();
        assert!(contains_text(&frame.display_list, "Caret:3"));
        engine.text_input("猫", 640, 400).unwrap();
        // The provisional multiline painter splits runs between lines, so
        // check the authoritative DOM value rather than a single text primitive.
        let page = engine.active_document.as_ref().unwrap();
        let node = page.interaction.focused.unwrap();
        let value = page
            .document
            .element(node)
            .unwrap()
            .attributes
            .iter()
            .find(|attr| attr.name == "value")
            .unwrap();
        assert_eq!(value.value, "ab\n猫😊Z");
    }

    #[test]
    fn javascript_value_property_and_mouse_focused_typing_share_dom_field() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><input id='q' placeholder='Search'>\
             <p id='out'>Idle</p><script>\
             var q=document.getElementById('q');q.value='Тест';\
             document.getElementById('out').textContent='VM:'+q.value;\
             q.addEventListener('input',function(){document.getElementById('out').textContent='Typed:'+q.value;});\
             </script></body>",
            640, 400,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let (x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let region = page
                .hit_regions
                .iter()
                .find(|r| {
                    page.document.element(r.node).is_some_and(|e| {
                        e.attributes
                            .iter()
                            .any(|a| a.name == "id" && a.value == "q")
                    })
                })
                .expect("DOM input should be clickable");
            (region.x + region.width - 3, region.y + 5)
        };
        let _ = engine.click_at(x, y, 640, 400);
        let focused = engine
            .active_document
            .as_ref()
            .unwrap()
            .interaction
            .focused
            .unwrap();
        assert!(
            engine
                .active_document
                .as_ref()
                .unwrap()
                .document
                .element(focused)
                .unwrap()
                .attributes
                .iter()
                .any(|a| a.name == "id" && a.value == "q")
        );
        let frame = engine.text_input("ы", 640, 400).unwrap();
        assert!(contains_text(&frame.display_list, "Typed:Тесты"));
        assert!(frame.display_list.commands.iter().any(|c| matches!(c,
            PaintCommand::Text {text,..} if text.starts_with("Тесты"))));
    }

    #[test]
    fn native_text_field_edits_unicode_and_reflects_live_value_to_javascript() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><input id='query' value='Привет' style='font-size:17px'>\
             <p id='result'>Idle</p><script>\
             var q=document.getElementById('query');\
             q.addEventListener('input',function(){document.getElementById('result').textContent=q.value;});\
             </script></body>",
            640, 380,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        engine.focus_next(false, 640, 380).unwrap();
        let frame = engine.text_input(" мир😊", 640, 380).unwrap();
        assert!(contains_text(&frame.display_list, "Привет мир😊"));
        let node = engine
            .active_document
            .as_ref()
            .unwrap()
            .interaction
            .focused
            .unwrap();
        assert_eq!(
            engine
                .active_document
                .as_ref()
                .unwrap()
                .document
                .element(node)
                .unwrap()
                .attributes
                .iter()
                .find(|a| a.name == "value")
                .unwrap()
                .value,
            "Привет мир😊"
        );
        let input = |engine: &mut Engine, key, code, ctrl| {
            engine
                .keyboard_event(
                    op_js::NativeKeyboardInput {
                        key,
                        code,
                        down: true,
                        shift: false,
                        ctrl,
                        repeat: false,
                    },
                    640,
                    380,
                )
                .unwrap()
                .unwrap()
        };
        let frame = input(&mut engine, "Backspace", "Backspace", false);
        assert!(contains_text(&frame.display_list, "Привет мир"));
        input(&mut engine, "a", "KeyA", true);
        // Ctrl+A emits no WM_CHAR; the next ordinary keydown enables text.
        let _ = engine.keyboard_event(
            op_js::NativeKeyboardInput {
                key: "м",
                code: "KeyV",
                down: true,
                shift: false,
                ctrl: false,
                repeat: false,
            },
            640,
            380,
        );
        let frame = engine.text_input("Москва", 640, 380).unwrap();
        assert!(contains_text(&frame.display_list, "Москва"));
        assert!(!contains_text(&frame.display_list, "Привет мир"));
        assert!(
            frame.display_list.commands.iter().any(|command| matches!(
                command,
                PaintCommand::FillRect {
                    color: Color {
                        r: 26,
                        g: 95,
                        b: 225
                    },
                    ..
                }
            )),
            "focused text field should show a caret"
        );
    }

    #[test]
    fn javascript_utf16_selection_controls_native_replacement_and_live_caret() {
        let mut engine = Engine::new();
        let list = engine.set_html_page(
            "<body><input id='q' value='A😊B'><p id='out'>old</p><script>\
             var q=document.getElementById('q');q.focus();\
             q.setSelectionRange(1,3,'backward');\
             document.getElementById('out').textContent=\
             q.selectionStart+'|'+q.selectionEnd+'|'+q.selectionDirection;\
             q.addEventListener('input',function(){document.getElementById('out').textContent=\
             q.value+'|'+q.selectionStart+'|'+q.selectionEnd;});\
             </script></body>",
            600,
            380,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        assert!(contains_text(&list, "1|3|backward"));
        let frame = engine.text_input("猫", 600, 380).unwrap();
        assert!(contains_text(&frame.display_list, "A猫B|2|2"));
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(page.editor.as_ref().unwrap().caret, 2);
        assert_eq!(page.editor.as_ref().unwrap().anchor, 2);
    }

    #[test]
    fn native_input_scroll_tracks_home_end_and_mouse_caret_without_losing_value() {
        let mut engine = Engine::new();
        let first = engine.set_html_page(
            "<body><input id='q' style='width:85px' value='ABCDEFGHIJKLMNOPQRSTUVWXYZ'><script>var q=document.getElementById('q');q.focus();q.setSelectionRange(26,26);</script></body>",
            640,
            380,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let page = engine.active_document.as_ref().unwrap();
        let editor = page.editor.as_ref().expect("JS focused input");
        assert!(editor.scroll_start > 0, "end caret must scroll into view");
        let initial_scroll = editor.scroll_start;
        let displayed = first
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::Text { text, .. } if text.ends_with('Z') => Some(text.as_str()),
                _ => None,
            })
            .expect("native input tail should be painted");
        assert!(
            !displayed.starts_with('A'),
            "only the visible tail is painted"
        );

        let key = |engine: &mut Engine, key: &str| {
            engine
                .keyboard_event(
                    op_js::NativeKeyboardInput {
                        key,
                        code: key,
                        down: true,
                        shift: false,
                        ctrl: false,
                        repeat: false,
                    },
                    640,
                    380,
                )
                .unwrap()
                .expect("repaint on caret movement")
        };
        key(&mut engine, "Home");
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(page.editor.as_ref().unwrap().scroll_start, 0);
        key(&mut engine, "End");
        let (node, left, top, scroll) = {
            let page = engine.active_document.as_ref().unwrap();
            let editor = page.editor.as_ref().unwrap();
            let region = page
                .hit_regions
                .iter()
                .find(|r| r.node == editor.node)
                .unwrap();
            (editor.node, region.x, region.y, editor.scroll_start)
        };
        assert_eq!(scroll, initial_scroll);
        engine
            .click_at(left + 2, top + 2, 640, 380)
            .expect("click visible left side");
        let page = engine.active_document.as_ref().unwrap();
        let editor = page.editor.as_ref().unwrap();
        assert_eq!(editor.node, node);
        assert!(editor.caret >= scroll && editor.caret <= scroll + 2);
        assert_eq!(
            page.document
                .element(node)
                .unwrap()
                .attributes
                .iter()
                .find(|attr| attr.name == "value")
                .unwrap()
                .value,
            "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
        );
        let frame = engine
            .text_input("猫😊", 640, 380)
            .expect("insert after scroll");
        assert!(frame.display_list.commands.iter().any(|paint| matches!(
            paint, PaintCommand::Text { text, .. } if text.contains("猫😊")
        )));
    }

    #[test]
    fn empty_fixed_size_input_is_clickable_across_its_box_and_keeps_unicode_dom_value() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><input id='one' style='width:180px;height:38px' value=''><script>\
             var q=document.getElementById('one');q.addEventListener('input',function(){\
             document.body.setAttribute('data-value',q.value);});\
             </script></body>",
            640,
            400,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let (node, x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let hit = page
                .hit_regions
                .iter()
                .find(|hit| {
                    page.document.element(hit.node).is_some_and(|element| {
                        element
                            .attributes
                            .iter()
                            .any(|attr| attr.name == "id" && attr.value == "one")
                    })
                })
                .expect("empty input must have a click target");
            assert_eq!((hit.width, hit.height), (180, 38));
            (hit.node, hit.x + 170, hit.y + 25)
        };
        engine
            .click_at(x, y, 640, 400)
            .expect("focus empty far side");
        let frame = engine.text_input("猫😊", 640, 400).expect("Unicode insert");
        assert!(contains_text(&frame.display_list, "猫😊"));
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(page.interaction.focused, Some(node));
        assert_eq!(
            page.document
                .element(node)
                .unwrap()
                .attributes
                .iter()
                .find(|attr| attr.name == "value")
                .unwrap()
                .value,
            "猫😊"
        );
        let body = page
            .document
            .node(node)
            .and_then(|node| node.parent)
            .unwrap();
        assert_eq!(
            page.document
                .element(body)
                .unwrap()
                .attributes
                .iter()
                .find(|attr| attr.name == "data-value")
                .unwrap()
                .value,
            "猫😊"
        );
    }

    #[test]
    fn solitary_input_renders_clicks_and_accepts_unicode_at_mouse_caret() {
        let mut engine = Engine::new();
        let initial = engine.set_html_page(
            "<body><input id='one' value='AB'><script>var q=document.getElementById('one');</script></body>",
            640, 400,
        );
        assert!(initial.commands.iter().any(|command| matches!(
            command, PaintCommand::Text { text, .. } if text.contains("AB")
        )));
        let (x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let hit = page
                .hit_regions
                .iter()
                .find(|hit| {
                    page.document.element(hit.node).is_some_and(|element| {
                        element
                            .attributes
                            .iter()
                            .any(|attr| attr.name == "id" && attr.value == "one")
                    })
                })
                .expect("solitary input should have a real hit target");
            (hit.x + 1, hit.y + 2)
        };
        engine
            .click_at(x, y, 640, 400)
            .expect("first click focuses input");
        engine
            .text_input("猫", 640, 400)
            .expect("Unicode text insertion");
        let page = engine.active_document.as_ref().unwrap();
        let node = page.interaction.focused.unwrap();
        assert_eq!(
            page.document
                .element(node)
                .unwrap()
                .attributes
                .iter()
                .find(|attr| attr.name == "value")
                .unwrap()
                .value,
            "猫AB"
        );
    }

    #[test]
    fn mouse_drag_selects_unicode_in_both_directions_without_click_event() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><input id='q' value='A😊BC'><p id='out'>idle</p><script>\
             var q=document.getElementById('q');\
             q.addEventListener('click',function(){document.getElementById('out').textContent='clicked';});\
             </script></body>",
            640,
            380,
        );
        let (node, x, right, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let hit = page
                .hit_regions
                .iter()
                .find(|hit| {
                    page.document.element(hit.node).is_some_and(|e| {
                        e.attributes
                            .iter()
                            .any(|a| a.name == "id" && a.value == "q")
                    })
                })
                .expect("real input region");
            (hit.node, hit.x + 1, hit.x + hit.width - 1, hit.y + 2)
        };
        engine.press_at(x, y, 640, 380);
        let frame = engine
            .drag_text_selection_at(right, y, 640, 380)
            .expect("drag should repaint selected text");
        assert!(frame.display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Clipped { command, .. }
                if matches!(command.as_ref(), PaintCommand::Text { color: Color::WHITE, .. })
        )));
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(
            page.runtime
                .as_ref()
                .unwrap()
                .dom_control_selection(node.index()),
            Some((0, 5, 1)),
            "emoji must count as two UTF-16 code units"
        );
        let frame = engine
            .finish_text_drag_at(right, y, 640, 380)
            .expect("release consumes drag rather than dispatching click");
        assert!(contains_text(&frame.display_list, "idle"));
        assert!(!contains_text(&frame.display_list, "clicked"));

        engine.press_at(right, y, 640, 380);
        engine
            .drag_text_selection_at(x, y, 640, 380)
            .expect("reverse drag should repaint");
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(
            page.runtime
                .as_ref()
                .unwrap()
                .dom_control_selection(node.index()),
            Some((0, 5, 2)),
            "backward selection must stay observable to JavaScript"
        );
        engine.finish_text_drag_at(x, y, 640, 380).unwrap();
        engine
            .text_input("猫", 640, 380)
            .expect("replace selection");
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(
            page.document
                .element(node)
                .unwrap()
                .attributes
                .iter()
                .find(|attr| attr.name == "value")
                .unwrap()
                .value,
            "猫"
        );
    }

    #[test]
    fn textarea_mouse_drag_spans_explicit_rows_and_replaces_selection() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><textarea id='notes'>ab\n猫😊Z</textarea><script>var q=document.getElementById('notes');</script></body>",
            640,
            380,
        );
        let (node, x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let hit = page
                .hit_regions
                .iter()
                .find(|hit| {
                    page.document.element(hit.node).is_some_and(|e| {
                        e.attributes
                            .iter()
                            .any(|a| a.name == "id" && a.value == "notes")
                    })
                })
                .expect("textarea region");
            (hit.node, hit.x + 1, hit.y + 2)
        };
        engine.press_at(x, y, 640, 380);
        engine
            .drag_text_selection_at(x + 250, y + 28, 640, 380)
            .expect("multiline drag should select through second row");
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(
            page.runtime
                .as_ref()
                .unwrap()
                .dom_control_selection(node.index()),
            Some((0, 7, 1))
        );
        engine
            .finish_text_drag_at(x + 250, y + 28, 640, 380)
            .unwrap();
        engine.text_input("X", 640, 380).unwrap();
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(
            page.document
                .element(node)
                .unwrap()
                .attributes
                .iter()
                .find(|a| a.name == "value")
                .unwrap()
                .value,
            "X"
        );
    }

    #[test]
    fn clipboard_unicode_selection_cut_and_single_line_paste_use_real_dom_events() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><input id='q' value='A😊B'><p id='out'>idle</p><script>\
             var q=document.getElementById('q');q.focus();q.setSelectionRange(1,3);\
             q.addEventListener('input',function(){document.getElementById('out').textContent=\
             q.value+'|'+q.selectionStart+'|'+q.selectionEnd;});\
             </script></body>",
            640,
            380,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        assert_eq!(engine.selected_clipboard_text(false).as_deref(), Some("😊"));
        assert_eq!(engine.selected_clipboard_text(true).as_deref(), Some("😊"));
        let frame = engine
            .cut_selection(640, 380)
            .expect("cut real selected text");
        assert!(contains_text(&frame.display_list, "AB|1|1"));
        assert!(engine.selected_clipboard_text(false).is_none());
        let frame = engine
            .paste_clipboard_text("猫\r\n😊", 640, 380)
            .expect("paste into single-line control");
        assert!(contains_text(&frame.display_list, "A猫😊B|4|4"));
        let page = engine.active_document.as_ref().unwrap();
        let focused = page.interaction.focused.unwrap();
        assert_eq!(
            page.document
                .element(focused)
                .unwrap()
                .attributes
                .iter()
                .find(|a| a.name == "value")
                .unwrap()
                .value,
            "A猫😊B"
        );
    }

    #[test]
    fn clipboard_textarea_preserves_lf_and_cut_removes_only_selection() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><textarea id='q'>ab\n猫😊Z</textarea><script>\
             var q=document.getElementById('q');q.focus();q.setSelectionRange(1,7);\
             </script></body>",
            640,
            380,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        assert_eq!(
            engine.selected_clipboard_text(true).as_deref(),
            Some("b\n猫😊Z")
        );
        engine.cut_selection(640, 380).expect("cut textarea range");
        let frame = engine
            .paste_clipboard_text("x\r\n😊", 640, 380)
            .expect("paste with normalized line endings");
        assert!(frame.display_list.commands.iter().any(|command| matches!(
            command, PaintCommand::Text { text, .. } if text.starts_with("ax")
        )));
        let page = engine.active_document.as_ref().unwrap();
        let focused = page.interaction.focused.unwrap();
        assert_eq!(
            page.document
                .element(focused)
                .unwrap()
                .attributes
                .iter()
                .find(|a| a.name == "value")
                .unwrap()
                .value,
            "ax\n😊"
        );
    }

    #[test]
    fn clipboard_respects_readonly_password_and_cancelable_keydown() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><input id='q' readonly value='A😊B'><script>\
             var q=document.getElementById('q');q.focus();q.setSelectionRange(1,3);\
             q.addEventListener('keydown',function(event){if(event.key==='v')event.preventDefault();});\
             </script></body>",
            640,
            380,
        );
        assert_eq!(engine.selected_clipboard_text(false).as_deref(), Some("😊"));
        assert!(engine.selected_clipboard_text(true).is_none());
        assert!(engine.cut_selection(640, 380).is_none());
        assert!(engine.paste_clipboard_text("insert", 640, 380).is_none());
        let _ = engine
            .keyboard_event(
                op_js::NativeKeyboardInput {
                    key: "v",
                    code: "KeyV",
                    down: true,
                    shift: false,
                    ctrl: true,
                    repeat: false,
                },
                640,
                380,
            )
            .unwrap();
        assert!(engine.keyboard_default_prevented());

        engine.set_html_page(
            "<body><input type='password' id='pass' value='secret'><script>\
             var q=document.getElementById('pass');q.focus();q.setSelectionRange(0,6);\
             </script></body>",
            640,
            380,
        );
        assert!(engine.selected_clipboard_text(false).is_none());
        assert!(engine.selected_clipboard_text(true).is_none());
    }

    #[test]
    fn keyboard_undo_redo_replays_unicode_selection_and_dom_input_events() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><input id='q' value='A😊B'><p id='out'>idle</p><script>\
             var q=document.getElementById('q');q.focus();q.setSelectionRange(1,3,'backward');\
             q.addEventListener('input',function(){document.getElementById('out').textContent=\
             q.value+'|'+q.selectionStart+'|'+q.selectionEnd;});\
             </script></body>",
            640,
            380,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let frame = engine
            .text_input("猫", 640, 380)
            .expect("replace selected emoji");
        assert!(contains_text(&frame.display_list, "A猫B|2|2"));
        let key = |engine: &mut Engine, key: &str, code: &str, shift: bool| {
            engine
                .keyboard_event(
                    op_js::NativeKeyboardInput {
                        key,
                        code,
                        down: true,
                        shift,
                        ctrl: true,
                        repeat: false,
                    },
                    640,
                    380,
                )
                .unwrap()
                .expect("native undo/redo frame")
        };
        let frame = key(&mut engine, "z", "KeyZ", false);
        assert!(contains_text(&frame.display_list, "A😊B|1|3"));
        let frame = key(&mut engine, "Z", "KeyZ", true);
        assert!(contains_text(&frame.display_list, "A猫B|2|2"));
        let _ = key(&mut engine, "z", "KeyZ", false);
        let frame = key(&mut engine, "y", "KeyY", false);
        assert!(contains_text(&frame.display_list, "A猫B|2|2"));
    }

    #[test]
    fn canceled_undo_keydown_and_script_owned_values_are_not_overwritten() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><input id='q' value='A'><script>\
             var q=document.getElementById('q');q.focus();\
             q.addEventListener('keydown',function(e){if(e.key==='z'){e.preventDefault();}});\
             </script></body>",
            640,
            380,
        );
        engine.text_input("😊", 640, 380).expect("native edit");
        let canceled = engine
            .keyboard_event(
                op_js::NativeKeyboardInput {
                    key: "z",
                    code: "KeyZ",
                    down: true,
                    shift: false,
                    ctrl: true,
                    repeat: false,
                },
                640,
                380,
            )
            .unwrap();
        assert!(engine.keyboard_default_prevented());
        assert!(canceled.is_none() || contains_text(&canceled.unwrap().display_list, "A😊"));
        let focused = engine
            .active_document
            .as_ref()
            .unwrap()
            .interaction
            .focused
            .unwrap();
        let value = |engine: &Engine| {
            engine
                .active_document
                .as_ref()
                .unwrap()
                .document
                .element(focused)
                .unwrap()
                .attributes
                .iter()
                .find(|attr| attr.name == "value")
                .unwrap()
                .value
                .clone()
        };
        assert_eq!(value(&engine), "A😊");

        engine.set_html_page(
            "<body><input id='q' value='A'><script>\
             var q=document.getElementById('q');q.focus();\
             q.addEventListener('keydown',function(e){if(e.key==='z')q.value='script';});\
             </script></body>",
            640,
            380,
        );
        engine.text_input("😊", 640, 380).expect("native edit");
        engine
            .keyboard_event(
                op_js::NativeKeyboardInput {
                    key: "z",
                    code: "KeyZ",
                    down: true,
                    shift: false,
                    ctrl: true,
                    repeat: false,
                },
                640,
                380,
            )
            .unwrap();
        let page = engine.active_document.as_ref().unwrap();
        let focused = page.interaction.focused.unwrap();
        assert_eq!(
            page.document
                .element(focused)
                .unwrap()
                .attributes
                .iter()
                .find(|attr| attr.name == "value")
                .unwrap()
                .value,
            "script"
        );
    }

    #[test]
    fn selected_input_emoji_paints_highlight_and_reverses_on_native_edit() {
        let mut engine = Engine::new();
        let list = engine.set_html_page(
            "<body><input id='q' value='A😊B'><script>\
             var q=document.getElementById('q');q.focus();q.setSelectionRange(1,3);\
             </script></body>",
            600,
            380,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let selected_glyphs = |list: &op_paint::DisplayList| {
            list.commands
                .iter()
                .filter(|cmd| {
                    matches!(
                        cmd,
                        PaintCommand::Clipped {
                            command,
                            ..
                        } if matches!(command.as_ref(),
                            PaintCommand::Text { text, color, .. }
                                if text == "😊" && *color == Color::WHITE)
                    )
                })
                .count()
        };
        assert_eq!(
            selected_glyphs(&list),
            1,
            "selected emoji must be repainted over the highlight"
        );
        let frame = engine.text_input("猫", 600, 380).unwrap();
        assert_eq!(
            selected_glyphs(&frame.display_list),
            0,
            "insertion collapses the selection"
        );
        let page = engine.active_document.as_ref().unwrap();
        let focused = page.interaction.focused.expect("focused input");
        assert_eq!(
            page.document
                .element(focused)
                .unwrap()
                .attributes
                .iter()
                .find(|attr| attr.name == "value")
                .unwrap()
                .value,
            "A猫B"
        );
    }

    #[test]
    fn textarea_multiline_js_selection_paints_each_selected_row() {
        let mut engine = Engine::new();
        let list = engine.set_html_page(
            "<body><textarea id='q'>ab\n猫😊Z</textarea><script>\
             var q=document.getElementById('q');q.focus();q.setSelectionRange(1,6);\
             </script></body>",
            600,
            380,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let fragments: Vec<(i32, String)> = list
            .commands
            .iter()
            .filter_map(|cmd| {
                if let PaintCommand::Clipped { command, .. } = cmd
                    && let PaintCommand::Text { y, text, color, .. } = command.as_ref()
                    && *color == Color::WHITE
                {
                    return Some((*y, text.clone()));
                }
                None
            })
            .collect();
        assert_eq!(fragments.len(), 2);
        assert_eq!(fragments[0].1, "b");
        assert_eq!(fragments[1].1, "猫😊");
        assert!(fragments[1].0 > fragments[0].0);
    }

    #[test]
    fn beforeinput_cancelation_blocks_edit_and_readonly_is_not_writable() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><input id='blocked' value='SAFE'>\
             <input id='readonly' value='LOCK' readonly><p id='out'>Waiting</p><script>\
             var block=document.getElementById('blocked');\
             block.addEventListener('beforeinput',function(e){e.preventDefault();document.getElementById('out').textContent='Canceled';});\
             block.addEventListener('input',function(){document.getElementById('out').textContent='BAD';});\
             </script></body>",
            600,380
        );
        engine.focus_next(false, 600, 380).unwrap();
        let frame = engine.text_input("evil", 600, 380).unwrap();
        assert!(contains_text(&frame.display_list, "Canceled"));
        assert!(
            frame
                .display_list
                .commands
                .iter()
                .any(|c| matches!(c,PaintCommand::Text{text,..} if text.starts_with("SAFE")))
        );
        assert!(!contains_text(&frame.display_list, "BAD"));
        engine.focus_next(false, 600, 380).unwrap();
        assert!(engine.text_input("evil", 600, 380).is_none());
        let node = engine
            .active_document
            .as_ref()
            .unwrap()
            .interaction
            .focused
            .unwrap();
        let el = engine
            .active_document
            .as_ref()
            .unwrap()
            .document
            .element(node)
            .unwrap();
        assert_eq!(
            el.attributes
                .iter()
                .find(|a| a.name == "value")
                .unwrap()
                .value,
            "LOCK"
        );
    }

    #[test]
    fn textarea_accepts_multiline_keyboard_enter_and_native_unicode_characters() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><textarea id='note'>Старт</textarea></body>",
            600,
            380,
        );
        engine.focus_next(false, 600, 380).unwrap();
        let frame = engine.text_input("猫", 600, 380).unwrap();
        assert!(
            frame
                .display_list
                .commands
                .iter()
                .any(|c| matches!(c,PaintCommand::Text{text,..} if text.starts_with("Старт猫")))
        );
        let frame = engine
            .keyboard_event(
                op_js::NativeKeyboardInput {
                    key: "Enter",
                    code: "Enter",
                    down: true,
                    shift: false,
                    ctrl: false,
                    repeat: false,
                },
                600,
                380,
            )
            .unwrap()
            .unwrap();
        let frame = engine
            .text_input("вторая строка", 600, 380)
            .unwrap_or(frame);
        let node = engine
            .active_document
            .as_ref()
            .unwrap()
            .interaction
            .focused
            .unwrap();
        let value = engine
            .active_document
            .as_ref()
            .unwrap()
            .document
            .element(node)
            .unwrap()
            .attributes
            .iter()
            .find(|a| a.name == "value")
            .unwrap()
            .value
            .as_str();
        assert_eq!(value, "Старт猫\nвторая строка");
        assert!(
            frame
                .display_list
                .commands
                .iter()
                .any(|c| matches!(c,PaintCommand::Text{text,..} if text.contains("вторая")))
        );
    }

    #[test]
    fn script_focus_and_blur_update_dom_events_and_css_focused_element() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><style>button:focus{color:red}</style>\
             <div id='outer'>\
               <button id='one' style='display:block;width:110px;height:40px'>One</button>\
               <button id='two' style='display:block;width:110px;height:40px'>Two</button>\
               <button id='disabled' disabled>Disabled</button>\
             </div><p id='status'>Waiting</p><script>\
             var one=document.getElementById('one');\
             var two=document.getElementById('two');\
             var no=document.getElementById('disabled');\
             var out=document.getElementById('status');\
             var log=(document.activeElement===document.body)?'body;':'wrong;';\
             one.addEventListener('focus',function(){log=log+'focus1;';});\
             one.addEventListener('blur',function(){log=log+'blur1;';});\
             two.addEventListener('focus',function(){log=log+'focus2;';});\
             two.addEventListener('blur',function(){log=log+'blur2;';});\
             one.focus();one.focus();no.focus();two.focus();\
             out.textContent=log+(document.activeElement===two);\
             </script></body>",
            600,
            400,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let display = engine.reflow(600, 400).unwrap().display_list;
        let page = engine.active_document.as_ref().unwrap();
        let node = page
            .interaction
            .focused
            .expect("script focus should reach host");
        assert!(
            page.document
                .element(node)
                .unwrap()
                .attributes
                .iter()
                .any(|a| a.name == "id" && a.value == "two")
        );
        assert_eq!(
            page.computed_styles.style_for(node).unwrap().color,
            op_css::CssColor::RED
        );
        assert!(contains_text(&display, "body;focus1;blur1;focus2;true"));
    }

    #[test]
    fn script_blur_returns_active_element_to_body_and_clears_css_focus() {
        let mut engine = Engine::new();
        let display = engine.set_html_page(
            "<body><button id='b' style='display:block;width:110px;height:40px'>B</button>\
             <p id='out'>Start</p><script>\
             var b=document.getElementById('b');var out=document.getElementById('out');\
             var log='';b.addEventListener('blur',function(){log='blur;';});\
             b.focus();b.blur();b.blur();out.textContent=log+(document.activeElement===document.body);\
             </script></body>",
            600,400,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        assert!(
            engine
                .active_document
                .as_ref()
                .unwrap()
                .interaction
                .focused
                .is_none()
        );
        assert!(contains_text(&display, "blur;true"));
    }

    #[test]
    fn script_focus_from_click_listener_changes_native_focus_without_duplicate_events() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><button id='a' style='display:block;width:150px;height:50px'>A</button>\
             <button id='b' style='display:block;width:150px;height:50px'>B</button>\
             <p id='out'>Idle</p><script>\
             var a=document.getElementById('a'),b=document.getElementById('b'),out=document.getElementById('out');\
             var log='';b.addEventListener('focus',function(){log=log+'focus;';});\
             a.addEventListener('click',function(){b.focus();out.textContent=log+(document.activeElement===b);});\
             </script></body>", 600, 400
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let (x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let r = page
                .hit_regions
                .iter()
                .find(|r| {
                    page.document.element(r.node).is_some_and(|e| {
                        e.attributes
                            .iter()
                            .any(|a| a.name == "id" && a.value == "a")
                    })
                })
                .unwrap();
            (r.x + 8, r.y + 8)
        };
        let frame = engine.click_at(x, y, 600, 400).unwrap();
        assert!(contains_text(&frame.display_list, "focus;true"));
        let page = engine.active_document.as_ref().unwrap();
        let focused = page.interaction.focused.unwrap();
        assert!(
            page.document
                .element(focused)
                .unwrap()
                .attributes
                .iter()
                .any(|a| a.name == "id" && a.value == "b")
        );
    }

    #[test]
    fn tab_focus_dispatches_capture_target_blur_and_bubbling_focus_events() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><div id='wrap'><a id='one' href='#one' style='display:block;height:24px'>One</a><a id='two' href='#two' style='display:block;height:24px'>Two</a></div>\
             <p id='log'>Initial</p><script>\
             var seq='';var wrap=document.getElementById('wrap');\
             wrap.addEventListener('focus',function(e){seq=seq+'C';},true);\
             wrap.addEventListener('focus',function(e){seq=seq+'X';});\
             wrap.addEventListener('focusin',function(e){seq=seq+'I';document.getElementById('log').textContent=seq;});\
             wrap.addEventListener('focusout',function(e){seq=seq+'O';});\
             document.getElementById('one').addEventListener('focus',function(e){seq=seq+'F';});\
             document.getElementById('one').addEventListener('blur',function(e){seq=seq+'B';});\
             document.getElementById('two').addEventListener('focus',function(e){seq=seq+'T';});\
             </script></body>",
            500, 320,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let first = engine.focus_next(false, 500, 320).unwrap();
        assert!(
            contains_text(&first.display_list, "CFI"),
            "first focus captures, hits target, bubbles focusin"
        );
        let second = engine.focus_next(false, 500, 320).unwrap();
        assert!(
            contains_text(&second.display_list, "CFIBOCTI"),
            "blur/focusout then second focus/focusin"
        );
        assert!(
            !contains_text(&second.display_list, "X"),
            "non-bubbling focus must not run parent's bubble listener"
        );
    }

    #[test]
    fn tab_focus_reveals_nested_overflow_ancestors_without_exposing_clipped_hits() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><div id='outer' style='width:240px;height:100px;overflow:auto'>\
              <div style='height:130px'></div>\
              <div id='inner' style='width:175px;height:70px;overflow:auto'>\
                <div style='height:185px'></div>\
                <div id='target' tabindex='0' style='height:30px;background:blue'>Target</div>\
              </div><div style='height:130px'></div>\
            </div></body>",
            520,
            350,
        );
        let page = engine.active_document.as_ref().unwrap();
        let target = page.keyboard_focus_order()[0];
        let before = page.layout_for_focus(520, 350);
        assert!(
            before
                .focus_regions
                .iter()
                .any(|r| r.node == target && r.height > 0)
        );
        let visible_before = before.click_regions.iter().find(|r| r.node == target);
        assert!(
            visible_before.is_none_or(|r| r.height == 0),
            "focus starts clipped"
        );
        assert!(engine.focus_next(false, 520, 350).is_some());
        let page = engine.active_document.as_ref().unwrap();
        let after = page.layout_for_focus(520, 350);
        let target_rect = after
            .focus_regions
            .iter()
            .find(|r| r.node == target)
            .unwrap();
        let own_container = |id: &str| -> &op_layout::ScrollContainer {
            after
                .scroll_containers
                .iter()
                .find(|c| {
                    page.document.element(c.node).is_some_and(|el| {
                        el.attributes
                            .iter()
                            .any(|a| a.name == "id" && a.value == id)
                    })
                })
                .unwrap()
        };
        let inner = own_container("inner");
        let outer = own_container("outer");
        assert!(
            inner.scroll_top > 0,
            "inner scroll should reveal focused child"
        );
        assert!(
            outer.scroll_top > 0,
            "outer scroll should reveal its nested target"
        );
        for container in [inner, outer] {
            assert!(
                target_rect.y >= container.rect.y,
                "focused top inside {}",
                container.node.index()
            );
            assert!(
                target_rect.y.saturating_add(target_rect.height)
                    <= container.rect.y.saturating_add(container.rect.height),
                "focused bottom inside {}",
                container.node.index()
            );
        }
        assert_eq!(page.interaction.focused, Some(target));
        assert!(engine.take_focus_scroll_bounds().is_some());
        assert!(engine.take_focus_scroll_bounds().is_none());
    }

    #[test]
    fn keyboard_focus_bounds_request_root_document_scroll_for_offscreen_target() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><a href='#top' style='display:block;height:20px'>Top</a>\
             <div style='height:1100px'></div>\
             <a href='#bottom' style='display:block;height:35px'>Bottom</a></body>",
            520,
            250,
        );
        engine.focus_next(false, 520, 250);
        let first = engine.take_focus_scroll_bounds().unwrap();
        engine.focus_next(false, 520, 250);
        let last = engine.take_focus_scroll_bounds().unwrap();
        assert!(
            last.0 > 1000,
            "offscreen target must retain document coordinate"
        );
        assert!(last.0 > first.1);
        engine.focus_next(true, 520, 250);
        assert_eq!(engine.take_focus_scroll_bounds().unwrap(), first);
    }

    #[test]
    fn hidden_messages_and_controls_follow_author_display_for_tab_and_editing() {
        let mut engine = Engine::new();
        let display = engine.set_html_page(
            "<body><style>.shown{display:block} #entry{display:inline}</style>\
             <p hidden>Suppressed</p><p hidden class='shown'>Revealed</p>\
             <div hidden><input value='ParentHidden'></div><input hidden value='Hidden'>\
             <input type='hidden' class='shown' tabindex='1'><input disabled class='shown'>\
             <div hidden class='shown'><input id='entry' hidden value='Ready'></div>\
             <p id='out'>Waiting</p><script>\
             var entry=document.getElementById('entry');\
             entry.addEventListener('focus',function(){entry.setSelectionRange(0,5);});\
             entry.addEventListener('input',function(){document.getElementById('out').textContent=entry.value;});\
             </script></body>",
            640,
            380,
        );
        assert!(!contains_text(&display, "Suppressed"));
        assert!(contains_text(&display, "Revealed"));
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(page.keyboard_focus_order().len(), 1);
        engine.focus_next(false, 640, 380).unwrap();
        assert_eq!(
            engine.selected_clipboard_text(false).as_deref(),
            Some("Ready")
        );
        let frame = engine.text_input("Updated", 640, 380).unwrap();
        assert!(contains_text(&frame.display_list, "Updated"));
    }

    #[test]
    fn hidden_focused_control_or_ancestor_blocks_native_edits_and_clipboard() {
        for rule in [
            "#owner{display:none}",
            "#entry{display:none}",
            "#owner{visibility:hidden} #entry{visibility:visible}",
        ] {
            let mut engine = Engine::new();
            engine.set_html_page(
                &format!(
                    "<body><style>@media (max-width:500px){{{rule}}}</style>\
                     <div id='owner'><textarea id='entry'>Private</textarea></div>\
                     <script>var entry=document.getElementById('entry');\
                     entry.focus();entry.setSelectionRange(0,7);</script></body>"
                ),
                640,
                380,
            );
            assert_eq!(
                engine.selected_clipboard_text(false).as_deref(),
                Some("Private")
            );
            engine.reflow(400, 380).unwrap();
            assert!(engine.focus_next(false, 400, 380).is_none(), "{rule}");
            assert!(engine.selected_clipboard_text(false).is_none(), "{rule}");
            assert!(engine.cut_selection(400, 380).is_none(), "{rule}");
            assert!(
                engine.paste_clipboard_text("paste", 400, 380).is_none(),
                "{rule}"
            );
            assert!(engine.text_input("typed", 400, 380).is_none(), "{rule}");
            engine.reflow(640, 380).unwrap();
            assert_eq!(
                engine.selected_clipboard_text(false).as_deref(),
                Some("Private")
            );
        }
    }

    #[test]
    fn keyboard_tab_order_skips_disabled_hidden_and_negative_tabindex() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><style>:focus-visible{color:red}</style>\
             <a id='plain' href='next.html' style='display:block;width:120px;height:30px'>Plain</a>\
             <div id='high' tabindex='5'>High</div>\
             <div id='first' tabindex='1'>First</div>\
             <button id='disabled' disabled>Disabled</button>\
             <input id='hidden' type='hidden'>\
             <a id='gone' href='next.html' style='display:none'>Gone</a>\
             <a id='negative' href='next.html' tabindex='-1'>Negative</a>\
             <div id='zero' tabindex='0'>Zero</div>\
             <button id='last'>Last</button>\
             </body>",
            640,
            480,
        );
        let current_id = |engine: &Engine| -> String {
            let page = engine.active_document.as_ref().unwrap();
            let focused = page.interaction.focused.unwrap();
            page.document
                .element(focused)
                .unwrap()
                .attributes
                .iter()
                .find(|attr| attr.name == "id")
                .unwrap()
                .value
                .clone()
        };
        for name in ["first", "high", "plain", "zero", "last", "first"] {
            let rendered = engine.focus_next(false, 640, 480).unwrap();
            assert_eq!(current_id(&engine), name);
            let focused = engine
                .active_document
                .as_ref()
                .unwrap()
                .interaction
                .focused
                .unwrap();
            assert!(
                engine
                    .active_document
                    .as_ref()
                    .unwrap()
                    .interaction
                    .focus_visible
            );
            assert_eq!(
                engine
                    .active_computed_styles()
                    .unwrap()
                    .style_for(focused)
                    .unwrap()
                    .color,
                op_css::CssColor::RED,
                "{name} should receive :focus-visible styling"
            );
            if name == "plain" {
                assert!(
                    rendered
                        .display_list
                        .commands
                        .iter()
                        .any(|command| matches!(
                            command,
                            PaintCommand::FillRect {
                                color: Color {
                                    r: 22,
                                    g: 105,
                                    b: 235
                                },
                                ..
                            }
                        ))
                );
            }
        }
        engine.focus_next(true, 640, 480);
        assert_eq!(current_id(&engine), "last");
        let (x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let region = page
                .hit_regions
                .iter()
                .find(|r| {
                    page.document.element(r.node).is_some_and(|e| {
                        e.attributes
                            .iter()
                            .any(|a| a.name == "id" && a.value == "plain")
                    })
                })
                .unwrap();
            (region.x + 8, region.y + 8)
        };
        engine.click_at(x, y, 640, 480);
        assert!(
            !engine
                .active_document
                .as_ref()
                .unwrap()
                .interaction
                .focus_visible
        );
        engine.set_html_page("<body>New page</body>", 640, 480);
        assert!(
            engine
                .active_document
                .as_ref()
                .unwrap()
                .interaction
                .focused
                .is_none()
        );
    }

    #[test]
    fn keydown_without_focused_element_bubbles_from_body_and_exposes_modifiers() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><p id='out'>Waiting</p><script>            document.addEventListener('keydown',function(e){              if(e.key==='A'){document.getElementById('out').textContent=e.code+' '+e.ctrlKey+' '+e.repeat+' '+(document.activeElement===document.body);}            });</script></body>",
            520, 350,
        );
        let frame = engine
            .keyboard_event(
                op_js::NativeKeyboardInput {
                    key: "A",
                    code: "KeyA",
                    down: true,
                    shift: true,
                    ctrl: true,
                    repeat: true,
                },
                520,
                350,
            )
            .unwrap()
            .expect("body should receive keyboard listeners before focus");
        assert!(contains_text(&frame.display_list, "KeyA true true true"));
        assert!(
            engine
                .active_document
                .as_ref()
                .unwrap()
                .interaction
                .focused
                .is_none()
        );
    }

    #[test]
    fn native_keyboard_events_can_cancel_tab_and_enter_before_default_action() {
        let root = std::env::temp_dir().join(format!(
            "opbrowser-native-key-events-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("next.html"), "<h1>Key destination</h1>").unwrap();
        std::fs::write(root.join("index.html"),
            "<body><a id='one' href='next.html' style='display:block;width:180px;height:45px'>First</a>\
             <a id='two' href='next.html' style='display:block;width:180px;height:45px'>Second</a>\
             <p id='out'>Idle</p><script>\
             var first=document.getElementById('one');var out=document.getElementById('out');\
             first.addEventListener('keydown',function(e){\
                if(e.key==='Tab'){e.preventDefault();out.textContent='Tab blocked '+e.code+' '+(document.activeElement===first);}\
                if(e.key==='Enter'){e.preventDefault();out.textContent='Enter blocked '+e.code;}\
             });\
             first.addEventListener('keyup',function(e){if(e.key==='Tab'){out.textContent='Up '+e.key+' '+e.code+' '+e.shiftKey;}});\
             </script></body>").unwrap();
        let mut engine = Engine::new();
        engine
            .navigate(root.join("index.html").to_str().unwrap(), 640, 400)
            .unwrap();
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        engine.focus_next(false, 640, 400);
        let first = engine.active_document.as_ref().unwrap().interaction.focused;
        let tab = engine
            .keyboard_event(
                op_js::NativeKeyboardInput {
                    key: "Tab",
                    code: "Tab",
                    down: true,
                    shift: false,
                    ctrl: false,
                    repeat: false,
                },
                640,
                400,
            )
            .unwrap()
            .expect("canceled Tab mutation must repaint");
        assert!(contains_text(&tab.display_list, "Tab blocked Tab true"));
        assert_eq!(
            engine.active_document.as_ref().unwrap().interaction.focused,
            first
        );
        let up = engine
            .keyboard_event(
                op_js::NativeKeyboardInput {
                    key: "Tab",
                    code: "Tab",
                    down: false,
                    shift: true,
                    ctrl: false,
                    repeat: false,
                },
                640,
                400,
            )
            .unwrap()
            .expect("keyup listener should paint");
        assert!(contains_text(&up.display_list, "Up Tab Tab true"));
        let entered = engine
            .keyboard_event(
                op_js::NativeKeyboardInput {
                    key: "Enter",
                    code: "Enter",
                    down: true,
                    shift: false,
                    ctrl: false,
                    repeat: false,
                },
                640,
                400,
            )
            .unwrap()
            .expect("canceled Enter should repaint");
        assert!(contains_text(&entered.display_list, "Enter blocked Enter"));
        assert_eq!(
            engine.navigation().entries().len(),
            1,
            "keydown prevention stops default link navigation"
        );
        engine.focus_next(false, 640, 400);
        let result = engine
            .keyboard_event(
                op_js::NativeKeyboardInput {
                    key: "Enter",
                    code: "Enter",
                    down: true,
                    shift: false,
                    ctrl: false,
                    repeat: false,
                },
                640,
                400,
            )
            .unwrap()
            .expect("uncanceled Enter should navigate");
        assert!(contains_text(&result.display_list, "Key destination"));
        assert_eq!(engine.navigation().entries().len(), 2);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn mouse_focus_transitions_update_active_element_before_focus_and_click_handlers() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><button id='first' style='display:block;width:130px;height:42px'>First</button>\
             <button id='second' style='display:block;width:130px;height:42px'>Second</button>\
             <p id='out'>Unchanged</p><script>\
             var first=document.getElementById('first');var second=document.getElementById('second');\
             var log=(document.activeElement===document.body)?'body;':'missing;';\
             first.addEventListener('focus',function(){log=log+'focus1='+(document.activeElement===first)+';';});\
             first.addEventListener('blur',function(){log=log+'blur1='+(document.activeElement===second)+';';});\
             second.addEventListener('focusin',function(){log=log+'focusin2='+(document.activeElement===second)+';';});\
             second.addEventListener('click',function(){document.getElementById('out').textContent=log+'click2';});\
             </script></body>",
            560, 390,
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let point = |engine: &Engine, name: &str| {
            let page = engine.active_document.as_ref().unwrap();
            let r = page
                .hit_regions
                .iter()
                .find(|r| {
                    page.document.element(r.node).is_some_and(|e| {
                        e.attributes
                            .iter()
                            .any(|a| a.name == "id" && a.value == name)
                    })
                })
                .unwrap();
            (r.x + 8, r.y + 8)
        };
        let (x, y) = point(&engine, "first");
        engine.click_at(x, y, 560, 390);
        let (x, y) = point(&engine, "second");
        let after = engine.click_at(x, y, 560, 390).unwrap();
        assert!(contains_text(
            &after.display_list,
            "body;focus1=true;blur1=true;focusin2=true;click2"
        ));
    }

    #[test]
    fn keyboard_enter_runs_click_handlers_then_cancelable_link_default() {
        let root =
            std::env::temp_dir().join(format!("opbrowser-keyboard-link-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("next.html"), "<h1>Keyboard destination</h1>").unwrap();
        for (script, should_navigate) in [
            (
                "a.addEventListener('click',function(e){e.preventDefault();document.getElementById('status').textContent='Stopped';});",
                false,
            ),
            (
                "a.addEventListener('click',function(){document.getElementById('status').textContent='Visited';});",
                true,
            ),
        ] {
            std::fs::write(
                root.join("index.html"),
                format!("<body><style>a:focus-visible{{color:red}}</style>\
                    <a id='a' href='next.html' style='display:block;width:130px;height:50px'>Link</a>\
                    <p id='status'>Original</p><script>var a=document.getElementById('a');{script}</script></body>"),
            ).unwrap();
            let mut engine = Engine::new();
            engine
                .navigate(root.join("index.html").to_str().unwrap(), 640, 480)
                .unwrap();
            engine.focus_next(false, 640, 480).unwrap();
            let result = engine.activate_focused(640, 480).unwrap().unwrap();
            assert_eq!(
                engine.navigation().entries().len(),
                if should_navigate { 2 } else { 1 }
            );
            assert!(contains_text(
                &result.display_list,
                if should_navigate {
                    "Keyboard destination"
                } else {
                    "Stopped"
                },
            ));
            if !should_navigate {
                assert!(
                    engine
                        .active_document
                        .as_ref()
                        .unwrap()
                        .interaction
                        .focus_visible
                );
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn clicking_focusable_native_control_recomputes_focus_style_without_js_handler() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><style>#control{width:160px;height:65px;color:blue}#control:focus{color:red}#control:focus-visible{background:yellow}</style><div id='control' tabindex='0'>Focus me</div></body>",
            640,
            480,
        );
        let (target, x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let region = page
                .hit_regions
                .iter()
                .find(|r| {
                    page.document.element(r.node).is_some_and(|e| {
                        e.attributes
                            .iter()
                            .any(|a| a.name == "id" && a.value == "control")
                    })
                })
                .expect("focusable element hit region");
            (region.node, region.x + 5, region.y + 5)
        };
        let original = engine
            .active_computed_styles()
            .unwrap()
            .style_for(target)
            .unwrap()
            .color;
        assert!(engine.click_at(x, y, 640, 480).is_some());
        let focused = engine
            .active_computed_styles()
            .unwrap()
            .style_for(target)
            .unwrap()
            .color;
        assert_ne!(original, focused);
        assert!(engine.click_at(x, y, 640, 480).is_none());
        assert_eq!(
            engine.active_document.as_ref().unwrap().interaction.focused,
            Some(target)
        );
        assert!(
            !engine
                .active_document
                .as_ref()
                .unwrap()
                .interaction
                .focus_visible
        );
        engine.set_html_page("<body><p>Fresh page</p></body>", 640, 480);
        assert_eq!(
            engine.active_document.as_ref().unwrap().interaction.focused,
            None
        );
    }

    #[test]
    fn pointer_active_style_changes_on_press_and_clears_on_release_or_click() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><style>article{display:block;width:180px;height:65px;color:blue}article:active{color:red}</style><article>Press and release</article></body>",
            640,
            480,
        );
        let (node, x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let region = page
                .hit_regions
                .iter()
                .find(|r| {
                    page.document
                        .element(r.node)
                        .is_some_and(|e| e.tag_name == "article")
                })
                .expect("native ID-less article hit box");
            (region.node, region.x + 8, region.y + 8)
        };
        let normal = engine
            .active_computed_styles()
            .unwrap()
            .style_for(node)
            .unwrap()
            .color;
        assert!(engine.press_at(x, y, 640, 480).is_some());
        assert!(engine.press_at(x, y, 640, 480).is_none());
        assert_ne!(
            engine
                .active_computed_styles()
                .unwrap()
                .style_for(node)
                .unwrap()
                .color,
            normal
        );
        assert!(engine.release_press(640, 480).is_some());
        assert_eq!(
            engine
                .active_computed_styles()
                .unwrap()
                .style_for(node)
                .unwrap()
                .color,
            normal
        );
        assert!(engine.release_press(640, 480).is_none());

        assert!(engine.press_at(x, y, 640, 480).is_some());
        assert!(engine.click_at(x, y, 640, 480).is_some());
        assert_eq!(
            engine.active_document.as_ref().unwrap().interaction.active,
            None
        );
        assert_eq!(
            engine
                .active_computed_styles()
                .unwrap()
                .style_for(node)
                .unwrap()
                .color,
            normal
        );
        engine.press_at(x, y, 640, 480);
        engine.set_html_page("<body>Next navigation</body>", 640, 480);
        assert_eq!(
            engine.active_document.as_ref().unwrap().interaction.active,
            None
        );
    }

    #[test]
    fn idless_block_and_inline_link_are_native_hover_targets() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><style>article{display:block;width:220px;height:65px;color:blue}article:hover{color:red}a:hover{color:red}</style><article>Ordinary block</article><p>Text <a href='/next'>Inline link</a> end</p></body>",
            640,
            480,
        );
        for tag in ["article", "a"] {
            let (target, x, y, before) = {
                let page = engine.active_document.as_ref().unwrap();
                let region = page
                    .hit_regions
                    .iter()
                    .find(|region| {
                        page.document
                            .element(region.node)
                            .is_some_and(|element| element.tag_name == tag)
                            && region.width > 2
                            && region.height > 2
                    })
                    .unwrap_or_else(|| panic!("no native {tag} hit region"));
                let color = page.computed_styles.style_for(region.node).unwrap().color;
                (
                    region.node,
                    region.x + region.width / 2,
                    region.y + region.height / 2,
                    color,
                )
            };
            assert!(engine.hover_at(x, y, 640, 480).is_some(), "{tag}");
            let page = engine.active_document.as_ref().unwrap();
            assert_eq!(page.interaction.hovered, Some(target), "{tag}");
            assert_ne!(
                page.computed_styles.style_for(target).unwrap().color,
                before
            );
            assert!(engine.hover_at(-1, -1, 640, 480).is_some());
        }
    }

    #[test]
    fn clipped_inline_hit_region_stays_inside_its_scroll_container() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><style>div{width:48px;height:18px;overflow:hidden;white-space:nowrap}span{color:blue}span:hover{color:red}</style><div><span>Very long unwrapped inline fragment</span></div></body>",
            500,
            300,
        );
        let page = engine.active_document.as_ref().unwrap();
        let container = page
            .hit_regions
            .iter()
            .find(|r| {
                page.document
                    .element(r.node)
                    .is_some_and(|e| e.tag_name == "div")
            })
            .expect("container geometry");
        let child = page
            .hit_regions
            .iter()
            .find(|r| {
                page.document
                    .element(r.node)
                    .is_some_and(|e| e.tag_name == "span")
            })
            .expect("inline fragment geometry");
        assert!(child.width > 0);
        assert!(child.x >= container.x);
        assert!(child.x.saturating_add(child.width) <= container.x.saturating_add(container.width));
        assert!(
            child.y.saturating_add(child.height) <= container.y.saturating_add(container.height)
        );
    }

    #[test]
    fn native_hover_repaints_block_and_ancestors_only_on_target_transitions() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><style>#card{width:180px;height:110px;color:blue}#card:hover{color:red}</style><div id='card'>Point at me</div></body>",
            640,
            480,
        );
        let (target, x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let region = page
                .hit_regions
                .iter()
                .find(|region| {
                    page.document.element(region.node).is_some_and(|element| {
                        element
                            .attributes
                            .iter()
                            .any(|a| a.name == "id" && a.value == "card")
                    })
                })
                .expect("id hit rectangle");
            assert!(region.width > 0 && region.height > 0);
            (region.node, region.x + 10, region.y + 10)
        };
        let original = engine
            .active_computed_styles()
            .unwrap()
            .style_for(target)
            .unwrap()
            .color;
        assert!(engine.hover_at(x, y, 640, 480).is_some());
        let hovered = engine
            .active_computed_styles()
            .unwrap()
            .style_for(target)
            .unwrap()
            .color;
        assert_ne!(original, hovered);
        assert!(engine.hover_at(x, y, 640, 480).is_none());
        assert!(engine.hover_at(-1, -1, 640, 480).is_some());
        assert_eq!(
            engine
                .active_computed_styles()
                .unwrap()
                .style_for(target)
                .unwrap()
                .color,
            original
        );
        assert!(engine.hover_at(-1, -1, 640, 480).is_none());
    }

    #[test]
    fn responsive_media_reflow_recomputes_styles_for_actual_viewport() {
        let mut engine = Engine::new();
        let html = "<body><style>@media (max-width: 600px) { p{display:none} } @media (min-width: 601px){p{display:block}}</style><p>Responsive</p></body>";
        let narrow = engine.set_html_page(html, 500, 500);
        assert!(!narrow.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, .. } if text == "Responsive"
        )));
        let page = engine.active_document.as_ref().unwrap();
        let target = (0..page.document.reserved_slots())
            .filter_map(|slot| page.document.node_id(slot))
            .find(|node| {
                page.document
                    .element(*node)
                    .is_some_and(|e| e.tag_name == "p")
            })
            .unwrap();
        assert_eq!(
            engine
                .active_computed_styles()
                .unwrap()
                .style_for(target)
                .unwrap()
                .display,
            op_css::Display::None
        );
        let wide = engine.reflow(900, 500).unwrap();
        assert!(wide.display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, .. } if text == "Responsive"
        )));
        assert_eq!(
            engine
                .active_computed_styles()
                .unwrap()
                .style_for(target)
                .unwrap()
                .display,
            op_css::Display::Block
        );
        assert_eq!(engine.active_style_errors().unwrap().len(), 0);
    }

    #[test]
    fn media_attributes_and_rules_reflow_without_refetching_linked_css() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        use std::sync::mpsc::{RecvTimeoutError, channel};
        use std::time::Duration;

        // Media em/rem units use the initial 16px font, even with a 32px root.
        const HTML: &str = "<html><head>\
            <style>html{font-size:32px} .narrow,.wide{display:none}</style>\
            <style media='(width < 48rem)'>\
                .narrow{display:block} .label{color:#ff0000;font-size:17px}\
            </style>\
            <link rel='stylesheet' href='/wide.css' media='screen and (min-width: 48em)'>\
            <style>@media (min-width:48rem){.label{font-size:27px}}</style>\
            </head><body><p class='narrow'>Narrow</p><p class='wide'>Wide</p>\
            <p class='label'>Label</p></body></html>";
        const CSS: &str = ".wide{display:block} .label{color:#0000ff;font-size:22px}";
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        // Keep accepting requests through both reflows so a duplicate fetch is observable.
        let (stop, stopped) = channel::<()>();
        let server = std::thread::spawn(move || {
            let mut paths = Vec::new();
            loop {
                let mut stream = match listener.accept() {
                    Ok((stream, _)) => stream,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        match stopped.recv_timeout(Duration::from_millis(5)) {
                            Err(RecvTimeoutError::Timeout) => continue,
                            _ => break,
                        }
                    }
                    Err(error) => panic!("{error}"),
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut lines = BufReader::new(&stream).lines();
                let request = lines.next().unwrap().unwrap();
                while !lines.next().unwrap().unwrap().is_empty() {}
                let path = request.split_whitespace().nth(1).unwrap();
                paths.push(path.to_owned());
                let (mime, body) = match path {
                    "/index.html" => ("text/html", HTML),
                    "/wide.css" => ("text/css", CSS),
                    _ => panic!("unexpected request: {request}"),
                };
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
            paths
        });

        let mut engine = Engine::new();
        let narrow = engine
            .navigate(&format!("{address}/index.html"), 767, 500)
            .unwrap();
        let wide = engine.reflow(768, 500).unwrap();
        let narrow_again = engine.reflow(767, 500).unwrap();
        drop(stop);
        assert_eq!(server.join().unwrap(), ["/index.html", "/wide.css"]);
        for (page, is_wide) in [(&narrow, false), (&wide, true), (&narrow_again, false)] {
            let list = &page.display_list;
            assert_eq!(contains_text(list, "Narrow"), !is_wide);
            assert_eq!(contains_text(list, "Wide"), is_wide);
            // The later @media rule wins on font size but preserves the linked color.
            let expected = if is_wide {
                (0, 0, 255, 27)
            } else {
                (255, 0, 0, 17)
            };
            assert!(list.commands.iter().any(|command| matches!(
                command,
                PaintCommand::Text { text, color, font_size, .. }
                    if text == "Label" && (color.r, color.g, color.b, *font_size) == expected
            )));
        }
        assert!(engine.active_style_errors().unwrap().is_empty());
    }

    #[test]
    fn blank_page_census_distinguishes_source_css_hidden_and_visible_body_text() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<html><head><title>Unpainted title</title><style>.hide{display:none}</style></head><body><script>var marker=1;</script><div class='hide'>Hidden words</div><p>Visible words</p><form><input></form><iframe></iframe></body></html>",
            640,
            480,
        );
        let stats = engine.active_dom_content_diagnostics().unwrap();
        assert_eq!(stats.body_elements, 1);
        assert_eq!(stats.script_elements, 1);
        assert_eq!(stats.form_elements, 1);
        assert_eq!(stats.input_elements, 1);
        assert_eq!(stats.iframe_elements, 1);
        assert_eq!(stats.potentially_visible_text_nodes, 1);
        assert_eq!(stats.css_hidden_text_nodes, 1);
        assert_eq!(stats.source_text_nodes, 0); // parser consumes script source
        assert!(!stats.scanned_limit_reached);
        engine.set_html_page("<body><p>Other page</p></body>", 640, 480);
        let clean = engine.active_dom_content_diagnostics().unwrap();
        assert_eq!(clean.script_elements, 0);
        assert_eq!(clean.potentially_visible_text_nodes, 1);
        assert_eq!(clean.css_hidden_text_nodes, 0);
    }

    #[test]
    fn connected_dom_census_ignores_detached_text_even_if_native_slot_survives() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><section id='gone'><p>Detached text</p></section><p>Visible text</p><script>document.getElementById('gone').remove();</script></body>",
            640,
            480,
        );
        let census = engine.active_dom_content_diagnostics().unwrap();
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        assert_eq!(census.potentially_visible_text_nodes, 1);
        assert_eq!(census.body_text_nodes, 1);
    }

    #[test]
    fn real_web_parser_diagnostics_capture_js_failure_and_skip_reasons() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><script>missingCallable();</script><script type='application/json'>{}</script></body>",
            640,
            480,
        );
        let report = engine.active_script_report().unwrap();
        assert_eq!(report.failed, 1);
        assert_eq!(report.skipped, 1);
        let diagnostics = engine.active_script_diagnostics().unwrap();
        assert!(
            diagnostics.iter().any(|d| d.contains("script:Reference")),
            "{diagnostics:?}"
        );
        assert!(
            diagnostics
                .iter()
                .any(|d| d == "skip:unsupported_script_type"),
            "{diagnostics:?}"
        );
        engine.set_html_page("<p>Clean next page</p>", 640, 480);
        assert!(engine.active_script_diagnostics().unwrap().is_empty());
    }

    #[test]
    fn real_web_parser_diagnostics_are_bounded_after_module_limit() {
        let mut engine = Engine::new();
        let html = format!(
            "<body>{}</body>",
            "<script type='module'>export const x=1;</script>".repeat(100)
        );
        engine.set_html_page(&html, 640, 480);
        let report = engine.active_script_report().unwrap();
        assert_eq!(
            (report.executed, report.failed, report.skipped),
            (16, 0, 84)
        );
        assert!(engine.active_script_diagnostics().unwrap().len() <= 24);
    }

    #[test]
    fn g3_host_checkpoint_includes_native_and_page_cleanup_and_resets_on_navigation() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><script>setInterval(function(){for(var i=0;i<80;i=i+1){var x={a:i};x.self=x;}},4);</script></body>",
            640,
            480,
        );
        assert_eq!(
            engine
                .active_host_gc_checkpoint_telemetry()
                .unwrap()
                .samples,
            0
        );
        for _ in 0..120 {
            let _ = engine.tick_timers(640, 480);
            std::thread::sleep(Duration::from_millis(4));
        }
        let gc = engine.active_host_gc_checkpoint_telemetry().unwrap();
        assert!(gc.samples > 0);
        let js = engine.active_script_gc_telemetry().unwrap();
        let native = engine.active_document_gc_telemetry().unwrap();
        assert_eq!(gc.samples, native.successful - 1); // Parser's initial native GC predates PreparedDocument.
        assert_eq!(js.failed, 0);
        assert_eq!(native.failed, 0);
        assert!(
            gc.worst_phases.js
                + gc.worst_phases.native
                + gc.worst_phases.metadata
                + gc.worst_phases.resources
                <= gc.max_pause
        );
        engine.set_html_page("<body><script>var next=42;</script></body>", 640, 480);
        assert_eq!(
            engine
                .active_host_gc_checkpoint_telemetry()
                .unwrap()
                .samples,
            0
        );
    }

    #[test]
    fn g3_stale_fetch_completion_cannot_cross_navigation_even_with_reused_request_id() {
        let mut engine = Engine::new();
        engine.set_html_page("<body><script>var old=42;</script></body>", 640, 480);
        let previous_generation = engine.generation;
        engine.set_html_page(
            "<body><script>var status='waiting';fetch('payload.txt').then(function(r){return r.text();}).then(function(body){status=body;});</script></body>",
            640,
            480,
        );
        assert_ne!(previous_generation, engine.generation);
        let request = engine
            .active_document
            .as_mut()
            .unwrap()
            .runtime
            .as_mut()
            .unwrap()
            .take_text_requests();
        assert_eq!(request.len(), 1);
        let id = request[0].id;
        let make_completion = |generation, text: &str| NetworkCompletion {
            generation,
            id,
            include_http_errors: false,
            result: Ok(op_net::LoadedTextResponse {
                address: "https://test.invalid/payload.txt".into(),
                text: text.into(),
                status: 200,
                status_text: "OK".into(),
                headers: vec![],
                redirected: false,
            }),
        };
        engine
            .network_completion_send
            .send(make_completion(previous_generation, "STALE"))
            .unwrap();
        engine.tick_timers(640, 480);
        let runtime = engine
            .active_document
            .as_ref()
            .unwrap()
            .runtime
            .as_ref()
            .unwrap();
        assert_eq!(
            runtime.global("status"),
            Some(&op_js::JsValue::String("waiting".into()))
        );
        engine
            .network_completion_send
            .send(make_completion(engine.generation, "CURRENT"))
            .unwrap();
        engine.tick_timers(640, 480);
        let runtime = engine
            .active_document
            .as_ref()
            .unwrap()
            .runtime
            .as_ref()
            .unwrap();
        assert_eq!(
            runtime.global("status"),
            Some(&op_js::JsValue::String("CURRENT".into()))
        );
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
    }

    #[test]
    fn g3_text_content_churn_recycles_unwrapped_nodes_and_preserves_held_text() {
        let mut engine = Engine::new();
        engine.set_html_page("<body><p id='target'>before</p><script>var target=document.getElementById('target');var held=target.firstChild;</script></body>", 640, 480);
        let prepared = engine.active_document.as_mut().unwrap();
        let runtime = prepared.runtime.as_mut().unwrap();
        for _ in 0..500 {
            runtime.eval_script("target.textContent='next';").unwrap();
            scripts::apply_dom_operations(&mut prepared.document, runtime);
            runtime.eval_script("if(held.data!=='before' || held.parentNode!==null)throw new Error('held text identity lost');").unwrap();
            scripts::collect_at_idle(&mut prepared.document, runtime, true);
        }
        assert!(prepared.document.reserved_slots() < 20);
        assert!(prepared.document.gc_telemetry().reclaimed >= 499);
        assert_eq!(prepared.document.gc_telemetry().failed, 0);
    }

    #[test]
    fn g3_native_pressure_collects_unwrapped_garbage_without_js_heap_pressure() {
        let mut engine = Engine::new();
        engine.set_html_page("<body><script>var keep=42;</script></body>", 640, 480);
        let prepared = engine.active_document.as_mut().unwrap();
        let baseline = prepared.document.len();
        for _ in 0..17_501 {
            prepared.document.create_text("native-only orphan");
        }
        let runtime = prepared.runtime.as_mut().unwrap();
        let before = runtime.automatic_gc_runs();
        scripts::collect_at_idle(&mut prepared.document, runtime, false);
        assert_eq!(runtime.automatic_gc_runs(), before + 1);
        assert_eq!(prepared.document.len(), baseline);
        assert_eq!(prepared.document.gc_telemetry().reclaimed, 17_501);
        assert_eq!(
            prepared.document.allocation_headroom(20_000),
            20_000 - baseline
        );
    }

    #[test]
    fn g3_pending_timer_owns_native_detached_node_until_cancellation() {
        let mut engine = Engine::new();
        engine.set_html_page("<body><script>var tid;function stage(){var node=document.createElement('div');tid=setTimeout(function(){document.body.appendChild(node);},60000);}stage();</script></body>", 640, 480);
        let prepared = engine.active_document.as_mut().unwrap();
        let before = prepared.document.len();
        let runtime = prepared.runtime.as_mut().unwrap();
        scripts::collect_at_idle(&mut prepared.document, runtime, true);
        assert_eq!(prepared.document.len(), before);
        runtime.eval_script("clearTimeout(tid);").unwrap();
        scripts::collect_at_idle(&mut prepared.document, runtime, true);
        assert_eq!(prepared.document.len(), before - 1);
        assert_eq!(prepared.document.gc_telemetry().failed, 0);
    }

    #[test]
    fn g3_native_gc_keeps_query_backing_tree_then_releases_it_and_weak_resources() {
        let mut engine = Engine::new();
        engine.set_html_page("<body><section id='gone'><span id='leaf'>retained</span></section><script>var list=document.getElementById('gone').querySelectorAll('span');</script></body>", 640, 480);
        let prepared = engine.active_document.as_mut().unwrap();
        let parent = prepared
            .document
            .children(prepared.document.root())
            .iter()
            .copied()
            .flat_map(|html| prepared.document.children(html).iter().copied())
            .flat_map(|body| prepared.document.children(body).iter().copied())
            .find(|id| {
                prepared
                    .document
                    .element(*id)
                    .is_some_and(|el| el.tag_name == "section")
            })
            .unwrap();
        prepared
            .linked_stylesheet_texts
            .insert(parent, "section{color:red}".into());
        prepared
            .stylesheet_addresses
            .insert(parent, "file:retained.css".into());
        let image = std::sync::Arc::new(
            op_image::RasterImage::from_premultiplied_bgra(1, 1, vec![0, 0, 255, 255]).unwrap(),
        );
        prepared.images.elements.insert(parent, image.clone());
        prepared.images.backgrounds.insert(parent, image.clone());
        prepared
            .images
            .generated
            .masks
            .insert((parent, op_css::PseudoElement::Before), image.clone());
        prepared
            .images
            .generated
            .insert((parent, op_css::PseudoElement::Before, 0), image);
        prepared.scroll_offsets.insert(parent.index(), 10);
        prepared.scroll_left_offsets.insert(parent.index(), 20);
        let runtime = prepared.runtime.as_mut().unwrap();
        runtime
            .eval_script("document.getElementById('gone').remove();")
            .unwrap();
        scripts::apply_dom_operations(&mut prepared.document, runtime);
        scripts::collect_at_idle(&mut prepared.document, runtime, true);
        assert!(prepared.document.node(parent).is_some());
        runtime.eval_script("var leaf=list[0];var parent=leaf.parentNode;document.body.appendChild(parent);if(document.getElementById('leaf')!==leaf)throw new Error('query identity lost');parent.remove();list=null;leaf=null;parent=null;").unwrap();
        scripts::apply_dom_operations(&mut prepared.document, runtime);
        scripts::collect_at_idle(&mut prepared.document, runtime, true);
        prepared.prune_native_resources();
        prepared.refresh_styles();
        assert!(prepared.document.node(parent).is_none());
        assert!(!prepared.linked_stylesheet_texts.contains_key(&parent));
        assert!(!prepared.stylesheet_addresses.contains_key(&parent));
        assert!(!prepared.images.elements.contains_key(&parent));
        assert!(!prepared.images.backgrounds.contains_key(&parent));
        assert!(
            !prepared
                .images
                .generated
                .masks
                .contains_key(&(parent, op_css::PseudoElement::Before))
        );
        assert!(!prepared.images.generated.content.contains_key(&(
            parent,
            op_css::PseudoElement::Before,
            0
        )));
        assert!(!prepared.scroll_offsets.contains_key(&parent.index()));
        assert!(!prepared.scroll_left_offsets.contains_key(&parent.index()));
        assert!(prepared.computed_styles.style_for(parent).is_none());
        assert_eq!(prepared.document.gc_telemetry().failed, 0);
    }

    #[test]
    fn g3_native_gc_waits_until_parser_releases_open_element_handles() {
        let mut engine = Engine::new();
        engine.set_html_page("<body><section id='removed'><script>document.getElementById('removed').remove();for(var i=0;i<300;i=i+1){var garbage={index:i};}garbage=null;</script><p>Parser still uses the detached section</p></section><p id='kept'>Connected</p></body>", 640, 480);
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
        let prepared = engine.active_document.as_ref().unwrap();
        assert_eq!(prepared.document.gc_telemetry().failed, 0);
        assert!(prepared.document.gc_telemetry().reclaimed > 0);
        let mut stack = vec![prepared.document.root()];
        let mut connected = 0;
        while let Some(id) = stack.pop() {
            connected += 1;
            stack.extend(prepared.document.children(id).iter().copied());
        }
        assert_eq!(prepared.document.len(), connected);
    }

    #[test]
    fn click_schedules_timer_then_tick_repaints_page() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<div id='button' style='display:block;width:160px;height:55px;background:#ddd'>Press</div>\
             <p id='result'>Idle</p>\
             <script>document.getElementById('button').addEventListener('click',function(){\
             setTimeout(function(){document.getElementById('result').textContent='Delayed';},0);\
             });</script>",
            800,600,
        );
        let prepared = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_backgrounds_and_resources(
            &prepared.document,
            800,
            600,
            (&prepared.images.elements, &prepared.images.backgrounds),
            &prepared.images.generated,
            &prepared.computed_styles,
            &mut text::Measurer::new(),
        );
        let region = layout
            .click_regions
            .iter()
            .find(|region| {
                prepared
                    .document
                    .element(region.node)
                    .is_some_and(|element| {
                        element
                            .attributes
                            .iter()
                            .any(|attr| attr.name == "id" && attr.value == "button")
                    })
            })
            .unwrap();
        let (x, y) = (region.x + 5, region.y + 5);
        let initial = engine.click_at(x, y, 800, 600).unwrap();
        assert!(contains_text(&initial.display_list, "Idle"));
        assert!(engine.next_timer_wait().is_some());
        let after = engine
            .tick_timers(800, 600)
            .expect("click timer updated page");
        assert!(contains_text(&after.display_list, "Delayed"));
        assert!(!contains_text(&after.display_list, "Idle"));
        assert_eq!(engine.active_script_report().unwrap().mutations, 1);
    }

    #[test]
    fn m420_dynamic_inserted_element_click_listener_repaints() {
        let mut engine = Engine::new();
        let page = engine.set_html_page(
            concat!(
                "<body><script>",
                "var button=document.createElement('p');",
                "button.id='dynamic-press';",
                "button.textContent='PRESS-M420';",
                "button.addEventListener('click',function(){",
                " button.textContent='CLICK-M420';",
                "});",
                "document.body.appendChild(button);",
                "</script>"
            ),
            800,
            600,
        );
        assert!(page.commands.iter().any(|cmd| matches!(
            cmd,op_paint::PaintCommand::Text{text,..} if text.contains("PRESS-M420")
        )));
        let active = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_backgrounds_and_resources(
            &active.document,
            800,
            600,
            (&active.images.elements, &active.images.backgrounds),
            &active.images.generated,
            &active.computed_styles,
            &mut text::Measurer::new(),
        );
        let region = layout
            .click_regions
            .iter()
            .find(|region| {
                active.document.element(region.node).is_some_and(|element| {
                    element
                        .attributes
                        .iter()
                        .any(|attr| attr.name == "id" && attr.value == "dynamic-press")
                })
            })
            .expect("dynamic node has real layout click bounds");
        let (x, y) = (region.x + 2, region.y + 2);
        let repainted = engine
            .click_at(x, y, 800, 600)
            .expect("dynamic listener causes repaint");
        assert!(repainted.display_list.commands.iter().any(|cmd| matches!(
            cmd,op_paint::PaintCommand::Text{text,..} if text.contains("CLICK-M420")
        )));
    }

    #[test]
    fn native_dom_click_dispatch_changes_retained_page_text() {
        let mut engine = Engine::new();
        let initial = engine.set_html_page(
            "<div id='activate' style='display:block;width:180px;height:50px;                background:#eeeeee'>Press</div>             <p id='result'>Before</p>             <script>var count=0;             document.getElementById('activate').addEventListener('click',               function(event){count=count+1;               document.getElementById('result').textContent='Count '+count;});             </script>", 800, 600
        );
        assert!(contains_text(&initial, "Before"));
        let active = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_backgrounds_and_resources(
            &active.document,
            800,
            600,
            (&active.images.elements, &active.images.backgrounds),
            &active.images.generated,
            &active.computed_styles,
            &mut text::Measurer::new(),
        );
        let region = layout
            .click_regions
            .iter()
            .find(|region| {
                active.document.element(region.node).is_some_and(|e| {
                    e.attributes
                        .iter()
                        .any(|a| a.name == "id" && a.value == "activate")
                })
            })
            .expect("clickable block has real layout bounds");
        let (x, y) = (region.x + 3, region.y + 3);
        assert!(region.width > 20 && region.height > 20);
        assert!(engine.click_at(0, 0, 800, 600).is_none());
        let first = engine.click_at(x, y, 800, 600).unwrap();
        assert!(contains_text(&first.display_list, "Count 1"));
        assert!(!contains_text(&first.display_list, "Before"));
        let second = engine.click_at(x, y, 800, 600).unwrap();
        assert!(contains_text(&second.display_list, "Count 2"));
        assert!(contains_text(
            &engine.reflow(600, 400).unwrap().display_list,
            "Count 2"
        ));
        assert_eq!(engine.active_script_report().unwrap().mutations, 2);
    }

    #[test]
    fn m432b_real_hit_test_click_is_trusted_but_programmatic_click_is_not() {
        let mut engine = Engine::new();
        engine.set_html_page(
            concat!(
                "<body><button id='press' style='display:block;width:220px;",
                "height:70px;background:#ddd'>CLICK</button>",
                "<p id='result'>WAIT</p><script>",
                "var press=document.getElementById('press');",
                "var seen='';",
                "press.addEventListener('click',function(e){",
                "seen=seen+(e.isTrusted?'T':'U');",
                "document.getElementById('result').textContent='M432B-'+seen;",
                "});",
                "press.click();",
                "</script></body>"
            ),
            800,
            600,
        );
        let active = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_backgrounds_and_resources(
            &active.document,
            800,
            600,
            (&active.images.elements, &active.images.backgrounds),
            &active.images.generated,
            &active.computed_styles,
            &mut text::Measurer::new(),
        );
        let region = layout
            .click_regions
            .iter()
            .find(|region| {
                active.document.element(region.node).is_some_and(|element| {
                    element
                        .attributes
                        .iter()
                        .any(|attr| attr.name == "id" && attr.value == "press")
                })
            })
            .expect("real clickable button region");
        let page = engine
            .click_at(region.x + 3, region.y + 3, 800, 600)
            .expect("trusted hit-tested native click updates DOM");
        assert!(contains_text(&page.display_list, "M432B-UT"));
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
    }

    #[test]
    fn g3_engine_reports_live_reachability_after_the_post_parser_gc() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><script>var keep={};keep.self=keep;var lost={};lost.self=lost;lost=null;</script></body>",
            500,350
        );
        let report = engine.active_script_heap_reachability().unwrap().unwrap();
        assert!(report.reachable_objects > 0);
        assert_eq!(
            report.unreachable_objects, 0,
            "post-parser checkpoint swept orphans"
        );
        let telemetry = engine.active_script_gc_telemetry().unwrap();
        assert_eq!(
            telemetry.live_objects,
            report.reachable_objects + report.unreachable_objects
        );
        assert_eq!(
            telemetry.live_environments,
            report.reachable_environments + report.unreachable_environments
        );

        engine.set_html_page("<body><p>Pure static</p></body>", 500, 350);
        assert!(
            engine.active_script_heap_reachability().is_none(),
            "static pages do not need a JS VM for memory statistics"
        );
    }

    #[test]
    fn r11_nested_wheel_scroll_chains_to_parent_at_inner_boundary() {
        let mut engine = Engine::new();
        engine.set_html_page(
            concat!(
                "<body><div id='outer' style='height:80px;width:170px;overflow:auto'>",
                "<div id='inner' style='height:40px;width:110px;overflow:auto'>",
                "<div style='height:120px;background:red'></div></div>",
                "<div style='height:200px;background:blue'></div>",
                "</div></body>"
            ),
            500,
            350,
        );
        let prepared = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_scrolling(
            &prepared.document,
            500,
            350,
            (&prepared.images.elements, &prepared.images.backgrounds),
            &prepared.images.generated,
            (&prepared.computed_styles, prepared.current_scroll_offsets()),
            &mut text::Measurer::new(),
        );
        assert_eq!(layout.scroll_containers.len(), 2);
        let inner = layout
            .scroll_containers
            .iter()
            .min_by_key(|c| c.rect.width)
            .unwrap();
        let outer = layout
            .scroll_containers
            .iter()
            .max_by_key(|c| c.rect.width)
            .unwrap();
        assert!(inner.max_scroll_top >= 80);
        assert!(outer.max_scroll_top > 0);
        let node_inner = inner.node.index();
        let node_outer = outer.node.index();
        let (x, y) = (inner.rect.x + 8, inner.rect.y + 8);
        assert!(engine.scroll_at(x, y, 72, 500, 350).is_some());
        assert_eq!(
            engine
                .active_document
                .as_ref()
                .unwrap()
                .scroll_offsets
                .get(&node_inner),
            Some(&72)
        );
        assert!(engine.scroll_at(x, y, 72, 500, 350).is_some());
        assert_eq!(
            engine
                .active_document
                .as_ref()
                .unwrap()
                .scroll_offsets
                .get(&node_inner),
            Some(&80)
        );
        assert!(
            engine.scroll_at(x, y, 72, 500, 350).is_some(),
            "outer container must accept excess wheel after child reaches its limit"
        );
        assert!(
            engine
                .active_document
                .as_ref()
                .unwrap()
                .scroll_offsets
                .get(&node_outer)
                .is_some_and(|offset| *offset > 0)
        );
    }

    #[test]
    fn r11_wheel_scrolls_nested_container_and_reports_document_fallback_when_exhausted() {
        let mut engine = Engine::new();
        engine.set_html_page(
            concat!(
                "<body><div id='pane' style='width:150px;height:40px;overflow:auto'>",
                "<div id='red' style='height:40px;background:red'></div>",
                "<div id='blue' style='height:40px;background:blue'></div>",
                "</div><p>Bottom</p></body>"
            ),
            500,
            350,
        );
        let active = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_scrolling(
            &active.document,
            500,
            350,
            (&active.images.elements, &active.images.backgrounds),
            &active.images.generated,
            (&active.computed_styles, active.current_scroll_offsets()),
            &mut text::Measurer::new(),
        );
        let rect = layout
            .scroll_containers
            .iter()
            .find(|region| region.max_scroll_top > 0)
            .expect("real overflow container")
            .rect;
        let next = engine
            .scroll_at(rect.x + 10, rect.y + 10, 72, 500, 350)
            .expect("nested wheel event must change scroll position");
        assert!(next.display_list.commands.iter().any(|cmd| {
            let op_paint::PaintCommand::Clipped { rect, command } = cmd else {
                return false;
            };
            matches!(command.as_ref(),op_paint::PaintCommand::FillRect{y,color,..}
                if color.b==255 && color.r==0 && *y==rect.y)
        }));
        assert!(
            engine
                .scroll_at(rect.x + 10, rect.y + 10, 72, 500, 350)
                .is_none(),
            "at scroll end the native document wheel fallback must run"
        );
        assert!(
            engine
                .scroll_at(rect.x + rect.width + 60, rect.y + 10, 72, 500, 350)
                .is_none(),
            "outside the scrollable element must not hijack document wheel"
        );
        assert!(
            engine
                .scroll_at(rect.x + 10, rect.y + 10, -72, 500, 350)
                .is_some(),
            "wheel up restores the first child"
        );
    }

    #[test]
    fn r12b_scrollbar_pixels_and_track_click_share_real_layout_geometry() {
        let mut engine = Engine::new();
        let display = engine.set_html_page(
            concat!(
                "<div id='pane' style='width:130px;height:50px;overflow:auto'>",
                "<div id='content' style='height:180px;background:red'>TEXT</div></div>",
                "<script>var hits=0;document.getElementById('pane').addEventListener('click',function(){hits=hits+1;});</script>"
            ),
            500,
            300,
        );
        let bar = display
            .commands
            .iter()
            .find_map(|command| {
                if let op_paint::PaintCommand::Scrollbar { track, thumb } = command {
                    Some((*track, *thumb))
                } else {
                    None
                }
            })
            .expect("overflow auto must paint a visible scrollbar");
        assert_eq!(bar.0.width, 10);
        assert!(bar.1.height < bar.0.height);
        let page = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_scrolling(
            &page.document,
            500,
            300,
            (&page.images.elements, &page.images.backgrounds),
            &page.images.generated,
            (&page.computed_styles, page.current_scroll_offsets()),
            &mut text::Measurer::new(),
        );
        let container = layout.scroll_containers.first().unwrap();
        assert_eq!(container.scrollbar_geometry().unwrap().track, bar.0);
        let target_x = bar.0.x + bar.0.width / 2;
        let target_y = bar.0.y + bar.0.height - 2;
        let changed = engine.click_at(target_x, target_y, 500, 300).unwrap();
        assert!(changed.display_list.commands.iter().any(|command| {
            matches!(command, op_paint::PaintCommand::Scrollbar { thumb, .. }
                if thumb.y > bar.1.y)
        }));
        let vm = engine
            .active_document
            .as_mut()
            .unwrap()
            .runtime
            .as_mut()
            .unwrap();
        assert_eq!(
            vm.global("hits"),
            Some(&op_js::JsValue::Number(0.0)),
            "scrollbar click must not dispatch a DOM click"
        );
        let actual = vm
            .dom_scroll_offsets()
            .get(&container.node.index())
            .copied()
            .unwrap();
        assert!(actual > 0 && actual <= container.max_scroll_top);
    }

    #[test]
    fn r12b_auto_hidden_and_forced_scroll_have_distinct_tracks() {
        let mut engine = Engine::new();
        let auto = engine.set_html_page(
            "<div style='height:60px;width:120px;overflow:auto'><div style='height:20px'></div></div>",
            500, 300
        );
        assert!(
            !auto
                .commands
                .iter()
                .any(|c| matches!(c, op_paint::PaintCommand::Scrollbar { .. }))
        );
        let hidden = engine.set_html_page(
            "<div style='height:40px;width:120px;overflow:hidden'><div style='height:180px'></div></div>",
            500, 300
        );
        assert!(
            !hidden
                .commands
                .iter()
                .any(|c| matches!(c, op_paint::PaintCommand::Scrollbar { .. }))
        );
        let forced = engine.set_html_page(
            "<div style='height:60px;width:120px;overflow:scroll'><div style='height:20px'></div></div>",
            500, 300
        );
        let (track, thumb) = forced
            .commands
            .iter()
            .find_map(|c| {
                if let op_paint::PaintCommand::Scrollbar { track, thumb } = c {
                    Some((track, thumb))
                } else {
                    None
                }
            })
            .expect("overflow scroll retains its visible inactive track");
        assert_eq!(track.height, thumb.height);
    }

    #[test]
    fn r12e_horizontal_wheel_and_track_click_shift_real_painted_children() {
        let mut engine = Engine::new();
        let first = engine.set_html_page(
            concat!(
                "<body><div id='pane' style='width:120px;height:60px;overflow-x:auto;overflow-y:hidden'>",
                "<div id='wide' style='width:300px;height:40px;background:red'>",
                "<div id='marker' style='width:35px;height:28px;margin-left:200px;background:blue'></div>",
                "</div></div></body>"
            ),
            500, 350,
        );
        let bar = first
            .commands
            .iter()
            .find_map(|cmd| {
                if let op_paint::PaintCommand::HorizontalScrollbar { track, thumb } = cmd {
                    Some((*track, *thumb))
                } else {
                    None
                }
            })
            .expect("real horizontal excess should paint an overlay track");
        assert!(bar.1.width < bar.0.width);
        let painted_blue_x = |list: &op_paint::DisplayList| {
            list.commands
                .iter()
                .find_map(|cmd| match cmd {
                    op_paint::PaintCommand::Clipped { command, .. } => match command.as_ref() {
                        op_paint::PaintCommand::FillRect { x, color, .. }
                            if color.b == 255 && color.r == 0 =>
                        {
                            Some(*x)
                        }
                        _ => None,
                    },
                    _ => None,
                })
                .expect("blue marker retains clipped paint geometry")
        };
        let before_x = painted_blue_x(&first);
        let after = engine
            .scroll_horizontal_at(bar.0.x + 15, bar.0.y - 15, 72, 500, 350)
            .unwrap();
        assert_eq!(painted_blue_x(&after.display_list), before_x - 72);
        let page = engine.active_document.as_ref().unwrap();
        let node = page
            .scroll_left_offsets
            .iter()
            .next()
            .map(|(node, _)| *node)
            .unwrap();
        assert_eq!(page.scroll_left_offsets[&node], 72);
        let new_bar = after
            .display_list
            .commands
            .iter()
            .find_map(|cmd| {
                if let op_paint::PaintCommand::HorizontalScrollbar { track, thumb } = cmd {
                    Some((*track, *thumb))
                } else {
                    None
                }
            })
            .unwrap();
        assert!(new_bar.1.x > bar.1.x);
        engine
            .click_at(new_bar.0.x + new_bar.0.width - 2, new_bar.0.y + 5, 500, 350)
            .expect("track click must update scroll and repaint");
        let page = engine.active_document.as_ref().unwrap();
        assert!(page.scroll_left_offsets[&node] > 72);
        assert!(
            engine
                .scroll_horizontal_at(new_bar.0.x - 40, new_bar.0.y, 72, 500, 350)
                .is_none()
        );
    }

    #[test]
    fn r12d_nested_scrollbar_respects_ancestor_clip_in_pixels_and_input() {
        let mut engine = Engine::new();
        let display = engine.set_html_page(
            concat!(
                "<div id='outer' style='height:70px;width:230px;overflow:auto'>",
                "<div style='height:50px'></div>",
                "<div id='inner' style='height:100px;width:90px;overflow:scroll'>",
                "<div style='height:220px;background:blue'></div></div></div>"
            ),
            500,
            350,
        );
        let prepared = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_scrolling(
            &prepared.document,
            500,
            350,
            (&prepared.images.elements, &prepared.images.backgrounds),
            &prepared.images.generated,
            (&prepared.computed_styles, prepared.current_scroll_offsets()),
            &mut text::Measurer::new(),
        );
        let inner = layout
            .scroll_containers
            .iter()
            .find(|s| s.rect.width == 90)
            .unwrap();
        let outer = layout
            .scroll_containers
            .iter()
            .find(|s| s.rect.width == 230)
            .unwrap();
        assert_eq!(inner.clip, Some(outer.rect));
        assert_eq!(outer.clip, None);
        let track = inner.scrollbar_geometry().unwrap().track;
        let hidden_y = inner.rect.y + inner.rect.height - 5;
        let x = track.x + 5;
        assert!(hidden_y >= outer.rect.y + outer.rect.height);
        assert!(!inner.visible_at(x, hidden_y));
        assert!(inner.scroll_top_at_track_point(x, hidden_y).is_none());
        assert!(display.commands.iter().any(|command| {
            matches!(command,
                op_paint::PaintCommand::Clipped { rect, command }
                if *rect == outer.rect
                    && matches!(command.as_ref(), op_paint::PaintCommand::Scrollbar { track: painted, .. } if *painted == track))
        }));
        assert!(engine.scroll_at(x - 5, hidden_y, 72, 500, 350).is_none());
        assert!(engine.click_at(x, hidden_y, 500, 350).is_none());
    }

    #[test]
    fn r12c_drag_captures_inner_thumb_and_clamps_beyond_track_without_dom_clicks() {
        let mut engine = Engine::new();
        engine.set_html_page(
            concat!(
                "<div id='outer' style='height:120px;width:240px;overflow:auto'>",
                "<div style='height:25px'>OUTER</div>",
                "<div id='inner' style='height:60px;width:100px;overflow:auto'>",
                "<div style='height:240px;background:blue'></div></div>",
                "<div style='height:190px;background:red'></div></div>",
                "<script>var hits=0;document.getElementById('inner').addEventListener('click',",
                "function(){hits=hits+1;});</script>"
            ),
            500,
            320,
        );
        let page = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_scrolling(
            &page.document,
            500,
            320,
            (&page.images.elements, &page.images.backgrounds),
            &page.images.generated,
            (&page.computed_styles, page.current_scroll_offsets()),
            &mut text::Measurer::new(),
        );
        assert_eq!(layout.scroll_containers.len(), 2);
        let inner = layout
            .scroll_containers
            .iter()
            .min_by_key(|r| r.rect.width)
            .unwrap();
        let outer = layout
            .scroll_containers
            .iter()
            .max_by_key(|r| r.rect.width)
            .unwrap();
        let inner_node = inner.node.index();
        let outer_node = outer.node.index();
        let geometry = inner.scrollbar_geometry().unwrap();
        let x = geometry.thumb.x + 3;
        let y = geometry.thumb.y + geometry.thumb.height / 2;
        assert!(!engine.start_scrollbar_drag_at(5, 5, 500, 320));
        assert!(engine.start_scrollbar_drag_at(x, y, 500, 320));
        assert_eq!(engine.scrollbar_drag.unwrap().node, inner_node);
        assert!(engine.move_scrollbar_drag_to(y + 300, 500, 320).is_some());
        {
            let vm = engine
                .active_document
                .as_ref()
                .unwrap()
                .runtime
                .as_ref()
                .unwrap();
            assert_eq!(
                vm.dom_scroll_offsets().get(&inner_node),
                Some(&inner.max_scroll_top)
            );
            assert_eq!(vm.dom_scroll_offsets().get(&outer_node), None);
            assert_eq!(vm.global("hits"), Some(&op_js::JsValue::Number(0.0)));
        }
        assert!(engine.move_scrollbar_drag_to(y - 500, 500, 320).is_some());
        {
            let vm = engine
                .active_document
                .as_ref()
                .unwrap()
                .runtime
                .as_ref()
                .unwrap();
            assert!(!vm.dom_scroll_offsets().contains_key(&inner_node));
        }
        engine.end_scrollbar_drag();
        assert!(engine.scrollbar_drag.is_none());
        assert!(engine.move_scrollbar_drag_to(y + 200, 500, 320).is_none());
        assert!(engine.start_scrollbar_drag_at(x, y, 500, 320));
        engine.set_html_page("<p>Different page</p>", 500, 320);
        assert!(
            engine.scrollbar_drag.is_none(),
            "new document must invalidate capture"
        );
    }

    #[test]
    fn r12c_drag_scrolls_scriptless_page_and_preserves_pointer_offset() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<div style='height:80px;width:170px;overflow:auto'><div style='height:260px;background:blue'></div></div>",
            500, 320,
        );
        let page = engine.active_document.as_ref().unwrap();
        assert!(page.runtime.is_none());
        let layout = layout_document_with_scrolling(
            &page.document,
            500,
            320,
            (&page.images.elements, &page.images.backgrounds),
            &page.images.generated,
            (&page.computed_styles, page.current_scroll_offsets()),
            &mut text::Measurer::new(),
        );
        let region = layout.scroll_containers.first().unwrap();
        let bar = region.scrollbar_geometry().unwrap();
        let x = bar.thumb.x + 2;
        let y = bar.thumb.y + bar.thumb.height - 2;
        assert!(engine.start_scrollbar_drag_at(x, y, 500, 320));
        assert!(engine.move_scrollbar_drag_to(y + 20, 500, 320).is_some());
        let offset = engine
            .active_document
            .as_ref()
            .unwrap()
            .scroll_offsets
            .get(&region.node.index())
            .copied()
            .unwrap();
        assert_eq!(
            offset,
            region
                .scroll_top_for_thumb_drag(y + 20, bar.thumb.height - 2)
                .unwrap()
        );
        assert!(offset > 0 && offset < region.max_scroll_top);
        assert!(engine.move_scrollbar_drag_to(y + 20, 500, 320).is_none());
        engine.end_scrollbar_drag();
    }

    #[test]
    fn r12b_track_click_scrolls_page_without_a_javascript_vm() {
        let mut engine = Engine::new();
        let page = engine.set_html_page(
            "<div style='height:48px;width:130px;overflow:auto'><div style='height:165px;background:blue'></div></div>",
            500, 300,
        );
        let (track, start_thumb) = page
            .commands
            .iter()
            .find_map(|cmd| {
                if let op_paint::PaintCommand::Scrollbar { track, thumb } = cmd {
                    Some((*track, *thumb))
                } else {
                    None
                }
            })
            .unwrap();
        assert!(engine.active_document.as_ref().unwrap().runtime.is_none());
        let changed = engine
            .click_at(track.x + 5, track.y + track.height - 2, 500, 300)
            .unwrap();
        assert!(
            engine
                .active_document
                .as_ref()
                .unwrap()
                .scroll_offsets
                .values()
                .any(|offset| *offset > 0)
        );
        assert!(changed.display_list.commands.iter().any(|cmd| {
            matches!(cmd, op_paint::PaintCommand::Scrollbar { thumb, .. } if thumb.y > start_thumb.y)
        }));
    }

    #[test]
    fn r12_script_reads_clamped_scroll_top_before_and_after_resize() {
        let mut engine = Engine::new();
        engine.set_html_page(
            concat!(
                "<div id='pane' style='width:160px;height:40px;overflow:auto'>",
                "<div style='height:120px;background:blue'></div></div>",
                "<script>document.getElementById('pane').scrollTop=99999;</script>"
            ),
            500,
            160,
        );
        let page = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_scrolling(
            &page.document,
            500,
            160,
            (&page.images.elements, &page.images.backgrounds),
            &page.images.generated,
            (&page.computed_styles, page.current_scroll_offsets()),
            &mut text::Measurer::new(),
        );
        let region = layout.scroll_containers.first().unwrap();
        let maximum = region.max_scroll_top;
        let node = region.node.index();
        assert!(maximum > 0);
        assert_eq!(region.scroll_top, maximum);

        {
            let vm = engine
                .active_document
                .as_mut()
                .unwrap()
                .runtime
                .as_mut()
                .unwrap();
            assert_eq!(vm.dom_scroll_offsets().get(&node), Some(&maximum));
            vm.eval_script("var actual=document.getElementById('pane').scrollTop;")
                .unwrap();
            assert_eq!(
                vm.global("actual"),
                Some(&op_js::JsValue::Number(maximum as f64))
            );
            vm.eval_script("document.getElementById('pane').scrollTop=99999;var again=document.getElementById('pane').scrollTop;").unwrap();
            assert_eq!(
                vm.global("again"),
                Some(&op_js::JsValue::Number(maximum as f64))
            );
        }

        {
            let prepared = engine.active_document.as_mut().unwrap();
            let vm = prepared.runtime.as_mut().unwrap();
            vm.eval_script("document.getElementById('pane').setAttribute('style','width:160px;height:200px;overflow:auto');").unwrap();
            let changed = scripts::apply_dom_operations(&mut prepared.document, vm);
            assert!(changed > 0);
            prepared.refresh_styles();
        }

        engine.reflow(500, 400).unwrap();
        let vm = engine
            .active_document
            .as_mut()
            .unwrap()
            .runtime
            .as_mut()
            .unwrap();
        vm.eval_script("var afterResize=document.getElementById('pane').scrollTop;")
            .unwrap();
        assert_eq!(vm.global("afterResize"), Some(&op_js::JsValue::Number(0.0)));
        vm.eval_script("document.getElementById('pane').scrollTop=40;var noOverflow=document.getElementById('pane').scrollTop;").unwrap();
        assert_eq!(vm.global("noOverflow"), Some(&op_js::JsValue::Number(0.0)));
    }

    #[test]
    fn r11_scroll_top_retargets_native_clicks_to_newly_visible_child() {
        let mut engine = Engine::new();
        engine.set_html_page(
            concat!(
                "<body><div id='viewport' style='height:42px;width:150px;overflow:auto'>",
                "<div id='first' style='height:42px;background:red'>FIRST</div>",
                "<div id='second' style='height:42px;background:blue'>SECOND</div>",
                "</div><p id='status'>WAIT</p><script>",
                "var viewport=document.getElementById('viewport');",
                "viewport.scrollTop=42;",
                "document.getElementById('first').addEventListener('click',function(){",
                "document.getElementById('status').textContent='WRONG';});",
                "document.getElementById('second').addEventListener('click',function(){",
                "document.getElementById('status').textContent='R11-SECOND';});",
                "</script></body>"
            ),
            500,
            350,
        );
        let active = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_scrolling(
            &active.document,
            500,
            350,
            (&active.images.elements, &active.images.backgrounds),
            &active.images.generated,
            (&active.computed_styles, active.current_scroll_offsets()),
            &mut text::Measurer::new(),
        );
        let first = layout
            .click_regions
            .iter()
            .find(|r| {
                active.document.element(r.node).is_some_and(|e| {
                    e.attributes
                        .iter()
                        .any(|a| a.name == "id" && a.value == "first")
                })
            })
            .unwrap();
        let second = layout
            .click_regions
            .iter()
            .find(|r| {
                active.document.element(r.node).is_some_and(|e| {
                    e.attributes
                        .iter()
                        .any(|a| a.name == "id" && a.value == "second")
                })
            })
            .unwrap();
        assert_eq!(first.height, 0);
        assert!(second.height > 0);
        let hit = engine
            .click_at(second.x + 9, second.y + 9, 500, 350)
            .unwrap();
        assert!(contains_text(&hit.display_list, "R11-SECOND"));
        assert!(!contains_text(&hit.display_list, "WRONG"));
    }

    #[test]
    fn r10_overflow_hidden_intersects_hit_region_and_blocks_hidden_clicks() {
        let mut engine = Engine::new();
        engine.set_html_page(
            concat!(
                "<body><div id='outer' style='display:block;width:150px;height:40px;",
                "overflow:hidden'>",
                "<div id='inner' style='display:block;width:150px;height:140px;",
                "background:red'>CLICK</div></div>",
                "<p id='result'>WAIT</p><script>",
                "document.getElementById('inner').addEventListener('click',function(){",
                "document.getElementById('result').textContent='R10-HIT-OK';",
                "});</script>"
            ),
            500,
            350,
        );
        let active = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_backgrounds_and_resources(
            &active.document,
            500,
            350,
            (&active.images.elements, &active.images.backgrounds),
            &active.images.generated,
            &active.computed_styles,
            &mut text::Measurer::new(),
        );
        let by_id = |name: &str| {
            *layout
                .click_regions
                .iter()
                .find(|region| {
                    active.document.element(region.node).is_some_and(|element| {
                        element
                            .attributes
                            .iter()
                            .any(|attr| attr.name == "id" && attr.value == name)
                    })
                })
                .expect("identified hit region")
        };
        let outer = by_id("outer");
        let inner = by_id("inner");
        assert_eq!(
            inner.height, 40,
            "descendant hit area must end at clipping edge"
        );
        assert_eq!(inner.y, outer.y);
        let visible = engine.click_at(inner.x + 8, inner.y + 8, 500, 350).unwrap();
        assert!(contains_text(&visible.display_list, "R10-HIT-OK"));
        let hidden = engine.click_at(inner.x + 8, inner.y + inner.height + 8, 500, 350);
        assert!(
            hidden.is_none(),
            "clipped-away child must not receive a native click"
        );
    }

    #[test]
    fn m429b_native_click_triggers_global_only_listeners_and_repaints() {
        let mut engine = Engine::new();
        engine.set_html_page(
            concat!(
                "<div id='press' style='display:block;width:210px;height:70px;background:#ddd'>",
                "CLICK ME</div><p id='result'>WAIT</p><script>",
                "var trace='';",
                "window.addEventListener('click',function(e){",
                "if(e.eventPhase===1&&e.target.id==='press')trace=trace+'W';},true);",
                "document.addEventListener('click',function(e){",
                "if(e.eventPhase===1)trace=trace+'D';},true);",
                "document.addEventListener('click',function(e){",
                "if(e.eventPhase===3)trace=trace+'d';});",
                "window.addEventListener('click',function(e){",
                "if(e.eventPhase===3)trace=trace+'w';",
                "document.getElementById('result').textContent='M429B-'+trace;",
                "});",
                "</script>"
            ),
            800,
            600,
        );
        let active = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_backgrounds_and_resources(
            &active.document,
            800,
            600,
            (&active.images.elements, &active.images.backgrounds),
            &active.images.generated,
            &active.computed_styles,
            &mut text::Measurer::new(),
        );
        let region = layout
            .click_regions
            .iter()
            .find(|region| {
                active.document.element(region.node).is_some_and(|element| {
                    element
                        .attributes
                        .iter()
                        .any(|attr| attr.name == "id" && attr.value == "press")
                })
            })
            .expect("real native click hit region");
        let result = engine
            .click_at(region.x + 3, region.y + 3, 800, 600)
            .expect("document/window click listeners must trigger dispatch");
        assert!(contains_text(&result.display_list, "M429B-WDdw"));
        assert_eq!(engine.active_script_report().unwrap().failed, 0);
    }

    #[test]
    fn native_click_on_child_bubbles_to_parent_listener() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<div id='outer' style='display:block;width:240px;height:110px;background:#ddd'>               <div id='inner' style='display:block;width:110px;height:40px;background:#bbb'>Click</div>             </div><p id='result'>Before</p><script>             document.getElementById('outer').addEventListener('click',function(event){               document.getElementById('result').textContent=                 event.target.id+':'+event.currentTarget.id+':'+event.eventPhase;             });</script>",
            800, 600,
        );
        let active = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_backgrounds_and_resources(
            &active.document,
            800,
            600,
            (&active.images.elements, &active.images.backgrounds),
            &active.images.generated,
            &active.computed_styles,
            &mut text::Measurer::new(),
        );
        let inner = layout
            .click_regions
            .iter()
            .find(|region| {
                active.document.element(region.node).is_some_and(|e| {
                    e.attributes
                        .iter()
                        .any(|a| a.name == "id" && a.value == "inner")
                })
            })
            .unwrap();
        let (x, y) = (inner.x + 5, inner.y + 5);
        let next = engine
            .click_at(x, y, 800, 600)
            .expect("click bubbles to parent");
        assert!(contains_text(&next.display_list, "inner:outer:3"));
        assert_eq!(engine.active_script_report().unwrap().mutations, 1);
    }

    #[test]
    fn early_parser_script_listener_can_find_node_inserted_after_script() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<div id='early' style='display:block;width:180px;height:60px'>Click</div>             <script>document.getElementById('early').addEventListener('click',             function(){document.getElementById('late').textContent='Handled';});</script>             <p id='late'>Before</p>",
            800, 600,
        );
        let prepared = engine.active_document.as_ref().unwrap();
        let layout = layout_document_with_backgrounds_and_resources(
            &prepared.document,
            800,
            600,
            (&prepared.images.elements, &prepared.images.backgrounds),
            &prepared.images.generated,
            &prepared.computed_styles,
            &mut text::Measurer::new(),
        );
        let region = layout
            .click_regions
            .iter()
            .find(|region| {
                prepared
                    .document
                    .element(region.node)
                    .is_some_and(|element| {
                        element
                            .attributes
                            .iter()
                            .any(|attribute| attribute.name == "id" && attribute.value == "early")
                    })
            })
            .expect("early clickable element");
        let page = engine
            .click_at(region.x + 3, region.y + 3, 800, 600)
            .expect("handler registered before the later element persists");
        assert!(contains_text(&page.display_list, "Handled"));
    }

    #[test]
    fn inline_page_script_changes_visible_text_and_reflow_keeps_the_mutation() {
        let mut engine = Engine::new();
        let list = engine.set_html_page(
            "<!doctype html><html><body><h1 id='title'>Before JS</h1>\
             <script>document.getElementById('title').textContent = 'JS works';</script>\
             </body></html>",
            800,
            600,
        );
        assert!(contains_text(&list, "JS works"));
        assert!(!contains_text(&list, "Before JS"));
        assert_eq!(engine.active_script_report().unwrap().executed, 1);
        assert_eq!(engine.active_script_report().unwrap().mutations, 1);
        let after_resize = engine.reflow(340, 380).unwrap();
        assert!(contains_text(&after_resize.display_list, "JS works"));
        assert!(!contains_text(&after_resize.display_list, "Before JS"));
    }

    #[test]
    fn inline_page_script_runs_during_real_data_url_navigation() {
        let mut engine = Engine::new();
        let html = "<p id='message'>Initial</p><script>document.getElementById('message').textContent='Updated';</script>";
        let source = format!(
            "data:text/html,{}",
            html.bytes()
                .map(|b| format!("%{b:02X}"))
                .collect::<String>()
        );
        let page = engine.navigate(&source, 800, 600).unwrap();
        assert!(contains_text(&page.display_list, "Updated"));
        assert!(!contains_text(&page.display_list, "Initial"));
        assert_eq!(engine.active_script_report().unwrap().mutations, 1);
    }

    #[test]
    fn engine_starts_in_created_state() {
        assert_eq!(Engine::new().state(), EngineState::Created);
    }

    #[test]
    fn engine_can_start() {
        let mut engine = Engine::new();
        engine.start();
        assert_eq!(engine.state(), EngineState::Running);
    }

    #[test]
    fn retains_author_style_candidates_and_errors_across_reflow() {
        fn find_tag(
            document: &op_dom::Document,
            node: op_dom::NodeId,
            tag: &str,
        ) -> Option<op_dom::NodeId> {
            if document
                .element(node)
                .is_some_and(|element| element.tag_name == tag)
            {
                return Some(node);
            }
            document
                .children(node)
                .iter()
                .find_map(|child| find_tag(document, *child, tag))
        }

        let mut engine = Engine::new();
        engine.set_html_page(
            "<style>.note { color: red } p.note { margin: 1px }</style><p class='note' style='color: blue; broken'>Styled</p>",
            800,
            600,
        );

        let paragraph = {
            let document = &engine.active_document.as_ref().unwrap().document;
            find_tag(document, document.root(), "p").unwrap()
        };
        let declarations = engine.active_styles().unwrap().declarations_for(paragraph);
        assert_eq!(declarations.len(), 3);
        assert!(declarations.iter().any(|matched| {
            matched.declaration.name == "color" && matched.source == op_css::StyleSource::Stylesheet
        }));
        assert!(declarations.iter().any(|matched| {
            matched.declaration.name == "color" && matched.source == op_css::StyleSource::Inline
        }));
        assert_eq!(engine.active_style_errors().unwrap().len(), 1);

        let computed = engine
            .active_computed_styles()
            .unwrap()
            .style_for(paragraph)
            .copied()
            .unwrap();
        assert_eq!(computed.color, op_css::CssColor::BLUE);
        assert_eq!(computed.font_size_px, 16.0);
        assert_eq!(computed.display, op_css::Display::Block);

        let retained = engine.active_styles().unwrap().clone();
        let retained_computed = engine.active_computed_styles().unwrap().clone();
        engine.reflow(320, 300).unwrap();
        assert_eq!(engine.active_styles().unwrap(), &retained);
        assert_eq!(engine.active_computed_styles().unwrap(), &retained_computed);
    }

    #[test]
    fn reflow_keeps_start_page_and_tracks_only_successful_history_changes() {
        let mut engine = Engine::new();
        assert!(engine.reflow(320, 300).is_none());
        engine.set_html_page("<p>Start page</p>", 800, 600);
        assert!(contains_text(
            &engine.reflow(320, 300).unwrap().display_list,
            "Start page"
        ));
        assert!(engine.navigation().entries().is_empty());
        assert!(engine.reload(320, 300).unwrap().is_none());
        let first = "data:text/html,%3Cp%3EFirst%3C%2Fp%3E";
        let second = "data:text/html,%3Cp%3ESecond%3C%2Fp%3E";
        engine.navigate(first, 800, 600).unwrap();
        engine.navigate(second, 800, 600).unwrap();
        engine.go_back(800, 600).unwrap();
        let history = engine.navigation().clone();
        assert!(engine.navigate("unsupported:failure", 320, 300).is_err());
        assert!(contains_text(
            &engine.reflow(320, 300).unwrap().display_list,
            "First"
        ));
        assert_eq!(engine.navigation(), &history);
        engine.go_forward(320, 300).unwrap();
        assert!(contains_text(
            &engine.reflow(800, 600).unwrap().display_list,
            "Second"
        ));
        engine.reload(800, 600).unwrap();
        assert_eq!(engine.navigation().entries().len(), 2);
        assert!(contains_text(
            &engine.reflow(320, 300).unwrap().display_list,
            "Second"
        ));
    }

    #[test]
    fn render_html_produces_text_paint_commands() {
        let mut engine = Engine::new();
        engine.start();

        let display_list = engine.render_html(
            "<html><body><h1>OPBrowser</h1><p>Own engine.</p></body></html>",
            800,
            600,
        );

        assert!(contains_text(&display_list, "OPBrowser"));
        assert!(contains_text(&display_list, "Own engine."));
    }

    #[test]
    fn author_css_reaches_layout_and_paint() {
        let display_list = Engine::new().render_html(
            "<style>.accent{color:#123456;font-size:30px;font-weight:bold}.block{display:block;color:red}.hidden{display:none}</style><p>before <span class='accent'>styled</span> after</p><span class='block'>block</span><span class='hidden'>hidden</span>",
            800,
            600,
        );

        let styled = display_list
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::Text {
                    text,
                    font_size,
                    bold,
                    color,
                    ..
                } if text == "styled" => Some((*font_size, *bold, *color)),
                _ => None,
            });
        assert_eq!(
            styled,
            Some((
                30,
                true,
                op_paint::Color {
                    r: 0x12,
                    g: 0x34,
                    b: 0x56,
                },
            ))
        );
        assert!(!contains_text(&display_list, "hidden"));

        let before_y = display_list
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::Text { text, y, .. } if text == "before " => Some(*y),
                _ => None,
            });
        let block_y = display_list
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::Text { text, y, color, .. } if text == "block" => {
                    assert_eq!(*color, op_paint::Color { r: 255, g: 0, b: 0 });
                    Some(*y)
                }
                _ => None,
            });
        assert!(before_y.is_some() && block_y.is_some() && block_y > before_y);
    }

    #[test]
    fn css_block_box_model_reaches_display_list_geometry_and_paint() {
        let display_list = Engine::new().render_html(
            "<style>.card{display:block;margin:10px 20px;padding:8px 12px;background-color:#eef2ff;border:2px solid #4338ca}</style><div class='card'>boxed</div>",
            800,
            600,
        );

        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::FillRect {
                x: 52,
                width: 696,
                color: op_paint::Color {
                    r: 0xee,
                    g: 0xf2,
                    b: 0xff
                },
                ..
            }
        )));
        assert!(
            display_list
                .commands
                .iter()
                .filter(|command| matches!(
                    command,
                    PaintCommand::FillRect {
                        color: op_paint::Color {
                            r: 0x43,
                            g: 0x38,
                            b: 0xca
                        },
                        ..
                    }
                ))
                .count()
                >= 4
        );
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, x: 66, .. } if text == "boxed"
        )));
    }

    #[test]
    fn expanded_box_model_reaches_native_display_list() {
        let display_list = Engine::new().render_html(
            "<div style='width:50%; margin:10px auto; padding:10%; box-sizing:border-box; background-color:#eef2ff; border-left:4px solid red; border-right:6px solid blue'>wide</div>",
            800,
            600,
        );

        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::FillRect {
                x: 216,
                width: 368,
                color: op_paint::Color {
                    r: 0xee,
                    g: 0xf2,
                    b: 0xff
                },
                ..
            }
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::FillRect {
                x: 216,
                width: 4,
                color: op_paint::Color { r: 255, g: 0, b: 0 },
                ..
            }
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::FillRect {
                x: 578,
                width: 6,
                color: op_paint::Color { r: 0, g: 0, b: 255 },
                ..
            }
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, x: 294, .. } if text == "wide"
        )));
    }

    #[test]
    fn expanded_selectors_reach_native_display_list() {
        let display_list = Engine::new().render_html(
            "<style>
                section[data-state=ready i] > span:first-child + span[data-kind~=accent] { color:#b42318; font-weight:bold }
                .seed ~ .tail[title$=target] { color:#0369a1; font-weight:bold }
                .blank:empty { min-height:16px; padding:4px; background-color:#f5f3ff; border:2px solid #7c3aed }
             </style>
             <section data-state='READY'><span>first</span><span data-kind='accent featured'>second</span></section>
             <p><span class='seed'>seed</span><span>middle</span><span class='tail' title='final-target'>tail</span></p>
             <div class='blank'></div>",
            800,
            600,
        );

        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text {
                text,
                bold: true,
                color: op_paint::Color { r: 0xb4, g: 0x23, b: 0x18 },
                ..
            } if text == "second"
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text {
                text,
                bold: true,
                color: op_paint::Color { r: 0x03, g: 0x69, b: 0xa1 },
                ..
            } if text == "tail"
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::FillRect {
                color: op_paint::Color {
                    r: 0xf5,
                    g: 0xf3,
                    b: 0xff
                },
                ..
            }
        )));
    }

    #[test]
    fn functional_colors_reach_text_background_and_border_paint() {
        let display_list = Engine::new().render_html(
            "<div style='color:rgb(255 0 0 / 50%); background-color:hsl(240 100% 50%); border:2px solid rgb(10 20 30); padding:4px'>colors</div>",
            800,
            600,
        );

        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text {
                text,
                color: op_paint::Color { r: 255, g: 127, b: 127 },
                ..
            } if text == "colors"
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::FillRect {
                color: op_paint::Color { r: 0, g: 0, b: 255 },
                ..
            }
        )));
        assert!(
            display_list
                .commands
                .iter()
                .filter(|command| matches!(
                    command,
                    PaintCommand::FillRect {
                        color: op_paint::Color {
                            r: 10,
                            g: 20,
                            b: 30
                        },
                        ..
                    }
                ))
                .count()
                >= 4
        );
    }

    #[test]
    fn text_alignment_and_line_height_reach_display_list_geometry() {
        let display_list = Engine::new().render_html(
            "<p style='width:300px;text-align:center'>align</p><p style='width:300px;text-align:right'>align</p><p style='line-height:40px'>first<br>second</p>",
            800,
            600,
        );

        let aligned: Vec<i32> = display_list
            .commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::Text { text, x, .. } if text == "align" => Some(*x),
                _ => None,
            })
            .collect();
        assert_eq!(aligned.len(), 2);
        assert!(aligned[1] > aligned[0]);

        let first_y = display_list
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::Text { text, y, .. } if text == "first" => Some(*y),
                _ => None,
            });
        let second_y = display_list
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::Text { text, y, .. } if text == "second" => Some(*y),
                _ => None,
            });
        assert_eq!(
            second_y.zip(first_y).map(|(second, first)| second - first),
            Some(40)
        );
    }

    #[test]
    fn font_style_decorations_and_white_space_reach_display_list() {
        let display_list = Engine::new().render_html(
            "<p><span style='font-style:italic; text-decoration:underline line-through'>styled</span></p><div style='white-space:pre'>a  b\n c</div>",
            800,
            600,
        );

        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text {
                text,
                italic: true,
                underline: true,
                line_through: true,
                ..
            } if text == "styled"
        )));
        let preserved: Vec<&str> = display_list
            .commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::Text { text, .. } if text == "a  b" || text == " c" => {
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect();
        assert_eq!(preserved, ["a  b", " c"]);
    }

    #[test]
    fn table_grid_geometry_and_header_weight_reach_display_list() {
        let display_list = Engine::new().render_html(
            "<style>
               table { width:300px; border:2px solid #222 }
               td, th { border:1px solid #000; padding:4px }
             </style>
             <table>
               <caption>Cap</caption>
               <tr><th>A</th><th>B</th></tr>
               <tr><td>one</td><td>two</td></tr>
             </table>",
            800,
            600,
        );

        let find_text = |needle: &str| {
            display_list
                .commands
                .iter()
                .find_map(|command| match command {
                    PaintCommand::Text {
                        x, y, text, bold, ..
                    } if text.contains(needle) => Some((*x, *y, *bold)),
                    _ => None,
                })
                .expect("table text must reach paint")
        };

        let cap = find_text("Cap");
        let a = find_text("A");
        let b = find_text("B");
        let one = find_text("one");
        let two = find_text("two");

        assert!(cap.1 < a.1);
        assert_eq!(a.1, b.1);
        assert_eq!(one.1, two.1);
        assert!(b.0 > a.0 + 100);
        assert!(a.2 && b.2);
        assert!(!one.2 && !two.2);
    }

    #[test]
    fn raw_select_text_does_not_render_as_page_content() {
        let html = "<style>.none{display:none} .red{color:red}</style>          <div>visible before</div><select class='red' size='4'>stray raw text</select>          <select class='red' size='4'><option class='none'>hidden option</option></select>          <div>visible after</div>";
        let page = Engine::new().render_html(html, 800, 600);
        let visible: Vec<&str> = page
            .commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            visible.iter().any(|text| text.contains("visible before")),
            "{visible:?}"
        );
        assert!(
            visible.iter().any(|text| text.contains("visible after")),
            "{visible:?}"
        );
        assert!(
            !visible.iter().any(|text| text.contains("stray raw text")),
            "{visible:?}"
        );
        assert!(
            !visible.iter().any(|text| text.contains("hidden option")),
            "{visible:?}"
        );
    }

    #[test]
    fn svg_defs_use_and_contents_do_not_leak_hidden_text() {
        let html = "<svg><defs><text id='letter'>S</text></defs>            <text style='display:contents'>FAIL</text>            <svg style='display:contents'><text>P</text></svg>            <g style='display:contents'><text>A</text></g>            <use xlink:href='#letter' style='display:contents'></use>            <text>S</text></svg>            <svg style='display:contents'><text>FAIL</text></svg>";
        let page = Engine::new().render_html(html, 800, 600);
        let text = page
            .commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<String>();
        assert_eq!(text.replace(' ', ""), "PASS");
    }

    #[test]
    fn first_line_pseudo_paints_only_first_line_after_explicit_break() {
        let html = "<style>p { color:red;line-height:20px }            p::first-line { color:green;background:#ffc0cb }</style>            <p>alpha<br>beta</p>";
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let text_color = |needle: &str| -> (u8, u8, u8) {
            commands
                .iter()
                .find_map(|command| match command {
                    PaintCommand::Text { text, color, .. } if text.contains(needle) => {
                        Some((color.r, color.g, color.b))
                    }
                    _ => None,
                })
                .expect("expected painted line")
        };
        assert_eq!(text_color("alpha"), (0, 128, 0));
        assert_eq!(text_color("beta"), (255, 0, 0));
        assert!(commands.iter().any(|command| matches!(command,
            PaintCommand::FillRect {color,..}
                if (color.r,color.g,color.b)==(255,192,203)
        )));
    }

    #[test]
    fn first_line_recolors_only_currentcolor_inline_ink() {
        let html = "<style>
            p {color:red}
            p::first-line {color:green}
            #relative span {background:currentcolor;border:2px solid currentcolor}
            #fixed span {background:red;border:2px solid red}
            #blue span {color:blue;background:currentcolor;border:2px solid currentcolor}
            </style>
            <p id='relative'><span>first</span><br><span>second</span></p>
            <p id='fixed'><span>fixed</span></p>
            <p id='blue'><span>blue</span></p>";
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let line_y = |needle: &str| {
            commands
                .iter()
                .find_map(|cmd| match cmd {
                    PaintCommand::Text { text, y, .. } if text == needle => Some(*y),
                    _ => None,
                })
                .expect("text must be rendered")
        };
        let color_near = |y: i32| {
            commands
                .iter()
                .filter_map(|cmd| match cmd {
                    PaintCommand::FillRect {
                        y: top,
                        height,
                        color,
                        ..
                    } if (*top - y).abs() <= 18 && *height >= 2 => {
                        Some((color.r, color.g, color.b))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let first = color_near(line_y("first"));
        let second = color_near(line_y("second"));
        let fixed = color_near(line_y("fixed"));
        let blue = color_near(line_y("blue"));
        assert!(first.contains(&(0, 128, 0)), "first: {first:?}");
        assert!(second.contains(&(255, 0, 0)), "second: {second:?}");
        assert!(fixed.contains(&(255, 0, 0)), "fixed: {fixed:?}");
        assert!(blue.contains(&(0, 0, 255)), "blue: {blue:?}");
        assert!(
            !fixed.contains(&(0, 128, 0)),
            "explicit red must stay red: {fixed:?}"
        );
    }

    #[test]
    fn first_line_background_uses_same_font_metrics_as_inline_background() {
        let html = "<style>p {font-size:10px}            #styled::first-line {background:#ffc0cb}            #control span {background:#ffc0cb}</style>            <p id='styled'>sample<br>plain</p>            <p id='control'><span>sample</span><br>plain</p>";
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let heights: Vec<i32> = commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::FillRect { height, color, .. }
                    if (color.r, color.g, color.b) == (255, 192, 203) =>
                {
                    Some(*height)
                }
                _ => None,
            })
            .collect();
        assert_eq!(heights.len(), 2, "{heights:?}");
        assert_eq!(heights[0], heights[1]);
    }

    #[test]
    fn intrinsic_table_tracks_and_spacing_reach_display_list() {
        let display_list = Engine::new().render_html(
            "<style>
               table { width:400px; border-spacing:10px 4px }
               td { padding:0 }
               #short { background:#ff0000 }
               #long { background:#0000ff }
             </style>
             <table><tr>
               <td id='short'>x</td>
               <td id='long'>a considerably longer table cell value</td>
             </tr></table>",
            800,
            600,
        );

        let rect = |expected: op_paint::Color| {
            display_list
                .commands
                .iter()
                .find_map(|command| match command {
                    PaintCommand::FillRect {
                        x,
                        y,
                        width,
                        height,
                        color,
                    } if *color == expected => Some((*x, *y, *width, *height)),
                    _ => None,
                })
                .expect("colored table cell must reach paint")
        };

        let short = rect(op_paint::Color { r: 255, g: 0, b: 0 });
        let long = rect(op_paint::Color { r: 0, g: 0, b: 255 });

        assert_eq!(short.1, long.1);
        assert!(long.2 > short.2 * 2);
        assert_eq!(long.0 - (short.0 + short.2), 10);
    }

    #[test]
    fn rowspan_does_not_inflate_height_of_first_row_or_table() {
        let html = r#"<table style="width:100px;border-spacing:0;background:lime">
          <tr><td rowspan="2" style="padding:0;background:red"><div style="height:120px;width:20px"></div></td>
              <td style="padding:0;background:blue"><div style="height:20px;width:20px"></div></td></tr>
          <tr><td style="padding:0;background:yellow"><div style="height:20px;width:20px"></div></td></tr>
        </table>"#;
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let find = |red: u8, green: u8, blue: u8| -> (i32, i32, i32, i32) {
            commands
                .iter()
                .find_map(|command| match command {
                    PaintCommand::FillRect {
                        x,
                        y,
                        width,
                        height,
                        color,
                    } if (color.r, color.g, color.b) == (red, green, blue) => {
                        Some((*x, *y, *width, *height))
                    }
                    _ => None,
                })
                .expect("expected colored table region")
        };
        let table = find(0, 255, 0);
        let span = find(255, 0, 0);
        let first = find(0, 0, 255);
        let second = find(255, 255, 0);
        assert_eq!(table.3, 120);
        assert_eq!(span.3, 120);
        assert_eq!(first.3 + second.3, 120);
        assert_eq!(first.1 + first.3, second.1);
        assert_eq!(span.1, first.1);
        assert_eq!(second.1 + second.3, span.1 + span.3);
    }

    #[test]
    fn overlapping_rowspans_keep_following_cells_at_shared_track_boundaries() {
        let html = r#"<table style="width:120px;border-spacing:0;background:lime">
            <tr><td rowspan="3" style="padding:0;background:red"><div style="height:150px;width:20px"></div></td>
                <td rowspan="2" style="padding:0;background:blue"><div style="height:70px;width:20px"></div></td>
                <td style="padding:0"><div style="height:20px;width:20px"></div></td></tr>
            <tr><td style="padding:0"><div style="height:20px;width:20px"></div></td></tr>
            <tr><td style="padding:0;background:yellow"><div style="height:20px;width:20px"></div></td>
                <td style="padding:0;background:aqua"><div style="height:20px;width:20px"></div></td></tr>
            <tr><td colspan="3" style="padding:0;background:fuchsia"><div style="height:20px;width:20px"></div></td></tr>
          </table>"#;
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let find = |rgb: (u8, u8, u8)| -> (i32, i32) {
            commands
                .iter()
                .find_map(|command| match command {
                    PaintCommand::FillRect {
                        y, height, color, ..
                    } if (color.r, color.g, color.b) == rgb => Some((*y, *height)),
                    _ => None,
                })
                .expect("colored cell")
        };
        let table = find((0, 255, 0));
        let three = find((255, 0, 0));
        let two = find((0, 0, 255));
        let final_span_row = find((255, 255, 0));
        let next_row = find((255, 0, 255));
        assert_eq!(three.1, 150);
        assert_eq!(two.1, 70);
        assert_eq!(final_span_row.0 + final_span_row.1, three.0 + three.1);
        assert_eq!(next_row.0, three.0 + three.1);
        assert_eq!(table.1, 170);
    }

    #[test]
    fn rowspan_respects_vertical_border_spacing_and_following_row_offset() {
        let html = r#"<table style="width:100px;border-spacing:0 5px;background:lime">
            <tr><td rowspan="2" style="padding:0;background:red"><div style="width:20px;height:120px"></div></td>
                <td style="padding:0;background:blue"><div style="width:20px;height:20px"></div></td></tr>
            <tr><td style="padding:0;background:yellow"><div style="width:20px;height:20px"></div></td></tr>
            <tr><td colspan="2" style="padding:0;background:fuchsia"><div style="width:20px;height:20px"></div></td></tr>
          </table>"#;
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let find = |rgb: (u8, u8, u8)| -> (i32, i32) {
            commands
                .iter()
                .find_map(|command| match command {
                    PaintCommand::FillRect {
                        y, height, color, ..
                    } if (color.r, color.g, color.b) == rgb => Some((*y, *height)),
                    _ => None,
                })
                .expect("colored cell")
        };
        let table = find((0, 255, 0));
        let span = find((255, 0, 0));
        let first = find((0, 0, 255));
        let second = find((255, 255, 0));
        let after = find((255, 0, 255));
        assert_eq!(span.1, 120);
        assert_eq!(first.0 + first.1 + 5, second.0);
        assert_eq!(span.0 + span.1 + 5, after.0);
        assert_eq!(table.1, 155);
    }

    #[test]
    fn auto_colspan_intrinsic_width_distributes_to_spanned_columns() {
        let html = r#"<div style="width:300px"><table style="border-spacing:0;background:lime">
          <tr><td colspan="2" style="padding:0;background:red"><div style="height:20px;width:120px"></div></td></tr>
          <tr><td style="padding:0;background:blue"><div style="height:20px;width:20px"></div></td>
              <td style="padding:0;background:yellow"><div style="height:20px;width:20px"></div></td></tr>
        </table></div>"#;
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let width = |rgb: (u8, u8, u8)| -> i32 {
            commands
                .iter()
                .find_map(|command| match command {
                    PaintCommand::FillRect { width, color, .. }
                        if (color.r, color.g, color.b) == rgb =>
                    {
                        Some(*width)
                    }
                    _ => None,
                })
                .expect("expected colored table region")
        };
        assert_eq!(width((0, 255, 0)), 120);
        assert_eq!(width((255, 0, 0)), 120);
        assert_eq!(width((0, 0, 255)) + width((255, 255, 0)), 120);
    }

    #[test]
    fn fixed_table_percent_tracks_and_bottom_caption_reach_paint() {
        let display_list = Engine::new().render_html(
            "<style>
               table { width:400px; table-layout:fixed; border-spacing:0; background:#eeeeee }
               caption { caption-side:bottom; background:#00ff00 }
               #first { width:25% }
               #left { background:#ff0000 }
               #right { background:#0000ff }
             </style>
             <table>
               <caption>bottom</caption>
               <colgroup><col id='first'><col></colgroup>
               <tr><td id='left'>a</td><td id='right'>b</td></tr>
               <tr><td>very very very very long late content</td><td>z</td></tr>
             </table>",
            800,
            600,
        );

        let rect = |expected: op_paint::Color| {
            display_list
                .commands
                .iter()
                .find_map(|command| match command {
                    PaintCommand::FillRect {
                        x,
                        y,
                        width,
                        height,
                        color,
                    } if *color == expected => Some((*x, *y, *width, *height)),
                    _ => None,
                })
                .expect("advanced table rectangle must reach paint")
        };
        let table = rect(op_paint::Color {
            r: 238,
            g: 238,
            b: 238,
        });
        let caption = rect(op_paint::Color { r: 0, g: 255, b: 0 });
        let left = rect(op_paint::Color { r: 255, g: 0, b: 0 });
        let right = rect(op_paint::Color { r: 0, g: 0, b: 255 });

        assert!((left.2 - 100).abs() <= 2);
        assert!((right.2 - 300).abs() <= 2);
        assert_eq!(right.0, left.0 + left.2);
        assert!(caption.1 >= table.1 + table.3);
    }

    #[test]
    fn auto_table_wrapper_shrinks_to_explicit_cell_descendant_width() {
        let html = r#"<div style="width:300px">
          <table style="border-spacing:0;background:lime">
            <tr><td style="padding:0"><div style="width:60px;height:20px;background:blue"></div></td></tr>
          </table>
        </div>"#;
        let page = Engine::new().render_html(html, 800, 600);
        let green = page
            .commands
            .iter()
            .find_map(|item| match item {
                PaintCommand::FillRect {
                    x,
                    y,
                    width,
                    height,
                    color,
                } if (color.r, color.g, color.b) == (0, 255, 0) => Some((*x, *y, *width, *height)),
                _ => None,
            })
            .expect("table background");
        let blue = page
            .commands
            .iter()
            .find_map(|item| match item {
                PaintCommand::FillRect {
                    x,
                    y,
                    width,
                    height,
                    color,
                } if (color.r, color.g, color.b) == (0, 0, 255) => Some((*x, *y, *width, *height)),
                _ => None,
            })
            .expect("cell's sized block");
        assert_eq!(green.2, 60);
        assert_eq!(blue.2, 60);
        assert_eq!((green.0, green.1), (blue.0, blue.1));
    }

    #[test]
    fn auto_table_two_column_width_matches_intrinsic_tracks() {
        let html = r#"<div style="width:300px">
            <table style="border-spacing:0;background:lime">
              <tr><td style="padding:0"><div style="width:40px;height:20px;background:red"></div></td>
                  <td style="padding:0"><div style="width:50px;height:20px;background:blue"></div></td></tr>
            </table>
          </div>"#;
        let page = Engine::new().render_html(html, 800, 600);
        let rect = |color: (u8, u8, u8)| {
            page.commands
                .iter()
                .find_map(|item| match item {
                    PaintCommand::FillRect {
                        x,
                        y,
                        width,
                        height,
                        color: c,
                    } if (c.r, c.g, c.b) == color => Some((*x, *y, *width, *height)),
                    _ => None,
                })
                .expect("paint rectangle")
        };
        let table = rect((0, 255, 0));
        let left = rect((255, 0, 0));
        let right = rect((0, 0, 255));
        assert_eq!(table.2, 90);
        assert_eq!(right.0, left.0 + left.2);
        assert_eq!(table.0 + table.2, right.0 + right.2);
    }

    #[test]
    fn auto_table_width_includes_spacing_padding_and_border() {
        let html = r#"<div style="width:300px">
          <table style="border-spacing:5px 0;padding:0 3px;border:2px solid black;background:lime">
            <tr><td style="padding:0"><div style="width:40px;height:20px;background:red"></div></td>
                <td style="padding:0"><div style="width:50px;height:20px;background:blue"></div></td></tr>
          </table>
        </div>"#;
        let page = Engine::new().render_html(html, 800, 600);
        let rect = |color: (u8, u8, u8)| {
            page.commands
                .iter()
                .find_map(|item| match item {
                    PaintCommand::FillRect {
                        x, width, color: c, ..
                    } if (c.r, c.g, c.b) == color => Some((*x, *width)),
                    _ => None,
                })
                .expect("paint rectangle")
        };
        let table = rect((0, 255, 0));
        let left = rect((255, 0, 0));
        let right = rect((0, 0, 255));
        assert_eq!(table.1, 115); // 40+50 + three 5px spacings + 6px padding + 4px border.
        assert_eq!(left.1, 40);
        assert_eq!(right.1, 50);
        assert_eq!(right.0, left.0 + left.1 + 5);
        assert_eq!(left.0, table.0 + 2 + 3 + 5);
    }

    #[test]
    fn table_explicit_width_remains_authoritative() {
        let html = r#"<div style="width:300px">
          <table style="width:200px;border-spacing:0;background:lime">
            <tr><td style="padding:0"><div style="width:40px;height:20px;background:blue"></div></td></tr>
          </table>
        </div>"#;
        let page = Engine::new().render_html(html, 800, 600);
        let width = page
            .commands
            .iter()
            .find_map(|item| match item {
                PaintCommand::FillRect { width, color, .. }
                    if (color.r, color.g, color.b) == (0, 255, 0) =>
                {
                    Some(*width)
                }
                _ => None,
            })
            .expect("table");
        assert_eq!(width, 200);
    }

    #[test]
    fn fixed_table_layout_with_auto_width_uses_intrinsic_sizing() {
        let html = r#"<div style="width:300px">
          <table style="table-layout:fixed;border-spacing:0;background:lime">
            <tr><td style="padding:0"><div style="width:60px;height:20px"></div></td></tr>
          </table>
        </div>"#;
        let page = Engine::new().render_html(html, 800, 600);
        let width = page
            .commands
            .iter()
            .find_map(|item| match item {
                PaintCommand::FillRect { width, color, .. }
                    if (color.r, color.g, color.b) == (0, 255, 0) =>
                {
                    Some(*width)
                }
                _ => None,
            })
            .expect("table background");
        assert_eq!(width, 60);
    }

    #[test]
    fn auto_table_preserves_min_width_constraint() {
        let html = r#"<div style="width:300px">
          <table style="min-width:100px;border-spacing:0;background:lime">
            <tr><td style="padding:0"><div style="width:60px;height:20px"></div></td></tr>
          </table>
        </div>"#;
        let page = Engine::new().render_html(html, 800, 600);
        let width = page
            .commands
            .iter()
            .find_map(|item| match item {
                PaintCommand::FillRect { width, color, .. }
                    if (color.r, color.g, color.b) == (0, 255, 0) =>
                {
                    Some(*width)
                }
                _ => None,
            })
            .expect("table background");
        assert_eq!(width, 100);
    }

    #[test]
    fn inline_table_reaches_paint_as_an_atomic_inline_context() {
        let display_list = Engine::new().render_html(
            "<style>
               #host { width:420px; font-size:16px; line-height:20px }
               #it { display:inline-table; width:100px; border-spacing:0; background:#ff0000 }
               .row { display:table-row }
               .cell { display:table-cell; padding:0 }
             </style>
             <div id='host'>before <span id='it'><span class='row'><span class='cell'>A</span><span class='cell'>B</span></span></span> after</div>",
            800,
            600,
        );

        let text_position = |needle: &str| {
            display_list
                .commands
                .iter()
                .find_map(|command| match command {
                    PaintCommand::Text { text, x, y, .. } if text.contains(needle) => {
                        Some((*x, *y))
                    }
                    _ => None,
                })
                .expect("inline-table text must reach paint")
        };
        let before = text_position("before");
        let a = text_position("A");
        let after = text_position("after");
        let table = display_list
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::FillRect {
                    x,
                    y,
                    width,
                    height,
                    color,
                } if *color == op_paint::Color { r: 255, g: 0, b: 0 } => {
                    Some((*x, *y, *width, *height))
                }
                _ => None,
            })
            .expect("inline-table background must reach paint");

        assert_eq!(before.1, a.1);
        assert_eq!(before.1, after.1);
        assert!(table.0 >= before.0);
        assert!(after.0 >= table.0 + table.2);
        assert!(table.2 >= 100);
        assert!(table.3 > 0);
    }

    #[test]
    fn orphan_table_cells_are_grouped_before_paint() {
        let display_list = Engine::new().render_html(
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
            800,
            600,
        );

        let rect = |expected: op_paint::Color| {
            display_list
                .commands
                .iter()
                .find_map(|command| match command {
                    PaintCommand::FillRect {
                        x,
                        y,
                        width,
                        height,
                        color,
                    } if *color == expected => Some((*x, *y, *width, *height)),
                    _ => None,
                })
                .expect("repaired orphan table content must reach paint")
        };

        let a = rect(op_paint::Color { r: 255, g: 0, b: 0 });
        let b = rect(op_paint::Color { r: 0, g: 0, b: 255 });
        let after = rect(op_paint::Color { r: 0, g: 255, b: 0 });

        assert_eq!(a.1, b.1);
        assert_eq!(b.0, a.0 + a.2);
        assert!(after.1 >= a.1 + a.3);
    }

    #[test]
    fn anonymous_table_rows_and_cells_reach_display_list() {
        let display_list = Engine::new().render_html(
            "<style>
               #table { display:table; width:360px; border-spacing:0; color:#ff0000 }
               .cell { display:table-cell; padding:0 }
               #a { background:#0000ff }
               #b { background:#00ff00 }
             </style>
             <div id='table'>
               loose
               <div id='a' class='cell'>A</div>
               <div id='b' class='cell'>B</div>
             </div>",
            800,
            600,
        );

        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, color, .. }
                if text.contains("loose")
                    && *color == op_paint::Color { r: 255, g: 0, b: 0 }
        )));

        let rect = |expected: op_paint::Color| {
            display_list
                .commands
                .iter()
                .find_map(|command| match command {
                    PaintCommand::FillRect {
                        x,
                        y,
                        width,
                        height,
                        color,
                    } if *color == expected => Some((*x, *y, *width, *height)),
                    _ => None,
                })
                .expect("anonymous-table child cell must reach paint")
        };
        let a = rect(op_paint::Color { r: 0, g: 0, b: 255 });
        let b = rect(op_paint::Color { r: 0, g: 255, b: 0 });

        assert_eq!(a.1, b.1);
        assert!(b.0 >= a.0 + a.2);
    }

    #[test]
    fn table_cell_vertical_align_reaches_display_list_geometry() {
        let display_list = Engine::new().render_html(
            "<style>
               table { width:360px; border-spacing:0 }
               td { height:84px; padding:0 }
               #top { vertical-align:top }
               #middle { vertical-align:middle }
               #bottom { vertical-align:bottom }
             </style>
             <table><tr>
               <td id='top'>top</td>
               <td id='middle'>middle</td>
               <td id='bottom'>bottom</td>
             </tr></table>",
            800,
            600,
        );

        let y = |needle: &str| {
            display_list
                .commands
                .iter()
                .find_map(|command| match command {
                    PaintCommand::Text { y, text, .. } if text == needle => Some(*y),
                    _ => None,
                })
                .expect("table cell text must reach paint")
        };

        let top = y("top");
        let middle = y("middle");
        let bottom = y("bottom");
        assert!(top < middle);
        assert!(middle < bottom);
        assert!((middle - top - (bottom - middle)).abs() <= 1);
    }

    #[test]
    fn table_foster_parenting_and_cell_text_reach_display_list() {
        let display_list =
            Engine::new().render_html("<table>outside<tr><td>cell</td></tr></table>tail", 800, 600);

        let painted_text: String = display_list
            .commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();

        let outside = painted_text
            .find("outside")
            .expect("foster-parented table text must paint");
        let cell = painted_text
            .find("cell")
            .expect("table cell text must paint");
        let tail = painted_text
            .find("tail")
            .expect("text after the table must paint");

        assert!(outside < cell);
        assert!(cell < tail);
    }

    #[test]
    fn misnested_html_formatting_recovery_reaches_display_list() {
        let display_list = Engine::new().render_html("<p>1<b>2<i>3</b>4</i>5</p>", 800, 600);

        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text {
                text,
                bold: true,
                italic: false,
                ..
            } if text == "2"
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text {
                text,
                bold: true,
                italic: true,
                ..
            } if text == "3"
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text {
                text,
                bold: false,
                italic: true,
                ..
            } if text == "4"
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text {
                text,
                bold: false,
                italic: false,
                ..
            } if text == "5"
        )));
    }

    #[test]
    fn text_transform_and_spacing_reach_display_list() {
        let display_list = Engine::new().render_html(
            "<p style='text-transform:uppercase;letter-spacing:3px;word-spacing:6px'><a href='next'>straße test</a></p>",
            800,
            600,
        );

        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text {
                text,
                letter_spacing: 3,
                word_spacing: 6,
                links,
                ..
            } if text == "STRASSE TEST"
                && links.len() == 1
                && &text[links[0].start..links[0].end] == "STRASSE TEST"
        )));
    }

    #[test]
    fn inline_box_fragments_reach_fill_rect_paint_commands() {
        let display_list = Engine::new().render_html(
            "<p>before <span style='padding:3px 6px;background-color:#eef2ff;border:2px solid #4338ca'>boxed <b>inline</b></span> after</p>",
            800,
            600,
        );

        let background = display_list
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::FillRect {
                    x,
                    y,
                    width,
                    height,
                    color,
                } if *color
                    == op_paint::Color {
                        r: 238,
                        g: 242,
                        b: 255,
                    } =>
                {
                    Some((*x, *y, *width, *height))
                }
                _ => None,
            });
        let background = background.expect("inline background must reach the display list");
        assert!(background.2 > 20 && background.3 >= 30, "{background:?}");
        assert!(
            display_list
                .commands
                .iter()
                .filter(|command| matches!(
                    command,
                    PaintCommand::FillRect { color, .. }
                        if *color == op_paint::Color { r: 67, g: 56, b: 202 }
                ))
                .count()
                >= 4
        );
        let boxed_x = display_list
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::Text { x, text, .. } if text.contains("boxed") => Some(*x),
                _ => None,
            })
            .unwrap();
        assert_eq!(boxed_x - background.0, 8);
        assert!(contains_text(&display_list, "inline"));
    }

    #[test]
    fn functional_pseudos_and_background_shorthand_reach_native_display_list() {
        let display_list = Engine::new().render_html(
            "<style>
               .card:is(.hot,.warm):not(.skip):nth-child(odd) { color:#b42318; background:#eef2ff; padding:2px 4px; }
               span:where(#three) { font-weight:bold; }
             </style>
             <main><span class='card hot'>one</span><span class='card hot skip'>two</span><span id='three' class='card warm'>three</span></main>",
            800,
            600,
        );

        let styled_texts: Vec<_> = display_list
            .commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::Text {
                    text, color, bold, ..
                } if text == "one" || text == "two" || text == "three" => {
                    Some((text.as_str(), *color, *bold))
                }
                _ => None,
            })
            .collect();
        assert!(styled_texts.iter().any(|(text, color, _)| {
            *text == "one"
                && *color
                    == op_paint::Color {
                        r: 180,
                        g: 35,
                        b: 24,
                    }
        }));
        assert!(
            styled_texts
                .iter()
                .any(|(text, color, _)| { *text == "two" && *color == op_paint::Color::BLACK })
        );
        assert!(styled_texts.iter().any(|(text, color, bold)| {
            *text == "three"
                && *color
                    == op_paint::Color {
                        r: 180,
                        g: 35,
                        b: 24,
                    }
                && *bold
        }));
        assert_eq!(
            display_list
                .commands
                .iter()
                .filter(|command| matches!(
                    command,
                    PaintCommand::FillRect { color, .. }
                        if *color == op_paint::Color { r: 238, g: 242, b: 255 }
                ))
                .count(),
            2
        );
    }

    #[test]
    fn generated_before_after_content_reaches_native_display_list() {
        let display_list = Engine::new().render_html(
            "<style>
               #note { color:#123456; font-size:20px }
               #note::before { content:'[GEN] '; color:#b42318; background:#eef2ff; padding:2px 4px; border:1px solid #4338ca }
               #note::after { content:' ✓'; color:#087a35; font-weight:bold }
             </style><p id='note'>Body</p>",
            800,
            600,
        );

        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, .. } if text.contains("[GEN]")
        )));
        assert!(contains_text(&display_list, "Body"));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, .. } if text.contains('✓')
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, color, .. }
                if text.contains("[GEN]")
                    && *color == op_paint::Color { r: 180, g: 35, b: 24 }
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, bold: true, color, .. }
                if text.contains('✓')
                    && *color == op_paint::Color { r: 8, g: 122, b: 53 }
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::FillRect { color, .. }
                if *color == op_paint::Color { r: 238, g: 242, b: 255 }
        )));
    }

    #[test]
    fn generated_attr_and_counters_reach_native_display_list() {
        let display_list = Engine::new().render_html(
            "<style>
               #outline { counter-reset:chapter }
               .item { counter-increment:chapter }
               .item::before { content:attr(data-label) ' ' counter(chapter, upper-roman) ': '; color:#b42318 }
               #outline::after { content:' total=' counter(chapter); color:#087a35; font-weight:bold }
             </style>
             <div id='outline'>
               <p class='item' data-label='Chapter'>One</p>
               <p class='item' data-label='Chapter'>Two</p>
             </div>",
            800,
            600,
        );

        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, color, .. }
                if text.contains("Chapter I:")
                    && *color == op_paint::Color { r: 180, g: 35, b: 24 }
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, color, .. }
                if text.contains("Chapter II:")
                    && *color == op_paint::Color { r: 180, g: 35, b: 24 }
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, bold: true, color, .. }
                if text.contains("total=2")
                    && *color == op_paint::Color { r: 8, g: 122, b: 53 }
        )));
    }

    #[test]
    fn nested_quotes_reach_paint_links_and_retained_reflow() {
        let mut engine = Engine::new();
        let html = "<style>p { quotes:'«' '»' '‹' '›' }
            q::before { color:red } q::after { color:green }
            </style><p><a href='next.html'><q>outer <q>inner</q> tail</q></a></p>";
        let original = engine.set_html_page(html, 800, 600);
        let text = original
            .commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<String>();
        assert_eq!(text, "«outer ‹inner› tail»");
        assert!(original.commands.iter().any(|command| matches!(command,
            PaintCommand::Text { text, links, color, .. }
            if text == "«" && links.iter().any(|link| link.href == "next.html")
                && *color == op_paint::Color { r:255, g:0, b:0 }
        )));
        engine.reflow(180, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn generated_block_geometry_and_empty_boxes_reach_retained_paint() {
        let mut engine = Engine::new();
        let original = engine.set_html_page(
            "<style>a::before { display:block; content:'PRE'; width:50%; margin:7px auto;
                padding:4px; border:2px solid blue; background:red }
             a::after { display:block; content:''; width:80px; height:20px; background:blue }
             </style><a href='next.html'>Body</a>",
            800,
            600,
        );
        let background = original
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::FillRect { x, y, color, .. }
                    if *color == op_paint::Color { r: 255, g: 0, b: 0 } =>
                {
                    Some((*x, *y))
                }
                _ => None,
            })
            .unwrap();
        let pre = original
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::Text {
                    x, y, text, links, ..
                } if text == "PRE" => {
                    assert!(links.iter().any(|link| link.href == "next.html"));
                    Some((*x, *y))
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(pre, (background.0 + 6, background.1 + 6));
        assert!(original.commands.iter().any(|command| matches!(command,
            PaintCommand::FillRect { width:80, height:20, color, .. }
                if *color == op_paint::Color { r:0, g:0, b:255 }
        )));
        let narrow = engine.reflow(400, 600).unwrap();
        assert_ne!(narrow.display_list, original);
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn cyclic_custom_properties_use_consumer_fallbacks_in_paint_and_reflow() {
        let mut engine = Engine::new();
        let original = engine.set_html_page(
            "<style>#item { --self:var(--self,red); --good:green;
                --a:var(--good,var(--b)); --b:var(--a); color:var(--self,blue);
                background:var(--a,#eef2ff); --empty:; }
             #item::before { --label:var(--label,'BAD'); content:var(--label,'GOOD') var(--empty,'BAD'); }
             </style><p id='item'>Body</p>", 800, 600);
        assert!(original.commands.iter().any(|command| matches!(command,
            PaintCommand::Text { text, color, .. } if text.contains("GOOD")
                && *color == op_paint::Color { r:0, g:0, b:255 }
        )));
        assert!(!original.commands.iter().any(|command| matches!(command,
            PaintCommand::Text { text, .. } if text.contains("BAD")
        )));
        engine.reflow(300, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn invalid_computed_var_winners_reach_paint_as_inherited_or_initial_values() {
        let mut engine = Engine::new();
        let original = engine.set_html_page(
            "<style>#parent { color:#123456 }
             #child { --bad:nope; color:red; color:var(--missing); padding:20px; padding:var(--bad);
                 background:red; background:var(--bad); border:4px solid red; border:var(--missing) }
             #child::before { content:'BAD'; content:var(--missing) }
             </style><div id='parent'><div id='child'>Body</div></div>", 800, 600);
        assert!(original.commands.iter().any(|command| matches!(command,
            PaintCommand::Text { x:32, text, color, .. } if text == "Body"
                && *color == op_paint::Color { r:0x12, g:0x34, b:0x56 }
        )));
        assert!(!original.commands.iter().any(|command| matches!(command,
            PaintCommand::Text { text, .. } if text.contains("BAD")
        )));
        assert!(!original.commands.iter().any(|command| matches!(command,
            PaintCommand::FillRect { color, .. } if *color == op_paint::Color { r:255, g:0, b:0 }
        )));
        engine.reflow(300, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn filtered_nth_and_forgiving_selectors_reach_generated_paint_and_reflow() {
        let mut engine = Engine::new();
        let original = engine.set_html_page(
            "<style>:nth-child(2 of .pick)::before { content:'SECOND '; color:red }
             :nth-last-child(1 of .pick)::after { content:' LAST'; color:blue }
             :is(:unsupported, .pick) { font-style:italic }
             </style><div><span class='pick'>One</span><em>Skip</em>
             <span class='pick'>Two</span><span class='pick'>Three</span></div>",
            800,
            600,
        );
        assert!(original.commands.iter().any(|command| matches!(command,
            PaintCommand::Text { text, color, italic:true, .. } if text.contains("SECOND")
                && *color == op_paint::Color { r:255, g:0, b:0 }
        )));
        assert!(original.commands.iter().any(|command| matches!(command,
            PaintCommand::Text { text, color, .. } if text.contains("LAST")
                && *color == op_paint::Color { r:0, g:0, b:255 }
        )));
        engine.reflow(300, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn empty_generated_inline_edges_reach_fill_rects_without_text_commands() {
        let mut engine = Engine::new();
        let original = engine.set_html_page(
            "<style>#host::before { content:''; padding:2px 5px; border:1px solid blue; background:red }
             #host::after { content:''; padding:2px 7px; border:1px solid red; background:blue }
             </style><div id='host'>Body</div>", 800, 600);
        let text: Vec<_> = original
            .commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::Text { text, x, .. } => Some((text.as_str(), *x)),
                _ => None,
            })
            .collect();
        assert_eq!(text, vec![("Body", 44)]);
        assert!(original.commands.iter().any(|command| matches!(command,
            PaintCommand::FillRect { width:12, color, .. } if *color == op_paint::Color { r:255, g:0, b:0 }
        )));
        assert!(original.commands.iter().any(|command| matches!(command,
            PaintCommand::FillRect { width:16, color, .. } if *color == op_paint::Color { r:0, g:0, b:255 }
        )));
        engine.reflow(300, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn authored_link_presentation_reaches_paint_and_retained_reflow() {
        let mut engine = Engine::new();
        let original = engine.set_html_page(
            "<style>#styled { color:red; text-decoration:none; letter-spacing:2px }
             #styled::before { content:'PRE'; color:green } #styled span { color:blue }</style>
             <p><a href='default.html'>Default</a> <a id='styled' href='next.html'>Styled<span>Nested</span></a></p>",
            800,
            600,
        );
        for (label, expected_color, expected_underline, href) in [
            ("Default", op_paint::Color::LINK, true, "default.html"),
            (
                "Styled",
                op_paint::Color { r: 255, g: 0, b: 0 },
                false,
                "next.html",
            ),
            (
                "PRE",
                op_paint::Color { r: 0, g: 128, b: 0 },
                false,
                "next.html",
            ),
            (
                "Nested",
                op_paint::Color { r: 0, g: 0, b: 255 },
                false,
                "next.html",
            ),
        ] {
            assert!(original.commands.iter().any(|command| matches!(command,
                PaintCommand::Text { text, color, underline, links, .. }
                    if text.contains(label) && *color == expected_color && *underline == expected_underline
                        && links.iter().any(|link| link.href == href)
            )), "missing computed link presentation for {label}");
        }
        engine.reflow(300, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn typed_structural_selectors_reach_pseudo_text_colors_and_retained_reflow() {
        let mut engine = Engine::new();
        let original = engine.set_html_page(
            "<style>span:first-of-type::before { content:'FIRST '; color:red }
             span:last-of-type::after { content:' LAST'; color:blue }
             span:nth-of-type(2):nth-last-of-type(2) { color:green; font-weight:bold }
             </style><p><em>Lead</em><span>One</span><b>Skip</b><span>Two</span>
             <span>Three</span><em>Tail</em></p>",
            800,
            600,
        );
        assert!(original.commands.iter().any(|command| matches!(command,
            PaintCommand::Text { text, color, .. } if text.contains("FIRST")
                && *color == op_paint::Color { r:255, g:0, b:0 }
        )));
        assert!(original.commands.iter().any(|command| matches!(command,
            PaintCommand::Text { text, color, .. } if text.contains("LAST")
                && *color == op_paint::Color { r:0, g:0, b:255 }
        )));
        assert!(original.commands.iter().any(|command| matches!(command,
            PaintCommand::Text { text, color, bold:true, .. } if text.contains("Two")
                && *color == op_paint::Color { r:0, g:128, b:0 }
        )));
        engine.reflow(300, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn custom_properties_and_var_reach_native_display_list() {
        let display_list = Engine::new().render_html(
            "<style>
               #card {
                 --accent:#b42318;
                 --surface:#eef2ff;
                 --edge:#4338ca;
                 --pad:4px 8px;
                 color:var(--accent);
                 background:var(--surface);
                 padding:var(--pad);
                 border:2px solid var(--edge);
               }
               #card::before {
                 --label:'[VAR] ';
                 content:var(--label);
                 color:var(--accent);
               }
             </style><p id='card'>Body</p>",
            800,
            600,
        );

        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, color, .. }
                if text.contains("Body")
                    && *color == op_paint::Color { r: 180, g: 35, b: 24 }
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, color, .. }
                if text.contains("[VAR]")
                    && *color == op_paint::Color { r: 180, g: 35, b: 24 }
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::FillRect { color, .. }
                if *color == op_paint::Color { r: 238, g: 242, b: 255 }
        )));
        assert!(display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::FillRect { color, .. }
                if *color == op_paint::Color { r: 67, g: 56, b: 202 }
        )));
    }

    #[test]
    fn nested_site_containers_keep_heading_and_paragraph_blocks() {
        let display_list = Engine::new().render_html(
            "<!doctype html><html><head><style>hidden</style></head><body><main><div><h1>Example Domain</h1><p>Visible text</p></div></main></body></html>", 800, 600,
        );
        assert!(display_list.commands.iter().any(|command| matches!(command, PaintCommand::Text { text, font_size: 34, bold: true, .. } if text == "Example Domain")));
        assert!(contains_text(&display_list, "Visible text"));
        assert!(!contains_text(&display_list, "hidden"));
    }

    #[test]
    fn hwb_colors_reach_text_background_borders_generated_runs_and_reflow() {
        let mut engine = Engine::new();
        let original = engine.set_html_page("<style>#p { --hue:120;color:hwb(var(--hue) 30 50 / 50%);background:hwb(240 0 0);border:2px solid hwb(45 40% 80%) } #p::before { content:'HWB ';color:hwb(0 0 0) }</style><p id=p>Body</p>", 800, 600);
        assert!(original.commands.iter().any(|command| matches!(command, PaintCommand::Text { text, color, .. } if text == "Body" && *color == (op_paint::Color { r:166, g:191, b:166 }))));
        assert!(original.commands.iter().any(|command| matches!(command, PaintCommand::Text { text, color, .. } if text.contains("HWB") && *color == (op_paint::Color { r:255, g:0, b:0 }))));
        for expected in [
            op_paint::Color { r: 0, g: 0, b: 255 },
            op_paint::Color {
                r: 85,
                g: 85,
                b: 85,
            },
        ] {
            assert!(original.commands.iter().any(|command| matches!(command, PaintCommand::FillRect { color, .. } if *color == expected)));
        }
        engine.reflow(240, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn expanded_named_colors_reach_paint_and_retained_reflow() {
        let mut engine = Engine::new();
        let original = engine.set_html_page("<style>p { --accent:StEeLbLuE;color:var(--accent);background:PapayaWhip;border:2px solid CornFlowerBlue } p::before { content:'[named] ';color:DarkSlateGrey }</style><p>Body</p>", 800, 600);
        assert!(original.commands.iter().any(|command| matches!(command, PaintCommand::Text { text, color, .. } if text == "Body" && *color == (op_paint::Color { r:70, g:130, b:180 }))));
        assert!(original.commands.iter().any(|command| matches!(command, PaintCommand::Text { text, color, .. } if text.contains("[named]") && *color == (op_paint::Color { r:47, g:79, b:79 }))));
        for expected in [
            op_paint::Color {
                r: 255,
                g: 239,
                b: 213,
            },
            op_paint::Color {
                r: 100,
                g: 149,
                b: 237,
            },
        ] {
            assert!(original.commands.iter().any(|command| matches!(command, PaintCommand::FillRect { color, .. } if *color == expected)));
        }
        engine.reflow(240, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn predefined_srgb_spaces_reach_text_box_and_generated_paint() {
        let mut engine = Engine::new();
        let original = engine.set_html_page("<style>p { --half:50%;color:color(srgb .25 .5 .75);background:color(srgb-linear var(--half) 25% 12.5%);border:2px solid color(srgb 1 0 0) } p::before { content:'[linear] ';color:color(srgb-linear .5 .25 .125 / .5) }</style><p>Body</p>",800,600);
        assert!(original.commands.iter().any(|command| matches!(command,PaintCommand::Text { text,color,.. } if text=="Body" && *color==(op_paint::Color { r:64,g:128,b:191 }))));
        assert!(original.commands.iter().any(|command| matches!(command,PaintCommand::Text { text,color,.. } if text.contains("[linear]") && *color==(op_paint::Color { r:221,g:196,b:177 }))));
        assert!(original.commands.iter().any(|command| matches!(command,PaintCommand::FillRect { color,.. } if *color==(op_paint::Color { r:188,g:137,b:99 }))));
        assert!(original.commands.iter().any(|command| matches!(command,PaintCommand::FillRect { color,.. } if *color==(op_paint::Color { r:255,g:0,b:0 }))));
        engine.reflow(240, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn modern_rgb_hsl_missing_components_and_numbers_reach_native_paint() {
        let mut engine = Engine::new();
        let original = engine.set_html_page("<style>p { color:rgb(none 50% 255);background:hsl(none none 50);border:2px solid rgba(255 0% none) } p::before { content:'[modern] ';color:hsla(120 100 50) }</style><p>Body</p>",800,600);
        assert!(original.commands.iter().any(|command| matches!(command,PaintCommand::Text { text,color,.. } if text=="Body" && *color==(op_paint::Color { r:0,g:128,b:255 }))));
        assert!(original.commands.iter().any(|command| matches!(command,PaintCommand::Text { text,color,.. } if text.contains("[modern]") && *color==(op_paint::Color { r:0,g:255,b:0 }))));
        for expected in [
            op_paint::Color {
                r: 128,
                g: 128,
                b: 128,
            },
            op_paint::Color { r: 255, g: 0, b: 0 },
        ] {
            assert!(original.commands.iter().any(
                |command| matches!(command,PaintCommand::FillRect { color,.. } if *color==expected)
            ));
        }
        engine.reflow(240, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn doctypes_and_bogus_declarations_do_not_paint_or_change_reflow() {
        let mut reference = Engine::new();
        let expected = reference.set_html_page("<p>ab</p>", 800, 600);
        for declaration in [
            "<!doctype html>",
            "<!doctype html PUBLIC 'legacy' 'system'>",
            "<!doctype html SYSTEM 'broken>",
            "<!bogus>",
            "<![CDATA[hidden]]>",
        ] {
            let mut engine = Engine::new();
            let source = format!("{declaration}<p>a{declaration}b</p>");
            assert_eq!(engine.set_html_page(&source, 800, 600), expected);
            assert_eq!(
                engine.reflow(240, 600).unwrap().display_list,
                reference.reflow(240, 600).unwrap().display_list
            );
        }
    }

    #[test]
    fn html_comments_do_not_paint_or_change_empty_selector_geometry() {
        let style = "<style>span:empty{padding:2px;border:1px solid red;background:blue}</style>";
        let mut engine = Engine::new();
        let original = engine.set_html_page(&format!("<!--hidden-->{style}<p>a<!--<img src=missing>--><span><!--empty--></span>b</p><!--unfinished"), 800, 600);
        let mut reference = Engine::new();
        assert_eq!(
            original,
            reference.set_html_page(&format!("{style}<p>a<span></span>b</p>"), 800, 600)
        );
        assert!(!contains_text(&original, "hidden"));
        assert!(!contains_text(&original, "empty"));
        for width in [240, 800] {
            assert_eq!(
                engine.reflow(width, 600).unwrap().display_list,
                reference.reflow(width, 600).unwrap().display_list
            );
        }
    }

    #[test]
    fn empty_inline_descendant_frames_paint_without_hidden_text_and_survive_reflow() {
        let mut engine = Engine::new();
        let original = engine.set_html_page("<p><span style='padding:2px;border:1px solid red;background:blue'><em style='display:none'>hidden</em></span>Tail</p><p><span style='padding:2px;border:1px solid green;background:red'> \n </span></p>",800,600);
        assert!(original.commands.iter().any(|command| matches!(command,PaintCommand::FillRect { width:6,color,.. } if *color==(op_paint::Color { r:0,g:0,b:255 }))));
        assert!(original.commands.iter().any(
            |command| matches!(command,PaintCommand::FillRect { width:6,height,.. } if *height>6)
        ));
        assert!(!contains_text(&original, "hidden"));
        assert_eq!(
            original
                .commands
                .iter()
                .filter(|command| matches!(command, PaintCommand::Text { .. }))
                .count(),
            1
        );
        engine.reflow(240, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn positioned_absolute_and_fixed_contents_paint_over_normal_flow() {
        for position in ["absolute", "fixed"] {
            let html = format!(
                "<div style='position:relative;height:90px'>\
                 <div style='position:{position};left:0;top:0;background:lime;width:170px;height:45px'>FRONT</div>\
                 <p>Normal flow underneath</p></div>"
            );
            let page = Engine::new().render_html(&html, 800, 600);
            let commands = &page.commands;
            let normal = commands.iter().position(|cmd| {
                matches!(cmd, PaintCommand::Text { text, .. } if text.contains("Normal flow"))
            }).expect("normal-flow text");
            let background = commands
                .iter()
                .position(|cmd| {
                    matches!(cmd, PaintCommand::FillRect { color, width:170, height:45, .. }
                    if *color == (op_paint::Color { r:0, g:255, b:0 }))
                })
                .expect("positioned background");
            let foreground = commands
                .iter()
                .position(|cmd| matches!(cmd, PaintCommand::Text { text, .. } if text == "FRONT"))
                .expect("positioned foreground text");
            assert!(normal < background && background < foreground, "{position}");
        }
    }

    fn expect_top_hit_by_id(html: &str, id: &str) {
        let mut engine = Engine::new();
        engine.set_html_page(html, 800, 600);
        let (expected, x, y) = {
            let page = engine.active_document.as_ref().expect("page loaded");
            let region = page
                .hit_regions
                .iter()
                .find(|region| {
                    page.document.element(region.node).is_some_and(|element| {
                        element
                            .attributes
                            .iter()
                            .any(|attr| attr.name == "id" && attr.value == id)
                    }) && region.width > 10
                        && region.height > 10
                })
                .expect("expected hit region");
            (region.node, region.x + 8, region.y + 8)
        };
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(
            page.hit_target(x, y),
            Some(expected),
            "{id}: cached native hit priority"
        );
        engine.press_at(x, y, 800, 600);
        assert_eq!(
            engine.active_document.as_ref().unwrap().interaction.active,
            Some(expected)
        );
        engine.release_press(800, 600);
        engine.click_at(x, y, 800, 600);
        assert_eq!(
            engine.active_document.as_ref().unwrap().interaction.hovered,
            Some(expected),
            "{id}: press and release keep the intended native element hovered"
        );
    }

    #[test]
    fn browser_link_default_action_respects_js_cancelation_and_passive_listeners() {
        let root = std::env::temp_dir().join(format!(
            "opbrowser-cancelable-native-link-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("destination.html"),
            "<h1>Destination reached</h1>",
        )
        .unwrap();
        let cases = [
            (
                "target-prevent",
                "a.addEventListener('click',function(e){e.preventDefault();status.textContent='Prevented';});",
                false,
                "Prevented",
            ),
            (
                "ancestor-capture-prevent",
                "document.getElementById('outer').addEventListener('click',function(e){e.preventDefault();status.textContent='Captured';},true);",
                false,
                "Captured",
            ),
            (
                "onclick-prevent",
                "a.onclick=function(e){e.preventDefault();status.textContent='Property prevented';};",
                false,
                "Property prevented",
            ),
            (
                "onclick-return-false",
                "a.onclick=function(e){status.textContent='Return false canceled';return false;};",
                false,
                "Return false canceled",
            ),
            (
                "listener-return-false-not-canceled",
                "a.addEventListener('click',function(e){return false;});",
                true,
                "Destination reached",
            ),
            (
                "return-value-prevent",
                "a.addEventListener('click',function(e){e.returnValue=false;status.textContent='Legacy canceled';});",
                false,
                "Legacy canceled",
            ),
            (
                "passive-prevent-ignored",
                "a.addEventListener('click',function(e){e.preventDefault();},{passive:true});",
                true,
                "Destination reached",
            ),
            (
                "stop-only-still-navigates",
                "a.addEventListener('click',function(e){e.stopPropagation();});",
                true,
                "Destination reached",
            ),
            (
                "plain-listener-navigates",
                "a.addEventListener('click',function(e){status.textContent='Observed';});",
                true,
                "Destination reached",
            ),
        ];
        for (label, js, should_navigate, expected_text) in cases {
            let html = format!(
                "<body><div id='outer'><a id='link' href='destination.html' style='display:block;width:175px;height:65px'>Native link</a></div><p id='status'>Idle</p><script>var a=document.getElementById('link');var status=document.getElementById('status');{js}</script></body>"
            );
            std::fs::write(root.join("index.html"), html).unwrap();
            let mut engine = Engine::new();
            engine
                .navigate(root.join("index.html").to_str().unwrap(), 540, 360)
                .unwrap();
            let (x, y) = {
                let page = engine.active_document.as_ref().unwrap();
                let region = page
                    .hit_regions
                    .iter()
                    .find(|r| {
                        page.document.element(r.node).is_some_and(|e| {
                            e.attributes
                                .iter()
                                .any(|attr| attr.name == "id" && attr.value == "link")
                        })
                    })
                    .expect("clickable source link");
                (region.x + 8, region.y + 8)
            };
            assert_eq!(engine.active_script_report().unwrap().failed, 0, "{label}");
            let result = engine
                .activate_link_at("destination.html", x, y, 540, 360)
                .unwrap()
                .expect("click or navigation paints");
            assert!(
                contains_text(&result.display_list, expected_text),
                "{label}: expected {expected_text}"
            );
            assert_eq!(
                engine.navigation().entries().len(),
                if should_navigate { 2 } else { 1 },
                "{label}"
            );
            if !should_navigate {
                assert!(engine.last_click_default_prevented, "{label}");
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn native_link_activation_rejects_covered_anchor_and_routes_overlay_click() {
        let root =
            std::env::temp_dir().join(format!("opbrowser-occluded-link-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("destination.html"),
            "<h1>Reached link target</h1>",
        )
        .unwrap();
        std::fs::write(
            root.join("index.html"),
            "<body><div style='position:relative;height:110px'>\
             <a id='link' href='destination.html' style='display:block;position:absolute;left:0;top:0;z-index:1;width:160px;height:75px'>A LINK</a>\
             <div id='cover' style='position:absolute;left:0;top:0;z-index:9;width:160px;height:75px;background:lime'>COVER</div>\
             </div><p id='status'>Not clicked</p><script>\
             document.getElementById('cover').addEventListener('click',function(){document.getElementById('status').textContent='Cover clicked';});\
             </script></body>",
        ).unwrap();
        let mut engine = Engine::new();
        engine
            .navigate(root.join("index.html").to_str().unwrap(), 600, 420)
            .unwrap();
        let (x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let region = page
                .hit_regions
                .iter()
                .find(|r| {
                    page.document.element(r.node).is_some_and(|e| {
                        e.attributes
                            .iter()
                            .any(|a| a.name == "id" && a.value == "link")
                    })
                })
                .expect("painted link rect");
            (region.x + 12, region.y + 12)
        };
        assert!(!engine.visible_link_at("destination.html", x, y));
        let page = engine
            .activate_link_at("destination.html", x, y, 600, 420)
            .unwrap()
            .expect("covered element must still receive DOM click");
        assert!(contains_text(&page.display_list, "Cover clicked"));
        assert_eq!(engine.navigation().entries().len(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn native_link_activation_can_navigate_through_pointer_events_none_overlay() {
        let root =
            std::env::temp_dir().join(format!("opbrowser-through-link-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("destination.html"),
            "<h1>Reached link target</h1>",
        )
        .unwrap();
        std::fs::write(
            root.join("index.html"),
            "<body><div style='position:relative;height:100px'>\
             <a id='link' href='destination.html' style='display:block;position:absolute;left:0;top:0;z-index:1;width:160px;height:75px'>A LINK</a>\
             <div style='position:absolute;pointer-events:none;left:0;top:0;z-index:9;width:160px;height:75px;background:lime'>PASS</div>\
             </div></body>",
        ).unwrap();
        let mut engine = Engine::new();
        engine
            .navigate(root.join("index.html").to_str().unwrap(), 600, 420)
            .unwrap();
        let (x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let region = page
                .hit_regions
                .iter()
                .find(|r| {
                    page.document.element(r.node).is_some_and(|e| {
                        e.attributes
                            .iter()
                            .any(|a| a.name == "id" && a.value == "link")
                    })
                })
                .expect("painted link rect");
            (region.x + 12, region.y + 12)
        };
        assert!(engine.visible_link_at("destination.html", x, y));
        assert!(!engine.visible_link_at("other.html", x, y));
        let target = engine
            .activate_link_at("destination.html", x, y, 600, 420)
            .unwrap()
            .expect("link should navigate");
        assert!(contains_text(&target.display_list, "Reached link target"));
        assert_eq!(engine.navigation().entries().len(), 2);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nested_flex_link_in_grid_uses_final_position_after_breakpoint_changes() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/css/grid-navigation.html");
        let mut engine = Engine::new();
        engine.navigate(path.to_str().unwrap(), 1040, 640).unwrap();
        let narrow = engine.reflow(390, 640).unwrap();
        assert!(!contains_text(&narrow.display_list, "Field notes"));
        let wide = engine.reflow(960, 640).unwrap();
        let (x, y) = wide
            .display_list
            .commands
            .iter()
            .find_map(|command| {
                if let PaintCommand::Text {
                    text, x, y, links, ..
                } = command
                    && text == "Field notes"
                    && links.iter().any(|link| link.href == "vector-icons.html")
                {
                    return Some((x + 1, y + 1));
                }
                None
            })
            .expect("visible link after reflow");
        let page = engine
            .activate_link_at("vector-icons.html", x, y, 960, 640)
            .unwrap()
            .unwrap();
        assert!(engine.navigation().can_go_back());
        assert!(contains_text(&page.display_list, "Along the headland"));
        assert_eq!(
            engine.go_back(960, 640).unwrap().unwrap().display_list,
            wide.display_list
        );
    }

    #[test]
    fn link_with_only_a_generated_image_activates_at_its_top_edge() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/css/generated-images.html");
        let mut engine = Engine::new();
        let page = engine.navigate(path.to_str().unwrap(), 800, 600).unwrap();
        let (href, x, y) = page
            .display_list
            .commands
            .iter()
            .find_map(|command| {
                if let PaintCommand::Image {
                    x,
                    y,
                    href: Some(href),
                    ..
                } = command
                {
                    Some((href, x + 1, y + 1))
                } else {
                    None
                }
            })
            .expect("image-only link");
        let next = engine
            .activate_link_at(href, x, y, 800, 600)
            .unwrap()
            .unwrap();
        assert!(engine.navigation().can_go_back());
        assert!(contains_text(&next.display_list, "Link destination"));
    }

    #[test]
    fn image_link_uses_painted_image_dom_region_to_navigate() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/images/index.html");
        let mut engine = Engine::new();
        engine.navigate(path.to_str().unwrap(), 800, 600).unwrap();
        let (x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let region = page
                .hit_regions
                .iter()
                .find(|r| {
                    page.document.element(r.node).is_some_and(|e| {
                        e.tag_name == "img"
                            && e.attributes
                                .iter()
                                .any(|a| a.name == "src" && a.value == "colors.png")
                    })
                })
                .expect("image source is in native hit map");
            (region.x + 10, region.y + 10)
        };
        let page = engine
            .activate_link_at("../navigation/destination.html", x, y, 800, 600)
            .unwrap()
            .expect("linked image navigation");
        assert!(contains_text(&page.display_list, "Link destination"));
    }

    #[test]
    fn pointer_events_none_makes_front_layer_transparent_to_native_hits() {
        let html = "<body><div style='position:relative;height:90px'>\
            <div id='under' style='position:absolute;z-index:1;left:0;top:0;width:110px;height:65px;background:lime'>Under</div>\
            <div id='overlay' style='position:absolute;z-index:9;left:0;top:0;width:110px;height:65px;pointer-events:none;background:red'>Overlay</div>\
            </div><p id='out'>Before</p><script>\
            document.getElementById('under').addEventListener('click',function(){document.getElementById('out').textContent='Under clicked';});\
            document.getElementById('overlay').addEventListener('click',function(){document.getElementById('out').textContent='Wrong overlay clicked';});\
            </script></body>";
        let mut engine = Engine::new();
        engine.set_html_page(html, 500, 350);
        let (under, overlay, x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let find = |name: &str| {
                page.hit_regions
                    .iter()
                    .find(|region| {
                        page.document.element(region.node).is_some_and(|e| {
                            e.attributes
                                .iter()
                                .any(|a| a.name == "id" && a.value == name)
                        })
                    })
                    .expect("target region")
            };
            let bottom = find("under");
            let top = find("overlay");
            (bottom.node, top.node, bottom.x + 15, bottom.y + 15)
        };
        let page = engine.active_document.as_ref().unwrap();
        assert_eq!(
            page.computed_styles
                .style_for(overlay)
                .unwrap()
                .pointer_events,
            PointerEvents::None
        );
        assert_eq!(page.hit_target(x, y), Some(under));
        let active = engine.press_at(x, y, 500, 350).unwrap();
        assert!(!active.display_list.commands.is_empty());
        assert_eq!(
            engine.active_document.as_ref().unwrap().interaction.active,
            Some(under)
        );
        let clicked = engine
            .click_at(x, y, 500, 350)
            .expect("underlay listener repaint");
        assert!(contains_text(&clicked.display_list, "Under clicked"));
        assert!(!contains_text(
            &clicked.display_list,
            "Wrong overlay clicked"
        ));
    }

    #[test]
    fn pointer_events_inherits_but_child_can_explicitly_restore_auto() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<body><div style='pointer-events:none;width:180px;height:100px'>\
             <div id='child' style='pointer-events:auto;width:80px;height:45px'>Child</div>\
             </div></body>",
            500,
            350,
        );
        let page = engine.active_document.as_ref().unwrap();
        let region = page
            .hit_regions
            .iter()
            .find(|r| {
                page.document.element(r.node).is_some_and(|e| {
                    e.attributes
                        .iter()
                        .any(|a| a.name == "id" && a.value == "child")
                })
            })
            .expect("child pointer region");
        assert_eq!(
            page.computed_styles
                .style_for(region.node)
                .unwrap()
                .pointer_events,
            PointerEvents::Auto
        );
        assert_eq!(
            page.hit_target(region.x + 10, region.y + 10),
            Some(region.node)
        );
    }

    #[test]
    fn native_z_order_routes_real_dom_click_to_frontmost_handler() {
        let mut engine = Engine::new();
        engine.set_html_page(
            "<div style='position:relative;height:100px'>\
               <div id='front' style='position:absolute;top:0;left:0;z-index:4;width:85px;height:60px;background:lime'>Front</div>\
               <div id='behind' style='position:absolute;top:0;left:0;z-index:1;width:22px;height:22px;background:red'>Back</div>\
             </div><p id='result'>Untouched</p><script>\
             document.getElementById('front').addEventListener('click',function(){document.getElementById('result').textContent='Front handled';});\
             document.getElementById('behind').addEventListener('click',function(){document.getElementById('result').textContent='Back handled';});\
             </script>",
            800,
            600,
        );
        let (x, y) = {
            let page = engine.active_document.as_ref().unwrap();
            let front = page
                .hit_regions
                .iter()
                .find(|region| {
                    page.document.element(region.node).is_some_and(|element| {
                        element
                            .attributes
                            .iter()
                            .any(|attr| attr.name == "id" && attr.value == "front")
                    })
                })
                .expect("topmost clickable element");
            (front.x + 8, front.y + 8)
        };
        let painted = engine
            .click_at(x, y, 800, 600)
            .expect("DOM listener repaint");
        assert!(contains_text(&painted.display_list, "Front handled"));
        assert!(!contains_text(&painted.display_list, "Back handled"));
    }

    #[test]
    fn native_hit_priority_obeys_z_index_not_smallest_rectangle() {
        expect_top_hit_by_id(
            "<div style='position:relative;height:90px'>\
                <div id='high' style='position:absolute;top:0;left:0;width:65px;height:45px;background:red;z-index:8'></div>\
                <div style='position:absolute;top:0;left:0;width:20px;height:20px;background:lime;z-index:-2'></div>\
                <div style='position:absolute;top:0;left:0;width:50px;height:40px;background:blue;z-index:2'></div>\
             </div>",
            "high",
        );
    }

    #[test]
    fn native_hit_priority_keeps_nested_high_z_below_outer_sibling() {
        expect_top_hit_by_id(
            "<div style='position:relative;height:100px'>\
                <div style='position:relative;z-index:1;width:100px;height:80px'>\
                    <div style='position:absolute;z-index:999;top:0;left:0;background:lime;width:22px;height:22px'></div>\
                </div>\
                <div id='front' style='position:absolute;z-index:2;top:0;left:0;background:blue;width:90px;height:60px'></div>\
             </div>",
            "front",
        );
    }

    #[test]
    fn native_hit_priority_places_normal_flow_over_negative_z_and_later_siblings_first() {
        expect_top_hit_by_id(
            "<div style='position:relative;height:100px'>\
                 <div style='position:absolute;z-index:-1;top:0;left:0;background:blue;width:20px;height:20px'></div>\
                 <div id='normal' style='background:lime;width:100px;height:70px'>Normal</div>\
             </div>",
            "normal",
        );
        expect_top_hit_by_id(
            "<div style='position:relative;height:90px'>\
                 <div style='position:absolute;z-index:0;top:0;left:0;background:red;width:20px;height:20px'></div>\
                 <div id='later' style='position:absolute;z-index:0;top:0;left:0;background:blue;width:90px;height:70px'></div>\
             </div>",
            "later",
        );
    }

    #[test]
    fn positioned_z_index_changes_actual_background_paint_order() {
        // The source order intentionally contradicts the stacking levels.
        let html = r#"<div style='position:relative;height:90px'>
            <div style='position:absolute;top:0;left:0;width:60px;height:40px;background:red;z-index:8'></div>
            <div style='position:absolute;top:0;left:0;width:60px;height:40px;background:lime;z-index:-2'></div>
            <div style='position:absolute;top:0;left:0;width:60px;height:40px;background:blue;z-index:2'></div>
            </div>"#;
        let mut engine = Engine::new();
        let original = engine.set_html_page(html, 800, 600);
        let order = |commands: &[PaintCommand]| {
            commands
                .iter()
                .filter_map(|command| match command {
                    PaintCommand::FillRect {
                        color,
                        width: 60,
                        height: 40,
                        ..
                    } => Some((color.r, color.g, color.b)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            order(&original.commands),
            [(0, 255, 0), (0, 0, 255), (255, 0, 0)]
        );
        engine.reflow(420, 600).unwrap();
        assert_eq!(
            order(&engine.reflow(800, 600).unwrap().display_list.commands),
            [(0, 255, 0), (0, 0, 255), (255, 0, 0)]
        );
    }

    #[test]
    fn child_high_z_stays_below_later_sibling_context() {
        let html = r#"<div style="position:relative;height:100px">
          <div style="position:relative;z-index:1;background:red;width:70px;height:60px">
            <div style="position:absolute;z-index:999;top:0;left:0;background:lime;width:60px;height:40px"></div>
          </div>
          <div style="position:absolute;z-index:2;top:0;left:0;background:blue;width:55px;height:40px"></div>
        </div>"#;
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let colors: Vec<_> = commands
            .iter()
            .filter_map(|item| match item {
                PaintCommand::FillRect { color, width, .. } if [70, 60, 55].contains(width) => {
                    Some((color.r, color.g, color.b))
                }
                _ => None,
            })
            .collect();
        assert_eq!(colors, [(255, 0, 0), (0, 255, 0), (0, 0, 255)]);
    }

    #[test]
    fn empty_stacking_context_still_contains_high_z_descendant() {
        let html = r#"<div style="position:relative;height:100px">
          <div style="position:relative;z-index:1;width:70px;height:60px">
            <div style="position:absolute;z-index:999;top:0;left:0;background:lime;width:60px;height:40px"></div>
          </div>
          <div style="position:absolute;z-index:2;top:0;left:0;background:blue;width:55px;height:40px"></div>
        </div>"#;
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let colors: Vec<_> = commands
            .iter()
            .filter_map(|item| match item {
                PaintCommand::FillRect { color, width, .. } if [60, 55].contains(width) => {
                    Some((color.r, color.g, color.b))
                }
                _ => None,
            })
            .collect();
        assert_eq!(colors, [(0, 255, 0), (0, 0, 255)]);
    }

    #[test]
    fn negative_positioned_context_paints_beneath_normal_block() {
        let html = r#"<div style="position:relative;height:100px">
          <div style="position:absolute;z-index:-1;top:0;left:0;background:blue;width:55px;height:40px"></div>
          <div style="background:lime;width:60px;height:40px">NORMAL</div>
        </div>"#;
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let negative = commands
            .iter()
            .position(|item| {
                matches!(item,
                    PaintCommand::FillRect { color, width:55, .. }
                        if *color == (op_paint::Color { r:0, g:0, b:255 })
                )
            })
            .unwrap();
        let normal = commands
            .iter()
            .position(|item| {
                matches!(item,
                    PaintCommand::FillRect { color, width:60, .. }
                        if *color == (op_paint::Color { r:0, g:255, b:0 })
                )
            })
            .unwrap();
        assert!(negative < normal);
    }

    #[test]
    fn positioned_same_level_follows_reparented_dom_order_not_creation_order() {
        let html = r#"<table>
          <tr><td><div style="position:absolute;top:0;left:0;z-index:0;background:blue;width:62px;height:40px"></div></td></tr>
          <div style="position:absolute;top:0;left:0;z-index:0;background:red;width:61px;height:40px"></div>
        </table>"#;
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let ordered: Vec<_> = commands
            .iter()
            .filter_map(|item| match item {
                PaintCommand::FillRect { color, width, .. } if [61, 62].contains(width) => {
                    Some((color.r, color.g, color.b))
                }
                _ => None,
            })
            .collect();
        // Foster parenting moves the late div before the table containing blue.
        assert_eq!(ordered, [(255, 0, 0), (0, 0, 255)]);
    }

    #[test]
    fn positioned_inline_background_and_text_obey_explicit_z_index() {
        let html = r#"<div style="position:relative">
            <span style="position:relative;z-index:5;background:red">HIGH</span>
            <span style="position:relative;z-index:1;background:lime">LOW</span>
            <div style="position:absolute;top:0;left:0;z-index:2;background:blue;width:50px;height:30px"></div>
        </div>"#;
        let mut engine = Engine::new();
        let first = engine.set_html_page(html, 800, 600);
        let inspect = |commands: &[PaintCommand]| {
            commands
                .iter()
                .filter_map(|item| match item {
                    PaintCommand::FillRect { color, .. }
                        if *color == (op_paint::Color { r: 255, g: 0, b: 0 }) =>
                    {
                        Some("high-bg")
                    }
                    PaintCommand::FillRect { color, .. }
                        if *color == (op_paint::Color { r: 0, g: 255, b: 0 }) =>
                    {
                        Some("low-bg")
                    }
                    PaintCommand::FillRect { color, .. }
                        if *color == (op_paint::Color { r: 0, g: 0, b: 255 }) =>
                    {
                        Some("middle-bg")
                    }
                    PaintCommand::Text { text, .. } if text.contains("HIGH") => Some("high-text"),
                    PaintCommand::Text { text, .. } if text.contains("LOW") => Some("low-text"),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            inspect(&first.commands),
            ["low-bg", "low-text", "middle-bg", "high-bg", "high-text"]
        );
        engine.reflow(330, 600).unwrap();
        assert_eq!(
            inspect(&engine.reflow(800, 600).unwrap().display_list.commands),
            ["low-bg", "low-text", "middle-bg", "high-bg", "high-text"]
        );
    }

    #[test]
    fn positioned_inline_context_keeps_high_child_below_outside_sibling() {
        let html = r#"<div style="position:relative">
            <span style="position:relative;z-index:1;background:red">PARENT
              <span style="position:relative;z-index:999;background:lime">CHILD</span>
            </span>
            <div style="position:absolute;top:0;left:0;z-index:2;background:blue;width:50px;height:30px"></div>
        </div>"#;
        let page = Engine::new().render_html(html, 800, 600);
        let colors: Vec<_> = page
            .commands
            .iter()
            .filter_map(|item| match item {
                PaintCommand::FillRect { color, .. }
                    if (color.r, color.g, color.b) == (255, 0, 0) =>
                {
                    Some("parent")
                }
                PaintCommand::FillRect { color, .. }
                    if (color.r, color.g, color.b) == (0, 255, 0) =>
                {
                    Some("child")
                }
                PaintCommand::FillRect { color, .. }
                    if (color.r, color.g, color.b) == (0, 0, 255) =>
                {
                    Some("sibling")
                }
                _ => None,
            })
            .collect();
        assert_eq!(colors, ["parent", "child", "sibling"]);
    }

    #[test]
    fn inline_z_auto_does_not_trap_explicitly_stacked_descendants() {
        let html = r#"<div style="position:relative">
            <span style="position:relative;z-index:auto;background:red">PARENT
              <span style="position:relative;z-index:99;background:lime">CHILD</span>
            </span>
            <div style="position:absolute;top:0;left:0;z-index:2;background:blue;width:50px;height:30px"></div>
        </div>"#;
        let page = Engine::new().render_html(html, 800, 600);
        let colors: Vec<_> = page
            .commands
            .iter()
            .filter_map(|item| match item {
                PaintCommand::FillRect { color, .. }
                    if (color.r, color.g, color.b) == (255, 0, 0) =>
                {
                    Some("parent")
                }
                PaintCommand::FillRect { color, .. }
                    if (color.r, color.g, color.b) == (0, 255, 0) =>
                {
                    Some("child")
                }
                PaintCommand::FillRect { color, .. }
                    if (color.r, color.g, color.b) == (0, 0, 255) =>
                {
                    Some("sibling")
                }
                _ => None,
            })
            .collect();
        assert_eq!(colors, ["parent", "sibling", "child"]);
    }

    #[test]
    fn wrapped_positioned_inline_keeps_all_fragments_in_one_paint_group() {
        let html = r#"<div style="position:relative;width:180px">
            <span style="position:relative;z-index:4;background:red">
            These many words have to wrap over several lines within a narrow parent and retain their painted fragments together
            </span>
            <div style="position:absolute;z-index:2;top:0;left:0;background:blue;width:38px;height:20px"></div>
        </div>"#;
        let page = Engine::new().render_html(html, 320, 600);
        let blue = page
            .commands
            .iter()
            .position(|command| {
                matches!(
                    command, PaintCommand::FillRect { color, .. }
                    if *color == (op_paint::Color {r:0,g:0,b:255})
                )
            })
            .expect("middle stacking context");
        let red_fragments: Vec<_> = page
            .commands
            .iter()
            .enumerate()
            .filter_map(|(i, command)| {
                matches!(command, PaintCommand::FillRect { color, .. }
                if *color == (op_paint::Color {r:255,g:0,b:0}))
                .then_some(i)
            })
            .collect();
        assert!(red_fragments.len() >= 2, "the inline should have wrapped");
        assert!(red_fragments.iter().all(|i| *i > blue));
    }

    #[test]
    fn atomic_inline_child_uses_parent_inline_stacking_level() {
        let html = r#"<div style="position:relative">
            <span style="position:relative;z-index:5;background:red">
                <span style="display:inline-block;background:lime;padding:3px">ATOMIC</span>
            </span>
            <div style="position:absolute;z-index:2;top:0;left:0;background:blue;width:50px;height:30px"></div>
        </div>"#;
        let page = Engine::new().render_html(html, 800, 600);
        let colors: Vec<_> = page
            .commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::FillRect { color, .. }
                    if (color.r, color.g, color.b) == (0, 0, 255) =>
                {
                    Some("outside")
                }
                PaintCommand::FillRect { color, .. }
                    if (color.r, color.g, color.b) == (255, 0, 0) =>
                {
                    Some("parent")
                }
                PaintCommand::FillRect { color, .. }
                    if (color.r, color.g, color.b) == (0, 255, 0) =>
                {
                    Some("atomic")
                }
                _ => None,
            })
            .collect();
        assert_eq!(colors, ["outside", "parent", "atomic"]);
    }

    #[test]
    fn relative_auto_block_paints_own_background_in_zero_level_source_order() {
        let html = r#"<div style="position:relative;height:120px">
            <div style="position:absolute;z-index:0;top:0;left:0;width:50px;height:25px;background:blue"></div>
            <div style="position:relative;z-index:auto;background:red;width:70px;height:60px">
              PARENT
              <div style="position:absolute;z-index:0;top:0;left:0;background:lime;width:60px;height:20px"></div>
            </div>
        </div>"#;
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let colors: Vec<_> = commands
            .iter()
            .filter_map(|item| match item {
                PaintCommand::FillRect { color, width, .. } if [50, 70, 60].contains(width) => {
                    Some((color.r, color.g, color.b))
                }
                _ => None,
            })
            .collect();
        assert_eq!(colors, [(0, 0, 255), (255, 0, 0), (0, 255, 0)]);
    }

    #[test]
    fn relative_auto_inline_block_paints_own_background_in_zero_level_source_order() {
        let html = r#"<div style="position:relative;height:120px">
            <div style="position:absolute;z-index:0;top:0;left:0;width:50px;height:25px;background:blue"></div>
            <span style="display:inline-block;position:relative;z-index:auto;background:red;width:70px;height:60px">
              PARENT
              <span style="position:absolute;z-index:0;top:0;left:0;background:lime;width:60px;height:20px"></span>
            </span>
        </div>"#;
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let colors: Vec<_> = commands
            .iter()
            .filter_map(|item| match item {
                PaintCommand::FillRect { color, width, .. } if [50, 70, 60].contains(width) => {
                    Some((color.r, color.g, color.b))
                }
                _ => None,
            })
            .collect();
        assert_eq!(colors, [(0, 0, 255), (255, 0, 0), (0, 255, 0)]);
    }

    #[test]
    fn relative_auto_inline_block_child_stacks_above_outside_higher_z() {
        let html = r#"<div style="position:relative;height:120px">
            <span style="display:inline-block;position:relative;z-index:auto;background:red;width:70px;height:60px">
              <span style="position:absolute;z-index:9;top:0;left:0;background:lime;width:60px;height:20px"></span>
            </span>
            <div style="position:absolute;z-index:2;top:0;left:0;width:50px;height:25px;background:blue"></div>
        </div>"#;
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let colors: Vec<_> = commands
            .iter()
            .filter_map(|item| match item {
                PaintCommand::FillRect { color, width, .. } if [50, 70, 60].contains(width) => {
                    Some((color.r, color.g, color.b))
                }
                _ => None,
            })
            .collect();
        assert_eq!(colors, [(255, 0, 0), (0, 0, 255), (0, 255, 0)]);
    }

    #[test]
    fn inline_block_with_explicit_z_is_atomic_against_outside_sibling() {
        let html = r#"<div style="position:relative;height:120px">
            <span style="display:inline-block;position:relative;z-index:1;background:red;width:70px;height:60px">
              <span style="position:absolute;z-index:99;top:0;left:0;background:lime;width:60px;height:20px"></span>
            </span>
            <div style="position:absolute;z-index:2;top:0;left:0;width:50px;height:25px;background:blue"></div>
        </div>"#;
        let mut engine = Engine::new();
        let first = engine.set_html_page(html, 800, 600);
        let colors = |commands: &[PaintCommand]| -> Vec<_> {
            commands
                .iter()
                .filter_map(|item| match item {
                    PaintCommand::FillRect { color, width, .. } if [50, 70, 60].contains(width) => {
                        Some((color.r, color.g, color.b))
                    }
                    _ => None,
                })
                .collect()
        };
        assert_eq!(
            colors(&first.commands),
            [(255, 0, 0), (0, 255, 0), (0, 0, 255)]
        );
        engine.reflow(440, 600).unwrap();
        assert_eq!(
            colors(&engine.reflow(800, 600).unwrap().display_list.commands),
            [(255, 0, 0), (0, 255, 0), (0, 0, 255)]
        );
    }

    #[test]
    fn relative_auto_inline_block_negative_child_paints_under_own_background() {
        let html = r#"<div style="position:relative;height:120px">
            <span style="display:inline-block;position:relative;z-index:auto;background:red;width:70px;height:60px">
              <span style="position:absolute;z-index:-1;top:0;left:0;background:lime;width:60px;height:20px"></span>
            </span>
        </div>"#;
        let commands = Engine::new().render_html(html, 800, 600).commands;
        let colors: Vec<_> = commands
            .iter()
            .filter_map(|item| match item {
                PaintCommand::FillRect { color, width, .. } if [70, 60].contains(width) => {
                    Some((color.r, color.g, color.b))
                }
                _ => None,
            })
            .collect();
        assert_eq!(colors, [(0, 255, 0), (255, 0, 0)]);
    }

    #[test]
    fn table_row_group_relative_shift_matches_indicator_geometry() {
        let html = r#"<style>
          table { border-collapse:collapse; } td { padding:0; }
          td > div { height:50px;width:50px; }
          .group {display:inline-block;position:relative;width:150px;height:200px;}
          .indicator {position:absolute;background:red;left:100px;height:50px;width:50px;}
          .relative {position:relative;left:100px;background:green;}
        </style>
        <div class="group"><div>
        <div class="indicator"></div>
        <table><tbody class="relative"><tr><td><div></div></td></tr></tbody></table>
        </div></div>"#;
        let page = Engine::new().render_html(html, 800, 600);
        let rectangles: Vec<_> = page
            .commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::FillRect {
                    x,
                    y,
                    width,
                    height,
                    color,
                } if (color.r == 255 && color.g == 0 && color.b == 0)
                    || (color.r == 0 && color.g == 128 && color.b == 0) =>
                {
                    Some((color.r, color.g, color.b, *x, *y, *width, *height))
                }
                _ => None,
            })
            .collect();
        assert_eq!(rectangles.len(), 2, "{rectangles:?}");
        let red = rectangles[0];
        let green = rectangles[1];
        assert_eq!(
            (green.3, green.4, green.5, green.6),
            (red.3, red.4, red.5, red.6),
            "{rectangles:?}"
        );
    }

    #[test]
    fn relative_table_footer_is_containing_block_for_absolute_cell_child() {
        let html = r#"<style>
          table {border-collapse:collapse} td {padding:0}
          td > div {width:50px;height:50px}
          .group {display:inline-block;position:relative;width:150px;height:200px}
          .relative {position:relative;top:50px;background:white}
          .absolute {position:absolute;top:50px;background:green}
        </style>
        <div class="group">
          <div style="position:absolute;left:0;top:150px;width:50px;height:50px;background:red"></div>
          <table><tbody><tr><td><div></div></td></tr></tbody>
          <tfoot class="relative"><tr><td style="width:50px;height:50px"><div class="absolute"></div></td></tr></tfoot></table>
        </div>"#;
        let page = Engine::new().render_html(html, 800, 600);
        let positions: Vec<_> = page
            .commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::FillRect {
                    x,
                    y,
                    width: 50,
                    height: 50,
                    color,
                } if (color.r, color.g, color.b) == (255, 0, 0)
                    || (color.r, color.g, color.b) == (0, 128, 0) =>
                {
                    Some((color.r, color.g, color.b, *x, *y))
                }
                _ => None,
            })
            .collect();
        assert_eq!(positions.len(), 2, "{positions:?}");
        assert_eq!(
            (positions[0].3, positions[0].4),
            (positions[1].3, positions[1].4),
            "{positions:?}"
        );
    }

    #[test]
    fn empty_relative_table_section_does_not_paint_a_stray_pixel() {
        let html = r#"<style>
          table {border-collapse:collapse} td {padding:0}
          .group {display:inline-block;position:relative;width:150px;height:200px}
          .relative {position:relative;left:50px;background:green}
          .absolute {position:absolute;left:50px;width:50px;height:50px;background:green}
        </style>
        <div class="group">
          <table><tbody class="relative"><tr><td><div class="absolute"></div></td></tr></tbody></table>
        </div>"#;
        let page = Engine::new().render_html(html, 800, 600);
        let fills: Vec<_> = page
            .commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::FillRect {
                    x,
                    y,
                    width,
                    height,
                    color,
                } if (color.r, color.g, color.b) == (0, 128, 0) => Some((*x, *y, *width, *height)),
                _ => None,
            })
            .collect();
        assert_eq!(fills.len(), 1, "{fills:?}");
        assert_eq!(fills[0].2, 50);
        assert_eq!(fills[0].3, 50);
    }

    #[test]
    fn relative_table_cell_background_paints_over_earlier_absolute_indicator() {
        let html = r#"<style>
          table {border-collapse:collapse} td {padding:0}
          td > div {width:50px;height:50px}
          .group {display:inline-block;position:relative;width:150px;height:200px}
          .relative {position:relative;top:100px;background:green}
        </style>
        <div class="group">
          <div style="position:absolute;left:0;top:100px;width:50px;height:50px;background:red"></div>
          <table><tbody><tr><td class="relative"><div></div></td></tr></tbody></table>
        </div>"#;
        let page = Engine::new().render_html(html, 800, 600);
        let fills: Vec<_> = page
            .commands
            .iter()
            .filter_map(|command| match command {
                PaintCommand::FillRect {
                    x,
                    y,
                    width: 50,
                    height: 50,
                    color,
                } if (color.r, color.g, color.b) == (255, 0, 0)
                    || (color.r, color.g, color.b) == (0, 128, 0) =>
                {
                    Some((color.r, color.g, color.b, *x, *y))
                }
                _ => None,
            })
            .collect();
        assert_eq!(fills.len(), 2, "{fills:?}");
        assert_eq!((fills[0].3, fills[0].4), (fills[1].3, fills[1].4));
        assert_eq!((fills[1].0, fills[1].1, fills[1].2), (0, 128, 0));
    }

    #[test]
    fn relative_table_caption_overlays_preceding_absolute_indicator() {
        let html = "<div style='display:inline-block;position:relative;height:200px'>\
            <div style='position:absolute;left:0;top:100px;width:50px;height:50px;background:red'></div>\
            <table><caption style='position:relative;top:100px;width:50px;height:50px;background:lime'></caption></table></div>";
        let page = Engine::new().render_html(html, 800, 600);
        let commands = &page.commands;
        let position_of_color = |r: u8, g: u8| {
            commands
                .iter()
                .position(|cmd| {
                    matches!(cmd,
                PaintCommand::FillRect { color, width:50, height:50, .. }
                if color.r == r && color.g == g && color.b == 0)
                })
                .expect("colored positioned rectangle")
        };
        assert!(position_of_color(255, 0) < position_of_color(0, 255));
    }

    #[test]
    fn nested_inline_backgrounds_paint_outer_first_and_survive_reflow() {
        let html = "<p><a href=next style='padding:2px 3px;background:red'>A<span style='padding:4px 5px;background:blue'><b>nested label wraps across lines</b></span>Z</a></p>";
        let mut engine = Engine::new();
        let original = engine.set_html_page(html, 800, 600);
        for width in [180, 800] {
            let page = engine.reflow(width, 600).unwrap();
            let mut outer = None;
            for command in &page.display_list.commands {
                if let PaintCommand::FillRect {
                    x,
                    y,
                    width,
                    height,
                    color,
                } = command
                {
                    if *color == (op_paint::Color { r: 255, g: 0, b: 0 }) {
                        outer = Some((*x, *y, *width, *height));
                    } else if *color == (op_paint::Color { r: 0, g: 0, b: 255 }) {
                        let (left, top, outer_width, outer_height) =
                            outer.expect("outer background paints before inner");
                        // Font-derived inline boxes share the text baseline, not
                        // the outer border top: a deeply padded child can extend
                        // above or below its ancestor without leaving its line.
                        assert!(*x >= left);
                        assert!(*x + *width <= left + outer_width);
                        assert!(*y < top + outer_height);
                        assert!(top < *y + *height);
                    }
                }
            }
            assert!(outer.is_some());
            assert!(page.display_list.commands.iter().any(|command| matches!(command,
                PaintCommand::Text { text, links, bold: true, .. }
                    if text.contains("nested") && links.iter().any(|link| link.href == "next")
            )));
        }
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn unavailable_replaced_boxes_paint_css_without_rasters_and_survive_reflow() {
        let html = "<style>a::before { content:url(missing);display:block;width:80px;height:30px;box-sizing:border-box;padding:4px;border:2px solid red;background:blue;margin:8px auto 12px }</style><a href=next>Alt link</a><img src=missing alt='' style='width:40px;height:20px;padding:2px;border:1px solid green;background:red'><img src=missing alt='Fallback' style='padding:3px;border:1px solid blue'>";
        let mut engine = Engine::new();
        let original = engine.set_html_page(html, 800, 600);
        assert!(
            !original
                .commands
                .iter()
                .any(|command| matches!(command, PaintCommand::Image { .. }))
        );
        assert!(original.commands.iter().any(|command| matches!(command, PaintCommand::FillRect { width:80, height:30, color, .. } if *color == (op_paint::Color { r:0, g:0, b:255 }))));
        assert!(original.commands.iter().any(|command| matches!(command, PaintCommand::FillRect { width:46, height:26, color, .. } if *color == (op_paint::Color { r:255, g:0, b:0 }))));
        assert!(original.commands.iter().any(|command| matches!(command, PaintCommand::Text { text, links, .. } if text == "Alt link" && links[0].href == "next")));
        assert!(contains_text(&original, "Fallback"));
        engine.reflow(240, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
    }

    #[test]
    fn legacy_document_text_and_entity_decoded_links_reach_paint() {
        let mut engine = Engine::new();
        let page = engine.navigate("data:text/html;charset=windows-1251,%3Ch1%3E%CF%F0%E8%E2%E5%F2%3C%2Fh1%3E%3Cp%3E%26copy%3B%3C%2Fp%3E%3Cp%3E%3Ca%20href%3D%27https%3A%2F%2Fexample.com%2F%3Fa%3D1%26amp%3Bb%3D2%27%3EGo%3C%2Fa%3E%3C%2Fp%3E", 800, 600).unwrap();
        assert!(contains_text(&page.display_list, "Привет"));
        assert!(contains_text(&page.display_list, "©"));
        assert!(page.display_list.commands.iter().any(|command| matches!(command, PaintCommand::Text { links, .. } if links.iter().any(|link| link.href == "https://example.com/?a=1&b=2"))));
        let before = engine.navigation().clone();
        assert!(
            engine
                .navigate("data:text/html;charset=unknown,x", 800, 600)
                .is_err()
        );
        assert_eq!(*engine.navigation(), before);
    }

    #[test]
    fn full_named_reference_fixture_reaches_paint_links_and_history() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/encoding/named-references.html");
        let mut engine = Engine::new();
        let page = engine.navigate(path.to_str().unwrap(), 800, 600).unwrap();
        assert!(contains_text(
            &page.display_list,
            "Latin: Á ä ß. Greek: α Ω. Cyrillic: Я я."
        ));
        assert!(contains_text(
            &page.display_list,
            "Math: ∉ \u{2242}\u{338}. Ligature: fj. Arrow: →."
        ));
        assert!(contains_text(
            &page.display_list,
            "Legacy without semicolon: ¬in / © 2026."
        ));
        assert!(contains_text(
            &page.display_list,
            "Escaped markup: <b>literal text</b>."
        ));
        let (text, link) = page
            .display_list
            .commands
            .iter()
            .find_map(|command| {
                if let PaintCommand::Text { text, links, .. } = command {
                    links.first().map(|link| (text, link))
                } else {
                    None
                }
            })
            .expect("fixture link must reach paint");
        assert_eq!(&text[link.start..link.end], "Перейти → fj");
        assert_eq!(
            link.href,
            "../navigation/destination.html?source=entities&word=Á"
        );
        let next = engine.follow_link(&link.href, 800, 600).unwrap();
        assert!(contains_text(&next.display_list, "Link destination"));
        assert_eq!(engine.navigation().entries().len(), 2);
    }

    #[test]
    fn local_windows1251_fixture_renders_cyrillic_and_decoded_query_link() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/encoding/windows-1251.html");
        let mut engine = Engine::new();
        let page = engine.navigate(path.to_str().unwrap(), 800, 600).unwrap();
        assert!(contains_text(&page.display_list, "Привет, мир!"));
        assert!(
            contains_text(&page.display_list, "Windows-1251: Ё ё №"),
            "{:?}",
            page.display_list
        );
        assert!(contains_text(&page.display_list, "© 2026 & OPBrowser"));
        assert!(page.display_list.commands.iter().any(|command| matches!(command, PaintCommand::Text { links, .. } if links.iter().any(|link| link.href == "../navigation/index.html?source=encoding&lang=ru"))));
        let next = engine
            .follow_link("../navigation/index.html?source=encoding&lang=ru", 800, 600)
            .unwrap();
        assert!(contains_text(
            &next.display_list,
            "OPBrowser link navigation"
        ));
        assert!(engine.navigation().can_go_back());
    }

    #[test]
    fn local_linked_stylesheet_reaches_paint_in_document_order() {
        let root =
            std::env::temp_dir().join(format!("opbrowser-linked-css-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("theme.css"),
            ".target { color: red } .external { color: #123456; font-size: 30px; font-weight: bold }",
        )
        .unwrap();
        std::fs::write(
            root.join("index.html"),
            "<link rel='stylesheet' href='missing.css'><link rel='stylesheet' href='theme.css'><style>.target { color: green }</style><p class='target'>Later embedded</p><p class='external'>External style</p>",
        )
        .unwrap();

        let mut engine = Engine::new();
        let page = engine
            .navigate(root.join("index.html").to_str().unwrap(), 800, 600)
            .unwrap();

        let assert_styles = |page: &RenderedPage| {
            assert!(page.display_list.commands.iter().any(|command| matches!(
                command,
                PaintCommand::Text { text, color, .. }
                    if text == "Later embedded" && *color == op_paint::Color { r: 0, g: 128, b: 0 }
            )));
            assert!(page.display_list.commands.iter().any(|command| matches!(
                command,
                PaintCommand::Text { text, color, font_size: 30, bold: true, .. }
                    if text == "External style" && *color == op_paint::Color { r: 0x12, g: 0x34, b: 0x56 }
            )));
        };
        assert_styles(&page);

        std::fs::remove_dir_all(&root).unwrap();
        let reflowed = engine.reflow(420, 480).unwrap();
        assert_styles(&reflowed);
    }

    #[test]
    fn navigation_timing_has_no_http_response_for_data_or_in_memory_pages() {
        let mut engine = Engine::new();
        let html = "<p id='state'>pending</p><script>\
                    var timing = performance.timing;\
                    if (timing.navigationStart > 0 && timing.responseStart === 0 && timing.responseEnd === 0)\
                      document.getElementById('state').textContent = 'local';</script>";
        let memory = engine.set_html_page(html, 400, 300);
        assert!(contains_text(&memory, "local"));
        let data = engine
            .navigate(&format!("data:text/html,{html}"), 400, 300)
            .unwrap();
        assert!(contains_text(&data.display_list, "local"));
    }

    #[test]
    #[cfg(windows)]
    fn performance_clock_includes_document_fetch_and_resets_on_navigation() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::time::UNIX_EPOCH;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut buffer = [0; 4096];
                assert!(stream.read(&mut buffer).unwrap() > 0);
                std::thread::sleep(Duration::from_millis(120));
                let body = "<script>var observed=performance.now();var origin=performance.timeOrigin;\
                            var nav=performance.timing.navigationStart;\
                            var headers=performance.timing.responseStart;\
                            var finished=performance.timing.responseEnd;</script><p>ok</p>";
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                std::thread::sleep(Duration::from_millis(100));
                stream.write_all(body.as_bytes()).unwrap();
            }
        });
        let before = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs_f64()
            * 1000.0;
        let mut engine = Engine::new();
        engine.navigate(&address, 400, 300).unwrap();
        let check_timing = |vm: &mut op_js::JsRuntime| {
            let [nav, headers, finished, origin, observed] =
                ["nav", "headers", "finished", "origin", "observed"].map(|name| {
                    let op_js::JsValue::Number(n) = vm.eval_script(name).unwrap() else {
                        panic!("missing navigation timestamp {name}");
                    };
                    n
                });
            assert_eq!(nav, origin.floor());
            assert!(headers >= nav + 100.0, "missing header delay");
            assert!(finished >= headers + 50.0, "missing body delay");
            assert!(finished <= origin + observed);
            origin
        };
        let vm = engine
            .active_document
            .as_mut()
            .unwrap()
            .runtime
            .as_mut()
            .unwrap();
        let first_origin = check_timing(vm);
        assert!(first_origin >= before - 10.0);
        engine.reload(400, 300).unwrap().unwrap();
        let vm = engine
            .active_document
            .as_mut()
            .unwrap()
            .runtime
            .as_mut()
            .unwrap();
        let second_origin = check_timing(vm);
        assert!(second_origin > first_origin);
        server.join().unwrap();
    }

    #[test]
    #[cfg(windows)]
    fn http_linked_stylesheet_reaches_native_display_list() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::time::{Duration, Instant};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let server = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for index in 0..2 {
                let started = Instant::now();
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(started.elapsed() < Duration::from_secs(5));
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("{error}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut request = String::new();
                while !request.ends_with("\r\n\r\n") {
                    let mut buffer = [0; 1024];
                    let count = stream.read(&mut buffer).unwrap();
                    assert!(count > 0 && request.len() < 32 * 1024);
                    request.push_str(std::str::from_utf8(&buffer[..count]).unwrap());
                }
                requests.push(request.clone());

                let (content_type, body) = if index == 0 {
                    (
                        "text/html; charset=utf-8",
                        "<link rel='stylesheet' href='/theme.css'><p class='remote'>Remote CSS</p>",
                    )
                } else {
                    (
                        "text/css; charset=utf-8",
                        ".remote { color: #7c3aed; font-size: 31px; font-weight: bold }",
                    )
                };
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
            requests
        });

        let page = Engine::new()
            .render_source(&format!("{address}/index.html"), 800, 600)
            .unwrap();
        assert!(page.display_list.commands.iter().any(|command| matches!(
            command,
            PaintCommand::Text { text, color, font_size: 31, bold: true, .. }
                if text == "Remote CSS" && *color == op_paint::Color { r: 0x7c, g: 0x3a, b: 0xed }
        )));
        let requests = server.join().unwrap();
        assert!(requests[0].starts_with("GET /index.html "));
        assert!(requests[1].starts_with("GET /theme.css "));
        assert!(requests[1].contains("text/css"));
    }

    #[test]
    fn render_source_loads_data_html_before_rendering() {
        let engine = Engine::new();
        let page = engine
            .render_source(
                "data:text/html,%3Ch1%3EExternal%20source%3C%2Fh1%3E",
                800,
                600,
            )
            .unwrap();

        assert_eq!(page.address, "data:text/html");
        assert_eq!(page.mime_type, "text/html");
        assert!(contains_text(&page.display_list, "External source"));
        assert!(engine.navigation().entries().is_empty());
    }

    #[test]
    fn navigation_tracks_back_forward_and_reload_without_duplicate_entries() {
        let mut engine = Engine::new();

        engine
            .navigate("data:text/html,%3Ch1%3EOne%3C%2Fh1%3E", 800, 600)
            .unwrap();
        engine
            .navigate("data:text/html,%3Ch1%3ETwo%3C%2Fh1%3E", 800, 600)
            .unwrap();
        engine
            .navigate("data:text/html,%3Ch1%3EThree%3C%2Fh1%3E", 800, 600)
            .unwrap();

        assert_eq!(engine.navigation().entries().len(), 3);
        assert_eq!(engine.navigation().current_index(), Some(2));
        assert!(engine.navigation().can_go_back());
        assert!(!engine.navigation().can_go_forward());

        let back = engine.go_back(800, 600).unwrap().unwrap();
        assert!(contains_text(&back.display_list, "Two"));
        assert_eq!(engine.navigation().current_index(), Some(1));
        assert!(engine.navigation().can_go_forward());

        let reload = engine.reload(800, 600).unwrap().unwrap();
        assert!(contains_text(&reload.display_list, "Two"));
        assert_eq!(engine.navigation().entries().len(), 3);
        assert_eq!(engine.navigation().current_index(), Some(1));

        let forward = engine.go_forward(800, 600).unwrap().unwrap();
        assert!(contains_text(&forward.display_list, "Three"));
        assert_eq!(engine.navigation().current_index(), Some(2));
    }

    #[test]
    fn new_navigation_after_back_discards_forward_history() {
        let mut engine = Engine::new();

        engine
            .navigate("data:text/html,%3Cp%3EOne%3C%2Fp%3E", 800, 600)
            .unwrap();
        engine
            .navigate("data:text/html,%3Cp%3ETwo%3C%2Fp%3E", 800, 600)
            .unwrap();
        engine
            .navigate("data:text/html,%3Cp%3EThree%3C%2Fp%3E", 800, 600)
            .unwrap();

        engine.go_back(800, 600).unwrap().unwrap();
        engine
            .navigate("data:text/html,%3Cp%3EBranch%3C%2Fp%3E", 800, 600)
            .unwrap();

        assert_eq!(engine.navigation().entries().len(), 3);
        assert_eq!(engine.navigation().current_index(), Some(2));
        assert!(!engine.navigation().can_go_forward());
        assert!(
            engine
                .navigation()
                .current()
                .unwrap()
                .request
                .contains("Branch")
        );
    }

    #[test]
    fn failed_navigation_does_not_change_history() {
        let mut engine = Engine::new();

        engine
            .navigate("data:text/html,%3Cp%3EStable%3C%2Fp%3E", 800, 600)
            .unwrap();

        let before = engine.navigation().clone();
        assert!(engine.navigate("ftp://example.com", 800, 600).is_err());
        assert_eq!(*engine.navigation(), before);
    }

    #[test]
    #[cfg(windows)]
    fn http_navigation_renders_and_preserves_history_on_failed_operations() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::time::{Duration, Instant};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let server = std::thread::spawn(move || {
            for (index, status) in [302, 200, 404, 200, 200, 200, 302, 200, 200, 500, 500]
                .into_iter()
                .enumerate()
            {
                let started = Instant::now();
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(started.elapsed() < Duration::from_secs(5));
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("{error}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut request = String::new();
                while !request.ends_with("\r\n\r\n") {
                    let mut buffer = [0; 1024];
                    let count = stream.read(&mut buffer).unwrap();
                    assert!(count > 0 && request.len() < 32 * 1024);
                    request.push_str(std::str::from_utf8(&buffer[..count]).unwrap());
                }
                if status == 302 {
                    let location = if index == 0 {
                        "/nested/one"
                    } else {
                        "/after-reload/two"
                    };
                    write!(stream, "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                    continue;
                }
                let text = if request.starts_with("GET /nested/one ")
                    || request.starts_with("GET /start ")
                {
                    "One"
                } else {
                    "Two"
                };
                let body = format!("<h1>{text}</h1>");
                write!(stream, "HTTP/1.1 {status} Test\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let mut engine = Engine::new();
        let first = engine
            .navigate(&format!("{address}/start"), 800, 600)
            .unwrap();
        assert!(contains_text(&first.display_list, "One"));
        assert_eq!(first.address, format!("{address}/nested/one"));
        let before = engine.navigation().clone();
        assert_eq!(
            engine
                .navigate(&format!("{address}/missing"), 800, 600)
                .unwrap_err(),
            LoadError::HttpStatus(404)
        );
        assert_eq!(*engine.navigation(), before);
        engine.follow_link("two", 800, 600).unwrap();
        assert_eq!(
            engine.navigation().current().unwrap().request,
            format!("{address}/nested/two")
        );
        assert!(contains_text(
            &engine.go_back(800, 600).unwrap().unwrap().display_list,
            "One"
        ));
        assert!(contains_text(
            &engine.go_forward(800, 600).unwrap().unwrap().display_list,
            "Two"
        ));
        assert!(contains_text(
            &engine.reload(800, 600).unwrap().unwrap().display_list,
            "Two"
        ));
        engine.follow_link("next", 800, 600).unwrap();
        assert_eq!(
            engine.navigation().current().unwrap().request,
            format!("{address}/after-reload/next")
        );
        let before = engine.navigation().clone();
        assert_eq!(
            engine.go_back(800, 600).unwrap_err(),
            LoadError::HttpStatus(500)
        );
        assert_eq!(*engine.navigation(), before);
        assert_eq!(
            engine.reload(800, 600).unwrap_err(),
            LoadError::HttpStatus(500)
        );
        assert_eq!(*engine.navigation(), before);
        server.join().unwrap();
    }

    #[test]
    fn back_and_forward_without_targets_are_noops() {
        let mut engine = Engine::new();

        assert!(engine.go_back(800, 600).unwrap().is_none());
        assert!(engine.go_forward(800, 600).unwrap().is_none());

        engine
            .navigate("data:text/html,%3Cp%3EOnly%3C%2Fp%3E", 800, 600)
            .unwrap();

        assert!(engine.go_back(800, 600).unwrap().is_none());
        assert!(engine.go_forward(800, 600).unwrap().is_none());
    }

    fn contains_text(display_list: &DisplayList, expected: &str) -> bool {
        display_list.commands.iter().any(|command| {
            matches!(
                command,
                PaintCommand::Text { text, .. } if text == expected
            )
        })
    }
}
