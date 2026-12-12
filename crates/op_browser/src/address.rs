//! Interpret explicit address-bar submissions only. Links and CLI paths never
//! go through the search provider. Typing alone performs no network I/O.
use std::fmt::Write;
use std::path::Path;

pub const HOME: &str = "data:text/html,%3Ctitle%3EOPBrowser%3C%2Ftitle%3E";
pub const BLANK: &str = "data:text/html,";
pub const NEW_TAB: &str = "Новая вкладка";

pub fn display(url: &str) -> &str {
    match url {
        HOME => "",
        BLANK => "about:blank",
        _ => url,
    }
}

pub fn title(url: &str) -> String {
    if url.is_empty() || url == HOME {
        return NEW_TAB.into();
    }
    if url == BLANK {
        return "Пустая страница".into();
    }
    if url.starts_with("data:") {
        return "Документ".into();
    }
    if let Some((_, rest)) = url.split_once("://") {
        return rest
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("")
            .trim_start_matches("www.")
            .to_owned();
    }
    url.rsplit(['/', '\\'])
        .next()
        .unwrap_or(url)
        .chars()
        .take(128)
        .collect()
}

fn search(query: &str) -> String {
    let mut url = String::from("https://html.duckduckgo.com/html/?q=");
    for b in query.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            url.push(char::from(b));
        } else {
            write!(url, "%{b:02X}").unwrap();
        }
    }
    url
}

pub fn submit(raw: &str) -> Result<String, &'static str> {
    let s = raw.trim();
    if s.is_empty() || s.chars().any(char::is_control) {
        return Err("Введите адрес или поисковый запрос");
    }
    if s.eq_ignore_ascii_case("about:home") || s.eq_ignore_ascii_case("about:newtab") {
        return Ok(HOME.into());
    }
    if s.eq_ignore_ascii_case("about:blank") {
        return Ok(BLANK.into());
    }
    if let Some(query) = s.strip_prefix('?').map(str::trim).filter(|q| !q.is_empty()) {
        return Ok(search(query));
    }
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("data:")
        || lower.starts_with("file:")
        || s.starts_with(['/', '\\'])
        || s.contains('\\')
        || s.starts_with("./")
        || s.starts_with("../")
        || s.as_bytes().get(1) == Some(&b':') && s.as_bytes().get(2) == Some(&b'/')
    {
        return Ok(s.into());
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Ok(s.replace(' ', "%20"));
    }
    // Never submit an unsupported scheme, malformed URL or a local path to search.
    let authority = s.split(['/', '?', '#']).next().unwrap_or("");
    let port = authority
        .rsplit_once(':')
        .filter(|(_, part)| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
    let host = port.map_or(authority, |(host, _)| host);
    let literal = host.starts_with('[') && host.ends_with(']');
    if !authority.contains(' ') && (authority.contains('@') || host.contains(':') && !literal)
        || s.contains("://")
    {
        return Err("Проверьте адрес. Доступны HTTP и HTTPS");
    }
    if !s.contains(' ')
        && (host.contains('.')
            || host.eq_ignore_ascii_case("localhost")
            || literal
            || port.is_some())
    {
        if (lower.ends_with(".html") || lower.ends_with(".htm")) && Path::new(s).is_file() {
            return Ok(s.into());
        }
        let scheme = if host.eq_ignore_ascii_case("localhost")
            || host == "[::1]"
            || host
                .parse::<std::net::Ipv4Addr>()
                .is_ok_and(|v| v.is_loopback())
        {
            "http"
        } else {
            "https"
        };
        return Ok(format!("{scheme}://{s}"));
    }
    if s.contains('/') && !authority.contains(char::is_whitespace)
        || lower.ends_with(".html")
        || lower.ends_with(".htm")
    {
        return Ok(s.into());
    }
    if s.contains('@') || s.contains(':') {
        return Err("Проверьте адрес или начните поисковый запрос со знака ?");
    }
    Ok(search(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_and_queries_are_distinct() {
        for (input, expected) in [
            (" example.org/docs?q=a+b ", "https://example.org/docs?q=a+b"),
            ("127.0.0.1:8080/a", "http://127.0.0.1:8080/a"),
            ("[::1]:8000", "http://[::1]:8000"),
            ("LocalHost:4000", "http://LocalHost:4000"),
            ("https://example.org/a b", "https://example.org/a%20b"),
            ("file:///C:/a.html", "file:///C:/a.html"),
            (r"C:\my files\a.html", r"C:\my files\a.html"),
            ("examples/forms/index.html", "examples/forms/index.html"),
            (
                "?a+b &я",
                "https://html.duckduckgo.com/html/?q=a%2Bb%20%26%D1%8F",
            ),
            (
                "hello world",
                "https://html.duckduckgo.com/html/?q=hello%20world",
            ),
        ] {
            assert_eq!(submit(input).unwrap(), expected);
        }
        for input in [
            "",
            "javascript:alert(1)",
            "ftp://server/private",
            "mailto:a@b",
            "user:pass@server",
            "foo\nbar",
        ] {
            assert!(submit(input).is_err(), "{input}");
        }
    }
}
