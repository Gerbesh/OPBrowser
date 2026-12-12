//! Same-origin HTML form activation. Read live controls after cancelable
//! events and keep the request separate from the page being replaced.
use super::{PreparedDocument, scripts};
use op_dom::{Document, NodeId, NodeKind};
use op_net::{LoadError, MAX_FORM_BYTES, resolve_link};

pub(crate) mod choices;
#[cfg(test)]
mod tests;
pub(crate) mod validation;

const MAX_DEPTH: usize = 512;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Submission {
    pub url: String,
    pub body: Option<String>,
}

#[derive(Clone, Copy)]
pub(super) struct Activation {
    form: NodeId,
    pub submitter: Option<NodeId>,
}

fn attr<'a>(doc: &'a Document, id: NodeId, key: &str) -> Option<&'a str> {
    doc.element(id)?
        .attributes
        .iter()
        .find(|a| a.name == key)
        .map(|a| a.value.as_str())
}

fn tag(doc: &Document, id: NodeId) -> &str {
    doc.element(id).map_or("", |e| e.tag_name.as_str())
}

fn kind(doc: &Document, id: NodeId) -> String {
    attr(doc, id, "type").unwrap_or("").to_ascii_lowercase()
}

fn ancestors(doc: &Document, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
    std::iter::successors(Some(id), |n| doc.node(*n).and_then(|node| node.parent)).take(MAX_DEPTH)
}

fn tree(doc: &Document, root: NodeId) -> impl Iterator<Item = NodeId> + '_ {
    let mut pending = vec![root];
    std::iter::from_fn(move || {
        let id = pending.pop()?;
        pending.extend(doc.children(id).iter().rev().copied());
        Some(id)
    })
}

pub(super) fn control(doc: &Document, target: NodeId) -> Option<NodeId> {
    ancestors(doc, target)
        .find(|&n| matches!(tag(doc, n), "input" | "button" | "select" | "textarea"))
}

pub(super) fn disabled(doc: &Document, id: NodeId) -> bool {
    if attr(doc, id, "disabled").is_some() {
        return true;
    }
    let mut child = id;
    for parent in ancestors(doc, id).skip(1) {
        if parent == doc.root() {
            return false;
        }
        if tag(doc, parent) == "fieldset" && attr(doc, parent, "disabled").is_some() {
            let first_legend = doc
                .children(parent)
                .iter()
                .find(|&&n| tag(doc, n) == "legend");
            if first_legend != Some(&child) {
                return true;
            }
        }
        child = parent;
    }
    true
}

fn form_owner(doc: &Document, id: NodeId) -> Option<NodeId> {
    if let Some(key) = attr(doc, id, "form") {
        if key.is_empty() {
            return None;
        }
        return tree(doc, doc.root())
            .find(|&n| attr(doc, n, "id") == Some(key))
            .filter(|&n| tag(doc, n) == "form");
    }
    ancestors(doc, id).find(|&n| tag(doc, n) == "form")
}

fn controls(doc: &Document, form: NodeId) -> impl Iterator<Item = NodeId> + '_ {
    let key = attr(doc, form, "id")
        .filter(|s| !s.is_empty())
        .filter(|key| {
            tree(doc, doc.root()).find(|&n| attr(doc, n, "id") == Some(*key)) == Some(form)
        });
    tree(doc, doc.root()).filter(move |&n| {
        if !matches!(tag(doc, n), "input" | "button" | "textarea" | "select") {
            return false;
        }
        if let Some(owner) = attr(doc, n, "form") {
            return key == Some(owner);
        }
        form_owner(doc, n) == Some(form)
    })
}

fn submit_button(doc: &Document, id: NodeId) -> bool {
    match tag(doc, id) {
        "button" => !matches!(kind(doc, id).as_str(), "button" | "reset"),
        "input" => kind(doc, id) == "submit",
        _ => false,
    }
}

