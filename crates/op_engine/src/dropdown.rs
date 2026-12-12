//! A native popup owns a snapshot of option IDs, never a borrow of the document.
use super::{Engine, PreparedDocument, RenderedPage, scripts, submission};
use op_dom::NodeId;

#[derive(Debug)]
pub struct SelectOption {
    pub label: String,
    pub disabled: bool,
}
#[derive(Debug)]
pub struct SelectMenu {
    pub options: Vec<SelectOption>,
    pub selected: Option<usize>,
}
#[derive(Debug)]
pub(super) struct PendingSelect {
    select: NodeId,
    snapshot: Option<Vec<(NodeId, bool)>>,
}
fn ready(page: &PreparedDocument, id: NodeId) -> bool {
    page.interaction.focused == Some(id)
        && page
            .document
            .element(id)
            .is_some_and(op_dom::ElementData::is_dropdown)
        && !submission::disabled(&page.document, id)
}

pub(super) fn open(page: &mut PreparedDocument, id: NodeId) -> bool {
    if !ready(page, id) {
        return false;
    }
    page.select_menu = Some(PendingSelect {
        select: id,
        snapshot: None,
    });
    true
}

impl Engine {
    pub fn take_select_menu(&mut self) -> Option<SelectMenu> {
        let page = self.active_document.as_mut()?;
        let menu = page.select_menu.as_ref()?;
        let id = menu.select;
        if menu.snapshot.is_some() || !ready(page, id) {
            return None;
        }
        let doc = &page.document;
        let items = doc.dropdown_options(id);
        if items.is_empty() {
            return None;
        }
        let selected = doc.dropdown_index(&items);
        let options = items
            .iter()
            .map(|&(n, disabled)| SelectOption {
                label: doc.option_label(n),
                disabled,
            })
            .collect();
        page.select_menu.as_mut()?.snapshot = Some(items);
        Some(SelectMenu { options, selected })
    }

    pub fn choose_option(&mut self, index: usize, width: i32, height: i32) -> Option<RenderedPage> {
        let page = self.active_document.as_mut()?;
        let menu = page.select_menu.take()?;
        let options = menu.snapshot?;
        if !ready(page, menu.select) || page.document.dropdown_options(menu.select) != options {
            return None;
        }
        choose(page, menu.select, &options, index).then(|| page.render(width, height))
    }
}

pub(super) fn key(page: &mut PreparedDocument, id: NodeId, key: &str) -> bool {
    if !ready(page, id) {
        return false;
    }
    if matches!(key, " " | "Enter") {
        return open(page, id);
    }
    if !matches!(
        key,
        "ArrowRight" | "ArrowDown" | "ArrowLeft" | "ArrowUp" | "Home" | "End"
    ) {
        return false;
    }
    page.select_menu = None;
    let options = page.document.dropdown_options(id);
    let current = page.document.dropdown_index(&options);
    let mut enabled = options
        .iter()
        .enumerate()
        .filter(|(_, (_, disabled))| !disabled)
        .map(|(i, _)| i);
    let next = match key {
        "Home" => enabled.next(),
        "End" => enabled.next_back(),
        "ArrowUp" | "ArrowLeft" => enabled.rfind(|&i| current.is_none_or(|c| i < c)),
        _ => enabled.find(|&i| current.is_none_or(|c| i > c)),
    };
    if let Some(index) = next {
        choose(page, id, &options, index);
    }
    true
}

fn choose(
    page: &mut PreparedDocument,
    id: NodeId,
    options: &[(NodeId, bool)],
    index: usize,
) -> bool {
    if !matches!(options.get(index), Some((_, false)))
        || page.document.dropdown_index(options) == Some(index)
    {
        return false;
    }
    page.invalid_field = None;
    for (i, &(node, _)) in options.iter().enumerate() {
        let selected = Some(i == index);
        if let Some(el) = page.document.element_mut(node) {
            el.checked_override = selected;
        }
        if let Some(vm) = page.runtime.as_mut() {
            vm.sync_dom_checkedness(node.index(), selected);
        }
    }
    if let Some(vm) = page.runtime.as_mut() {
        let _ = vm.dispatch_dom_choice_events(id.index());
        page.scripts.mutations += scripts::apply_dom_operations(&mut page.document, vm);
        let checkpoint = scripts::collect_at_idle(&mut page.document, vm, false);
        page.finish_gc_checkpoint(checkpoint);
    }
    page.refresh_styles();
    true
}
