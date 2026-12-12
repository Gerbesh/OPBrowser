//! Document source loading, URL networking, cache, cookies and request filtering.
//!
//! Local/data loading and bounded HTTP(S) document requests via Windows WinHTTP.

mod encoding;
mod http;
pub use http::same_origin;
mod images;
mod links;
mod request_filter;
mod scripts;
mod stylesheets;
pub use images::resolve_image_source;
pub use links::resolve_link;
pub use request_filter::{
    FilterImportReport, FilterStats, RequestDecision, RequestFilter, ResourceType,
};
pub use scripts::resolve_script_source;
pub use stylesheets::resolve_stylesheet_source;

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Byte budget for application/x-www-form-urlencoded data after encoding.
pub const MAX_FORM_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceKind {
    File,
    DataUrl,
    Http,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedDocument {
    pub address: String,
    pub mime_type: String,
    pub text: String,
    pub source_kind: SourceKind,
    pub http_timing: Option<HttpResponseTiming>,
}

/// Monotonic observations for the final successful HTTP document response.
/// Header availability is later than the arrival of the first wire byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HttpResponseTiming {
    /// Negotiated version on the final response, independent of offered flags.
    pub protocol: HttpProtocol,
    pub headers_received: Instant,
    pub body_finished: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpProtocol {
    Unknown,
    Http1,
    Http2,
    Http3,
}

impl HttpProtocol {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Http1 => "http/1.x",
            Self::Http2 => "h2",
            Self::Http3 => "h3",
        }
    }
}

/// Bounded basic HTTP response for the first fetch() implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedTextResponse {
    pub address: String,
    pub text: String,
    pub status: u32,
    pub status_text: String,
    /// Lowercase names and UTF-8 values, with Set-Cookie deliberately omitted.
    pub headers: Vec<(String, String)>,
    pub redirected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedStylesheet {
    pub address: String,
    pub mime_type: String,
    pub text: String,
    pub source_kind: SourceKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    EmptySource,
    UnsupportedScheme(String),
    InvalidFileUrl(String),
    InvalidDataUrl(String),
    UnsupportedDataMime(String),
    Io { path: PathBuf, message: String },
    InvalidUtf8 { source: String },
    InvalidEncoding { source: String, encoding: String },
    InvalidHttpUrl(String),
    Network(String),
    HttpStatus(u32),
    UnsupportedContentType(String),
    UnsupportedCharset(String),
    DocumentTooLarge,
    FormTooLarge,
    ImageTooLarge,
    StylesheetTooLarge,
    ScriptTooLarge,
    InvalidLink(String),
    BlockedRequest { url: String, rule: String },
}

impl fmt::Display for LoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySource => write!(formatter, "document source is empty"),
            Self::UnsupportedScheme(scheme) => {
                write!(formatter, "unsupported source scheme: {scheme}")
            }
            Self::InvalidFileUrl(value) => write!(formatter, "invalid file URL: {value}"),
            Self::InvalidDataUrl(message) => write!(formatter, "invalid data URL: {message}"),
            Self::UnsupportedDataMime(mime) => {
                write!(formatter, "unsupported data URL media type: {mime}")
            }
            Self::Io { path, message } => {
                write!(formatter, "failed to read {}: {message}", path.display())
            }
            Self::InvalidUtf8 { source } => {
                write!(formatter, "{source} is not valid UTF-8")
            }
            Self::InvalidEncoding { source, encoding } => {
                write!(formatter, "{source} is not valid {encoding}")
            }
            Self::InvalidHttpUrl(message) => write!(formatter, "invalid HTTP URL: {message}"),
            Self::Network(message) => write!(formatter, "network request failed: {message}"),
            Self::HttpStatus(status) => write!(formatter, "server returned HTTP {status}"),
            Self::UnsupportedContentType(mime) => {
                write!(formatter, "unsupported content type: {mime}")
            }
            Self::UnsupportedCharset(charset) => {
                write!(formatter, "unsupported charset: {charset}")
            }
            Self::DocumentTooLarge => write!(formatter, "document exceeds the 2 MiB limit"),
            Self::FormTooLarge => write!(formatter, "encoded form exceeds the 64 KiB limit"),
            Self::ImageTooLarge => write!(formatter, "image exceeds the byte budget"),
            Self::StylesheetTooLarge => write!(formatter, "stylesheet exceeds the byte budget"),
            Self::ScriptTooLarge => write!(formatter, "script exceeds the byte budget"),
            Self::InvalidLink(message) => write!(formatter, "cannot open link: {message}"),
            Self::BlockedRequest { url, rule } => {
                write!(
                    formatter,
                    "request blocked by content filter: {url} ({rule})"
                )
            }
        }
    }
}

