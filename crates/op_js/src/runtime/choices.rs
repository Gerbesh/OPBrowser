//! Live HTML checkedness is independent of the content attribute. Keep the
//! dirty value across parser snapshots; coalesce host writes by native handle.
use super::*;

impl JsRuntime {
    pub(super) fn boolean_attribute(&self, node: usize, key: &str) -> Option<&'static str> {
        match (key, self.dom_tags.get(&node)?.as_str()) {
            ("defaultChecked", "input") => Some("checked"),
            ("defaultSelected", "option") => Some("selected"),
            ("required", "input" | "textarea" | "select") => Some("required"),
            (
                "disabled",
                "input" | "button" | "select" | "textarea" | "fieldset" | "optgroup" | "option",
            ) => Some("disabled"),
            ("readOnly", "input" | "textarea") => Some("readonly"),
            ("formNoValidate", "input" | "button") => Some("formnovalidate"),
            ("noValidate", "form") => Some("novalidate"),
            ("open", "details") => Some("open"),
            _ => None,
        }
    }

    fn choice_attr(&self, node: usize, name: &str) -> Option<&str> {
        self.dom_attributes
            .get(&node)?
            .get(name)
            .map(String::as_str)
    }

    pub(super) fn checkable_input(&self, node: usize) -> bool {
        self.dom_tags.get(&node).is_some_and(|s| s == "input")
            && self.choice_attr(node, "type").is_some_and(|kind| {
                kind.eq_ignore_ascii_case("checkbox") || kind.eq_ignore_ascii_case("radio")
            })
    }

    pub(super) fn input_checked(&self, node: usize) -> bool {
        self.dom_checked
            .get(&node)
            .copied()
            .unwrap_or_else(|| self.choice_attr(node, "checked").is_some())
    }

    pub fn sync_dom_checkedness(&mut self, node: usize, checked: Option<bool>) {
        if let Some(value) = checked {
            self.dom_checked.insert(node, value);
        } else {
            self.dom_checked.remove(&node);
        }
    }

    pub fn take_dom_checked_changes(&mut self) -> Vec<(usize, Option<bool>)> {
        self.dom_changed_checks
            .drain()
            .map(|node| (node, self.dom_checked.get(&node).copied()))
            .collect()
    }

    fn set_choice(&mut self, node: usize, checked: Option<bool>) {
        if self.dom_checked.get(&node).copied() != checked {
            self.sync_dom_checkedness(node, checked);
            self.dom_changed_checks.insert(node);
        }
    }

    // Same root, same form owner (including explicit form=) and nonempty name.
    fn radio_scope(&self, node: usize) -> (usize, Option<usize>) {
        let mut cursor = node;
        let mut owner = None;
        for _ in 0..512 {
            let Some(&next) = self.dom_pending_parents.get(&cursor) else {
                break;
            };
            cursor = next;
            if owner.is_none() && self.dom_tags.get(&cursor).is_some_and(|s| s == "form") {
                owner = Some(cursor);
            }
        }
        if let Some(id) = self.choice_attr(node, "form") {
            owner =
                self.dom_ids.get(id).copied().filter(|n| {
                    !id.is_empty() && self.dom_tags.get(n).is_some_and(|s| s == "form")
                });
        }
        (cursor, owner)
    }

    fn selected_peers(&self, node: usize) -> Vec<usize> {
        if !self
            .choice_attr(node, "type")
            .is_some_and(|s| s.eq_ignore_ascii_case("radio"))
        {
            return vec![];
        }
        let Some(name) = self.choice_attr(node, "name").filter(|s| !s.is_empty()) else {
            return vec![];
        };
        let scope = self.radio_scope(node);
        self.dom_tags
            .iter()
            .filter_map(|(&other, tag)| {
                (other != node
                    && tag == "input"
                    && self
                        .choice_attr(other, "type")
                        .is_some_and(|s| s.eq_ignore_ascii_case("radio"))
                    && self.choice_attr(other, "name") == Some(name)
                    && self.input_checked(other)
                    && self.radio_scope(other) == scope)
                    .then_some(other)
            })
            .collect()
    }

    pub(super) fn uncheck_radio_peers(&mut self, node: usize) {
        if !self.input_checked(node) {
            return;
        }
        for other in self.selected_peers(node) {
            self.set_choice(other, Some(false));
        }
    }

    pub(super) fn write_checked(&mut self, node: usize, checked: bool) {
        self.set_choice(node, Some(checked));
        if checked {
            self.uncheck_radio_peers(node);
        }
    }

    pub(super) fn click_choice(
        &mut self,
        node: usize,
        path: &[usize],
        trusted: bool,
    ) -> Result<DomClickDispatch, JsError> {
        if self.choice_attr(node, "disabled").is_some() {
            return Ok(DomClickDispatch {
                handled: false,
                default_prevented: false,
            });
        }
        let radio = self
            .choice_attr(node, "type")
            .is_some_and(|value| value.eq_ignore_ascii_case("radio"));
        let previous = self.input_checked(node);
        let mut restore = vec![(node, self.dom_checked.get(&node).copied())];
        if radio {
            for other in self.selected_peers(node) {
                restore.push((other, self.dom_checked.get(&other).copied()));
                self.set_choice(other, Some(false));
            }
        }
        // Click listeners see the pending state. Cancellation restores the
        // previous selection and suppresses both input and change.
        self.set_choice(node, Some(radio || !previous));
        let result = self.dispatch_dom_native_event_path(path, "click", true, true, trusted, None);
        if !matches!(&result, Ok(event) if !event.default_prevented) {
            for (id, value) in restore {
                self.set_choice(id, value);
            }
            return result;
        }
        let mut event = result?;
        event.handled = true;
        if (!radio || !previous) && self.dom_attached.contains(&node) {
            self.dispatch_dom_choice_events(node)?;
        }
        Ok(event)
    }

    pub fn dispatch_dom_choice_events(&mut self, node: usize) -> Result<(), JsError> {
        for name in ["input", "change"] {
            let path = self.element_event_path(node)?;
            self.dispatch_dom_native_event_path(&path, name, true, false, true, None)?;
        }
        Ok(())
    }

    fn option_value(&self, node: usize) -> String {
        self.choice_attr(node, "value")
            .map(str::to_owned)
            .unwrap_or_else(|| {
                self.dom_text
                    .get(&node)
                    .map(|s| s.split_ascii_whitespace().collect::<Vec<_>>().join(" "))
                    .unwrap_or_default()
            })
    }

    pub(super) fn select_property(&self, node: usize, key: &str) -> Option<JsValue> {
        let tag = self.dom_tags.get(&node)?.as_str();
        let selected = |n| {
            self.dom_checked
                .get(&n)
                .copied()
                .unwrap_or_else(|| self.choice_attr(n, "selected").is_some())
        };
        if tag == "option" {
            return match key {
                "value" => Some(JsValue::String(self.option_value(node))),
                "selected" => Some(JsValue::Boolean(selected(node))),
                _ => None,
            };
        }
        if tag != "select" || !matches!(key, "value" | "selectedIndex" | "length") {
            return None;
        }
        let mut current = None;
        let mut first = None;
        let mut count = 0usize;
        let mut stack = vec![(node, false)];
        let mut budget = 20_000usize;
        while let Some((id, disabled)) = stack.pop() {
            budget = budget.checked_sub(1)?;
            let tag = self.dom_tags.get(&id).map(String::as_str);
            let disabled = disabled || (id != node && self.choice_attr(id, "disabled").is_some());
            if tag == Some("option") {
                if first.is_none() && !disabled {
                    first = Some((count, id));
                }
                if selected(id)
                    && (current.is_none() || self.choice_attr(node, "multiple").is_none())
                {
                    current = Some((count, id));
                }
                count += 1;
            } else if (id == node || tag == Some("optgroup"))
                && let Some(children) = self.dom_children.get(&id)
            {
                stack.extend(children.iter().rev().map(|&n| (n, disabled)));
            }
        }
        if current.is_none()
            && self.choice_attr(node, "multiple").is_none()
            && self
                .choice_attr(node, "size")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(1)
                <= 1
        {
            current = first;
        }
        Some(match key {
            "length" => JsValue::Number(count as f64),
            "selectedIndex" => JsValue::Number(current.map_or(-1., |(i, _)| i as f64)),
            _ => JsValue::String(
                current
                    .map(|(_, id)| self.option_value(id))
                    .unwrap_or_default(),
            ),
        })
    }

    pub fn dispatch_dom_invalid_path(
        &mut self,
        path: &[usize],
    ) -> Result<DomClickDispatch, JsError> {
        self.dispatch_dom_native_event_path(path, "invalid", false, true, true, None)
    }
}
