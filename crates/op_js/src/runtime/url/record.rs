//! Passive URL records for script values. Navigation and fetching still go
//! through the host's own origin and resource policy.
use super::*;
use std::fmt::Write;
use std::net::Ipv6Addr;

pub(super) fn encode(value: &str, form: bool, extra: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if form && b == b' ' {
            out.push('+');
        } else if if form {
            b.is_ascii_alphanumeric() || b"*-._".contains(&b)
        } else {
            b.is_ascii_graphic() && !extra.contains(char::from(b))
        } {
            out.push(char::from(b));
        } else {
            write!(out, "%{b:02X}").unwrap();
        }
    }
    out
}

pub(super) fn decode(value: &str, form: bool) -> String {
    let mut bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    while let Some((&ch, rest)) = bytes.split_first() {
        if ch == b'%'
            && rest.len() >= 2
            && let Some(a) = char::from(rest[0]).to_digit(16)
            && let Some(b) = char::from(rest[1]).to_digit(16)
        {
            out.push((a * 16 + b) as u8);
            bytes = &rest[2..];
        } else {
            out.push(if form && ch == b'+' { b' ' } else { ch });
            bytes = rest;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn scheme(text: &str) -> Option<&str> {
    let (scheme, _) = text.split_once(':')?;
    (scheme.as_bytes().first()?.is_ascii_alphabetic()
        && scheme
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"+.-".contains(&c)))
    .then_some(scheme)
}

fn default_port(protocol: &str) -> Option<u16> {
    match protocol {
        "https" | "wss" => Some(443),
        "http" | "ws" => Some(80),
        "ftp" => Some(21),
        _ => None,
    }
}

fn port(value: &str, protocol: &str) -> Option<String> {
    if value.is_empty() {
        return Some(String::new());
    }
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = value.parse::<u16>().ok()?;
    Some(if default_port(protocol) == Some(number) {
        String::new()
    } else {
        number.to_string()
    })
}

fn parse_host(host: &str, protocol: &str) -> Option<(String, Option<String>)> {
    let (host, tail) = if host.starts_with('[') {
        let (addr, rest) = host.strip_prefix('[')?.split_once(']')?;
        (format!("[{}]", addr.parse::<Ipv6Addr>().ok()?), rest)
    } else {
        let end = host.find(':').unwrap_or(host.len());
        let domain = decode(&host[..end], false);
        if domain
            .bytes()
            .any(|b| !b.is_ascii_graphic() || b"#%/:<>?@[\\]^|".contains(&b))
        {
            return None;
        }
        (domain.to_ascii_lowercase(), &host[end..])
    };
    if host.is_empty() && (default_port(protocol).is_some() || !tail.is_empty()) {
        return None;
    }
    let port = if tail.is_empty() {
        None
    } else {
        Some(port(tail.strip_prefix(':')?, protocol)?)
    };
    Some((host, port))
}

fn path(text: &str) -> String {
    let mut segments = Vec::new();
    let mut parts = text.strip_prefix('/').unwrap_or(text).split('/').peekable();
    while let Some(segment) = parts.next() {
        let single = segment == "." || segment.eq_ignore_ascii_case("%2e");
        let double = ["..", "%2e.", ".%2e", "%2e%2e"]
            .iter()
            .any(|s| segment.eq_ignore_ascii_case(s));
        if double {
            segments.pop();
        }
        if !single && !double {
            segments.push(segment);
        } else if parts.peek().is_none() {
            segments.push("");
        }
    }
    format!("/{}", encode(&segments.join("/"), false, "\"<>?#\x60{}"))
}

#[derive(Clone, Default)]
pub(super) struct Record {
    protocol: String,
    username: String,
    password: String,
    hostname: Option<String>,
    port: String,
    pathname: String,
    pub query: Option<String>,
    fragment: Option<String>,
    opaque: bool,
}

impl Record {
    pub fn parse(text: &str, base: Option<Self>) -> Option<Self> {
        let clean = text
            .trim_matches(|c: char| c <= ' ')
            .replace(['\r', '\n', '\t'], "");
        let (rest, fragment) = clean
            .split_once('#')
            .map_or((clean.as_str(), None), |(s, f)| {
                (s, Some(encode(f, false, "\"<>\x60")))
            });
        let (rest, query) = rest
            .split_once('?')
            .map_or((rest, None), |(s, q)| (s, Some(q)));
        let explicit = scheme(rest);
        let (mut value, rest) = if let Some(s) = explicit {
            (
                Self {
                    protocol: s.to_ascii_lowercase(),
                    ..Default::default()
                },
                &rest[s.len() + 1..],
            )
        } else {
            (base?, rest)
        };
        let special = default_port(&value.protocol).is_some();
        let rest = if special {
            rest.replace('\\', "/")
        } else {
            rest.to_owned()
        };
        if value.opaque && (!rest.is_empty() || query.is_some() || fragment.is_none()) {
            return None;
        }
        if explicit.is_some() || !rest.is_empty() || query.is_some() {
            value.query = query.map(|q| encode(q, false, if special { "\"#<>'" } else { "\"#<>" }));
        }
        value.fragment = fragment;
        if let Some(authority) = rest.strip_prefix("//") {
            let end = authority.find('/').unwrap_or(authority.len());
            let (authority, tail) = authority.split_at(end);
            value.username.clear();
            value.password.clear();
            let host = if let Some((credentials, host)) = authority.rsplit_once('@') {
                let (user, pass) = credentials.split_once(':').unwrap_or((credentials, ""));
                value.username = encode(user, false, "/:;=@[\\]^|");
                value.password = encode(pass, false, "/:;=@[\\]^|");
                if host.is_empty() {
                    return None;
                }
                host
            } else {
                authority
            };
            let (host, port) = parse_host(host, &value.protocol)?;
            value.hostname = Some(host);
            value.port = port.unwrap_or_default();
            value.pathname = if !special && tail.is_empty() {
                String::new()
            } else {
                path(tail)
            };
        } else if explicit.is_some() && special {
            return None;
        } else if rest.starts_with('/') {
            value.pathname = path(&rest);
        } else if explicit.is_some() {
            value.opaque = true;
            value.pathname = encode(&rest, false, "");
        } else if !rest.is_empty() {
            let dir = value.pathname.rsplit_once('/').map_or("", |(dir, _)| dir);
            value.pathname = path(&format!("{dir}/{rest}"));
        }
        Some(value)
    }

    fn host(&self) -> String {
        let mut host = self.hostname.clone().unwrap_or_default();
        if !self.port.is_empty() {
            host.push(':');
            host.push_str(&self.port);
        }
        host
    }

    pub fn href(&self) -> String {
        let mut out = format!("{}:", self.protocol);
        if self.hostname.is_some() {
            out.push_str("//");
            if !self.username.is_empty() || !self.password.is_empty() {
                out.push_str(&self.username);
                if !self.password.is_empty() {
                    out.push(':');
                    out.push_str(&self.password);
                }
                out.push('@');
            }
            out.push_str(&self.host());
        }
        out.push_str(&self.pathname);
        if let Some(query) = &self.query {
            out.push('?');
            out.push_str(query);
        }
        if let Some(fragment) = &self.fragment {
            out.push('#');
            out.push_str(fragment);
        }
        out
    }

    pub fn properties(&self) -> [(&'static str, String); 11] {
        let suffix = |delimiter: char, part: &Option<String>| {
            part.as_ref()
                .filter(|s| !s.is_empty())
                .map_or_else(String::new, |s| format!("{delimiter}{s}"))
        };
        let origin = if default_port(&self.protocol).is_some() {
            format!("{}://{}", self.protocol, self.host())
        } else {
            "null".into()
        };
        [
            ("href", self.href()),
            ("protocol", format!("{}:", self.protocol)),
            ("origin", origin),
            ("username", self.username.clone()),
            ("password", self.password.clone()),
            ("host", self.host()),
            ("hostname", self.hostname.clone().unwrap_or_default()),
            ("port", self.port.clone()),
            ("pathname", self.pathname.clone()),
            ("search", suffix('?', &self.query)),
            ("hash", suffix('#', &self.fragment)),
        ]
    }

    pub fn set(&mut self, key: &str, text: &str) -> Result<(), JsError> {
        match key {
            "href" => *self = Self::parse(text, None).ok_or_else(invalid)?,
            "pathname" if !self.opaque => self.pathname = path(text),
            "search" => {
                self.query = (!text.is_empty()).then(|| {
                    encode(
                        text.strip_prefix('?').unwrap_or(text),
                        false,
                        if default_port(&self.protocol).is_some() {
                            "\"#<>'"
                        } else {
                            "\"#<>"
                        },
                    )
                })
            }
            "hash" => {
                self.fragment = (!text.is_empty())
                    .then(|| encode(text.strip_prefix('#').unwrap_or(text), false, "\"<>\x60"))
            }
            "username" | "password" if self.hostname.as_ref().is_some_and(|s| !s.is_empty()) => {
                let encoded = encode(text, false, "/:;=@[\\]^|?#");
                if key == "username" {
                    self.username = encoded;
                } else {
                    self.password = encoded;
                }
            }
            "port" if self.hostname.is_some() => {
                if let Some(port) = port(text, &self.protocol) {
                    self.port = port;
                }
            }
            "host" | "hostname" if !self.opaque => {
                if let Some((host, port)) = parse_host(text, &self.protocol) {
                    if key == "hostname" && port.is_some() {
                        return Ok(());
                    }
                    self.hostname = Some(host);
                    if let Some(port) = port {
                        self.port = port;
                    }
                }
            }
            "protocol" => {
                let new = format!("{}:", text.trim_end_matches(':').to_ascii_lowercase());
                if let Some(protocol) = scheme(&new)
                    && default_port(protocol).is_some() == default_port(&self.protocol).is_some()
                {
                    self.protocol = protocol.to_owned();
                    self.port = port(&self.port, &self.protocol).unwrap_or_default();
                }
            }
            _ => {}
        }
        Ok(())
    }
}