impl std::error::Error for LoadError {}

#[derive(Debug, Default, Clone)]
pub struct NetworkContext {
    request_filter: RequestFilter,
}

impl NetworkContext {
    pub fn request_filter(&self) -> &RequestFilter {
        &self.request_filter
    }

    pub fn request_filter_mut(&mut self) -> &mut RequestFilter {
        &mut self.request_filter
    }

    pub fn load_image(&self, source: &str, byte_limit: usize) -> Result<Vec<u8>, LoadError> {
        self.load_image_for_page(source, None, byte_limit)
    }

    pub fn load_image_for_page(
        &self,
        source: &str,
        top_level_url: Option<&str>,
        byte_limit: usize,
    ) -> Result<Vec<u8>, LoadError> {
        self.enforce_filter(source, ResourceType::Image, top_level_url)?;
        images::load(source, byte_limit)
    }

    pub fn load_script_for_page(
        &self,
        source: &str,
        top_level_url: &str,
        byte_limit: usize,
    ) -> Result<String, LoadError> {
        scripts::enforce_same_origin(top_level_url, source)?;
        self.enforce_filter(source, ResourceType::Script, Some(top_level_url))?;
        scripts::load(source, top_level_url, byte_limit)
    }

    /// Load a resolved module URL, returning the base for its imports and its
    /// UTF-8 source. Apply the page's script policy before every redirect hop.
    pub fn load_module_for_page(
        &self,
        source: &str,
        top_level_url: &str,
        byte_limit: usize,
    ) -> Result<(String, String), LoadError> {
        let check = |url: &str| {
            scripts::enforce_same_origin(top_level_url, url)?;
            self.enforce_filter(url, ResourceType::Script, Some(top_level_url))
        };
        check(source)?;
        scripts::load_module(source, byte_limit, check)
    }

    /// Preserve the M4.11 callback API: HTTP errors still use its error arm.
    pub fn load_text_for_page(
        &self,
        source: &str,
        top_level_url: &str,
        byte_limit: usize,
    ) -> Result<String, LoadError> {
        let response = self.load_text_response_for_page(source, top_level_url, byte_limit)?;
        if !(200..300).contains(&response.status) {
            return Err(LoadError::HttpStatus(response.status));
        }
        Ok(response.text)
    }

    /// Fetch-oriented GET transport. HTTP 4xx/5xx are valid response objects;
    /// only transport, policy, decoding and byte-budget failures return Err.
    pub fn load_text_response_for_page(
        &self,
        source: &str,
        top_level_url: &str,
        byte_limit: usize,
    ) -> Result<LoadedTextResponse, LoadError> {
        self.load_text_response_for_page_with_options(source, top_level_url, byte_limit, &[], false)
    }

    /// Only vetted headers can be supplied by the JS Request subset.
    pub fn load_text_response_for_page_with_options(
        &self,
        source: &str,
        top_level_url: &str,
        byte_limit: usize,
        headers: &[(String, String)],
        reject_redirect: bool,
    ) -> Result<LoadedTextResponse, LoadError> {
        if headers.len() > 32
            || headers
                .iter()
                .map(|(n, v)| n.len() + v.len())
                .sum::<usize>()
                > 8192
            || headers.iter().any(|(name, value)| {
                !(matches!(
                    name.as_str(),
                    "accept" | "accept-language" | "if-none-match" | "if-modified-since"
                ) || name.starts_with("x-"))
                    || name.is_empty()
                    || !name
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                    || !value.bytes().all(|b| (32..=126).contains(&b))
            })
        {
            return Err(LoadError::InvalidLink("unsafe request headers".into()));
        }
        scripts::enforce_same_origin(top_level_url, source)?;
        self.enforce_filter(source, ResourceType::Other, Some(top_level_url))?;
        if source.starts_with("http://") || source.starts_with("https://") {
            let response = http::load_text_with_options(
                source,
                byte_limit.min(64 * 1024),
                headers,
                reject_redirect,
            )?;
            scripts::enforce_same_origin(top_level_url, &response.address)?;
            Ok(response)
        } else {
            if !headers.is_empty() {
                return Err(LoadError::InvalidLink(
                    "request headers unavailable for local files".into(),
                ));
            }
            let text = scripts::load(source, top_level_url, byte_limit.min(64 * 1024))?;
            Ok(LoadedTextResponse {
                address: source.to_owned(),
                text,
                status: 200,
                status_text: "OK".into(),
                headers: Vec::new(),
                redirected: false,
            })
        }
    }

