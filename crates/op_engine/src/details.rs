//! Native disclosure activation and name-based exclusivity.
use super::{PreparedDocument, scripts};
use op_dom::{Attribute, Document, NodeId};
use std::collections::HashMap;

fn open(doc: &Document, id: NodeId) -> bool {
    doc.element(id).is_some_and(|el| {
        el.tag_name == "details" && el.attributes.iter().any(|a| a.name == "open")
    })
}

fn set_open(doc: &mut Document, id: NodeId, value: bool) {
    if let Some(el) = doc.element_mut(id) {
        el.attributes.retain(|a| a.name != "open");
        if value {
            el.attributes.push(Attribute {
                name: "open".into(),
                value: String::new(),
            });
        }
    }
}

// Initially the first open member in tree order wins. Subsequent explicit
// openings take precedence in mutation order, including across parents.
pub(super) fn normalize(doc: &mut Document, opened: &[NodeId]) -> Vec<NodeId> {
    let mut groups = HashMap::new();
    let mut closed = Vec::new();
    let mut stack = vec![doc.root()];
    while let Some(node) = stack.pop() {
        stack.extend(doc.children(node).iter().rev().copied());
        if !open(doc, node) {
            continue;
        }
        let Some(name) = doc.element(node).and_then(|el| {
            el.attributes
                .iter()
                .find(|a| a.name == "name" && !a.value.is_empty())
        }) else {
            continue;
        };
        let rank = opened.iter().rposition(|&id| id == node);
        let winner = groups.entry(name.value.as_str()).or_insert((node, rank));
        if winner.0 == node {
            continue;
        }
        if rank > winner.1 {
            closed.push(winner.0);
            *winner = (node, rank);
        } else {
            closed.push(node);
        }
    }
    for &id in &closed {
        set_open(doc, id, false);
    }
    closed
}

pub(super) fn summary(doc: &Document, mut target: NodeId) -> Option<NodeId> {
    loop {
        let el = doc.element(target)?;
        if el.tag_name == "summary" {
            return doc.summary_owner(target).map(|_| target);
        }
        if matches!(
            el.tag_name.as_str(),
            "button" | "input" | "textarea" | "select" | "a" | "details"
        ) {
            return None;
        }
        target = doc.node(target)?.parent?;
    }
}

pub(super) fn activate(page: &mut PreparedDocument, summary: NodeId) {
    let Some(owner) = page.document.summary_owner(summary) else {
        return;
    };
    let opening = !open(&page.document, owner);
    set_open(&mut page.document, owner, opening);
    let mut changed = if opening {
        normalize(&mut page.document, &[owner])
    } else {
        Vec::new()
    };
    changed.push(owner);
    if let Some(vm) = page.runtime.as_mut() {
        for &id in &changed {
            if let Some(el) = page.document.element(id) {
                vm.sync_dom_attributes(
                    id.index(),
                    el.attributes
                        .iter()
                        .map(|a| (a.name.clone(), a.value.clone()))
                        .collect(),
                );
            }
        }
        // Expose the complete group state to both toggle listeners.
        for id in changed {
            let path: Vec<_> = std::iter::successors(Some(id), |n| {
                page.document.node(*n).and_then(|node| node.parent)
            })
            .take(64)
            .filter(|&n| page.document.element(n).is_some())
            .map(NodeId::index)
            .collect();
            let _ = vm.dispatch_dom_toggle_path(&path, open(&page.document, id));
        }
        page.scripts.mutations += scripts::apply_dom_operations(&mut page.document, vm);
        let checkpoint = scripts::collect_at_idle(&mut page.document, vm, false);
        page.finish_gc_checkpoint(checkpoint);
    }
    page.refresh_styles();
}

#[cfg(test)]
mod tests {
    use crate::{Engine, PaintCommand, RenderedPage};

    fn shows(page: &RenderedPage, value: &str) -> bool {
        page.display_list
            .commands
            .iter()
            .any(|cmd| matches!(cmd, PaintCommand::Text{text,..} if text.contains(value)))
    }

    #[test]
    fn named_details_share_state_across_parents_and_report_both_toggles() {
        let mut engine = Engine::new();
        engine.set_html_page(r#"<details id='a' name='g' open><summary>First</summary>Alpha</details>
            <div><details id='b' name='g' open><summary>Second</summary><p>Beta</p></details></div>
            <p id='state'>initial</p>
            <script>var a=document.getElementById('a'),b=document.getElementById('b'),s=document.getElementById('state');
            a.addEventListener('toggle',function(e){s.textContent=e.newState;});
            b.addEventListener('toggle',function(e){s.textContent+=e.newState+b.open+a.open;});</script>"#,600,420);
        let first = engine.reflow(600, 420).unwrap();
        assert!(shows(&first, "Alpha") && !shows(&first, "Beta"));
        engine.focus_next(false, 600, 420);
        engine.focus_next(false, 600, 420);
        let second = engine.activate_focused(600, 420).unwrap().unwrap();
        assert!(!shows(&second, "Alpha") && shows(&second, "Beta"));
        assert!(shows(&second, "closedopentruefalse"));
    }

    #[test]
    fn pointer_opens_only_first_summary_and_respects_canceled_clicks() {
        for canceled in [false, true] {
            let mut engine = Engine::new();
            let handler = if canceled {
                "<script>document.getElementById('s').addEventListener('click',function(e){e.preventDefault();});</script>"
            } else {
                ""
            };
            engine.set_html_page(&format!("<details>Hidden<summary id='s'>Toggle</summary><summary>Extra</summary></details>{handler}"),600,420);
            let initial = engine.reflow(600, 420).unwrap();
            assert!(
                shows(&initial, "Toggle")
                    && !shows(&initial, "Hidden")
                    && !shows(&initial, "Extra")
            );
            let page = engine.active_document.as_ref().unwrap();
            let hit = page
                .hit_regions
                .iter()
                .find(|r| page.document.summary_owner(r.node).is_some())
                .unwrap();
            let page = engine
                .try_click_at(hit.x + 2, hit.y + 2, 600, 420)
                .unwrap()
                .unwrap();
            assert_eq!(shows(&page, "Hidden"), !canceled);
            assert_eq!(shows(&page, "Extra"), !canceled);
        }
    }
}
