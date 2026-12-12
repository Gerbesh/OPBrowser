//! Bounded selector grammar for the DOM APIs. Parse selectors once per
//! query, preserving quoted attribute text across list and child separators.
use super::*;

pub(super) type Group<'a> = Vec<(Compound<'a>, bool)>;

pub(super) struct Compound<'a> {
    tag: Option<&'a str>,
    attributes: Vec<Attribute<'a>>,
}

struct Attribute<'a> {
    name: String,
    operator: Operator,
    expected: &'a str,
}

#[derive(Clone, Copy)]
enum Operator {
    Present,
    Equal,
    Word,
    Language,
    Prefix,
    Suffix,
    Contains,
}

impl Attribute<'_> {
    fn matches(&self, value: &str) -> bool {
        let expected = self.expected;
        match self.operator {
            Operator::Present => true,
            Operator::Equal => value == expected,
            Operator::Word => value
                .split_ascii_whitespace()
                .any(|token| token == expected),
            Operator::Language => {
                value == expected
                    || value
                        .strip_prefix(expected)
                        .is_some_and(|tail| tail.starts_with('-'))
            }
            Operator::Prefix => !expected.is_empty() && value.starts_with(expected),
            Operator::Suffix => !expected.is_empty() && value.ends_with(expected),
            Operator::Contains => !expected.is_empty() && value.contains(expected),
        }
    }
}

fn invalid() -> JsError {
    JsError::type_error("unsupported compound CSS selector")
}

fn take(input: &mut &str, prefix: &str) -> bool {
    if let Some(tail) = input.strip_prefix(prefix) {
        *input = tail;
        true
    } else {
        false
    }
}

fn ident<'a>(input: &mut &'a str) -> Result<&'a str, JsError> {
    let count = input
        .bytes()
        .take_while(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'-' | b'_'))
        .count();
    if count == 0 {
        return Err(invalid());
    }
    let (name, rest) = input.split_at(count);
    *input = rest;
    Ok(name)
}

fn attribute<'a>(input: &mut &'a str) -> Result<Attribute<'a>, JsError> {
    *input = input.trim_start();
    let name = ident(input)?.to_ascii_lowercase();
    *input = input.trim_start();
    if take(input, "]") {
        return Ok(Attribute {
            name,
            operator: Operator::Present,
            expected: "",
        });
    }
    let operator = [
        ("=", Operator::Equal),
        ("~=", Operator::Word),
        ("|=", Operator::Language),
        ("^=", Operator::Prefix),
        ("$=", Operator::Suffix),
        ("*=", Operator::Contains),
    ]
    .into_iter()
    .find(|(prefix, _)| take(input, prefix))
    .ok_or_else(invalid)?
    .1;
    *input = input.trim_start();
    let expected = if let Some(quote @ ('\'' | '"')) = input.chars().next() {
        let (value, rest) = input[1..].split_once(quote).ok_or_else(invalid)?;
        *input = rest;
        value
    } else {
        ident(input)?
    };
    *input = input.trim_start();
    if !take(input, "]") {
        return Err(invalid());
    }
    Ok(Attribute {
        name,
        operator,
        expected,
    })
}

fn compound<'a>(input: &mut &'a str) -> Result<Compound<'a>, JsError> {
    let tag = if take(input, "*") {
        Some("*")
    } else if input.starts_with(['#', '.', '[']) {
        None
    } else {
        Some(ident(input)?)
    };
    let mut attributes = Vec::new();
    loop {
        if take(input, "[") {
            attributes.push(attribute(input)?);
        } else {
            let (name, operator) = if take(input, "#") {
                ("id", Operator::Equal)
            } else if take(input, ".") {
                ("class", Operator::Word)
            } else {
                break;
            };
            attributes.push(Attribute {
                name: name.into(),
                operator,
                expected: ident(input)?,
            });
        }
    }
    Ok(Compound { tag, attributes })
}