    /// One explicit same-origin URL-encoded POST. Never forward a form on redirect.
    pub fn submit_form(
        &self,
        document: &str,
        source: &str,
        body: &str,
    ) -> Result<LoadedDocument, LoadError> {
        if !same_origin(document, source) {
            return Err(LoadError::Network(
                "form requires the original HTTP origin".into(),
            ));
        }
        if body.len() > MAX_FORM_BYTES {
            return Err(LoadError::FormTooLarge);
        }
        self.enforce_filter(source, ResourceType::Document, Some(document))?;
        http::load_document(source, Some(body.as_bytes()))
    }

    pub fn load_document(&self, source: &str) -> Result<LoadedDocument, LoadError> {
        self.enforce_filter(source, ResourceType::Document, Some(source))?;
        load_document(source)
    }

    pub fn load_stylesheet(
        &self,
        source: &str,
        byte_limit: usize,
    ) -> Result<LoadedStylesheet, LoadError> {
        self.load_stylesheet_for_page(source, None, byte_limit)
    }

    pub fn load_stylesheet_for_page(
        &self,
        source: &str,
        top_level_url: Option<&str>,
        byte_limit: usize,
    ) -> Result<LoadedStylesheet, LoadError> {
        self.enforce_filter(source, ResourceType::Stylesheet, top_level_url)?;
        stylesheets::load(source, byte_limit)
    }

    fn enforce_filter(
        &self,
        source: &str,
        resource_type: ResourceType,
        top_level_url: Option<&str>,
    ) -> Result<(), LoadError> {
        match self
            .request_filter
            .check(source, resource_type, top_level_url)
        {
            RequestDecision::Allow => Ok(()),
            RequestDecision::Block { rule } => Err(LoadError::BlockedRequest {
                url: source.to_owned(),
                rule,
            }),
        }
    }
}

pub fn load_document(source: &str) -> Result<LoadedDocument, LoadError> {
    let source = source.trim();
    if source.is_empty() {
        return Err(LoadError::EmptySource);
    }

    if source
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:"))
    {
        return load_data_url(source);
    }

    if source
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file:"))
    {
        return load_file_url(source);
    }

    if looks_like_windows_path(source) || !has_uri_scheme(source) {
        return load_file_path(PathBuf::from(source));
    }

    if source.split_once(':').is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    }) {
        return http::load(source);
    }

    let scheme = source
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase())
        .unwrap_or_else(|| source.to_ascii_lowercase());

    Err(LoadError::UnsupportedScheme(scheme))
}

fn load_file_url(source: &str) -> Result<LoadedDocument, LoadError> {
    load_file_path(file_url_path(source)?)
}

fn file_url_path(source: &str) -> Result<PathBuf, LoadError> {
    let rest = &source[5..];

    let path_text = if let Some(without_slashes) = rest.strip_prefix("//") {
        if without_slashes
            .get(..10)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("localhost/"))
        {
            &without_slashes[10..]
        } else if without_slashes.starts_with('/') {
            without_slashes
        } else {
            return Err(LoadError::InvalidFileUrl(source.to_owned()));
        }
    } else {
        rest
    };

    let decoded = percent_decode(path_text)
        .map_err(|message| LoadError::InvalidFileUrl(format!("{source}: {message}")))?;

    let normalized = normalize_windows_file_url_path(&decoded);
    Ok(PathBuf::from(normalized))
}

fn load_file_path(path: PathBuf) -> Result<LoadedDocument, LoadError> {
    let bytes = fs::read(&path).map_err(|error| LoadError::Io {
        path: path.clone(),
        message: error.to_string(),
    })?;

    let text = encoding::decode_html(&bytes, None, &path.display().to_string())?;

    let address = path
        .canonicalize()
        .unwrap_or_else(|_| path.clone())
        .display()
        .to_string();

    Ok(LoadedDocument {
        address,
        mime_type: mime_for_path(&path).to_owned(),
        text,
        source_kind: SourceKind::File,
        http_timing: None,
    })
}

