//! Static, slot-free declarative content. Keep unsupported trees inert as a
//! unit: rendering only half a control can expose fallback or duplicate UI.
use super::{Document, NodeId, NodeKind, attribute_value};

const MAX_NODES: usize = 256;
const MAX_BYTES: usize = 64 * 1024;

pub(super) fn supported(document: &Document, root: NodeId) -> bool {
    let Some(template) = document.element(root) else {
        return false;
    };
    if !attribute_value(template, "shadowrootmode")
        .is_some_and(|mode| mode.eq_ignore_ascii_case("open"))
        || attribute_value(template, "hidden").is_some()
    {
        return false;
    }
    let Some(host) = document.node(root).and_then(|n| n.parent) else {
        return false;
    };
    let Some(element) = document.element(host) else {
        return false;
    };
    let tag = element.tag_name.as_str();
    if !(tag.contains('-')
        || matches!(
            tag,
            "article"
                | "aside"
                | "blockquote"
                | "body"
                | "div"
                | "footer"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "header"
                | "main"
                | "nav"
                | "p"
                | "section"
                | "span"
        ))
    {
        return false;
    }
    let siblings = document.children(host);
    if siblings.len() > MAX_NODES
        || siblings.iter().any(|&id| {
            id != root
                && match document.node(id).map(|node| &node.kind) {
                    Some(NodeKind::Text(s)) => !s.trim().is_empty(),
                    Some(NodeKind::Comment(_)) => false,
                    _ => true,
                }
        })
    {
        return false;
    }

    let mut pending = vec![root];
    let mut nodes_left = MAX_NODES;
    let mut bytes = 0usize;
    while let Some(id) = pending.pop() {
        let Some(node) = document.node(id) else {
            return false;
        };
        match &node.kind {
            NodeKind::Text(s) => bytes = bytes.saturating_add(s.len()),
            NodeKind::Comment(_) => (),
            NodeKind::Element(_) if id == root => (),
            NodeKind::Element(el) => {
                match el.tag_name.as_str() {
                    "style" if node.parent == Some(root) => (),
                    "div" | "span" | "button" | "b" | "strong" | "i" | "em" | "small" | "p"
                    | "br" | "svg" | "path" | "circle" | "title" | "desc" => (),
                    _ => return false,
                }
                for attr in &el.attributes {
                    bytes = bytes
                        .saturating_add(attr.name.len())
                        .saturating_add(attr.value.len());
                }
            }
            _ => return false,
        }
        let children = document.children(id);
        if bytes > MAX_BYTES || children.len() > nodes_left {
            return false;
        }
        nodes_left -= children.len();
        pending.extend(children);
    }
    true
}
