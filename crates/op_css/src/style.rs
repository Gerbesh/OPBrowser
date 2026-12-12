use crate::{
    AttributeMatcher, AttributeSelector, Combinator, CssError, Declaration, NthSelector,
    PseudoClass, PseudoElement, RelativeSelector, Selector, SimpleSelector, Specificity, StyleRule,
    TokenKind, parse_declaration_list, parse_stylesheet, parse_stylesheet_at_viewport,
};
use op_dom::{Document, NodeId, NodeKind};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

mod shadow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleSource {
    Stylesheet,
    Inline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchedDeclaration {
    pub declaration: Declaration,
    pub specificity: Specificity,
    pub source_order: usize,
    pub source: StyleSource,
    /// DOM style/link node, or the element carrying an inline style attribute.
    pub style_node: NodeId,
    /// Computed copies retain pending-substitution priority after var() expansion.
    pub value_from_var: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleMap {
    pub(crate) rendered_templates: HashSet<NodeId>,
    entries: HashMap<NodeId, Vec<MatchedDeclaration>>,
    pseudo_entries: HashMap<(NodeId, PseudoElement), Vec<MatchedDeclaration>>,
}

impl StyleMap {
    /// Replace supported color(--profile R G B) function tokens after the
    /// named ICC resources have been loaded. This is token-aware: quoted text,
    /// comments and invalid/unknown color functions remain untouched.
    pub fn resolve_custom_profile_colors(
        &mut self,
        mut resolve: impl FnMut(&str, [u8; 3]) -> Option<[u8; 3]>,
    ) {
        for declarations in self
            .entries
            .values_mut()
            .chain(self.pseudo_entries.values_mut())
        {
            for matched in declarations {
                let tokens = &mut matched.declaration.value;
                let mut index = 0usize;
                while index < tokens.len() {
                    if !matches!(&tokens[index], TokenKind::Function(name)
                        if name.eq_ignore_ascii_case("color"))
                    {
                        index += 1;
                        continue;
                    }
                    let mut meaningful = Vec::new();
                    let mut cursor = index + 1;
                    while cursor < tokens.len() && meaningful.len() < 8 {
                        if matches!(tokens[cursor], TokenKind::CloseParen) {
                            meaningful.push(cursor);
                            break;
                        }
                        if !matches!(tokens[cursor], TokenKind::Whitespace) {
                            meaningful.push(cursor);
                        }
                        cursor += 1;
                    }
                    let payload: Vec<_> = meaningful.iter().map(|&at| &tokens[at]).collect();
                    let Some((profile, components, end)) = (match payload.as_slice() {
                        [TokenKind::Ident(profile), a, b, c, TokenKind::CloseParen]
                            if profile.starts_with("--") =>
                        {
                            let channels = [*a, *b, *c].map(|t| match t {
                                TokenKind::Number(v) => v.parse::<f64>().ok(),
                                TokenKind::Percentage(v) => {
                                    v.parse::<f64>().ok().map(|x| x / 100.0)
                                }
                                _ => None,
                            });
                            channels
                                .into_iter()
                                .collect::<Option<Vec<_>>>()
                                .map(|channels| (profile.clone(), channels, meaningful[4]))
                        }
                        _ => None,
                    }) else {
                        index += 1;
                        continue;
                    };
                    let input = [components[0], components[1], components[2]]
                        .map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8);
                    if let Some([red, green, blue]) = resolve(&profile, input) {
                        tokens.splice(
                            index..=end,
                            [TokenKind::Hash {
                                value: format!("{red:02x}{green:02x}{blue:02x}"),
                                id: false,
                            }],
                        );
                    }
                    index += 1;
                }
            }
        }
    }

    pub fn declarations_for(&self, node: NodeId) -> &[MatchedDeclaration] {
        self.entries
            .get(&node)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub fn declarations_for_pseudo(
        &self,
        node: NodeId,
        pseudo: PseudoElement,
    ) -> &[MatchedDeclaration] {
        self.pseudo_entries
            .get(&(node, pseudo))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub fn len(&self) -> usize {
        self.entries.len().saturating_add(self.pseudo_entries.len())
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.pseudo_entries.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleError {
    pub node: NodeId,
    pub error: CssError,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleCollection {
    pub styles: StyleMap,
    pub errors: Vec<StyleError>,
}

/// A generation-safe snapshot of native pointer and focus targets.
/// Script/selector state never relies on recycled DOM slot indices.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StyleInteractionState {
    pub hovered: Option<NodeId>,
    pub active: Option<NodeId>,
    pub focused: Option<NodeId>,
    pub focus_visible: bool,
}

pub fn collect_author_styles(document: &Document) -> StyleCollection {
    collect_author_styles_with_linked(document, &HashMap::new())
}

pub fn collect_author_styles_with_linked(
    document: &Document,
    linked_stylesheets: &HashMap<NodeId, String>,
) -> StyleCollection {
    collect_author_styles_with_linked_internal(
        document,
        linked_stylesheets,
        None,
        &StyleInteractionState::default(),
    )
}

pub fn collect_author_styles_at_viewport(
    document: &Document,
    width: i32,
    height: i32,
) -> StyleCollection {
    collect_author_styles_with_linked_internal(
        document,
        &HashMap::new(),
        Some((width, height)),
        &StyleInteractionState::default(),
    )
}

pub fn collect_author_styles_with_linked_at_viewport(
    document: &Document,
    linked_stylesheets: &HashMap<NodeId, String>,
    width: i32,
    height: i32,
) -> StyleCollection {
    collect_author_styles_with_linked_at_viewport_with_state(
        document,
        linked_stylesheets,
        width,
        height,
        &StyleInteractionState::default(),
    )
}

/// Collect author cascade using native pointer/focus state.
pub fn collect_author_styles_with_linked_at_viewport_with_state(
    document: &Document,
    linked_stylesheets: &HashMap<NodeId, String>,
    width: i32,
    height: i32,
    state: &StyleInteractionState,
) -> StyleCollection {
    collect_author_styles_with_linked_internal(
        document,
        linked_stylesheets,
        Some((width, height)),
        state,
    )
}

fn collect_author_styles_with_linked_internal(
    document: &Document,
    linked_stylesheets: &HashMap<NodeId, String>,
    viewport: Option<(i32, i32)>,
    state: &StyleInteractionState,
) -> StyleCollection {
    let mut errors = Vec::new();
    let mut rules = CollectedSheets::default();
    let mut next_source_order = 0;

    collect_stylesheet_rules(
        document,
        document.root(),
        linked_stylesheets,
        viewport,
        &mut rules,
        &mut errors,
        &mut next_source_order,
    );

    let mut styles = StyleMap::default();
    apply_author_styles(
        document,
        document.root(),
        &rules.document,
        state,
        &mut styles,
        &mut errors,
        &mut next_source_order,
    );

    for (root, local) in rules.shadow {
        styles.rendered_templates.insert(root);
        for &child in document.children(root) {
            apply_author_styles(
                document,
                child,
                &local,
                state,
                &mut styles,
                &mut errors,
                &mut next_source_order,
            );
        }
    }

    StyleCollection { styles, errors }
}

pub fn selector_matches(document: &Document, node: NodeId, selector: &Selector) -> bool {
    selector_matches_with_state(document, node, selector, &StyleInteractionState::default())
}

pub fn selector_matches_with_state(
    document: &Document,
    node: NodeId,
    selector: &Selector,
    state: &StyleInteractionState,
) -> bool {
    if selector.compounds.is_empty() {
        return false;
    }
    matches_selector_at(
        document,
        node,
        selector,
        selector.compounds.len().saturating_sub(1),
        state,
    )
}

#[derive(Debug)]
struct CollectedRule {
    style_node: NodeId,
    rule: StyleRule,
    declaration_orders: Vec<usize>,
}

#[derive(Default)]
struct CollectedSheets {
    document: Vec<CollectedRule>,
    shadow: Vec<(NodeId, Vec<CollectedRule>)>,
}

fn is_template(document: &Document, node: NodeId) -> bool {
    document
        .element(node)
        .is_some_and(|el| el.tag_name == "template")
}

fn collect_stylesheet_rules(
    document: &Document,
    node: NodeId,
    linked_stylesheets: &HashMap<NodeId, String>,
    viewport: Option<(i32, i32)>,
    rules: &mut CollectedSheets,
    errors: &mut Vec<StyleError>,
    next_source_order: &mut usize,
) {
    if is_template(document, node) {
        if shadow::supported(document, node) {
            let mut local = Vec::new();
            for &child in document.children(node) {
                if let Some(el) = document.element(child)
                    && el.tag_name == "style"
                    && is_css_style_element(el)
                    && stylesheet_media_matches(el, child, viewport, errors)
                {
                    append_parsed_rules(
                        child,
                        &descendant_text(document, child),
                        viewport,
                        &mut local,
                        errors,
                        next_source_order,
                    );
                }
            }
            rules.shadow.push((node, local));
        }
        return;
    }
    let css = document.element(node).and_then(|element| {
        // Check the current viewport on each collection, even for cached links.
        // Skip inactive sheets before reading their text or parsing their rules.
        let mut applies = || stylesheet_media_matches(element, node, viewport, errors);
        if element.tag_name.eq_ignore_ascii_case("style") && is_css_style_element(element) {
            applies().then(|| Cow::Owned(descendant_text(document, node)))
        } else {
            let linked = linked_stylesheets.get(&node)?;
            applies().then_some(Cow::Borrowed(linked.as_str()))
        }
    });

    if let Some(css) = css {
        append_parsed_rules(
            node,
            &css,
            viewport,
            &mut rules.document,
            errors,
            next_source_order,
        );
    }

    for child in document.children(node) {
        collect_stylesheet_rules(
            document,
            *child,
            linked_stylesheets,
            viewport,
            rules,
            errors,
            next_source_order,
        );
    }
}

fn stylesheet_media_matches(
    element: &op_dom::ElementData,
    node: NodeId,
    viewport: Option<(i32, i32)>,
    errors: &mut Vec<StyleError>,
) -> bool {
    let Some(media) = attribute_value(element, "media") else {
        return true;
    };
    crate::media::matches_attribute(media, viewport).unwrap_or_else(|| {
        errors.push(StyleError {
            node,
            error: CssError {
                offset: 0,
                message: "unsupported @media condition was ignored".into(),
            },
        });
        false
    })
}

fn append_parsed_rules(
    node: NodeId,
    css: &str,
    viewport: Option<(i32, i32)>,
    rules: &mut Vec<CollectedRule>,
    errors: &mut Vec<StyleError>,
    next_source_order: &mut usize,
) {
    let parsed = viewport.map_or_else(
        || parse_stylesheet(css),
        |(width, height)| parse_stylesheet_at_viewport(css, width, height),
    );
    errors.extend(
        parsed
            .errors
            .into_iter()
            .map(|error| StyleError { node, error }),
    );

    for rule in parsed.value.rules {
        let declaration_orders = (0..rule.declarations.len())
            .map(|_| {
                let order = *next_source_order;
                *next_source_order = next_source_order.saturating_add(1);
                order
            })
            .collect();
        rules.push(CollectedRule {
            style_node: node,
            rule,
            declaration_orders,
        });
    }
}

fn apply_author_styles(
    document: &Document,
    node: NodeId,
    rules: &[CollectedRule],
    state: &StyleInteractionState,
    styles: &mut StyleMap,
    errors: &mut Vec<StyleError>,
    next_source_order: &mut usize,
) {
    if let Some(element) = document.element(node) {
        if element.tag_name == "template" {
            return;
        }
        for collected in rules {
            for pseudo in [
                None,
                Some(PseudoElement::Before),
                Some(PseudoElement::After),
                Some(PseudoElement::FirstLetter),
                Some(PseudoElement::FirstLine),
            ] {
                let specificity = collected
                    .rule
                    .selectors
                    .iter()
                    .filter(|selector| selector.pseudo_element == pseudo)
                    .filter(|selector| selector_matches_with_state(document, node, selector, state))
                    .map(|selector| selector.specificity)
                    .max();

                if let Some(specificity) = specificity {
                    for (declaration, source_order) in collected
                        .rule
                        .declarations
                        .iter()
                        .cloned()
                        .zip(collected.declaration_orders.iter().copied())
                    {
                        let matched = MatchedDeclaration {
                            declaration,
                            specificity,
                            source_order,
                            source: StyleSource::Stylesheet,
                            style_node: collected.style_node,
                            value_from_var: false,
                        };
                        if let Some(pseudo) = pseudo {
                            styles
                                .pseudo_entries
                                .entry((node, pseudo))
                                .or_default()
                                .push(matched);
                        } else {
                            styles.entries.entry(node).or_default().push(matched);
                        }
                    }
                }
            }
        }

        if let Some(style) = attribute_value(element, "style") {
            let parsed = parse_declaration_list(style);
            errors.extend(
                parsed
                    .errors
                    .into_iter()
                    .map(|error| StyleError { node, error }),
            );

            for declaration in parsed.value {
                let source_order = *next_source_order;
                *next_source_order = next_source_order.saturating_add(1);
                styles
                    .entries
                    .entry(node)
                    .or_default()
                    .push(MatchedDeclaration {
                        declaration,
                        specificity: Specificity::default(),
                        source_order,
                        source: StyleSource::Inline,
                        style_node: node,
                        value_from_var: false,
                    });
            }
        }
    }

    for child in document.children(node) {
        apply_author_styles(
            document,
            *child,
            rules,
            state,
            styles,
            errors,
            next_source_order,
        );
    }
}

fn matches_selector_at(
    document: &Document,
    node: NodeId,
    selector: &Selector,
    compound_index: usize,
    state: &StyleInteractionState,
) -> bool {
    if !compound_matches(document, node, &selector.compounds[compound_index], state) {
        return false;
    }
    if compound_index == 0 {
        return true;
    }

    match selector.combinators[compound_index - 1] {
        Combinator::Child => document
            .node(node)
            .and_then(|current| current.parent)
            .is_some_and(|parent| {
                document
                    .element(parent)
                    .is_some_and(|el| el.tag_name != "template")
                    && matches_selector_at(document, parent, selector, compound_index - 1, state)
            }),
        Combinator::Descendant => {
            let mut ancestor = document.node(node).and_then(|current| current.parent);
            while let Some(candidate) = ancestor {
                if is_template(document, candidate) {
                    break;
                }
                if document.element(candidate).is_some()
                    && matches_selector_at(document, candidate, selector, compound_index - 1, state)
                {
                    return true;
                }
                ancestor = document.node(candidate).and_then(|current| current.parent);
            }
            false
        }
        Combinator::AdjacentSibling => {
            previous_element_sibling(document, node).is_some_and(|sibling| {
                matches_selector_at(document, sibling, selector, compound_index - 1, state)
            })
        }
        Combinator::GeneralSibling => preceding_element_siblings(document, node).any(|sibling| {
            matches_selector_at(document, sibling, selector, compound_index - 1, state)
        }),
    }
}

fn compound_matches(
    document: &Document,
    node: NodeId,
    compound: &crate::CompoundSelector,
    state: &StyleInteractionState,
) -> bool {
    let Some(element) = document.element(node) else {
        return false;
    };

    compound.simple.iter().all(|selector| match selector {
        SimpleSelector::Type(name) => element.tag_name.eq_ignore_ascii_case(name),
        SimpleSelector::Universal => true,
        SimpleSelector::Class(name) => attribute_value(element, "class")
            .is_some_and(|classes| classes.split_ascii_whitespace().any(|class| class == name)),
        SimpleSelector::Id(name) => attribute_value(element, "id").is_some_and(|id| id == name),
        SimpleSelector::Attribute(attribute) => attribute_matches(element, attribute),
        SimpleSelector::PseudoClass(pseudo) => pseudo_class_matches(document, node, *pseudo, state),
        SimpleSelector::Lang(ranges) => language_matches(document, node, ranges),
        SimpleSelector::Dir(direction) => direction_matches(document, node, direction),
        SimpleSelector::Is(selectors) | SimpleSelector::Where(selectors) => selectors
            .iter()
            .any(|selector| selector_matches_with_state(document, node, selector, state)),
        SimpleSelector::Not(selectors) => selectors
            .iter()
            .all(|selector| !selector_matches_with_state(document, node, selector, state)),
        SimpleSelector::Has(selectors) => selectors
            .iter()
            .any(|relative| relative_selector_matches(document, node, relative, state)),
        SimpleSelector::NthChild(nth) => nth_child_matches(document, node, nth, state),
    })
}

fn relative_selector_matches(
    document: &Document,
    anchor: NodeId,
    relative: &RelativeSelector,
    state: &StyleInteractionState,
) -> bool {
    let selector = &relative.selector;
    let Some(first) = selector.compounds.first() else {
        return false;
    };

    let mut current = related_elements(document, anchor, relative.leading_combinator)
        .into_iter()
        .filter(|candidate| compound_matches(document, *candidate, first, state))
        .collect::<Vec<_>>();

    for (index, combinator) in selector.combinators.iter().copied().enumerate() {
        if current.is_empty() {
            return false;
        }
        let next_compound = &selector.compounds[index + 1];
        let mut next = Vec::new();
        for source in current {
            for candidate in related_elements(document, source, combinator) {
                if compound_matches(document, candidate, next_compound, state)
                    && !next.contains(&candidate)
                {
                    next.push(candidate);
                }
            }
        }
        current = next;
    }

    !current.is_empty()
}

fn related_elements(document: &Document, node: NodeId, combinator: Combinator) -> Vec<NodeId> {
    if matches!(combinator, Combinator::Child | Combinator::Descendant)
        && is_template(document, node)
    {
        return Vec::new();
    }
    match combinator {
        Combinator::Child => document
            .children(node)
            .iter()
            .copied()
            .filter(|candidate| document.element(*candidate).is_some())
            .collect(),
        Combinator::Descendant => {
            let mut result = Vec::new();
            let mut stack = document.children(node).to_vec();
            while let Some(candidate) = stack.pop() {
                if document.element(candidate).is_some() {
                    result.push(candidate);
                }
                if !is_template(document, candidate) {
                    stack.extend(document.children(candidate).iter().copied());
                }
            }
            result
        }
        Combinator::AdjacentSibling => next_element_sibling(document, node).into_iter().collect(),
        Combinator::GeneralSibling => following_element_siblings(document, node),
    }
}

fn next_element_sibling(document: &Document, node: NodeId) -> Option<NodeId> {
    following_element_siblings(document, node)
        .into_iter()
        .next()
}

fn following_element_siblings(document: &Document, node: NodeId) -> Vec<NodeId> {
    let Some(parent) = document.node(node).and_then(|current| current.parent) else {
        return Vec::new();
    };
    let siblings = document.children(parent);
    let Some(index) = siblings.iter().position(|candidate| *candidate == node) else {
        return Vec::new();
    };
    siblings[index + 1..]
        .iter()
        .copied()
        .filter(|candidate| document.element(*candidate).is_some())
        .collect()
}

fn attribute_matches(element: &op_dom::ElementData, selector: &AttributeSelector) -> bool {
    let Some(actual) = attribute_value(element, &selector.name) else {
        return false;
    };
    if selector.matcher == AttributeMatcher::Exists {
        return true;
    }
    let Some(expected) = selector.value.as_deref() else {
        return false;
    };
    let equals = |left: &str, right: &str| {
        if selector.case_insensitive {
            left.eq_ignore_ascii_case(right)
        } else {
            left == right
        }
    };
    let normalize = |value: &str| {
        if selector.case_insensitive {
            value.to_ascii_lowercase()
        } else {
            value.to_owned()
        }
    };

    match selector.matcher {
        AttributeMatcher::Exists => true,
        AttributeMatcher::Exact => equals(actual, expected),
        AttributeMatcher::Includes => {
            !expected.is_empty()
                && actual
                    .split_ascii_whitespace()
                    .any(|word| equals(word, expected))
        }
        AttributeMatcher::DashMatch => {
            equals(actual, expected)
                || (!expected.is_empty()
                    && normalize(actual).starts_with(&(normalize(expected) + "-")))
        }
        AttributeMatcher::Prefix => {
            !expected.is_empty() && normalize(actual).starts_with(&normalize(expected))
        }
        AttributeMatcher::Suffix => {
            !expected.is_empty() && normalize(actual).ends_with(&normalize(expected))
        }
        AttributeMatcher::Substring => {
            !expected.is_empty() && normalize(actual).contains(&normalize(expected))
        }
    }
}

fn language_matches(document: &Document, node: NodeId, ranges: &[String]) -> bool {
    let language = effective_language(document, node).unwrap_or("");
    ranges
        .iter()
        .any(|range| extended_language_range_matches(language, range))
}

fn effective_language(document: &Document, mut node: NodeId) -> Option<&str> {
    loop {
        if let Some(element) = document.element(node)
            && let Some(language) = attribute_value(element, "lang")
        {
            // An explicit empty lang means "unknown", and intentionally stops inheritance.
            return Some(language);
        }
        node = document.node(node)?.parent?;
    }
}

fn extended_language_range_matches(language: &str, range: &str) -> bool {
    if range.is_empty() {
        return language.is_empty();
    }
    if language.is_empty() {
        return false;
    }

    let language: Vec<_> = language.split('-').collect();
    let range: Vec<_> = range.split('-').collect();
    if language.iter().any(|part| part.is_empty()) || range.iter().any(|part| part.is_empty()) {
        return false;
    }

    let first_range = range[0];
    if first_range != "*" && !first_range.eq_ignore_ascii_case(language[0]) {
        return false;
    }

    let mut language_index = 1usize;
    let mut range_index = 1usize;
    while range_index < range.len() {
        let expected = range[range_index];
        if expected == "*" {
            range_index += 1;
            continue;
        }
        if language_index >= language.len() {
            return false;
        }
        let actual = language[language_index];
        if expected.eq_ignore_ascii_case(actual) {
            range_index += 1;
            language_index += 1;
            continue;
        }
        if actual.len() == 1 && actual.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return false;
        }
        language_index += 1;
    }
    true
}

fn direction_matches(document: &Document, node: NodeId, requested: &str) -> bool {
    if !requested.eq_ignore_ascii_case("ltr") && !requested.eq_ignore_ascii_case("rtl") {
        return false;
    }
    effective_direction(document, node).eq_ignore_ascii_case(requested)
}

fn effective_direction(document: &Document, mut node: NodeId) -> &'static str {
    loop {
        if let Some(element) = document.element(node)
            && let Some(direction) = attribute_value(element, "dir")
        {
            if direction.eq_ignore_ascii_case("ltr") {
                return "ltr";
            }
            if direction.eq_ignore_ascii_case("rtl") {
                return "rtl";
            }
            // Invalid values are ignored for directionality and inherit from the ancestor.
        }
        let Some(parent) = document.node(node).and_then(|current| current.parent) else {
            return "ltr";
        };
        node = parent;
    }
}

fn is_ancestor_or_self(document: &Document, ancestor: NodeId, target: NodeId) -> bool {
    let mut cursor = Some(target);
    let mut visited = 0usize;
    while let Some(id) = cursor {
        if document.node(id).is_none() {
            return false;
        }
        if id == ancestor {
            return true;
        }
        cursor = document.node(id).and_then(|node| node.parent);
        visited += 1;
        if visited >= 20_000 {
            return false;
        }
    }
    false
}

fn pseudo_class_matches(
    document: &Document,
    node: NodeId,
    pseudo: PseudoClass,
    state: &StyleInteractionState,
) -> bool {
    match pseudo {
        PseudoClass::Root => document
            .node(node)
            .and_then(|current| current.parent)
            .is_some_and(|parent| parent == document.root()),
        PseudoClass::FirstChild => {
            element_siblings(document, node).and_then(|siblings| siblings.first().copied())
                == Some(node)
        }
        PseudoClass::LastChild => {
            element_siblings(document, node).and_then(|siblings| siblings.last().copied())
                == Some(node)
        }
        PseudoClass::OnlyChild => {
            element_siblings(document, node).is_some_and(|siblings| siblings.as_slice() == [node])
        }
        PseudoClass::FirstOfType => {
            type_siblings(document, node).and_then(|siblings| siblings.first().copied())
                == Some(node)
        }
        PseudoClass::LastOfType => {
            type_siblings(document, node).and_then(|siblings| siblings.last().copied())
                == Some(node)
        }
        PseudoClass::OnlyOfType => {
            type_siblings(document, node).is_some_and(|siblings| siblings.as_slice() == [node])
        }
        PseudoClass::Empty => document.children(node).iter().all(|child| {
            document.node(*child).is_none_or(|child| match &child.kind {
                NodeKind::Element(_) => false,
                NodeKind::Text(text) => text.is_empty(),
                NodeKind::Document | NodeKind::Comment(_) | NodeKind::DocumentType(_) => true,
            })
        }),
        PseudoClass::Link => document.element(node).is_some_and(|element| {
            element.tag_name.eq_ignore_ascii_case("a")
                && attribute_value(element, "href").is_some_and(|href| !href.is_empty())
        }),
        // An empty href resolves to the document being rendered, already in
        // navigation history. External targets remain unvisited until a private,
        // history-aware link-color pass exists.
        PseudoClass::Visited => document.element(node).is_some_and(|element| {
            element.tag_name.eq_ignore_ascii_case("a")
                && attribute_value(element, "href") == Some("")
        }),
        PseudoClass::Hover => state
            .hovered
            .is_some_and(|target| is_ancestor_or_self(document, node, target)),
        PseudoClass::Active => state
            .active
            .is_some_and(|target| is_ancestor_or_self(document, node, target)),
        PseudoClass::Focus => state.focused == Some(node),
        PseudoClass::FocusVisible => state.focused == Some(node) && state.focus_visible,
        PseudoClass::FocusWithin => state
            .focused
            .is_some_and(|target| is_ancestor_or_self(document, node, target)),
        PseudoClass::Disabled => document.element(node).is_some_and(|element| {
            supports_disabled_state(element) && attribute_value(element, "disabled").is_some()
        }),
        PseudoClass::Enabled => document.element(node).is_some_and(|element| {
            supports_disabled_state(element) && attribute_value(element, "disabled").is_none()
        }),
        PseudoClass::Checked => document.element(node).is_some_and(|element| {
            (element.tag_name.eq_ignore_ascii_case("input")
                && matches!(
                    attribute_value(element, "type")
                        .unwrap_or("text")
                        .to_ascii_lowercase()
                        .as_str(),
                    "checkbox" | "radio"
                )
                && attribute_value(element, "checked").is_some())
                || (element.tag_name.eq_ignore_ascii_case("option")
                    && attribute_value(element, "selected").is_some())
        }),
        PseudoClass::ReadOnly => document.element(node).is_some_and(|element| {
            attribute_value(element, "readonly").is_some()
                || (!matches!(
                    element.tag_name.to_ascii_lowercase().as_str(),
                    "input" | "textarea"
                ) && attribute_value(element, "contenteditable") != Some("true"))
        }),
        PseudoClass::Required => document.element(node).is_some_and(|element| {
            supports_required_state(element) && attribute_value(element, "required").is_some()
        }),
        PseudoClass::Optional => document.element(node).is_some_and(|element| {
            supports_required_state(element) && attribute_value(element, "required").is_none()
        }),
        PseudoClass::Open => document.element(node).is_some_and(|element| {
            element.tag_name.eq_ignore_ascii_case("details")
                && attribute_value(element, "open").is_some()
        }),
    }
}

fn supports_disabled_state(element: &op_dom::ElementData) -> bool {
    matches!(
        element.tag_name.to_ascii_lowercase().as_str(),
        "input" | "button" | "select" | "textarea" | "fieldset" | "option" | "optgroup"
    )
}

fn supports_required_state(element: &op_dom::ElementData) -> bool {
    if element.tag_name.eq_ignore_ascii_case("select")
        || element.tag_name.eq_ignore_ascii_case("textarea")
    {
        return true;
    }
    if !element.tag_name.eq_ignore_ascii_case("input") {
        return false;
    }
    let input_type = attribute_value(element, "type").unwrap_or("text");
    !matches!(
        input_type.to_ascii_lowercase().as_str(),
        "hidden" | "range" | "color" | "submit" | "reset" | "button" | "image"
    )
}

fn nth_child_matches(
    document: &Document,
    node: NodeId,
    nth: &NthSelector,
    state: &StyleInteractionState,
) -> bool {
    let Some(siblings) = (if nth.same_type {
        type_siblings(document, node)
    } else {
        element_siblings(document, node)
    }) else {
        return false;
    };
    let siblings: Vec<_> = siblings
        .into_iter()
        .filter(|candidate| {
            nth.of.is_empty()
                || nth.of.iter().any(|selector| {
                    selector_matches_with_state(document, *candidate, selector, state)
                })
        })
        .collect();
    let Some(position) = siblings.iter().position(|candidate| *candidate == node) else {
        return false;
    };
    let index = if nth.from_end {
        siblings.len() - position
    } else {
        position + 1
    } as i64;
    let a = i64::from(nth.expression.a);
    let b = i64::from(nth.expression.b);
    if a == 0 {
        return index == b;
    }
    let difference = index - b;
    difference % a == 0 && difference / a >= 0
}

fn element_siblings(document: &Document, node: NodeId) -> Option<Vec<NodeId>> {
    let parent = document.node(node)?.parent?;
    Some(
        document
            .children(parent)
            .iter()
            .copied()
            .filter(|candidate| document.element(*candidate).is_some())
            .collect(),
    )
}

fn previous_element_sibling(document: &Document, node: NodeId) -> Option<NodeId> {
    preceding_element_siblings(document, node).next()
}

fn type_siblings(document: &Document, node: NodeId) -> Option<Vec<NodeId>> {
    let tag = &document.element(node)?.tag_name;
    Some(
        element_siblings(document, node)?
            .into_iter()
            .filter(|candidate| {
                document
                    .element(*candidate)
                    .is_some_and(|element| element.tag_name.eq_ignore_ascii_case(tag))
            })
            .collect(),
    )
}

fn preceding_element_siblings(
    document: &Document,
    node: NodeId,
) -> impl Iterator<Item = NodeId> + '_ {
    let siblings = document
        .node(node)
        .and_then(|current| current.parent)
        .map(|parent| document.children(parent))
        .unwrap_or_default();
    let before = siblings
        .iter()
        .position(|candidate| *candidate == node)
        .unwrap_or(0);
    siblings[..before]
        .iter()
        .rev()
        .copied()
        .filter(|candidate| document.element(*candidate).is_some())
}

fn is_css_style_element(element: &op_dom::ElementData) -> bool {
    attribute_value(element, "type").is_none_or(|value| {
        value.trim().is_empty() || value.trim().eq_ignore_ascii_case("text/css")
    })
}

fn attribute_value<'a>(element: &'a op_dom::ElementData, name: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
        .map(|attribute| attribute.value.as_str())
}

fn descendant_text(document: &Document, node: NodeId) -> String {
    let mut text = String::new();
    append_descendant_text(document, node, &mut text);
    text
}

fn append_descendant_text(document: &Document, node: NodeId, output: &mut String) {
    for child in document.children(node) {
        if let Some(child_node) = document.node(*child) {
            match &child_node.kind {
                NodeKind::Text(value) => output.push_str(value),
                NodeKind::Document | NodeKind::Element(_) => {
                    append_descendant_text(document, *child, output)
                }
                NodeKind::Comment(_) | NodeKind::DocumentType(_) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_html::parse_document;

    #[test]
    fn declarative_rules_stop_at_template_boundaries_and_follow_media() {
        let doc = parse_document(
            r#"<style>
            .same { color: red }
            x-first:has(.same) { display:none }
            </style><body>
            <x-first id="host"><template shadowrootmode="OPEN">
                <style>body .same, template > button { padding: 9px }
                       .same { width: 42px }</style>
                <style media="(min-width: 500px)">button { height: 24px }</style>
                <button class="same" id="one">A</button>
            </template></x-first>
            <x-second><template shadowrootmode="open">
                <button class="same" id="two" style="color:blue">B</button>
            </template></x-second>
            <template><style>.same { margin: 3px }</style></template>
            <button id="outside" class="same">C</button>"#,
        );
        for width in [499, 500] {
            let result = collect_author_styles_at_viewport(&doc, width, 300);
            assert!(result.errors.is_empty(), "{:?}", result.errors);
            assert_eq!(result.styles.rendered_templates.len(), 2);
            let names = |id| {
                result
                    .styles
                    .declarations_for(element_by_id(&doc, id))
                    .iter()
                    .map(|m| m.declaration.name.as_str())
                    .collect::<Vec<_>>()
            };
            assert!(names("host").is_empty());
            assert_eq!(names("outside"), ["color"]);
            assert_eq!(names("two"), ["color"]);
            if width < 500 {
                assert_eq!(names("one"), ["width"]);
            } else {
                assert_eq!(names("one"), ["width", "height"]);
            }
        }
    }

    #[test]
    fn unsupported_or_oversized_declarative_content_stays_inert() {
        for (host, mode, body, after) in [
            ("div", "closed", "Hidden", ""),
            ("div", "open", "<slot></slot>", ""),
            ("div", "open", "Hidden", "<span>Light</span>"),
            (
                "div",
                "open",
                "Hidden",
                "<template shadowrootmode=open></template>",
            ),
            ("div", "open", "<img src='no'>", ""),
            ("div", "open", "<script>ignored()</script>", ""),
            ("div", "open", "<template>Hidden</template>", ""),
            ("button", "open", "Hidden", ""),
            ("x-box", "open", &"<br>".repeat(257), ""),
            ("x-box", "open", &"X".repeat(65537), ""),
        ] {
            let html = format!(
                "<body><{host}><template shadowrootmode='{mode}'>{body}</template>{after}</{host}>"
            );
            let result = collect_author_styles(&parse_document(&html));
            assert!(
                result.styles.rendered_templates.is_empty(),
                "{host} {mode} {}",
                body.len()
            );
        }
    }

    fn first_element_by_tag(document: &Document, tag: &str) -> NodeId {
        fn find(document: &Document, node: NodeId, tag: &str) -> Option<NodeId> {
            if document
                .element(node)
                .is_some_and(|element| element.tag_name == tag)
            {
                return Some(node);
            }
            document
                .children(node)
                .iter()
                .find_map(|child| find(document, *child, tag))
        }

        find(document, document.root(), tag).expect("expected element")
    }

    fn element_by_id(document: &Document, id: &str) -> NodeId {
        fn find(document: &Document, node: NodeId, id: &str) -> Option<NodeId> {
            if document.element(node).is_some_and(|element| {
                attribute_value(element, "id").is_some_and(|value| value == id)
            }) {
                return Some(node);
            }
            document
                .children(node)
                .iter()
                .find_map(|child| find(document, *child, id))
        }
        find(document, document.root(), id).expect("expected id")
    }

    #[test]
    fn matches_supported_compounds_child_and_descendant_combinators() {
        let document = parse_document(
            "<main id='app'><section class='card featured'><span class='label'>x</span></section></main>",
        );
        let span = first_element_by_tag(&document, "span");

        let child = parse_stylesheet("section.card > span.label { color: red }");
        let descendant = parse_stylesheet("#app .featured span { color: red }");
        let miss = parse_stylesheet("main > span { color: red }");

        assert!(selector_matches(
            &document,
            span,
            &child.value.rules[0].selectors[0]
        ));
        assert!(selector_matches(
            &document,
            span,
            &descendant.value.rules[0].selectors[0]
        ));
        assert!(!selector_matches(
            &document,
            span,
            &miss.value.rules[0].selectors[0]
        ));
    }

    #[test]
    fn matches_attribute_sibling_and_structural_pseudo_selectors() {
        let document = parse_document(
            "<html><body><main id='main' data-mode='Dark'>
                <a id='a' href='https://x' rel='external noopener'></a>
                text
                <span id='s' data-lang='en-US' title='HelloWorld'></span>
                <em id='e'></em>
                <i><b id='only'></b></i>
                <div id='empty'></div>
                <div id='notempty'> </div>
             </main></body></html>",
        );
        let html = first_element_by_tag(&document, "html");
        let main = element_by_id(&document, "main");
        let a = element_by_id(&document, "a");
        let span = element_by_id(&document, "s");
        let em = element_by_id(&document, "e");
        let only = element_by_id(&document, "only");
        let empty = element_by_id(&document, "empty");
        let notempty = element_by_id(&document, "notempty");

        let matches = |node, source: &str| {
            let parsed = parse_stylesheet(&format!("{source} {{ color:red }}"));
            assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
            selector_matches(&document, node, &parsed.value.rules[0].selectors[0])
        };

        assert!(matches(html, ":root"));
        assert!(matches(main, "[data-mode=dark i]"));
        assert!(matches(
            a,
            "a:link:first-child[rel~=external][href^=https][href$=x][href*='://']"
        ));
        assert!(matches(span, "a + span[data-lang|=en][title='HelloWorld']"));
        assert!(matches(em, "a ~ em"));
        assert!(matches(only, "b:only-child:first-child:last-child"));
        assert!(matches(empty, "div:empty"));
        assert!(!matches(notempty, "div:empty"));
        assert!(!matches(span, "a + em"));
        assert!(!matches(span, "[data-mode=dark]"));
    }

    #[test]
    fn matched_declarations_retain_style_link_and_inline_source_nodes() {
        let document = parse_document(
            "<style id='embedded'>p { color:red } p::before { content:'A' } p::first-letter { font-size:2em }</style><link id='linked' rel='stylesheet'><p id='target' style='font-size:20px'>Body</p>",
        );
        let target = element_by_id(&document, "target");
        let embedded = element_by_id(&document, "embedded");
        let linked = element_by_id(&document, "linked");
        let sheets = HashMap::from([(linked, "p { color:blue } p::after { content:'B' }".into())]);
        let collection = collect_author_styles_with_linked(&document, &sheets);
        assert!(collection.errors.is_empty());
        let declarations = collection.styles.declarations_for(target);
        assert_eq!(
            declarations
                .iter()
                .map(|declaration| declaration.style_node)
                .collect::<Vec<_>>(),
            [embedded, linked, target]
        );
        assert_eq!(
            collection
                .styles
                .declarations_for_pseudo(target, PseudoElement::Before)[0]
                .style_node,
            embedded
        );
        assert_eq!(
            collection
                .styles
                .declarations_for_pseudo(target, PseudoElement::After)[0]
                .style_node,
            linked
        );
        assert_eq!(
            collection
                .styles
                .declarations_for_pseudo(target, PseudoElement::FirstLetter)[0]
                .style_node,
            embedded
        );
    }

    #[test]
    fn matches_functional_pseudos_and_nth_child_against_element_siblings() {
        let document = parse_document(
            "<ul><li id='one' class='hot'></li>text<li id='two' class='hot skip'></li><li id='three' class='warm target'></li><li id='four' class='cold'></li></ul>",
        );
        let one = element_by_id(&document, "one");
        let two = element_by_id(&document, "two");
        let three = element_by_id(&document, "three");
        let four = element_by_id(&document, "four");
        let matches = |node, source: &str| {
            let parsed = parse_stylesheet(&format!("{source} {{ color:red }}"));
            assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
            selector_matches(&document, node, &parsed.value.rules[0].selectors[0])
        };

        assert!(matches(one, "li:is(.hot,.warm):not(.skip):nth-child(odd)"));
        assert!(!matches(two, "li:is(.hot,.warm):not(.skip)"));
        assert!(matches(three, "li:where(.target,#never):nth-child(2n+1)"));
        assert!(!matches(four, "li:is(.hot,.warm)"));
        assert!(matches(two, "li:nth-child(2)"));
        assert!(matches(four, "li:nth-child(-n+4)"));
        assert!(!matches(four, "li:nth-child(2n+1)"));
    }

    #[test]
    fn live_hover_and_focus_reach_ancestors_and_nested_selectors() {
        let document = parse_document(
            "<div id='outer'><section id='inner'><button id='target'>Click</button></section></div>",
        );
        let outer = element_by_id(&document, "outer");
        let inner = element_by_id(&document, "inner");
        let target = element_by_id(&document, "target");
        let state = StyleInteractionState {
            hovered: Some(target),
            active: Some(target),
            focused: Some(target),
            focus_visible: true,
        };
        let matches = |id, selector: &str, state: &StyleInteractionState| {
            let parsed = parse_stylesheet(&format!("{selector}{{color:red}}"));
            assert!(parsed.errors.is_empty(), "{selector}: {:?}", parsed.errors);
            selector_matches_with_state(&document, id, &parsed.value.rules[0].selectors[0], state)
        };
        assert!(matches(outer, "#outer:hover", &state));
        assert!(matches(inner, "#inner:active", &state));
        assert!(matches(outer, "#outer:focus-within", &state));
        assert!(matches(target, "button:is(:focus-visible)", &state));
        assert!(matches(target, "button:not(:hover:disabled)", &state));
        assert!(!matches(inner, "#inner:focus", &state));
        assert!(!matches(
            outer,
            "#outer:hover",
            &StyleInteractionState::default()
        ));
        assert!(!matches(
            target,
            "button:focus-visible",
            &StyleInteractionState {
                focus_visible: false,
                ..state
            }
        ));
    }

    #[test]
    fn interactive_pseudos_parse_without_painting_untouched_hover_and_match_form_attributes() {
        let document = parse_document(
            "<body><button id='button'>Go</button><input id='disabled' disabled><input id='tick' type='checkbox' checked><input id='plain' type='checkbox'><p id='paragraph'>Text</p></body>",
        );
        let matches = |id: &str, selector: &str| {
            let parsed = parse_stylesheet(&format!("{selector} {{ color:red }}"));
            assert!(parsed.errors.is_empty(), "{selector}: {:?}", parsed.errors);
            selector_matches(
                &document,
                element_by_id(&document, id),
                &parsed.value.rules[0].selectors[0],
            )
        };
        assert!(!matches("button", "button:hover"));
        assert!(!matches("button", "button:focus-visible"));
        assert!(!matches("button", "button:active"));
        assert!(matches("button", "button:not(:hover)"));
        assert!(matches("button", "button:enabled"));
        assert!(!matches("button", "button:disabled"));
        assert!(matches("disabled", "input:disabled"));
        assert!(!matches("disabled", "input:enabled"));
        assert!(matches("tick", "input:checked"));
        assert!(!matches("plain", "input:checked"));
        assert!(matches("paragraph", "p:read-only"));
        assert!(!matches("plain", "input:read-only"));
    }

    #[test]
    fn matches_has_from_anchor_across_descendants_children_and_following_siblings() {
        let document = parse_document(
            "<main id='anchor'><section><span class='deep'></span></section><b class='direct'></b></main>
             <aside id='adjacent' class='next'><em class='inside'></em></aside>
             <div id='later' class='later'></div>",
        );
        let anchor = element_by_id(&document, "anchor");
        let adjacent = element_by_id(&document, "adjacent");
        let matches = |node, source: &str| {
            let parsed = parse_stylesheet(&format!("{source} {{ color:red }}"));
            assert!(parsed.errors.is_empty(), "{source}: {:?}", parsed.errors);
            selector_matches(&document, node, &parsed.value.rules[0].selectors[0])
        };

        assert!(matches(anchor, "main:has(.deep)"));
        assert!(matches(anchor, "main:has(> .direct)"));
        assert!(matches(anchor, "main:has(+ aside.next)"));
        assert!(matches(anchor, "main:has(~ .later)"));
        assert!(matches(anchor, "main:has(+ aside .inside)"));
        assert!(matches(anchor, "main:not(:has(.missing))"));
        assert!(!matches(anchor, "main:has(> .deep)"));
        assert!(!matches(adjacent, "aside:has(.deep)"));
    }

    #[test]
    fn matches_language_direction_and_basic_state_pseudos() {
        let document = parse_document(
            "<html lang='en-US' dir='rtl'><body>
               <div id='fr' lang='fr-Latn-FR'><span id='fr-child'></span></div>
               <div id='ltr' dir='ltr'><span id='ltr-child' dir='foopy'></span></div>
               <input id='required' required><input id='optional'>
               <details id='details' open><summary>x</summary></details>
               <a id='link' href='#'>x</a>
             </body></html>",
        );
        let matches = |node, source: &str| {
            let parsed = parse_stylesheet(&format!("{source} {{ color:red }}"));
            assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
            selector_matches(&document, node, &parsed.value.rules[0].selectors[0])
        };

        let fr_child = element_by_id(&document, "fr-child");
        assert!(matches(fr_child, r#":lang("FR")"#));
        assert!(matches(fr_child, r#":lang("*-Latn")"#));
        assert!(matches(fr_child, r#":lang(de, "*-FR")"#));
        assert!(!matches(fr_child, r#":lang("fr-CH")"#));

        let ltr_child = element_by_id(&document, "ltr-child");
        assert!(matches(ltr_child, ":dir(ltr)"));
        assert!(!matches(ltr_child, ":dir(rtl)"));
        assert!(!matches(ltr_child, ":dir(foopy)"));
        assert!(matches(
            first_element_by_tag(&document, "body"),
            ":dir(rtl)"
        ));

        assert!(matches(element_by_id(&document, "required"), ":required"));
        assert!(matches(element_by_id(&document, "optional"), ":optional"));
        assert!(matches(element_by_id(&document, "details"), ":open"));
        assert!(matches(element_by_id(&document, "link"), ":link"));
        assert!(!matches(element_by_id(&document, "link"), ":visited"));
    }

    #[test]
    fn self_navigation_empty_href_is_visited_but_external_links_are_not() {
        let document = parse_document(
            "<a id='self' href=''>self</a><a id='other' href='next.html'>next</a>\
             <a id='fragment' href='#part'>fragment</a><a id='no-href'>plain</a>",
        );
        let matches = |id, selector: &str| {
            let sheet = parse_stylesheet(&format!("{selector} {{ color:red }}"));
            let node = element_by_id(&document, id);
            selector_matches(&document, node, &sheet.value.rules[0].selectors[0])
        };
        assert!(matches("self", ":visited"));
        assert!(!matches("self", ":link"));
        assert!(matches("other", ":link"));
        assert!(!matches("other", ":visited"));
        assert!(matches("fragment", ":link"));
        assert!(!matches("no-href", ":visited"));
        assert!(!matches("no-href", ":link"));
    }

    #[test]
    fn custom_icc_color_rewrites_tokens_without_touching_strings_or_unknown_spaces() {
        let doc = op_html::parse_document(
            "<style>
               #known { background: color(--swap 60% 0 0) }
               #unknown { background:color(--absent 0.6 0 0); color:blue }
               #content::before { content:'color(--swap 0.6 0 0)' }
               #mixed { color:color-mix(in srgb, color(--swap 0.6 0 0), white 0%) }
             </style>
             <div id='known'></div><div id='unknown'></div>
             <div id='content'></div><div id='mixed'></div>",
        );
        let mut author = collect_author_styles(&doc);
        let mut calls = 0usize;
        author.styles.resolve_custom_profile_colors(|name, rgb| {
            calls += 1;
            (name == "--swap" && rgb == [153, 0, 0]).then_some([0, 153, 0])
        });
        assert_eq!(calls, 3);
        let styles = crate::computed::compute_styles(&doc, &author.styles);
        let known = element_by_id(&doc, "known");
        assert_eq!(
            styles.style_for(known).unwrap().background_color,
            crate::computed::CssColor {
                red: 0,
                green: 153,
                blue: 0,
                alpha: 255
            }
        );
        let unknown = element_by_id(&doc, "unknown");
        assert_eq!(
            styles.style_for(unknown).unwrap().color,
            crate::computed::CssColor::BLUE
        );
        let mixed = element_by_id(&doc, "mixed");
        assert_eq!(
            styles.style_for(mixed).unwrap().color,
            crate::computed::CssColor {
                red: 0,
                green: 153,
                blue: 0,
                alpha: 255
            }
        );
        let content = element_by_id(&doc, "content");
        assert!(
            author
                .styles
                .declarations_for_pseudo(content, crate::PseudoElement::Before)
                .iter()
                .any(|d| d
                    .declaration
                    .value
                    .iter()
                    .any(|v| matches!(v,TokenKind::String(s) if s=="color(--swap 0.6 0 0)")))
        );
    }

    #[test]
    fn keeps_host_before_and_after_declarations_in_separate_style_buckets() {
        let document = parse_document(
            "<style>
               .note { color:red }
               .note::before { content:'['; color:blue }
               .note::after { content:']'; font-weight:bold }
               .note, .note::before { padding:2px }
             </style><p id='note' class='note'>text</p>",
        );
        let note = element_by_id(&document, "note");
        let collected = collect_author_styles(&document);
        assert!(collected.errors.is_empty(), "{:?}", collected.errors);

        let host = collected.styles.declarations_for(note);
        let before = collected
            .styles
            .declarations_for_pseudo(note, PseudoElement::Before);
        let after = collected
            .styles
            .declarations_for_pseudo(note, PseudoElement::After);
        assert!(
            host.iter()
                .any(|matched| matched.declaration.name == "color")
        );
        assert!(
            host.iter()
                .any(|matched| matched.declaration.name == "padding")
        );
        assert!(
            !host
                .iter()
                .any(|matched| matched.declaration.name == "content")
        );
        assert!(
            before
                .iter()
                .any(|matched| matched.declaration.name == "content")
        );
        assert!(
            before
                .iter()
                .any(|matched| matched.declaration.name == "padding")
        );
        assert!(
            after
                .iter()
                .any(|matched| matched.declaration.name == "content")
        );
        assert!(
            !after
                .iter()
                .any(|matched| matched.declaration.name == "padding")
        );
    }

    #[test]
    fn collects_embedded_rules_globally_and_inline_declarations_separately() {
        let document = parse_document(
            "<div id='hero' class='card' style='color: blue; padding: 2px !important'><span class='label'>x</span></div>
             <style>.card { color: red; margin: 1px } #hero.card, .missing { color: green } .card > .label { font-weight: bold }</style>",
        );
        let hero = first_element_by_tag(&document, "div");
        let span = first_element_by_tag(&document, "span");
        let collected = collect_author_styles(&document);

        assert!(collected.errors.is_empty(), "{:?}", collected.errors);

        let hero_declarations = collected.styles.declarations_for(hero);
        assert_eq!(hero_declarations.len(), 5);
        assert!(hero_declarations.iter().any(|matched| {
            matched.declaration.name == "color"
                && matched.source == StyleSource::Stylesheet
                && matched.specificity
                    == Specificity {
                        ids: 1,
                        classes: 1,
                        types: 0,
                    }
        }));
        assert!(hero_declarations.iter().any(|matched| {
            matched.declaration.name == "color" && matched.source == StyleSource::Inline
        }));
        assert!(hero_declarations.iter().any(|matched| {
            matched.declaration.name == "padding"
                && matched.source == StyleSource::Inline
                && matched.declaration.important
        }));

        let span_declarations = collected.styles.declarations_for(span);
        assert_eq!(span_declarations.len(), 1);
        assert_eq!(span_declarations[0].declaration.name, "font-weight");
        assert_eq!(
            span_declarations[0].specificity,
            Specificity {
                ids: 0,
                classes: 2,
                types: 0,
            }
        );
    }

    #[test]
    fn interleaves_linked_and_embedded_stylesheets_in_document_order() {
        let document = parse_document(
            "<link rel='stylesheet' href='first.css'><style>p { color: green }</style><link rel='stylesheet' href='last.css'><p>x</p>",
        );
        let mut links = Vec::new();
        let mut stack = vec![document.root()];
        while let Some(node) = stack.pop() {
            if document
                .element(node)
                .is_some_and(|element| element.tag_name == "link")
            {
                links.push(node);
            }
            stack.extend(document.children(node).iter().rev());
        }
        let mut linked = HashMap::new();
        linked.insert(links[0], "p { color: red }".to_owned());
        linked.insert(links[1], "p { color: blue }".to_owned());
        let p = first_element_by_tag(&document, "p");
        let collected = collect_author_styles_with_linked(&document, &linked);
        let colors: Vec<_> = collected
            .styles
            .declarations_for(p)
            .iter()
            .filter(|matched| matched.declaration.name == "color")
            .collect();

        assert_eq!(colors.len(), 3);
        assert!(colors[0].source_order < colors[1].source_order);
        assert!(colors[1].source_order < colors[2].source_order);
    }

    #[test]
    fn stylesheet_media_attributes_recheck_cached_links_and_embedded_rules_in_order() {
        let document = parse_document(
            "<style id='base' media=' '>p { color:black }</style>\
             <style id='narrow' media='(max-width: 599px)'>p { color:red }</style>\
             <link id='wide' rel='stylesheet' media='screen and (min-width: 600px)'>\
             <style id='last' media='print, screen'>p { color:green }</style>\
             <p>x</p>",
        );
        let id = |name| element_by_id(&document, name);
        let linked = HashMap::from([(
            id("wide"),
            "@media (min-height: 400px) { p { color:blue } }".to_owned(),
        )]);
        let p = first_element_by_tag(&document, "p");
        let sources = |width, height| {
            let collected =
                collect_author_styles_with_linked_at_viewport(&document, &linked, width, height);
            assert!(collected.errors.is_empty(), "{:?}", collected.errors);
            collected
                .styles
                .declarations_for(p)
                .iter()
                .map(|matched| matched.style_node)
                .collect::<Vec<_>>()
        };
        assert_eq!(sources(599, 400), [id("base"), id("narrow"), id("last")]);
        assert_eq!(sources(600, 400), [id("base"), id("wide"), id("last")]);
        assert_eq!(sources(600, 399), [id("base"), id("last")]);
        assert_eq!(sources(599, 400), [id("base"), id("narrow"), id("last")]);
    }

    #[test]
    fn unsupported_sheet_media_reports_only_processed_sources_and_skips_their_css() {
        let document = parse_document(
            "<style id='unknown' media='(unknown-feature: 1px)'>p { broken }</style>\
             <style media='print'>p { broken }</style>\
             <style type='text/plain' media='(unknown-feature: 1px)'>p { broken }</style>\
             <link rel='stylesheet' media='(unknown-feature: 1px)'>\
             <link id='cached' rel='stylesheet' media='(unknown-feature: 1px)'>\
             <style media='screen'>p { color:green }</style><p>x</p>",
        );
        let cached = element_by_id(&document, "cached");
        let linked = HashMap::from([(cached, "p { broken }".to_owned())]);
        let collected = collect_author_styles_with_linked_at_viewport(&document, &linked, 800, 600);
        assert_eq!(collected.errors.len(), 2);
        assert_eq!(
            collected.errors[0].node,
            element_by_id(&document, "unknown")
        );
        assert_eq!(collected.errors[1].node, cached);
        for error in &collected.errors {
            assert_eq!(
                error.error.message,
                "unsupported @media condition was ignored"
            );
        }
        let p = first_element_by_tag(&document, "p");
        assert_eq!(collected.styles.declarations_for(p).len(), 1);
    }

    #[test]
    fn uses_highest_matching_specificity_once_for_selector_lists() {
        let document = parse_document(
            "<style>.card, #hero { color: red }</style><div id='hero' class='card'>x</div>",
        );
        let div = first_element_by_tag(&document, "div");
        let collected = collect_author_styles(&document);
        let declarations = collected.styles.declarations_for(div);

        assert_eq!(declarations.len(), 1);
        assert_eq!(
            declarations[0].specificity,
            Specificity {
                ids: 1,
                classes: 0,
                types: 0,
            }
        );
    }

    #[test]
    fn reports_css_errors_without_losing_valid_author_styles() {
        let document = parse_document(
            "<style>.ok { color: red; broken } :no-such-state { color: black } p { margin: 1px }</style>
             <p class='ok' style='padding: ; width: 20px'>x</p>",
        );
        let p = first_element_by_tag(&document, "p");
        let collected = collect_author_styles(&document);

        assert_eq!(collected.errors.len(), 3);
        let declarations = collected.styles.declarations_for(p);
        assert!(
            declarations
                .iter()
                .any(|matched| matched.declaration.name == "color")
        );
        assert!(
            declarations
                .iter()
                .any(|matched| matched.declaration.name == "margin")
        );
        assert!(
            declarations
                .iter()
                .any(|matched| matched.declaration.name == "width")
        );
    }

    #[test]
    fn skips_non_css_style_types() {
        let document =
            parse_document("<style type='text/not-css'>p { color: red }</style><p>x</p>");
        let p = first_element_by_tag(&document, "p");
        let collected = collect_author_styles(&document);

        assert!(collected.errors.is_empty());
        assert!(collected.styles.declarations_for(p).is_empty());
    }
}