fn load_data_url(source: &str) -> Result<LoadedDocument, LoadError> {
    let data = &source[5..];
    let (metadata, payload) = data
        .split_once(',')
        .ok_or_else(|| LoadError::InvalidDataUrl("missing comma separator".into()))?;

    let mut parts = metadata.split(';');
    let media_type = parts.next().unwrap_or_default();
    let media_type = if media_type.is_empty() {
        "text/plain"
    } else {
        media_type
    };

    if !media_type.eq_ignore_ascii_case("text/html") {
        return Err(LoadError::UnsupportedDataMime(media_type.to_owned()));
    }

    let mut base64 = false;
    let mut charset = None;
    for parameter in parts {
        if parameter.eq_ignore_ascii_case("base64") {
            base64 = true;
        } else if let Some((name, value)) = parameter.split_once('=')
            && name.trim().eq_ignore_ascii_case("charset")
        {
            if charset.is_none() {
                charset = Some(value.trim().trim_matches(['\'', '"']));
            }
        } else {
            return Err(LoadError::InvalidDataUrl(format!(
                "unsupported parameter: {parameter}"
            )));
        }
    }

    let decoded_bytes = if base64 {
        decode_base64(payload)?
    } else {
        percent_decode_bytes(payload)
            .map_err(|message| LoadError::InvalidDataUrl(message.to_owned()))?
    };

    let text = encoding::decode_html(&decoded_bytes, charset, "data URL payload")?;

    Ok(LoadedDocument {
        address: "data:text/html".into(),
        mime_type: "text/html".into(),
        text,
        source_kind: SourceKind::DataUrl,
        http_timing: None,
    })
}

fn mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("html" | "htm") => "text/html",
        Some("txt") => "text/plain",
        _ => "application/octet-stream",
    }
}

fn looks_like_windows_path(source: &str) -> bool {
    let bytes = source.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
}

fn has_uri_scheme(source: &str) -> bool {
    let Some((scheme, _)) = source.split_once(':') else {
        return false;
    };

    !scheme.is_empty()
        && scheme.bytes().enumerate().all(|(index, byte)| {
            byte.is_ascii_alphabetic()
                || (index > 0 && (byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'.')))
        })
}

fn normalize_windows_file_url_path(path: &str) -> &str {
    if path.len() >= 3
        && path.starts_with('/')
        && path.as_bytes()[1].is_ascii_alphabetic()
        && path.as_bytes()[2] == b':'
    {
        &path[1..]
    } else {
        path
    }
}

fn percent_decode(value: &str) -> Result<String, &'static str> {
    let bytes = percent_decode_bytes(value)?;
    String::from_utf8(bytes).map_err(|_| "percent-decoded value is not UTF-8")
}

fn percent_decode_bytes(value: &str) -> Result<Vec<u8>, &'static str> {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] != b'%' {
            output.push(bytes[index]);
            index += 1;
            continue;
        }

        if index + 2 >= bytes.len() {
            return Err("truncated percent escape");
        }

        let high = hex_value(bytes[index + 1]).ok_or("invalid percent escape")?;
        let low = hex_value(bytes[index + 2]).ok_or("invalid percent escape")?;
        output.push((high << 4) | low);
        index += 3;
    }

    Ok(output)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn decode_base64(value: &str) -> Result<Vec<u8>, LoadError> {
    let filtered: Vec<u8> = value
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();

    if !filtered.len().is_multiple_of(4) {
        return Err(LoadError::InvalidDataUrl(
            "base64 payload length is not divisible by four".into(),
        ));
    }

    let mut output = Vec::with_capacity(filtered.len() / 4 * 3);

    let (chunks, remainder) = filtered.as_chunks::<4>();
    debug_assert!(remainder.is_empty());
    for chunk in chunks {
        let a = base64_value(chunk[0]).ok_or_else(invalid_base64)?;
        let b = base64_value(chunk[1]).ok_or_else(invalid_base64)?;
        let c_padding = chunk[2] == b'=';
        let d_padding = chunk[3] == b'=';

        if c_padding && !d_padding {
            return Err(invalid_base64());
        }

        let c = if c_padding {
            0
        } else {
            base64_value(chunk[2]).ok_or_else(invalid_base64)?
        };
        let d = if d_padding {
            0
        } else {
            base64_value(chunk[3]).ok_or_else(invalid_base64)?
        };

        output.push((a << 2) | (b >> 4));

        if !c_padding {
            output.push((b << 4) | (c >> 2));
        }

        if !d_padding {
            output.push((c << 6) | d);
        }
    }

    Ok(output)
}

