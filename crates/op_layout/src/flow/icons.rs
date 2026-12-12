//! Explicitly sized generated icons. Missing masks keep their space but
//! never expose the unmasked background of the pseudo-element.
use super::*;

struct Icon {
    style: Style,
    width: i32,
    height: i32,
    left: i32,
    top: i32,
    outer_width: i32,
    outer_height: i32,
}

impl Icon {
    fn positioned(&self) -> bool {
        matches!(self.style.position, Position::Absolute | Position::Fixed)
    }
}

impl<'a> Context<'a, '_> {
    fn mask_icon(&self, id: NodeId, pseudo: PseudoElement, basis: i32) -> Option<Icon> {
        let generated = self.computed_styles.pseudo_style_for(id, pseudo)?;
        if generated.style.display == Display::None || !generated.is_mask_icon() {
            return None;
        }
        let style = computed_style(generated.style);
        let width = resolve_length(style.width?, basis);
        let height = resolve_length(style.height?, 0);
        if width <= 0 || height <= 0 {
            return None;
        }
        let left = resolve_margin(style.margin.left, basis).unwrap_or(0);
        let top = resolve_vertical_margin(style.margin.top, basis);
        let right = resolve_margin(style.margin.right, basis).unwrap_or(0);
        let bottom = resolve_vertical_margin(style.margin.bottom, basis);
        Some(Icon {
            style,
            width,
            height,
            left,
            top,
            outer_width: left.saturating_add(width).saturating_add(right).max(0),
            outer_height: top.saturating_add(height).saturating_add(bottom).max(0),
        })
    }

    fn icon_atomic(
        &mut self,
        id: NodeId,
        pseudo: PseudoElement,
        href: Option<&str>,
        icon: &Icon,
    ) -> InlineAtomic {
        let mut atomic = InlineAtomic {
            hit_node: None,
            hit_regions: Vec::new(),
            overflow: OverflowOutput::default(),
            width: icon.outer_width,
            height: icon.outer_height,
            baselines: None,
            decorations: Vec::new(),
            text_boxes: Vec::new(),
            image_boxes: Vec::new(),
            order: Vec::new(),
        };
        if let Some(source) = self.generated_images.masks.get(&(id, pseudo))
            && let Some(generated) = self.computed_styles.pseudo_style_for(id, pseudo)
            && let Some(image) = self.mask_cache.tint(
                source,
                icon.width,
                icon.height,
                generated.style.background_color,
                generated.mask_size,
            )
        {
            atomic.order.push(LayoutItem::Image(0));
            atomic.image_boxes.push(ImageBox {
                node: (generated.style.pointer_events == op_css::PointerEvents::Auto).then_some(id),
                x: icon.left,
                y: icon.top,
                width: icon.width,
                height: icon.height,
                image,
                visible: icon.style.inline.visible,
                href: href.map(str::to_owned),
            });
        }
        atomic
    }

    pub(super) fn inline_mask_icon(
        &mut self,
        id: NodeId,
        pseudo: PseudoElement,
        href: Option<&str>,
        basis: i32,
    ) -> Option<(InlineAtomic, VerticalAlign)> {
        let icon = self.mask_icon(id, pseudo, basis)?;
        let mut atomic = self.icon_atomic(id, pseudo, href, &icon);
        if icon.positioned() {
            // Anchor to the static inline position. The host's padding reserves
            // any space for the icon. Do not advance the pen or raise the line.
            atomic.width = 0;
            atomic.height = 0;
            for image in &mut atomic.image_boxes {
                image.y = image.y.saturating_sub(icon.height / 2);
            }
            return Some((atomic, VerticalAlign::Middle));
        }
        Some((atomic, icon.style.vertical_align))
    }

    pub(super) fn flex_icon_width(&self, id: NodeId, pseudo: PseudoElement) -> Option<i32> {
        let icon = self.mask_icon(id, pseudo, 0)?;
        (!icon.positioned()).then_some(icon.outer_width)
    }

    pub(super) fn push_flex_icon(
        &mut self,
        id: NodeId,
        pseudo: PseudoElement,
        href: Option<&'a str>,
        basis: i32,
        output: &mut Vec<FlexItem<'a>>,
    ) {
        if let Some(icon) = self.mask_icon(id, pseudo, basis)
            && !icon.positioned()
        {
            output.push(FlexItem {
                atomic: self.icon_atomic(id, pseudo, href, &icon),
                positioned: Vec::new(),
                node: None,
                style: icon.style,
                href,
                grow: 0.0,
                shrink: 0.0,
                auto_minimum: 0,
            });
        }
    }
}