pub(super) fn implicit_input(doc: &Document, id: NodeId) -> bool {
    tag(doc, id) == "input"
        && matches!(
            kind(doc, id).as_str(),
            "" | "text"
                | "search"
                | "tel"
                | "email"
                | "url"
                | "password"
                | "number"
                | "date"
                | "month"
                | "week"
                | "time"
                | "datetime-local"
        )
}

pub(super) fn activation(doc: &Document, target: NodeId, implicit: bool) -> Option<Activation> {
    let id = control(doc, target)?;
    if disabled(doc, id) {
        return None;
    }
    if !implicit && !submit_button(doc, id) {
        return None;
    }
    let form = form_owner(doc, id)?;
    let submitter = if implicit {
        let first = controls(doc, form).find(|&n| submit_button(doc, n));
        if first.is_some_and(|n| disabled(doc, n))
            || (first.is_none()
                && controls(doc, form)
                    .filter(|&n| implicit_input(doc, n))
                    .take(2)
                    .count()
                    != 1)
        {
            return None;
        }
        first
    } else {
        Some(id)
    };
    Some(Activation { form, submitter })
}

fn text(doc: &Document, id: NodeId) -> String {
    tree(doc, id)
        .filter_map(|n| match &doc.node(n)?.kind {
            NodeKind::Text(s) => Some(s.as_str()),
            _ => None,
        })
        .collect()
}

// The application/x-www-form-urlencoded alphabet differs from URI encoding:
// space is '+', '*' is literal and '~' is escaped. Normalize all line breaks.
fn encode(output: &mut String, text: &str) -> Result<(), LoadError> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut previous_cr = false;
    for b in text.bytes() {
        match b {
            b'\n' if previous_cr => {}
            b'\r' | b'\n' => output.push_str("%0D%0A"),
            b' ' => output.push('+'),
            b'*' | b'-' | b'.' | b'_' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {
                output.push(b as char)
            }
            _ => {
                output.push('%');
                output.push(HEX[(b >> 4) as usize] as char);
                output.push(HEX[(b & 15) as usize] as char);
            }
        }
        previous_cr = b == b'\r';
        if output.len() > MAX_FORM_BYTES {
            return Err(LoadError::FormTooLarge);
        }
    }
    Ok(())
}

fn append(data: &mut String, name: &str, value: &str) -> Result<(), LoadError> {
    if !data.is_empty() {
        data.push('&');
    }
    encode(data, name)?;
    data.push('=');
    encode(data, value)?;
    if data.len() > MAX_FORM_BYTES {
        return Err(LoadError::FormTooLarge);
    }
    Ok(())
}