fn invalid_base64() -> LoadError {
    LoadError::InvalidDataUrl("invalid base64 payload".into())
}

fn base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn loads_percent_encoded_html_data_url() {
        let loaded =
            load_document("data:text/html;charset=utf-8,%3Ch1%3EOPBrowser%3C%2Fh1%3E").unwrap();

        assert_eq!(loaded.source_kind, SourceKind::DataUrl);
        assert_eq!(loaded.http_timing, None);
        assert_eq!(loaded.mime_type, "text/html");
        assert_eq!(loaded.text, "<h1>OPBrowser</h1>");
    }

    #[test]
    fn loads_windows1251_data_payload() {
        let loaded = load_document(
            "data:text/html;charset=windows-1251,%3Ch1%3E%CF%F0%E8%E2%E5%F2%3C%2Fh1%3E",
        )
        .unwrap();
        assert_eq!(loaded.text, "<h1>Привет</h1>");
    }

    #[test]
    fn loads_base64_html_data_url() {
        let loaded = load_document("data:text/html;base64,PGgxPk9QQnJvd3NlcjwvaDE+").unwrap();

        assert_eq!(loaded.text, "<h1>OPBrowser</h1>");
    }

    #[test]
    fn rejects_unsupported_schemes() {
        assert_eq!(
            load_document("ftp://example.com").unwrap_err(),
            LoadError::UnsupportedScheme("ftp".into())
        );
    }

    #[test]
    fn loads_utf8_file_and_strips_bom() {
        let path = std::env::temp_dir().join(format!(
            "opbrowser-source-loader-{}.html",
            std::process::id()
        ));

        {
            let mut file = fs::File::create(&path).unwrap();
            file.write_all(&[0xEF, 0xBB, 0xBF]).unwrap();
            file.write_all(b"<p>local file</p>").unwrap();
        }

        let loaded = load_document(path.to_str().unwrap()).unwrap();
        fs::remove_file(&path).unwrap();

        assert_eq!(loaded.source_kind, SourceKind::File);
        assert_eq!(loaded.http_timing, None);
        assert_eq!(loaded.mime_type, "text/html");
        assert_eq!(loaded.text, "<p>local file</p>");
    }

    #[test]
    fn recognizes_windows_drive_paths_as_files_not_schemes() {
        assert!(looks_like_windows_path(r"C:\pages\test.html"));
        assert!(
            !has_uri_scheme(r"C:\pages\test.html")
                || looks_like_windows_path(r"C:\pages\test.html")
        );
    }

    #[test]
    fn form_rejects_origin_changes_and_oversized_bodies_before_filter_or_io() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let page = format!("http://{}/page", listener.local_addr().unwrap());
        let foreign = format!("http://{}/page", other.local_addr().unwrap());
        let action = format!("http://{}/submit", listener.local_addr().unwrap());
        let mut network = NetworkContext::default();
        network
            .request_filter_mut()
            .import_adblock_rules("*submit*$document");
        for source in [&foreign, &page.replace("http:", "https:")] {
            assert!(matches!(
                network.submit_form(source, &action, "a=b"),
                Err(LoadError::Network(_))
            ));
        }
        let oversized = "x".repeat(64 * 1024 - 1) + "é";
        assert_eq!(
            network.submit_form(&page, &action, &oversized),
            Err(LoadError::FormTooLarge)
        );
        assert_eq!(network.request_filter().stats().checked, 0);
        assert!(matches!(
            network.submit_form(&page, &action, "a=b"),
            Err(LoadError::BlockedRequest { url, .. }) if url == action
        ));
        assert_eq!(network.request_filter().stats().blocked, 1);
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn protocol_labels_distinguish_negotiation_from_an_unknown_protocol() {
        assert_eq!(HttpProtocol::Unknown.label(), "unknown");
        assert_eq!(HttpProtocol::Http1.label(), "http/1.x");
        assert_eq!(HttpProtocol::Http2.label(), "h2");
        assert_eq!(HttpProtocol::Http3.label(), "h3");
    }

    #[test]
    fn network_context_blocks_before_transport() {
        let mut network = NetworkContext::default();
        network
            .request_filter_mut()
            .import_adblock_rules("||blocked.example^");

        let error = network
            .load_document("https://blocked.example/page")
            .unwrap_err();
        assert!(matches!(error, LoadError::BlockedRequest { .. }));
        assert_eq!(network.request_filter().stats().blocked, 1);
    }
}
