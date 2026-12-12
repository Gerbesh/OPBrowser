//! Inline path and circle icons share the page's decoded BGRA budget, but never issue requests.

use op_css::{ComputedStyleMap, Display, Visibility};
use op_dom::{Document, ElementData, NodeId, NodeKind};
use op_layout::ImageResources;
use std::collections::HashMap;
use std::sync::Arc;

const MAX_NODES: usize = 20_000;
const MAX_CANDIDATES: usize = 256;
const MAX_SHAPES: usize = 16;
const MAX_ICON_SOURCE: usize = 32 * 1024;
const MAX_PAGE_SOURCE: usize = 512 * 1024;
const MAX_ICON_BYTES: usize = 256 * 256 * 4;

pub(super) fn load(
    document: &Document,
    computed: &ComputedStyleMap,
    elements: &mut ImageResources,
    mut remaining_pixels: usize,
) {
    let mut cache = HashMap::new();
    let mut budget = op_image::SvgBudget::default();
    let mut pending = vec![document.root()];
    let mut nodes_left = MAX_NODES - 1;
    let mut attempts = MAX_CANDIDATES;
    let mut source_left = MAX_PAGE_SOURCE;
    // Visible icons have priority. Spend only the remaining page budget on
    // static controls in alternate layouts, without walking other hidden DOM.
    let mut alternates = computed.suppressed_template_roots().iter().copied();
    loop {
        let node = if let Some(node) = pending.pop() {
            node
        } else if nodes_left > 0
            && let Some(root) = alternates.next()
        {
            nodes_left -= 1;
            root
        } else {
            break;
        };
        if attempts == 0 || source_left == 0 {
            break;
        }
        if let Some(element) = document.element(node) {
            let Some(style) = computed.style_for(node) else {
                continue;
            };
            if style.display == Display::None
                || style.visibility != Visibility::Visible
                || matches!(
                    element.tag_name.as_str(),
                    "head" | "script" | "style" | "title" | "defs" | "use"
                )
            {
                continue;
            }
            if element.tag_name == "svg" {
                if style.display == Display::Contents || elements.contains_key(&node) {
                    continue;
                }
                attempts -= 1;
                let Some(source) = path_icon(document, computed, node, element) else {
                    continue;
                };
                if source.len() > source_left {
                    continue;
                }
                source_left -= source.len();
                let color = style.color;
                let rgba = [color.red, color.green, color.blue, color.alpha];
                let cached = cache
                    .entry((source, rgba))
                    .or_insert_with_key(|(source, color)| {
                        if remaining_pixels < 4 {
                            return None;
                        }
                        let image = budget
                            .decode(
                                source.as_bytes(),
                                remaining_pixels.min(MAX_ICON_BYTES),
                                *color,
                            )
                            .ok()?;
                        remaining_pixels -= image.pixels().len();
                        Some(Arc::new(image))
                    });
                if let Some(image) = cached {
                    elements.insert(node, Arc::clone(image));
                }
                continue;
            }
        }
        // Bound the stack even for a single element with many siblings.
        let children = document.children(node);
        let count = children.len().min(nodes_left);
        pending.extend(children[..count].iter().rev().copied());
        nodes_left -= count;
    }
}

fn path_icon(
    document: &Document,
    computed: &ComputedStyleMap,
    node: NodeId,
    root: &ElementData,
) -> Option<String> {
    let children = document.children(node);
    if children.len() > 64 {
        return None;
    }
    let mut source = String::from("<svg");
    append_attributes(&mut source, root, &["width", "height", "viewBox"])?;
    source.push('>');
    let mut shapes = 0;
    for &child in children {
        let shape = match &document.node(child)?.kind {
            NodeKind::Comment(_) => continue,
            NodeKind::Text(text) if text.len() <= 1024 && text.trim().is_empty() => continue,
            NodeKind::Element(e) if matches!(e.tag_name.as_str(), "title" | "desc") => continue,
            NodeKind::Element(e) if matches!(e.tag_name.as_str(), "path" | "circle") => e,
            // Mixed SVG content (including text and use) keeps its existing layout.
            _ => return None,
        };
        let style = computed.style_for(child)?;
        if matches!(style.display, Display::None | Display::Contents)
            || style.visibility != Visibility::Visible
        {
            continue;
        }
        if shapes == MAX_SHAPES || !document.children(child).is_empty() {
            return None;
        }
        if shape.tag_name == "circle" {
            source.push_str("<circle");
            append_attributes(&mut source, shape, &["cx", "cy", "r"])?;
        } else {
            source.push_str("<path");
            append_attributes(&mut source, shape, &["d"])?;
        }
        source.push_str("/>");
        shapes += 1;
    }
    source.push_str("</svg>");
    (shapes > 0 && source.len() <= MAX_ICON_SOURCE).then_some(source)
}

