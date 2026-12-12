//! Syntax checks for RegExp literals. The VM separately decides which
//! syntactically valid patterns it can execute. No matching takes place here.
use super::{JsError, Lexer, identifier_char};
use std::collections::HashSet;

#[derive(Default)]
struct Group {
    assertion: bool,
    // Alternative branches are mutually exclusive. Track all captures for
    // later references, but allow a name to recur in a disjoint alternative.
    branch: HashSet<String>,
    alternatives: HashSet<String>,
}

fn name(input: &mut Lexer<'_>, offset: usize) -> Result<String, JsError> {
    let mut name = String::new();
    while let Some(ch) = input.source[input.index..].chars().next() {
        input.index += ch.len_utf8();
        if ch == '>' && !name.is_empty() {
            return Ok(name);
        }
        let ch = if ch == '\\' && input.take(b'u') {
            input.unicode_escape(offset)?
        } else {
            ch
        };
        if !identifier_char(ch, name.is_empty()) {
            break;
        }
        name.push(ch);
    }
    Err(JsError::syntax(
        offset,
        "invalid named capture or reference",
    ))
}

fn modifiers(input: &mut Lexer<'_>) -> bool {
    let mut seen = 0;
    let mut subtract = false;
    loop {
        let flag = match input.bytes.get(input.index) {
            Some(b'i') => 1,
            Some(b'm') => 2,
            Some(b's') => 4,
            Some(b'-') if !subtract => {
                subtract = true;
                input.index += 1;
                continue;
            }
            Some(b':') if seen != 0 => return input.take(b':'),
            _ => return false,
        };
        if seen & flag != 0 {
            return false;
        }
        seen |= flag;
        input.index += 1;
    }
}

// Quantifier limits can have arbitrarily many decimal digits. Compare their
// significant strings instead of truncating to a machine integer.
fn range(text: &str, offset: usize) -> Result<Option<usize>, JsError> {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let n = digits(text);
    if n == 0 {
        return Ok(None);
    }
    let mut end = n;
    if let Some(after) = text[n..].strip_prefix(',') {
        let m = digits(after);
        end += 1 + m;
        if m > 0 && after[m..].starts_with('}') {
            let min = text[..n].trim_start_matches('0');
            let max = after[..m].trim_start_matches('0');
            if (min.len(), min) > (max.len(), max) {
                return Err(JsError::syntax(
                    offset,
                    "reversed regular expression quantifier",
                ));
            }
        }
    }
    Ok(text[end..].starts_with('}').then_some(end + 1))
}

pub(super) fn validate(pattern: &str, flags: &str, offset: usize) -> Result<(), JsError> {
    let unicode = flags.contains(['u', 'v']);
    let mut input = Lexer::new(pattern);
    let mut parents: Vec<Group> = Vec::new();
    let mut group = Group::default();
    let mut names = HashSet::new();
    let mut references = Vec::new();
    let mut identity_k = false;
    let mut atom = false;
    let mut class = false;
    while let Some(ch) = input.source[input.index..].chars().next() {
        let pos = offset + input.index;
        input.index += ch.len_utf8();
        if ch == '\\' {
            let Some(ch) = input.source[input.index..].chars().next() else {
                return Err(JsError::syntax(
                    pos,
                    "unterminated regular expression escape",
                ));
            };
            input.index += ch.len_utf8();
            if !class && ch == 'k' {
                if input.take(b'<') {
                    let start = input.index;
                    match name(&mut input, pos) {
                        Ok(n) => references.push(n),
                        Err(e) if unicode => return Err(e),
                        Err(_) => {
                            identity_k = true;
                            input.index = start;
                        }
                    }
                } else {
                    identity_k = true;
                }
            }
            // Braced escapes are a single atom, not a counted repetition.
            if unicode && ch == 'u' && input.bytes.get(input.index) == Some(&b'{') {
                input.braced_code_point(pos)?;
            } else if unicode && matches!(ch, 'p' | 'P') && input.take(b'{') {
                let Some(i) = input.source[input.index..].find('}') else {
                    return Err(JsError::syntax(pos, "unterminated Unicode property escape"));
                };
                input.index += i + 1;
            }
            atom = !matches!(ch, 'b' | 'B');
            continue;
        }
        if class {
            if ch == ']' {
                class = false;
                atom = true;
            }
            continue;
        }
        match ch {
            '[' => class = true,
            '(' => {
                let mut assertion = false;
                if input.take(b'?') && !input.take(b':') {
                    if input.take(b'=') || input.take(b'!') {
                        // Annex B permits quantified lookaheads outside u/v.
                        assertion = unicode;
                    } else if input.take(b'<') {
                        if input.take(b'=') || input.take(b'!') {
                            assertion = true;
                        } else {
                            let n = name(&mut input, pos)?;
                            if !names.insert(n.clone())
                                && (group.branch.contains(&n)
                                    || parents.iter().any(|g| g.branch.contains(&n)))
                            {
                                return Err(JsError::syntax(
                                    pos,
                                    "duplicate regular expression group",
                                ));
                            }
                            group.branch.insert(n);
                        }
                    } else if !modifiers(&mut input) {
                        return Err(JsError::syntax(pos, "invalid regular expression modifiers"));
                    }
                }
                parents.push(group);
                group = Group {
                    assertion,
                    ..Group::default()
                };
                atom = false;
            }
            ')' => {
                let Some(mut parent) = parents.pop() else {
                    return Err(JsError::syntax(
                        pos,
                        "unmatched regular expression parenthesis",
                    ));
                };
                atom = !group.assertion;
                parent.branch.extend(group.branch);
                parent.branch.extend(group.alternatives);
                group = parent;
            }
            '|' => {
                group.alternatives.extend(group.branch.drain());
                atom = false;
            }
            '^' | '$' => atom = false,
            '*' | '+' | '?' | '{' => {
                if ch == '{' {
                    if let Some(len) = range(&pattern[input.index..], pos)? {
                        input.index += len;
                    } else if !unicode {
                        atom = true;
                        continue;
                    } else {
                        return Err(JsError::syntax(
                            pos,
                            "invalid regular expression quantifier",
                        ));
                    }
                }
                if !atom {
                    return Err(JsError::syntax(
                        pos,
                        "regular expression has no quantifiable atom",
                    ));
                }
                input.take(b'?');
                atom = false;
            }
            '}' | ']' if unicode => {
                return Err(JsError::syntax(
                    pos,
                    "unescaped regular expression delimiter",
                ));
            }
            _ => atom = true,
        }
    }
    if !parents.is_empty() || class {
        return Err(JsError::syntax(
            offset,
            "unclosed regular expression group or class",
        ));
    }
    if (unicode || !names.is_empty())
        && (identity_k || references.iter().any(|n| !names.contains(n)))
    {
        return Err(JsError::syntax(
            offset,
            "invalid named regular expression reference",
        ));
    }
    Ok(())
}