pub(super) fn matches_chain<N: Copy + Eq>(
    node: N,
    root: N,
    sequence: &[(Compound<'_>, bool)],
    parent: impl Fn(N) -> Option<N>,
    matches: impl Fn(N, &Compound<'_>) -> bool,
) -> bool {
    let Some((last, _)) = sequence.last() else {
        return false;
    };
    if !matches(node, last) {
        return false;
    }
    let mut current = node;
    for part in (1..sequence.len()).rev() {
        let (wanted, _) = &sequence[part - 1];
        let direct = sequence[part].1;
        let mut ancestor = parent(current);
        let mut found = None;
        let mut checked = 0usize;
        while let Some(candidate) = ancestor {
            checked += 1;
            if checked > 256 {
                return false;
            }
            if matches(candidate, wanted) {
                found = Some(candidate);
                break;
            }
            if candidate == root || direct {
                break;
            }
            ancestor = parent(candidate);
        }
        let Some(match_node) = found else {
            return false;
        };
        current = match_node;
    }
    true
}

impl Compound<'_> {
    pub(super) fn matches(&self, tag: &str, attrs: Option<&HashMap<String, String>>) -> bool {
        if self
            .tag
            .is_some_and(|expected| expected != "*" && !tag.eq_ignore_ascii_case(expected))
        {
            return false;
        }
        self.attributes.iter().all(|test| {
            attrs
                .and_then(|attrs| attrs.get(&test.name))
                .is_some_and(|value| test.matches(value))
        })
    }
}

impl JsRuntime {
    pub(super) fn selector_groups(mut selector: &str) -> Result<Vec<Group<'_>>, JsError> {
        if selector.len() > 256 || !selector.is_ascii() || selector.contains('\\') {
            return Err(JsError::type_error("unsupported CSS selector"));
        }
        let mut groups = Vec::new();
        loop {
            if groups.len() >= 8 {
                return Err(JsError::execution_limit("selector groups exceeded"));
            }
            let mut sequence = Vec::new();
            let mut direct = false;
            loop {
                selector = selector.trim_start();
                if sequence.len() >= 16 {
                    return Err(invalid());
                }
                sequence.push((compound(&mut selector)?, direct));
                let rest = selector.trim_start();
                let separated = rest.len() < selector.len();
                selector = rest;
                if selector.is_empty() || selector.starts_with(',') {
                    break;
                }
                direct = take(&mut selector, ">");
                if !direct && !separated {
                    return Err(invalid());
                }
            }
            groups.push(sequence);
            if !take(&mut selector, ",") {
                break;
            }
        }
        Ok(groups)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn attribute_selectors_respect_operators_combinators_and_quoted_delimiters() {
        let mut vm = JsRuntime::new();
        vm.install_dom_snapshot([]).unwrap();
        vm.eval_script(
            r#"
             var root=document.createElement('main'), el=document.createElement('script');
             el.setAttribute('src','/assets/main.min.js');
             el.setAttribute('class','one two');
             el.setAttribute('lang','en-GB');
             el.setAttribute('data-msg','a,b > c');
             root.appendChild(el);
        "#,
        )
        .unwrap();
        for script in [
            r#"root.querySelector('script[src*="main.min.js"]')===el"#,
            r#"el.matches('[src^="/assets/"][src$=".js"]')"#,
            "el.matches('[CLASS~=two][lang|=en]') && !el.matches('[class~=tw]')",
            r#"el.closest('main > script[data-msg = "a,b > c"]')===el"#,
            "root.querySelectorAll('p, *[src].one').length===1",
            r#"!el.matches('[src*=""]') && !el.matches('[missing=""]')"#,
        ] {
            assert_eq!(
                vm.eval_script(script).unwrap(),
                JsValue::Boolean(true),
                "{script}"
            );
        }
        for selector in [
            "[",
            "[]",
            "[src=]",
            "[src*=abc",
            "[]]",
            "div>",
            ":unknown()",
            "a,,b",
            "[x='",
        ] {
            assert!(JsRuntime::selector_groups(selector).is_err(), "{selector}");
        }
    }
}