fn append_attributes(out: &mut String, element: &ElementData, geometry: &[&str]) -> Option<()> {
    const PAINT: &[&str] = &[
        "fill",
        "fill-rule",
        "fill-opacity",
        "stroke",
        "stroke-width",
        "stroke-linecap",
        "stroke-linejoin",
        "stroke-opacity",
    ];
    if element.attributes.len() > 64 {
        return None;
    }
    for &name in geometry.iter().chain(PAINT) {
        let Some(attr) = element
            .attributes
            .iter()
            .find(|attr| attr.name.eq_ignore_ascii_case(name))
        else {
            if name == "d" {
                return None;
            }
            continue;
        };
        let value = &attr.value;
        // Only fixed names and ASCII value alphabets enter the decoder. No
        // quotes, entities, URL functions, event handlers or source markup.
        if value.len() > MAX_ICON_SOURCE.saturating_sub(out.len())
            || (name != "d" && value.len() > 128)
            || !value.bytes().all(|b| {
                b.is_ascii_whitespace()
                    || b.is_ascii_digit()
                    || b".,+-".contains(&b)
                    || if name == "d" {
                        b"MmLlHhVvCcSsQqTtAaZzEe".contains(&b)
                    } else {
                        b.is_ascii_alphabetic() || matches!(b, b'#' | b'%')
                    }
            })
        {
            return None;
        }
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        out.push_str(value);
        out.push('"');
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icons(html: &str, budget: usize) -> ImageResources {
        let document = op_html::parse_document(html);
        let styles = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &styles.styles);
        let mut elements = ImageResources::new();
        load(&document, &computed, &mut elements, budget);
        elements
    }

    #[test]
    fn inline_paths_use_host_color_viewbox_and_visible_siblings() {
        let elements = icons(
            "<body><div style='display:flex;color:#123456'>\
             <svg width='8' height='4' viewBox='0 0 16 8' fill='currentColor' onload='ignored'>\
             <title>Label</title><path d='M0 0H8V8H0Z'/><path fill='red' d='M8 0H16V8H8Z'/>\
             <path style='display:none' fill='blue' d='M0 0H16V8H0Z'/></svg></div>",
            8 * 4 * 4,
        );
        assert_eq!(elements.len(), 1);
        let image = elements.values().next().unwrap();
        assert_eq!((image.width(), image.height()), (8, 4));
        let row = &image.pixels()[8 * 4..];
        assert_eq!(&row[4..8], &[0x56, 0x34, 0x12, 255]);
        assert_eq!(&row[24..28], &[0, 0, 255, 255]);
    }

    #[test]
    fn inline_circle_and_path_form_one_current_color_search_icon() {
        let html = "<body><div style='color:#123456'>\
            <svg width='24' height='24' viewBox='0 0 24 24' fill='none' stroke='currentColor'\
             stroke-width='2' stroke-linecap='round' stroke-linejoin='round'>\
            <circle cx='10' cy='10' r='6'/><path d='M14 14l7 7'/>\
            <circle style='display:none' cx='10' cy='10' r='3' fill='red'/></svg></div>";
        let bytes = 24 * 24 * 4;
        assert!(icons(html, bytes - 1).is_empty());
        let elements = icons(html, bytes);
        assert_eq!(elements.len(), 1);
        let image = elements.values().next().unwrap();
        let pixel = |x: usize, y: usize| image.pixels().as_chunks::<4>().0[y * 24 + x];
        assert_eq!(pixel(10, 10), [0; 4]);
        assert_eq!(pixel(10, 4), [0x56, 0x34, 0x12, 255]);
        assert_eq!(pixel(18, 18), [0x56, 0x34, 0x12, 255]);
    }

    #[test]
    fn inline_svg_paints_as_a_link_and_flex_item_across_reflow() {
        let icon =
            "<svg width='16' height='12' fill='currentColor'><path d='M0 0H16V12H0Z'/></svg>";
        let source = format!(
            "data:text/html,<body><a href='plain'>{icon}</a>\
             <a style='display:flex;align-items:center;gap:6px;color:red' href='flex'>\
             {icon}<span>Label</span></a></body>"
        );
        let mut engine = crate::Engine::new();
        let mut page = engine.navigate(&source, 640, 360).unwrap();
        for width in [640, 320] {
            if width != 640 {
                page = engine.reflow(width, 360).unwrap();
            }
            let mut links = Vec::new();
            for command in &page.display_list.commands {
                if let op_paint::PaintCommand::Image {
                    x,
                    y,
                    width,
                    height,
                    href,
                    image,
                } = command
                {
                    assert_eq!((*width, *height), (16, 12), "icon in {href:?}");
                    links.push(href.as_deref().unwrap());
                    let active = engine.active_document.as_ref().unwrap();
                    let hit = active.hit_target(x + 8, y + 6).expect("linked icon");
                    assert!(
                        std::iter::successors(Some(hit), |id| active.document.node(*id)?.parent)
                            .any(|id| active
                                .document
                                .element(id)
                                .is_some_and(|e| e.tag_name == "a"))
                    );
                    if href.as_deref() == Some("flex") {
                        assert_eq!(&image.pixels()[..4], &[0, 0, 255, 255]);
                    }
                }
            }
            assert_eq!(links, ["plain", "flex"]);
        }
    }

    #[test]
    fn inline_icons_share_the_remaining_bgra_bytes_and_skip_hidden_subtrees() {
        let icon = "<svg width='4' height='4'><path d='M0 0H4V4H0Z'/></svg>";
        let html = format!(
            "<body><div hidden>{icon}</div><div style='visibility:hidden'>{icon}</div>{icon}{icon}"
        );
        assert_eq!(icons(&html, 63).len(), 0);
        let visible = icons(&html, 64);
        assert_eq!(visible.len(), 2);
        let mut images = visible.values();
        assert!(Arc::ptr_eq(images.next().unwrap(), images.next().unwrap()));
        assert_eq!(icons(&html, 512).len(), 2);
        let varied = format!("<body>{icon}<div style='color:red'>{icon}</div>");
        assert_eq!(icons(&varied, 127).len(), 1);
        assert_eq!(icons(&varied, 128).len(), 2);
    }

    #[test]
    fn icon_source_uses_only_whitelisted_geometry_and_paint() {
        let mut document = op_html::parse_document(
            "<body><svg viewbox='0 0 4 4' onload='ignored()'>\
             <path href='outside.svg' onclick='ignored()' d='M0 0H4V4Z' fill='red'/></svg>",
        );
        let styles = op_css::collect_author_styles(&document);
        let computed = op_css::compute_styles(&document, &styles.styles);
        let mut elements = ImageResources::new();
        load(&document, &computed, &mut elements, MAX_ICON_BYTES);
        let svg = *elements.keys().next().unwrap();
        let source = |doc: &Document| path_icon(doc, &computed, svg, doc.element(svg).unwrap());
        assert_eq!(
            source(&document).as_deref(),
            Some(r#"<svg viewBox="0 0 4 4"><path d="M0 0H4V4Z" fill="red"/></svg>"#)
        );
        let script = document.create_element("script");
        document.append_child(svg, script).unwrap();
        assert!(source(&document).is_none());
    }

    #[test]
    fn mixed_or_unsafe_inline_svg_is_not_rasterized() {
        let path = "<path d='M0 0H4V4H0Z'/>";
        for content in [
            format!("{path}<text>Keep me</text>"),
            format!("<defs>{path}</defs><use href='#other'/>"),
            format!("<g>{path}</g>"),
            format!("<foreignObject>{path}</foreignObject>"),
            "<path d='M0 0H4V4Z\" />&lt;path'/>".into(),
            "<path d='M0 0H4V4Z' fill='url(https://example.test/a)'/>".into(),
            path.repeat(MAX_SHAPES + 1),
            format!("{}<circle r='2'/>", path.repeat(MAX_SHAPES)),
            "<circle cx='2' cy='2' r='url(#r)'/>".into(),
            format!("<path d='M0 0{}Z'/>", "L1 1".repeat(MAX_ICON_SOURCE / 4)),
        ] {
            let html = format!("<body><svg width='4' height='4'>{content}</svg>");
            assert!(icons(&html, 1024).is_empty());
        }
    }
}
