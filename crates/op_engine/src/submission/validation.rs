//! Required-field checks before the cancelable submit event. An invalid
//! event can suppress the message, but cannot authorize sending bad data.
use super::*;
use std::collections::HashSet;

fn select_missing(doc: &Document, id: NodeId) -> bool {
    let single = attr(doc, id, "multiple").is_none();
    let dropdown = single
        && attr(doc, id, "size")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(1)
            <= 1;
    let mut first = None;
    let mut selected = None;
    let mut default = None;
    for option in tree(doc, id).filter(|&n| tag(doc, n) == "option") {
        first.get_or_insert(option);
        if default.is_none()
            && !disabled(doc, option)
            && !ancestors(doc, option)
                .take_while(|&n| n != id)
                .any(|n| tag(doc, n) == "optgroup" && attr(doc, n, "disabled").is_some())
        {
            default = Some(option);
        }
        if doc
            .element(option)
            .is_some_and(op_dom::ElementData::is_selected)
        {
            selected = Some(option);
        }
    }
    let Some(choice) = selected.or(if dropdown { default } else { None }) else {
        return true;
    };
    dropdown
        && Some(choice) == first
        && doc.node(choice).and_then(|n| n.parent) == Some(id)
        && attr(doc, choice, "value")
            .map_or_else(|| text(doc, choice).trim().is_empty(), str::is_empty)
}

fn missing(doc: &Document, form: NodeId) -> Vec<NodeId> {
    let members: Vec<_> = controls(doc, form).collect();
    let mut required = HashSet::new();
    let mut checked = HashSet::new();
    for &id in &members {
        if tag(doc, id) == "input"
            && kind(doc, id) == "radio"
            && let Some(name) = attr(doc, id, "name").filter(|s| !s.is_empty())
        {
            if attr(doc, id, "required").is_some() {
                required.insert(name);
            }
            if doc.element(id).is_some_and(|e| e.is_checked()) {
                checked.insert(name);
            }
        }
    }
    members
        .into_iter()
        .filter(|&id| {
            let input_type = kind(doc, id);
            let tag = tag(doc, id);
            if tag == "button"
                || disabled(doc, id)
                || ancestors(doc, id).any(|n| super::tag(doc, n) == "datalist")
            {
                return false;
            }
            if tag == "input"
                && input_type == "radio"
                && let Some(name) = attr(doc, id, "name").filter(|s| !s.is_empty())
            {
                return required.contains(name) && !checked.contains(name);
            }
            if attr(doc, id, "required").is_none() {
                return false;
            }
            match tag {
                "input"
                    if matches!(
                        input_type.as_str(),
                        "hidden" | "button" | "image" | "reset" | "submit" | "range" | "color"
                    ) =>
                {
                    false
                }
                "input" if matches!(input_type.as_str(), "checkbox" | "radio") => {
                    !doc.element(id).is_some_and(|e| e.is_checked())
                }
                "input" if input_type == "file" => true,
                "input" => {
                    attr(doc, id, "readonly").is_none()
                        && attr(doc, id, "value").unwrap_or("").is_empty()
                }
                "textarea" => {
                    attr(doc, id, "readonly").is_none()
                        && attr(doc, id, "value")
                            .map_or_else(|| text(doc, id).is_empty(), str::is_empty)
                }
                "select" => select_missing(doc, id),
                _ => false,
            }
        })
        .collect()
}

pub(super) fn allowed(page: &mut PreparedDocument, activation: Activation) -> bool {
    page.invalid_field = None;
    let doc = &page.document;
    if attr(doc, activation.form, "novalidate").is_some()
        || activation
            .submitter
            .is_some_and(|id| attr(doc, id, "formnovalidate").is_some())
    {
        return true;
    }
    let invalid = missing(doc, activation.form);
    if invalid.is_empty() {
        return true;
    }
    let mut target = None;
    if let Some(vm) = page.runtime.as_mut() {
        for &id in invalid.iter().take(64) {
            let path: Vec<_> = ancestors(doc, id)
                .filter(|&n| doc.element(n).is_some())
                .map(NodeId::index)
                .collect();
            if !vm
                .dispatch_dom_invalid_path(&path)
                .is_ok_and(|event| event.default_prevented)
            {
                target.get_or_insert(id);
            }
        }
        let count = scripts::apply_dom_operations(&mut page.document, vm);
        let checkpoint = scripts::collect_at_idle(&mut page.document, vm, false);
        page.finish_gc_checkpoint(checkpoint);
        page.scripts.mutations += count;
        if count > 0 {
            page.refresh_styles();
        }
    } else {
        target = invalid.first().copied();
    }
    if let Some(id) = target
        && page.document.element(id).is_some()
        && !disabled(&page.document, id)
    {
        choices::focus(page, id, true);
        page.invalid_field = Some(id);
    }
    false
}

pub(crate) fn paint(
    page: &PreparedDocument,
    commands: &mut Vec<op_paint::PaintCommand>,
    width: i32,
) {
    use op_paint::{Color, PaintCommand};
    let Some(id) = page.invalid_field else {
        return;
    };
    let Some(hit) = page
        .hit_regions
        .iter()
        .find(|r| r.node == id && r.width > 0 && r.height > 0)
    else {
        return;
    };
    let choice = choices::is_choice(&page.document, id) || tag(&page.document, id) == "select";
    let x = hit.x.clamp(0, width.saturating_sub(176).max(0));
    let y = hit.y.saturating_add(hit.height).saturating_add(4);
    commands.push(PaintCommand::FillRect {
        x,
        y,
        width: 174,
        height: 27,
        color: Color {
            r: 156,
            g: 39,
            b: 29,
        },
    });
    commands.push(PaintCommand::Text {
        x: x + 8,
        y: y.saturating_add(4),
        text: if choice {
            "Сделайте выбор".into()
        } else {
            "Заполните поле".into()
        },
        font_size: 14,
        bold: false,
        italic: false,
        underline: false,
        line_through: false,
        letter_spacing: 0,
        word_spacing: 0,
        color: Color {
            r: 255,
            g: 255,
            b: 255,
        },
        links: vec![],
    });
}
