//! Resolve sticky movement after measuring the nearest scrollport. The layout
//! cursor stays in normal flow. Paint, hit areas and nested clips move together.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Pending {
    pub start: OutputStart,
    pub end: OutputStart,
    pub inset: InsetEdges,
    pub margins: Edges,
    pub travel: Option<Edges>,
}

fn axis(
    origin: i32,
    length: i32,
    port: i32,
    extent: i32,
    leading: Option<LengthPercentage>,
    trailing: Option<LengthPercentage>,
) -> i32 {
    let start = leading
        .map(|value| resolve_length(value, extent))
        .unwrap_or(0);
    let room = extent.saturating_sub(length);
    let mut shift = 0;
    if let Some(value) = trailing {
        // A short scrollport reduces the end inset, possibly below zero.
        let end = resolve_length(value, extent).min(room.saturating_sub(start));
        shift = port
            .saturating_add(room)
            .saturating_sub(end)
            .saturating_sub(origin)
            .min(0);
    }
    if leading.is_some() {
        shift = shift.max(port.saturating_add(start).saturating_sub(origin));
    }
    shift
}

impl Context<'_, '_> {
    pub(super) fn constrain_sticky(&mut self, from: usize, parent: ClipRect) {
        // Freeze movement limits relative to the child's normal position.
        // This survives later translations of an intermediate ancestor.
        for item in &mut self.sticky[from..] {
            if item.travel.is_some() {
                continue;
            }
            let rect = self.click_regions[item.end.clicks - 1];
            let dx = parent.x.saturating_sub(rect.x);
            let dy = parent.y.saturating_sub(rect.y);
            item.travel = Some(Edges {
                left: dx.saturating_add(item.margins.left).min(0),
                right: dx
                    .saturating_add(parent.width)
                    .saturating_sub(rect.width)
                    .saturating_sub(item.margins.right)
                    .max(0),
                top: dy.saturating_add(item.margins.top).min(0),
                bottom: dy
                    .saturating_add(parent.height)
                    .saturating_sub(rect.height)
                    .saturating_sub(item.margins.bottom)
                    .max(0),
            });
        }
    }

    pub(super) fn resolve_sticky(&mut self, from: usize, port: ClipRect) {
        // Children were registered first. Move outer boxes first so nested
        // sticky constraints see their parent's adjusted coordinates.
        while self.sticky.len() > from {
            let item = self.sticky.pop().unwrap();
            let Some(limits) = item.travel else {
                continue;
            };
            let rect = self.click_regions[item.end.clicks - 1];
            let dx = axis(
                rect.x,
                rect.width,
                port.x,
                port.width,
                item.inset.left,
                item.inset.right,
            )
            .clamp(limits.left, limits.right);
            let dy = axis(
                rect.y,
                rect.height,
                port.y,
                port.height,
                item.inset.top,
                item.inset.bottom,
            )
            .clamp(limits.top, limits.bottom);
            self.translate_output_range(item.start, item.end, dx, dy);
        }
    }
}