fn select(doc: &Document, id: NodeId, data: &mut String, name: &str) -> Result<(), LoadError> {
    let multiple = attr(doc, id, "multiple").is_some();
    let mut first = None;
    let mut selected = None;
    let enabled = |option| {
        !disabled(doc, option)
            && !ancestors(doc, option)
                .take_while(|&n| n != id)
                .any(|n| tag(doc, n) == "optgroup" && attr(doc, n, "disabled").is_some())
    };
    let mut push = |option| {
        if let Some(value) = attr(doc, option, "value") {
            append(data, name, value)
        } else {
            append(
                data,
                name,
                &text(doc, option)
                    .split_ascii_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        }
    };
    for option in tree(doc, id).filter(|&n| tag(doc, n) == "option") {
        if first.is_none() && enabled(option) {
            first = Some(option);
        }
        if doc
            .element(option)
            .is_some_and(op_dom::ElementData::is_selected)
        {
            if multiple && enabled(option) {
                push(option)?;
            }
            selected = Some(option);
        }
    }
    if !multiple {
        let default = attr(doc, id, "size")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(1)
            <= 1;
        if let Some(option) = selected
            .or(if default { first } else { None })
            .filter(|&n| enabled(n))
        {
            push(option)?;
        }
    }
    Ok(())
}

impl Activation {
    fn valid(self, doc: &Document) -> bool {
        tag(doc, self.form) == "form"
            && ancestors(doc, self.form).any(|n| n == doc.root())
            && self.submitter.is_none_or(|id| {
                submit_button(doc, id)
                    && !disabled(doc, id)
                    && form_owner(doc, id) == Some(self.form)
            })
    }

    fn serialize(self, doc: &Document, base: &str) -> Result<Option<Submission>, LoadError> {
        if !self.valid(doc) {
            return Ok(None);
        }
        let setting = |name: &str, override_key: &str| {
            self.submitter
                .and_then(|id| attr(doc, id, override_key))
                .or_else(|| attr(doc, self.form, name))
                .unwrap_or("")
                .trim()
        };
        let method = setting("method", "formmethod");
        let post = method.eq_ignore_ascii_case("post");
        let enctype = setting("enctype", "formenctype");
        let target = setting("target", "formtarget");
        if method.eq_ignore_ascii_case("dialog")
            || (!target.is_empty() && !target.eq_ignore_ascii_case("_self"))
            || (post
                && !enctype.is_empty()
                && !enctype.eq_ignore_ascii_case("application/x-www-form-urlencoded"))
        {
            return Ok(None);
        }
        let mut url = resolve_link(Some(base), setting("action", "formaction"))?;
        if !op_net::same_origin(base, &url) {
            return Err(LoadError::InvalidLink(
                "form action must be same-origin HTTP(S)".into(),
            ));
        }
        let mut data = String::new();
        for id in controls(doc, self.form) {
            let Some(name) = attr(doc, id, "name").filter(|s| !s.is_empty()) else {
                continue;
            };
            if disabled(doc, id) || ancestors(doc, id).any(|n| tag(doc, n) == "datalist") {
                continue;
            }
            let value = attr(doc, id, "value");
            match tag(doc, id) {
                "select" => select(doc, id, &mut data, name)?,
                "textarea" => {
                    if let Some(value) = value {
                        append(&mut data, name, value)?;
                    } else {
                        append(&mut data, name, &text(doc, id))?;
                    }
                }
                "button" if self.submitter != Some(id) => continue,
                "input" => match kind(doc, id).as_str() {
                    "button" | "reset" | "file" | "image" => continue,
                    "submit" if self.submitter != Some(id) => continue,
                    "checkbox" | "radio"
                        if !doc.element(id).is_some_and(|input| input.is_checked()) =>
                    {
                        continue;
                    }
                    "checkbox" | "radio" => append(&mut data, name, value.unwrap_or("on"))?,
                    "hidden" if name.eq_ignore_ascii_case("_charset_") => {
                        append(&mut data, name, "UTF-8")?
                    }
                    _ => append(&mut data, name, value.unwrap_or(""))?,
                },
                _ => append(&mut data, name, value.unwrap_or(""))?,
            }
        }
        let body = if post {
            Some(data)
        } else {
            let fragment = url.find('#').map(|at| url.split_off(at));
            if let Some(at) = url.find('?') {
                url.truncate(at);
            }
            url.push('?');
            url.push_str(&data);
            if let Some(fragment) = fragment {
                url.push_str(&fragment);
            }
            None
        };
        Ok(Some(Submission { url, body }))
    }

    pub(super) fn dispatch(
        self,
        page: &mut PreparedDocument,
    ) -> Result<Option<Submission>, LoadError> {
        if !self.valid(&page.document) || !validation::allowed(page, self) {
            return Ok(None);
        }
        if let Some(vm) = page.runtime.as_mut() {
            let path: Vec<_> = ancestors(&page.document, self.form)
                .filter(|&n| page.document.element(n).is_some())
                .map(NodeId::index)
                .collect();
            let canceled = vm
                .dispatch_dom_submit_path(&path, self.submitter.map(NodeId::index))
                .map_or(true, |event| event.default_prevented);
            let changes = scripts::apply_dom_operations(&mut page.document, vm);
            let checkpoint = scripts::collect_at_idle(&mut page.document, vm, false);
            page.finish_gc_checkpoint(checkpoint);
            page.scripts.mutations += changes;
            if changes > 0 {
                page.refresh_styles();
            }
            if canceled {
                return Ok(None);
            }
        }
        self.serialize(&page.document, &page.address)
    }
}
