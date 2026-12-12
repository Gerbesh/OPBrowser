//! Native defaults for checkboxes, named radio groups, and associated labels.
//! Documents without page scripts never need to create an interpreter.
use super::*;
use std::collections::HashMap;

fn group(doc: &Document, node: NodeId) -> Option<(Option<NodeId>, &str)> {
    if tag(doc, node) != "input"
        || !attr(doc, node, "type").is_some_and(|s| s.eq_ignore_ascii_case("radio"))
    {
        return None;
    }
    let name = attr(doc, node, "name").filter(|s| !s.is_empty())?;
    Some((form_owner(doc, node), name))
}

fn checked(doc: &Document, node: NodeId) -> bool {
    doc.element(node).is_some_and(|input| input.is_checked())
}

/// An additional checked radio in the parser stream replaces the previous
/// selected member. Leave both original attributes available to JS.
pub(crate) fn normalize(doc: &mut Document) {
    let mut groups = HashMap::new();
    let mut clear = Vec::new();
    for id in tree(doc, doc.root()) {
        if checked(doc, id)
            && let Some(key) = group(doc, id)
            && let Some(old) = groups.insert(key, id)
        {
            clear.push(old);
        }
    }
    for old in clear {
        if let Some(input) = doc.element_mut(old) {
            input.checked_override = Some(false);
        }
    }
}

pub(crate) fn tab_stops(doc: &Document, order: Vec<NodeId>) -> Vec<NodeId> {
    let mut stops = HashMap::new();
    for &node in &order {
        if let Some(key) = group(doc, node) {
            let slot = stops.entry(key).or_insert(node);
            if checked(doc, node) {
                *slot = node;
            }
        }
    }
    order
        .into_iter()
        .filter(|&node| group(doc, node).is_none_or(|key| stops[&key] == node))
        .collect()
}

pub(crate) fn arrow_target(
    doc: &Document,
    current: NodeId,
    order: Vec<NodeId>,
    backwards: bool,
) -> Option<NodeId> {
    let key = group(doc, current)?;
    let peers: Vec<_> = order
        .into_iter()
        .filter(|&node| group(doc, node) == Some(key))
        .collect();
    if peers.len() < 2 {
        return None;
    }
    let pos = peers.iter().position(|&n| n == current)?;
    Some(peers[(pos + if backwards { peers.len() - 1 } else { 1 }) % peers.len()])
}

pub(crate) fn label_target(doc: &Document, target: NodeId) -> Option<NodeId> {
    let label = ancestors(doc, target)
        .take_while(|&n| {
            !matches!(
                tag(doc, n),
                "a" | "button" | "input" | "textarea" | "select" | "summary"
            )
        })
        .find(|&n| tag(doc, n) == "label")?;
    let node = if let Some(key) = attr(doc, label, "for") {
        tree(doc, doc.root()).find(|&n| !key.is_empty() && attr(doc, n, "id") == Some(key))?
    } else {
        tree(doc, label).find(|&n| {
            matches!(tag(doc, n), "button" | "textarea" | "select")
                || (tag(doc, n) == "input" && kind(doc, n) != "hidden")
        })?
    };
    ((is_choice(doc, node)
        || doc
            .element(node)
            .is_some_and(op_dom::ElementData::is_dropdown))
        && !disabled(doc, node))
    .then_some(node)
}

pub(crate) fn is_choice(doc: &Document, node: NodeId) -> bool {
    doc.element(node).is_some_and(|input| input.is_checkable())
}

pub(crate) fn focus(page: &mut PreparedDocument, next: NodeId, keyboard: bool) {
    page.invalid_field = None;
    let previous = page.interaction.focused;
    page.interaction.focused = Some(next);
    page.interaction.focus_visible = keyboard;
    page.interaction.active = None;
    if previous != Some(next)
        && let Some(vm) = page.runtime.as_mut()
    {
        let (mutations, checkpoint) =
            scripts::dispatch_focus_change(&mut page.document, vm, previous, Some(next));
        page.scripts.mutations += mutations;
        page.finish_gc_checkpoint(checkpoint);
    }
    page.refresh_styles();
}

pub(crate) fn activate(page: &mut PreparedDocument, node: NodeId) -> bool {
    if !is_choice(&page.document, node) || disabled(&page.document, node) {
        return true;
    }
    page.invalid_field = None;
    let canceled = if let Some(vm) = page.runtime.as_mut() {
        let (_, canceled, mutations, checkpoint) =
            scripts::dispatch_click(&mut page.document, vm, node);
        page.finish_gc_checkpoint(checkpoint);
        page.scripts.mutations += mutations;
        canceled
    } else {
        let doc = &mut page.document;
        let radio = kind(doc, node) == "radio";
        if let Some(key) = group(doc, node) {
            let clear: Vec<_> = tree(doc, doc.root())
                .filter(|&id| id != node && checked(doc, id) && group(doc, id) == Some(key))
                .collect();
            for id in clear {
                if let Some(input) = doc.element_mut(id) {
                    input.checked_override = Some(false);
                }
            }
        }
        if let Some(input) = doc.element_mut(node) {
            input.checked_override = Some(radio || !input.is_checked());
        }
        false
    };
    page.refresh_styles();
    canceled
}
