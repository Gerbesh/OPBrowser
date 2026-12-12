//! Adapt the linear matcher to UTF-8 byte ranges. VM callers convert the
//! reported positions to and from JS UTF-16 indices at the API boundary.
use super::*;

pub(super) struct Pattern {
    pub(super) regex: regex::Regex,
    pub(super) trailing_class: bool,
}

// A terminal class assertion can be matched with one extra capture. It must
// be last on the branch and outside capturing groups, so that trimming that
// capture leaves all earlier groups and alternatives intact.
pub(super) fn trailing_class(rest: &str) -> Option<usize> {
    let class = rest.strip_prefix("?=[")?;
    let mut escaped = false;
    for (i, c) in class.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if c == '[' {
            return None;
        }
        if c == ']' {
            let end = 3 + i + 1;
            let tail = rest[end..].strip_prefix(')')?;
            let tail = tail.strip_prefix("|$").unwrap_or(tail);
            if tail.bytes().all(|b| b == b')') {
                return Some(end + 1);
            }
            break;
        }
    }
    None
}

pub(super) struct Hit<'a> {
    pub start: usize,
    pub end: usize,
    parts: Vec<Option<&'a str>>,
}

impl Hit<'_> {
    pub fn values(&self) -> Vec<JsValue> {
        self.parts
            .iter()
            .map(|s| s.map_or(JsValue::Undefined, |s| JsValue::String(s.into())))
            .collect()
    }
    // Substitute JS tokens without exposing the internal lookahead capture.
    fn replace(&self, input: &str, replacement: &str, out: &mut String) -> Result<(), JsError> {
        let mut chars = replacement.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '$' {
                let next = chars.peek().copied();
                let mut skip = 1;
                let item = match next {
                    Some('$') => Some("$"),
                    Some('&') => self.parts[0],
                    Some('\u{60}') => Some(&input[..self.start]),
                    Some('\'') => Some(&input[self.end..]),
                    Some(d @ '0'..='9') => {
                        let mut n = d as usize - '0' as usize;
                        if let Some(b) = chars.clone().nth(1).and_then(|c| c.to_digit(10)) {
                            let pair = n * 10 + b as usize;
                            if pair < self.parts.len() {
                                n = pair;
                                skip = 2;
                            }
                        }
                        if n > 0 && n < self.parts.len() {
                            Some(self.parts[n].unwrap_or(""))
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some(s) = item {
                    chars.nth(skip - 1);
                    out.push_str(s);
                } else {
                    out.push(c);
                }
            } else {
                out.push(c);
            }
            if out.len() > 65536 {
                return Err(JsError::execution_limit(
                    "String.replace output limit exceeded",
                ));
            }
        }
        Ok(())
    }
}

impl Pattern {
    pub fn at<'a>(&self, input: &'a str, start: usize) -> Option<Hit<'a>> {
        let caps = self.regex.captures_at(input, start)?;
        let m = caps.get(0)?;
        let count = caps.len() - usize::from(self.trailing_class);
        let end = if self.trailing_class {
            caps.get(count).map_or(m.end(), |last| last.start())
        } else {
            m.end()
        };
        let mut parts = vec![Some(&input[m.start()..end])];
        parts.extend(
            caps.iter()
                .take(count.min(32))
                .skip(1)
                .map(|p| p.map(|m| m.as_str())),
        );
        Some(Hit {
            start: m.start(),
            end,
            parts,
        })
    }

    pub fn strings(
        &self,
        op: BuiltinFunction,
        input: &str,
        global: bool,
        replacement: &str,
    ) -> Result<Vec<JsValue>, JsError> {
        let mut values = Vec::new();
        let mut out = String::new();
        let mut pos = 0;
        let mut written = 0;
        let mut count = 0;
        let split = op == BuiltinFunction::StringSplit;
        let replace = op == BuiltinFunction::StringReplace;
        while let Some(hit) = self.at(input, pos) {
            count += 1;
            if count > if replace { 4096 } else { 256 } {
                return Err(JsError::execution_limit(
                    "String RegExp result budget exceeded",
                ));
            }
            let empty = hit.start == hit.end;
            if split {
                if empty && hit.end == input.len() {
                    if input.is_empty() {
                        return Ok(vec![]);
                    }
                    break;
                }
                if !empty || hit.start != written {
                    values.push(JsValue::String(input[written..hit.start].into()));
                    values.extend(hit.values().into_iter().skip(1));
                    if values.len() >= 256 {
                        return Err(JsError::execution_limit(
                            "String.split result budget exceeded",
                        ));
                    }
                    written = hit.end;
                }
            } else if replace {
                out.push_str(&input[written..hit.start]);
                hit.replace(input, replacement, &mut out)?;
                written = hit.end;
                if !global {
                    break;
                }
            } else if global {
                values.push(JsValue::String(input[hit.start..hit.end].into()));
            } else {
                return Ok(hit.values());
            }
            pos = hit.end;
            if empty {
                let Some(c) = input[pos..].chars().next() else {
                    break;
                };
                pos += c.len_utf8();
            }
        }
        if split {
            values.push(JsValue::String(input[written..].into()));
        }
        if replace {
            out.push_str(&input[written..]);
            if out.len() > 65536 {
                return Err(JsError::execution_limit(
                    "String.replace output limit exceeded",
                ));
            }
            values.push(JsValue::String(out));
        }
        Ok(values)
    }
}
