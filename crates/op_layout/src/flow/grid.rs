//! Horizontal, row-major CSS grid with explicit columns and automatic rows.
//! Keep cells in the parent context so links, clips and scroll containers
//! survive row alignment, including nested flex and grid children.
mod tracks;
use super::*;
use op_css::GridTrack;

const MAX_CELLS: usize = 2048;

enum Source {
    Element(NodeId, Display),
    Text(Vec<NodeId>),
}

struct Cell<'a> {
    source: Source,
    href: Option<&'a str>,
    style: Style,
    justify: AlignItems,
    full_row: bool,
    row: usize,
    column: usize,
    intrinsic: (i32, i32),
}

impl Cell<'_> {
    fn shrink_wrap(&self, images: &ImageResources) -> bool {
        self.style.width.is_none()
            && (self.justify != AlignItems::Stretch
                || self.style.margin.left == MarginValue::Auto
                || self.style.margin.right == MarginValue::Auto
                || matches!(self.source, Source::Element(id, _) if images.contains_key(&id)))
    }
}

struct Placed {
    start: OutputStart,
    end: OutputStart,
    baselines: Option<LineBaselines>,
    height: i32,
    stretch: Option<usize>,
    stretch_limit: i32,
}

impl<'a> Context<'a, '_> {
    /// Unsupported templates keep ordinary block flow. Do not partially
    /// consume the children before knowing that the entire grid fits.
    pub(super) fn layout_grid(
        &mut self,
        id: NodeId,
        href: Option<&'a str>,
        style: Style,
        x: i32,
        width: i32,
        height: ContentHeight,
    ) -> bool {
        let Some(columns) = self
            .computed_styles
            .grid_columns_for(id)
            .filter(|v| !v.is_empty())
        else {
            return false;
        };
        let Some((mut cells, positioned)) = self.grid_children(id, href, style) else {
            return false;
        };
        let top = self.y;
        let gap = resolve_length(style.flex_gap.column, width).max(0);
        let row_gap = resolve_length(style.flex_gap.row, height.definite.unwrap_or(0)).max(0);
        let (row_count, contributions) = self.grid_contributions(columns, &mut cells, style);
        let widths = tracks::size_columns(
            columns,
            &contributions,
            width,
            gap,
            style.justify_content == JustifyContent::Start,
        );
        let rtl = style.direction == Direction::Rtl;
        let offsets = column_offsets(&widths, width, gap, style.justify_content, rtl);
        let mut rows = vec![0; row_count];
        let mut placed = Vec::with_capacity(cells.len());
        let previous = self.line_baselines.take();
        // An automatic row in a multi-row grid has no definite basis for
        // percentage descendants during intrinsic height measurement.
        let definite = if rows.len() == 1 && style.align_content == AlignContent::Stretch {
            height.definite
        } else {
            None
        };
        self.flow_height_stack.push(definite);
        for cell in &cells {
            let offset = offsets[cell.column];
            let size = if cell.full_row {
                let last = columns.len() - 1;
                offsets[last]
                    .saturating_add(widths[last])
                    .saturating_sub(offset)
            } else {
                widths[cell.column]
            };
            let left = if rtl {
                x.saturating_add(width)
                    .saturating_sub(offset)
                    .saturating_sub(size)
            } else {
                x.saturating_add(offset)
            };
            self.y = top;
            let result = self.place_grid_cell(cell, left, size, style.align_items, rtl);
            rows[cell.row] = rows[cell.row].max(result.height);
            placed.push(result);
        }
        self.flow_height_stack.pop();
        self.line_baselines = previous;

        let natural = extent(&rows, row_gap);
        let extra = height.used(natural).saturating_sub(natural).max(0);
        let starts = row_offsets(&mut rows, row_gap, extra, style.align_content);
        for (cell, result) in cells.iter().zip(placed) {
            let available = rows[cell.row].saturating_sub(result.height).max(0);
            let align = cell.style.align_self.unwrap_or(style.align_items);
            let dy = starts[cell.row].saturating_add(align_offset(
                align,
                available,
                false,
                cell.style.margin.top,
                cell.style.margin.bottom,
            ));
            self.finish_grid_cell(cell, result, dy, available);
        }
        self.y = top.saturating_add(natural);
        for child in positioned {
            self.positioned_element(
                child.id,
                child.href,
                child.style,
                child.display,
                (x, top, width),
                None,
            );
        }
        true
    }

    /// Assign cells before measuring so both the intrinsic and used tracks
    /// see the same outer edge margins, even for an incomplete final row.
    fn grid_contributions(
        &mut self,
        columns: &[GridTrack],
        cells: &mut [Cell<'a>],
        style: Style,
    ) -> (usize, Vec<(i32, i32)>) {
        let mut contributions = vec![(0i32, 0i32); columns.len()];
        let mut next = 0usize;
        for cell in &mut *cells {
            if cell.full_row {
                next = next.next_multiple_of(columns.len());
            }
            cell.row = next / columns.len();
            cell.column = next % columns.len();
            next += if cell.full_row { columns.len() } else { 1 };
        }
        let rows = next.div_ceil(columns.len());
        let inline = trim::Sides::for_axis(style, FlexAxis::Horizontal);
        let block = trim::Sides::for_axis(style, FlexAxis::Vertical);
        for cell in cells {
            let sides = if cell.full_row {
                inline
            } else {
                inline.at(
                    style.direction == Direction::Rtl,
                    cell.column,
                    columns.len(),
                )
            };
            sides.clear(&mut cell.style.margin, FlexAxis::Horizontal);
            block
                .at(false, cell.row, rows)
                .clear(&mut cell.style.margin, FlexAxis::Vertical);
            let contributes = (!cell.full_row || columns.len() == 1)
                && !matches!(
                    columns[cell.column],
                    GridTrack::Length(_) | GridTrack::MinMax(_, _)
                );
            // Fixed tracks and spanning banners often contain a whole page.
            // Skip a second walk when the cell will fill its assigned area.
            if contributes || cell.shrink_wrap(self.images) {
                cell.intrinsic = self.grid_intrinsic(cell);
            }
            if contributes {
                let (min, max) = &mut contributions[cell.column];
                *min = (*min).max(cell.intrinsic.0);
                *max = (*max).max(cell.intrinsic.1);
            }
        }

        (rows, contributions)
    }

    pub(super) fn inline_grid_size(
        &mut self,
        id: NodeId,
        style: Style,
        available: i32,
    ) -> Option<i32> {
        let columns = self
            .computed_styles
            .grid_columns_for(id)
            .filter(|v| !v.is_empty())?;
        let (mut cells, _) = self.grid_children(id, None, style)?;
        let (_, contributions) = self.grid_contributions(columns, &mut cells, style);
        let gap = resolve_length(style.flex_gap.column, 0).max(0);
        let extras = horizontal_box_extras(style, available);
        let free = available.saturating_sub(extras).max(0);
        let widths = tracks::size_columns(columns, &contributions, free, gap, false);
        let content = extent(&widths, gap);
        Some(if style.box_sizing == BoxSizing::BorderBox {
            content.saturating_add(extras)
        } else {
            content
        })
    }

    fn grid_children(
        &self,
        id: NodeId,
        href: Option<&'a str>,
        parent: Style,
    ) -> Option<(Vec<Cell<'a>>, Vec<InlinePositioned<'a>>)> {
        let mut cells = Vec::new();
        let mut positioned = Vec::new();
        let justify = self.computed_styles.style_for(id)?.justify_items;
        let mut pending = vec![(id, href)];
        let mut visited = 0;
        while let Some((node, href)) = pending.pop() {
            visited += 1;
            if visited > MAX_CELLS * 4 || cells.len() > MAX_CELLS {
                return None;
            }
            let data = self.document.node(node)?;
            match &data.kind {
                NodeKind::Text(text) => {
                    if let Some(Cell {
                        source: Source::Text(nodes),
                        ..
                    }) = cells.last_mut()
                    {
                        nodes.push(node);
                    } else if !text
                        .chars()
                        .all(|c| matches!(c, ' ' | '\n' | '\r' | '\t' | '\x0c'))
                    {
                        let mut style = default_style();
                        style.inline = parent.inline;
                        style.text_align = parent.text_align;
                        cells.push(Cell {
                            source: Source::Text(vec![node]),
                            href,
                            style,
                            justify,
                            full_row: false,
                            row: 0,
                            column: 0,
                            intrinsic: (0, 0),
                        });
                    }
                }
                NodeKind::Element(element) => {
                    let computed = self.computed_styles.style_for(node)?;
                    let display = computed.display;
                    if display == Display::None {
                        continue;
                    }
                    let href = if element.tag_name == "a" {
                        attribute(element, "href").or(href)
                    } else {
                        href
                    };
                    if node == id || display == Display::Contents {
                        if [PseudoElement::Before, PseudoElement::After]
                            .into_iter()
                            .any(|pseudo| {
                                self.computed_styles
                                    .pseudo_style_for(node, pseudo)
                                    .is_some()
                            })
                            || data.children.len().saturating_add(pending.len()) > MAX_CELLS * 4
                        {
                            return None;
                        }
                        pending.extend(data.children.iter().rev().map(|&child| (child, href)));
                        continue;
                    }
                    let mut style = computed_style(*computed);
                    if matches!(style.position, Position::Absolute | Position::Fixed) {
                        positioned.push(InlinePositioned {
                            id: node,
                            href,
                            style,
                            display,
                        });
                        continue;
                    }
                    style.float_side = FloatSide::None;
                    style.clear = Clear::None;
                    cells.push(Cell {
                        source: Source::Element(node, display),
                        href,
                        style,
                        justify: computed.justify_self.unwrap_or(justify),
                        full_row: computed.grid_full_row,
                        row: 0,
                        column: 0,
                        intrinsic: (0, 0),
                    });
                }
                _ => {}
            }
        }
        cells.sort_by_key(|cell| cell.style.order);
        (cells.len() <= MAX_CELLS).then_some((cells, positioned))
    }

    fn grid_intrinsic(&mut self, cell: &Cell<'a>) -> (i32, i32) {
        let style = cell.style;
        let (mut min, max) = match &cell.source {
            Source::Text(nodes) => {
                let mut text = String::new();
                for &node in nodes {
                    self.collect_intrinsic_text(node, &mut text, true);
                }
                return self.measure_table_intrinsic_text(&text, style.inline);
            }
            Source::Element(node, display) => {
                let (mut min, mut max) = self.flex_content_widths(*node, style, *display, 0);
                if !matches!(display, Display::Flex | Display::InlineFlex) {
                    if let Some((image_min, image_sum)) = self.inline_image_widths(*node, style) {
                        // A single inline run adds the icons to the text. A
                        // table-style maximum across descendants loses these
                        // widths and wraps a short label under its own logo.
                        let (words, line) = self.flex_intrinsic_text_widths(*node, style.inline, 0);
                        min = image_min.max(words);
                        max = image_sum.saturating_add(line);
                    }
                    for pseudo in [PseudoElement::Before, PseudoElement::After] {
                        if let Some(icon) = self.flex_icon_width(*node, pseudo) {
                            min = min.max(icon);
                            max = max.saturating_add(icon);
                        }
                    }
                }
                (min, max)
            }
        };
        if style.inline.white_space == WhiteSpace::NoWrap {
            min = max;
        }
        intrinsic_flex_outer_widths(style, false, min, max)
    }

    fn inline_image_widths(&self, parent: NodeId, inherited: Style) -> Option<(i32, i32)> {
        let mut widest = 0;
        let mut total = 0i32;
        for &id in self.document.rendered_children(parent) {
            let Some(element) = self.document.element(id) else {
                continue;
            };
            if self.out_of_flow_descendant(id) {
                continue;
            }
            let tag = element.tag_name.as_str();
            match self.element_display(id, tag) {
                Display::None => continue,
                Display::Inline if self.is_replaced(id, tag) => {
                    let style = self.element_style(id, tag, inherited);
                    let width = self.table_intrinsic_image_width(id, inherited, 0);
                    let (_, outer) = intrinsic_flex_outer_widths(style, false, width, width);
                    widest = widest.max(outer);
                    total = total.saturating_add(outer);
                }
                Display::Inline if tag != "br" => {}
                _ => return None,
            }
        }
        (total > 0).then_some((widest, total))
    }

    fn place_grid_cell(
        &mut self,
        cell: &Cell<'a>,
        x: i32,
        width: i32,
        parent_align: AlignItems,
        rtl: bool,
    ) -> Placed {
        let start = self.output_start();
        let top = self.y;
        let mut style = cell.style;
        let mut stretch = None;
        let mut stretch_limit = 0;
        let auto_x =
            style.margin.left == MarginValue::Auto || style.margin.right == MarginValue::Auto;
        let replaced =
            matches!(cell.source, Source::Element(id, _) if self.images.contains_key(&id));
        if cell.shrink_wrap(self.images) {
            let outer = width.min(cell.intrinsic.1).max(cell.intrinsic.0);
            let metrics = resolve_block_horizontal(style, width);
            style.width = Some(metrics.flex_width(style.box_sizing, outer));
        }
        let used = resolve_block_horizontal(style, width);
        let free = width
            .saturating_sub(used.border_width)
            .saturating_sub(used.margin_left)
            .saturating_sub(used.margin_right);
        let x = if auto_x {
            x
        } else {
            x.saturating_add(align_offset(
                cell.justify,
                free,
                rtl,
                style.margin.left,
                style.margin.right,
            ))
        };

        self.line_baselines = None;
        let floats = std::mem::take(&mut self.floats);
        match &cell.source {
            Source::Text(nodes) => {
                let mut items = Vec::new();
                for &id in nodes {
                    self.collect(id, cell.href, style, x, width, &mut items);
                }
                self.emit(&mut items, style, x, used.content_width.max(1));
            }
            Source::Element(id, display) => {
                let id = *id;
                let tag = self
                    .document
                    .element(id)
                    .map_or("", |e| e.tag_name.as_str());
                if self.is_replaced(id, tag)
                    && (replaced
                        || self
                            .document
                            .element(id)
                            .and_then(|e| attribute(e, "alt"))
                            .is_none_or(str::is_empty))
                {
                    self.block_image(
                        (id, None),
                        cell.href,
                        style,
                        self.images.get(&id),
                        (x, width),
                    );
                } else if matches!(tag, "input" | "textarea") {
                    let mut items = Vec::new();
                    self.collect(id, cell.href, style, x, width, &mut items);
                    self.emit(&mut items, style, x, width);
                } else if matches!(display, Display::Table | Display::InlineTable) {
                    self.table(id, style, x, width);
                } else {
                    let content = if tag == "img" {
                        BlockContent::ImageAlt(id)
                    } else {
                        BlockContent::Element(id)
                    };
                    // A grid item establishes an independent formatting
                    // context. Even an empty cell can stretch and receive hits.
                    let display = match *display {
                        Display::Block | Display::Inline => Display::FlowRoot,
                        other => other,
                    };
                    self.block_with_display(content, cell.href, style, x, width, display);
                    if style.align_self.unwrap_or(parent_align) == AlignItems::Stretch
                        && style.height.is_none()
                        && style.margin.top != MarginValue::Auto
                        && style.margin.bottom != MarginValue::Auto
                    {
                        let borders = used.border;
                        if style.background.alpha > 0
                            || self.backgrounds.contains_key(&id)
                            || [borders.top, borders.right, borders.bottom, borders.left]
                                .iter()
                                .any(|side| side.width > 0)
                        {
                            stretch = Some(start.decorations);
                        }
                        let limits = ContentHeight::resolve(
                            style,
                            self.flow_height_stack.last().copied().flatten(),
                            used.padding.top,
                            used.padding.bottom,
                            borders,
                        );
                        stretch_limit = limits
                            .maximum
                            .saturating_add(used.vertical_extras())
                            .saturating_add(resolve_vertical_margin(style.margin.top, width))
                            .saturating_add(resolve_vertical_margin(style.margin.bottom, width));
                    }
                }
            }
        }
        self.flush_pending_margin();
        for float in &self.floats {
            self.y = self.y.max(float.bottom());
        }
        self.floats = floats;
        Placed {
            start,
            end: self.output_start(),
            baselines: self.line_baselines.take(),
            height: self.y.saturating_sub(top).max(0),
            stretch,
            stretch_limit,
        }
    }

    fn finish_grid_cell(&mut self, item: &Cell<'_>, cell: Placed, dy: i32, extra: i32) {
        let Placed {
            start,
            end,
            baselines,
            height,
            stretch,
            stretch_limit,
        } = cell;
        // Finalize auto-height item bounds without laying out a nested grid
        // a second time for each ancestor. Its children keep intrinsic heights.
        let grow = extra.min(stretch_limit.saturating_sub(height)).max(0);
        if grow > 0 {
            if let Some(index) = stretch
                && index < end.decorations
            {
                let decoration = &mut self.decorations[index];
                decoration.height = decoration.height.saturating_add(grow);
            }
            // The block emits its own target, clip and scrollbar after
            // descendants. Never stretch a nested child's hit rectangle.
            if let Source::Element(id, _) = item.source {
                if let Some(hit) = self.click_regions[start.clicks..end.clicks].last_mut()
                    && hit.node == id
                {
                    hit.height = hit.height.saturating_add(grow);
                }
                if (item.style.overflow_x.clips() || item.style.overflow_y.clips())
                    && let Some(scope) = self.overflow.scopes[start.scopes..end.scopes].last_mut()
                {
                    scope.rect.height = scope.rect.height.saturating_add(grow);
                }
                if let Some(scroll) =
                    self.overflow.containers[start.scrolls..end.scrolls].last_mut()
                    && scroll.node == id
                {
                    scroll.rect.height = scroll.rect.height.saturating_add(grow);
                    scroll.max_scroll_top = scroll.max_scroll_top.saturating_sub(grow).max(0);
                }
            }
        }
        if let Some(lines) = baselines {
            lines.translated(dy).append_to(&mut self.line_baselines);
        }
        self.translate_output_range(start, end, 0, dy);
    }
}

