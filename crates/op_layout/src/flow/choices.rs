//! Native input glyphs. Render a fixed, bounded alpha mask once per state and
//! let the ordinary image paint path clip and scale it with the control.
use super::*;
use std::sync::OnceLock;

const EDGE: usize = 36;
static GLYPHS: [OnceLock<Arc<RasterImage>>; 8] = [const { OnceLock::new() }; 8];

fn raster(radio: bool, checked: bool, disabled: bool) -> Arc<RasterImage> {
    let edge = if disabled {
        [182, 180, 176, 255]
    } else {
        [125, 108, 92, 255]
    };
    let active = if disabled {
        [165, 162, 157, 255]
    } else {
        [211, 103, 27, 255]
    };
    let fill = if disabled {
        [246, 245, 244, 255]
    } else {
        [255; 4]
    };
    let mut pixels = Vec::with_capacity(EDGE * EDGE * 4);
    for y in 0..EDGE as i32 {
        for x in 0..EDGE as i32 {
            let dx = x - 18;
            let dy = y - 18;
            let r2 = dx * dx + dy * dy;
            let boundary = if radio {
                r2
            } else {
                let qx = (dx.abs() - 10).max(0);
                let qy = (dy.abs() - 10).max(0);
                qx * qx + qy * qy
            };
            let outer = if radio { 16 * 16 } else { 6 * 6 };
            let inner = if radio { 13 * 13 } else { 3 * 3 };
            let color = if boundary > outer {
                [0; 4]
            } else if boundary > inner {
                if checked { active } else { edge }
            } else if !checked {
                fill
            } else if radio {
                if r2 <= 8 * 8 { active } else { fill }
            } else if ((7..=16).contains(&x) && (dy - dx - 11).abs() <= 3)
                || ((14..=28).contains(&x) && (dy + dx - 3).abs() <= 3)
            {
                [255; 4]
            } else {
                active
            };
            pixels.extend_from_slice(&color);
        }
    }
    Arc::new(
        RasterImage::from_premultiplied_bgra(EDGE as u32, EDGE as u32, pixels)
            .expect("fixed control image"),
    )
}

pub(super) fn atomic(
    id: NodeId,
    element: &op_dom::ElementData,
    width: i32,
    height: i32,
    visible: bool,
) -> InlineAtomic {
    let radio = attribute(element, "type").is_some_and(|s| s.eq_ignore_ascii_case("radio"));
    let checked = element.is_checked();
    let disabled = attribute(element, "disabled").is_some();
    let key = usize::from(radio) * 4 + usize::from(checked) * 2 + usize::from(disabled);
    let image = GLYPHS[key].get_or_init(|| raster(radio, checked, disabled));
    InlineAtomic {
        hit_node: Some(id),
        hit_regions: Vec::new(),
        overflow: OverflowOutput::default(),
        width,
        height,
        baselines: None,
        decorations: Vec::new(),
        text_boxes: Vec::new(),
        image_boxes: vec![ImageBox {
            node: Some(id),
            x: 0,
            y: 0,
            width,
            height,
            image: image.clone(),
            visible,
            href: None,
        }],
        order: vec![LayoutItem::Image(0)],
    }
}