fn extent(sizes: &[i32], gap: i32) -> i32 {
    let gaps = gap.saturating_mul(sizes.len().saturating_sub(1) as i32);
    sizes.iter().copied().fold(gaps, i32::saturating_add)
}

fn align_offset(
    align: AlignItems,
    free: i32,
    rtl: bool,
    before: MarginValue,
    after: MarginValue,
) -> i32 {
    if before == MarginValue::Auto {
        return if after == MarginValue::Auto {
            free.max(0) / 2
        } else {
            free.max(0)
        };
    }
    if after == MarginValue::Auto {
        return 0;
    }
    match align {
        AlignItems::Center => free / 2,
        AlignItems::End | AlignItems::PhysicalEnd if !rtl => free,
        AlignItems::End | AlignItems::PhysicalEnd => 0,
        _ if rtl => free,
        _ => 0,
    }
}

// Use cumulative offsets rather than rounding each individual gap.
fn portion(free: i32, index: usize, count: usize) -> i32 {
    (i64::from(free) * index as i64 / count.max(1) as i64) as i32
}

fn column_offsets(
    widths: &[i32],
    width: i32,
    gap: i32,
    justify: JustifyContent,
    rtl: bool,
) -> Vec<i32> {
    let free = width.saturating_sub(extent(widths, gap)).max(0);
    let count = widths.len();
    let mut cursor = 0i32;
    widths
        .iter()
        .enumerate()
        .map(|(i, &size)| {
            let offset = match justify {
                JustifyContent::End | JustifyContent::InlineEnd => free,
                JustifyContent::Left if rtl => free,
                JustifyContent::Right if !rtl => free,
                JustifyContent::Center => free / 2,
                JustifyContent::SpaceBetween if count > 1 => portion(free, i, count - 1),
                JustifyContent::SpaceAround => portion(free, 2 * i + 1, 2 * count),
                JustifyContent::SpaceEvenly => portion(free, i + 1, count + 1),
                _ => 0,
            };
            let start = cursor.saturating_add(offset);
            cursor = cursor.saturating_add(size).saturating_add(gap);
            start
        })
        .collect()
}

fn row_offsets(rows: &mut [i32], gap: i32, extra: i32, align: AlignContent) -> Vec<i32> {
    let count = rows.len();
    let mut cursor = 0i32;
    rows.iter_mut()
        .enumerate()
        .map(|(i, size)| {
            let offset = match align {
                AlignContent::Stretch => {
                    *size = size
                        .saturating_add(portion(extra, i + 1, count) - portion(extra, i, count));
                    0
                }
                AlignContent::End | AlignContent::PhysicalEnd => extra,
                AlignContent::Center => extra / 2,
                AlignContent::SpaceBetween if count > 1 => portion(extra, i, count - 1),
                AlignContent::SpaceAround => portion(extra, 2 * i + 1, 2 * count),
                AlignContent::SpaceEvenly => portion(extra, i + 1, count + 1),
                _ => 0,
            };
            let start = cursor.saturating_add(offset);
            cursor = cursor.saturating_add(*size).saturating_add(gap);
            start
        })
        .collect()
}
