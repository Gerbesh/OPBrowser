use crate::{LoadError, LoadedDocument, LoadedStylesheet, SourceKind};

pub(crate) const MAX_DOCUMENT_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResourceKind {
    Document,
    Image,
    Stylesheet,
    Script,
    Module,
    Text,
}

pub(crate) fn same_origin(a: &str, b: &str) -> bool {
    match (HttpUrl::parse(a), HttpUrl::parse(b)) {
        (Ok(a), Ok(b)) => {
            a.secure == b.secure && a.port == b.port && a.host.eq_ignore_ascii_case(&b.host)
        }
        _ => false,
    }
}

pub(crate) fn validate_url(source: &str) -> Result<(), LoadError> {
    HttpUrl::parse(source).map(|_| ())
}

/// Initial HTTP URL subset: ASCII DNS/IPv4 or bracketed IPv6, optional port,
/// UTF-8 path/query encoded as bytes. Credentials and malformed escapes are rejected.
#[derive(Debug, PartialEq, Eq)]
struct HttpUrl {
    secure: bool,
    host: String,
    port: u16,
    target: String,
}

impl HttpUrl {
    fn parse(source: &str) -> Result<Self, LoadError> {
        let invalid = || LoadError::InvalidHttpUrl(source.to_owned());
        if source
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
        {
            return Err(invalid());
        }
        let (scheme, rest) = source.split_once("://").ok_or_else(invalid)?;
        let secure = match scheme.to_ascii_lowercase().as_str() {
            "https" => true,
            "http" => false,
            _ => return Err(invalid()),
        };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..end];
        let (host, port_text) = if let Some(ipv6) = authority.strip_prefix('[') {
            let (host, suffix) = ipv6.split_once(']').ok_or_else(invalid)?;
            host.parse::<std::net::Ipv6Addr>().map_err(|_| invalid())?;
            let port = if suffix.is_empty() {
                None
            } else {
                Some(suffix.strip_prefix(':').ok_or_else(invalid)?)
            };
            (host, port)
        } else {
            let (host, port) = authority
                .split_once(':')
                .map_or((authority, None), |(h, p)| (h, Some(p)));
            if host.is_empty()
                || !host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
            {
                return Err(invalid());
            }
            (host, port)
        };
        let port = match port_text {
            Some(value) if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) => {
                value.parse::<u16>().map_err(|_| invalid())?
            }
            Some(_) => return Err(invalid()),
            None => {
                if secure {
                    443
                } else {
                    80
                }
            }
        };
        if port == 0 {
            return Err(invalid());
        }
        let path = rest[end..].split('#').next().unwrap_or_default();
        let mut target = String::new();
        if !path.starts_with('/') {
            target.push('/');
        }
        let bytes = path.as_bytes();
        for (index, byte) in bytes.iter().copied().enumerate() {
            if byte == b'%'
                && (index + 2 >= bytes.len()
                    || !bytes[index + 1].is_ascii_hexdigit()
                    || !bytes[index + 2].is_ascii_hexdigit())
            {
                return Err(invalid());
            }
            if byte.is_ascii() {
                target.push(char::from(byte));
            } else {
                use std::fmt::Write;
                write!(target, "%{byte:02X}").expect("writing to String");
            }
        }
        Ok(Self {
            secure,
            host: host.to_ascii_lowercase(),
            port,
            target,
        })
    }
}

fn decode_document(
    address: String,
    content_type: &str,
    bytes: Vec<u8>,
) -> Result<LoadedDocument, LoadError> {
    let mut parts = content_type.split(';');
    let mime = parts
        .next()
        .unwrap_or("text/html")
        .trim()
        .to_ascii_lowercase();
    let mime = if mime.is_empty() {
        "text/html".to_owned()
    } else {
        mime
    };
    if mime != "text/html" {
        return Err(LoadError::UnsupportedContentType(mime));
    }
    let charset = crate::encoding::charset_parameter(content_type);
    let text = crate::encoding::decode_html(&bytes, charset.as_deref(), &address)?;
    Ok(LoadedDocument {
        address,
        mime_type: mime,
        text,
        source_kind: SourceKind::Http,
        http_timing: None,
    })
}

pub(crate) fn load(source: &str) -> Result<LoadedDocument, LoadError> {
    let url = HttpUrl::parse(source)?;
    #[cfg(windows)]
    {
        let response = windows::load(url, ResourceKind::Document, MAX_DOCUMENT_BYTES)?;
        let mut document =
            decode_document(response.address, &response.content_type, response.bytes)?;
        document.http_timing = response.document_timing;
        Ok(document)
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err(LoadError::Network("HTTP transport requires Windows".into()))
    }
}

pub(crate) fn load_stylesheet(source: &str, limit: usize) -> Result<LoadedStylesheet, LoadError> {
    let url = HttpUrl::parse(source)?;
    #[cfg(windows)]
    {
        let response = windows::load(url, ResourceKind::Stylesheet, limit)?;
        let mime = response
            .content_type
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !mime.is_empty() && mime != "text/css" {
            return Err(LoadError::UnsupportedContentType(mime));
        }
        let charset = crate::encoding::charset_parameter(&response.content_type);
        let text =
            crate::encoding::decode_css(&response.bytes, charset.as_deref(), &response.address)?;
        Ok(LoadedStylesheet {
            address: response.address,
            mime_type: "text/css".into(),
            text,
            source_kind: SourceKind::Http,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (url, limit);
        Err(LoadError::Network("HTTP transport requires Windows".into()))
    }
}

#[cfg(windows)]
fn check_script_mime(content_type: &str, required: bool) -> Result<(), LoadError> {
    let mime = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    match mime.as_str() {
        "" if !required => Ok(()),
        "text/javascript"
        | "application/javascript"
        | "application/x-javascript"
        | "text/ecmascript"
        | "application/ecmascript" => Ok(()),
        _ => Err(LoadError::UnsupportedContentType(mime)),
    }
}

pub(crate) fn load_script(source: &str, limit: usize) -> Result<(String, String), LoadError> {
    let url = HttpUrl::parse(source)?;
    #[cfg(windows)]
    {
        let response = windows::load(url, ResourceKind::Script, limit)?;
        check_script_mime(&response.content_type, false)?;
        let charset = crate::encoding::charset_parameter(&response.content_type);
        let text =
            crate::encoding::decode_script(&response.bytes, charset.as_deref(), &response.address)?;
        Ok((response.address, text))
    }
    #[cfg(not(windows))]
    {
        let _ = (url, limit);
        Err(LoadError::Network("HTTP transport requires Windows".into()))
    }
}

pub(crate) fn load_module(
    source: &str,
    limit: usize,
    check: impl Fn(&str) -> Result<(), LoadError>,
) -> Result<(String, Vec<u8>), LoadError> {
    #[cfg(windows)]
    {
        let response = load_same_origin(source, ResourceKind::Module, limit, &[], false, check)?;
        check_script_mime(&response.content_type, true)?;
        Ok((response.address, response.bytes))
    }
    #[cfg(not(windows))]
    {
        let _ = (source, limit, check);
        Err(LoadError::Network("HTTP transport requires Windows".into()))
    }
}

/// With WinHTTP redirects disabled, check each Location before issuing a GET.
#[cfg(windows)]
fn load_same_origin(
    source: &str,
    resource: ResourceKind,
    limit: usize,
    headers: &[(String, String)],
    reject_redirect: bool,
    check: impl Fn(&str) -> Result<(), LoadError>,
) -> Result<windows::Response, LoadError> {
    let mut current = source.to_owned();
    for hop in 0..=5 {
        let url = HttpUrl::parse(&current)?;
        let mut response = windows::load_with_headers(url, resource, limit, headers)?;
        if !same_origin(source, &response.address) {
            return Err(LoadError::InvalidLink(
                "response leaves original origin".into(),
            ));
        }
        if !matches!(response.status, 301 | 302 | 303 | 307 | 308) {
            if response.address != current {
                check(&response.address)?;
            }
            response.redirected = hop != 0;
            return Ok(response);
        }
        if reject_redirect {
            return Err(LoadError::Network(
                "fetch redirect disallowed by RequestInit".into(),
            ));
        }
        if hop == 5 {
            break;
        }
        let location = response
            .headers
            .iter()
            .find(|(name, _)| name == "location")
            .map(|(_, value)| value.as_str())
            .ok_or_else(|| LoadError::Network("redirect without Location".into()))?;
        let next = crate::resolve_link(Some(&current), location)?;
        if !same_origin(source, &next) {
            return Err(LoadError::InvalidLink(
                "fetch redirect leaves original origin".into(),
            ));
        }
        check(&next)?;
        current = next;
    }
    Err(LoadError::Network("fetch redirect limit exceeded".into()))
}

/// Decode only bounded plain text/JSON/HTML source; reject binary MIME and
/// cross-origin redirects at the NetworkContext boundary.
#[cfg(test)]
pub(crate) fn load_text(
    source: &str,
    limit: usize,
) -> Result<crate::LoadedTextResponse, LoadError> {
    load_text_with_options(source, limit, &[], false)
}

/// Same-origin bounded HTTP GET, with vetted caller header options.
pub(crate) fn load_text_with_options(
    source: &str,
    limit: usize,
    headers: &[(String, String)],
    reject_redirect: bool,
) -> Result<crate::LoadedTextResponse, LoadError> {
    #[cfg(windows)]
    {
        let response = load_same_origin(
            source,
            ResourceKind::Text,
            limit.min(64 * 1024),
            headers,
            reject_redirect,
            |_| Ok(()),
        )?;
        let mime = response
            .content_type
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !mime.is_empty()
            && !matches!(
                mime.as_str(),
                "text/plain"
                    | "text/html"
                    | "text/javascript"
                    | "application/javascript"
                    | "application/json"
                    | "text/css"
            )
        {
            return Err(LoadError::UnsupportedContentType(mime));
        }
        let charset = crate::encoding::charset_parameter(&response.content_type);
        let text =
            crate::encoding::decode_script(&response.bytes, charset.as_deref(), &response.address)?;
        Ok(crate::LoadedTextResponse {
            address: response.address,
            text,
            status: response.status,
            status_text: response.status_text,
            headers: response.headers,
            redirected: response.redirected,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (source, limit, headers, reject_redirect);
        Err(LoadError::Network("HTTP transport requires Windows".into()))
    }
}

pub(crate) fn load_image(source: &str, limit: usize) -> Result<Vec<u8>, LoadError> {
    let url = HttpUrl::parse(source)?;
    #[cfg(windows)]
    {
        let response = windows::load(url, ResourceKind::Image, limit)?;
        let mime = response
            .content_type
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !mime.is_empty()
            && !matches!(
                mime.as_str(),
                "image/png"
                    | "image/svg+xml"
                    | "image/webp"
                    | "image/jpeg"
                    | "image/gif"
                    | "image/bmp"
                    | "image/x-ms-bmp"
                    | "application/octet-stream"
            )
        {
            return Err(LoadError::UnsupportedContentType(mime));
        }
        Ok(response.bytes)
    }
    #[cfg(not(windows))]
    {
        let _ = (url, limit);
        Err(LoadError::Network("HTTP transport requires Windows".into()))
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Networking::WinHttp::*;

    struct Handle(*mut c_void);
    impl Handle {
        fn checked(value: *mut c_void, operation: &str) -> Result<Self, LoadError> {
            if value.is_null() {
                Err(error(operation))
            } else {
                Ok(Self(value))
            }
        }
        fn option(&self, option: u32, value: u32) -> Result<(), LoadError> {
            check(
                unsafe { WinHttpSetOption(self.0, option, (&value as *const u32).cast(), 4) },
                "set request option",
            )
        }
    }
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
    fn error(operation: &str) -> LoadError {
        LoadError::Network(format!("{operation}: {}", std::io::Error::last_os_error()))
    }
    fn check(result: i32, operation: &str) -> Result<(), LoadError> {
        if result == 0 {
            Err(error(operation))
        } else {
            Ok(())
        }
    }
    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(Some(0)).collect()
    }

    pub(super) struct Response {
        pub(super) address: String,
        pub(super) document_timing: Option<crate::HttpResponseTiming>,
        pub(super) content_type: String,
        pub(super) bytes: Vec<u8>,
        pub(super) status: u32,
        pub(super) status_text: String,
        pub(super) headers: Vec<(String, String)>,
        pub(super) redirected: bool,
    }

    pub(super) fn load(
        url: HttpUrl,
        resource: ResourceKind,
        byte_limit: usize,
    ) -> Result<Response, LoadError> {
        load_with_headers(url, resource, byte_limit, &[])
    }

    pub(super) fn load_with_headers(
        url: HttpUrl,
        resource: ResourceKind,
        byte_limit: usize,
        headers: &[(String, String)],
    ) -> Result<Response, LoadError> {
        // WinHTTP handles only transport/TLS/proxy/framing, never HTML or rendering.
        let agent = wide("OPBrowser/0.1");
        let session = Handle::checked(
            unsafe {
                WinHttpOpen(
                    agent.as_ptr(),
                    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                    null(),
                    null(),
                    0,
                )
            },
            "open session",
        )?;
        check(
            unsafe {
                let timeout = if resource == ResourceKind::Document {
                    10_000
                } else {
                    2_000
                };
                WinHttpSetTimeouts(session.0, timeout, timeout, timeout, timeout)
            },
            "set timeouts",
        )?;
        let host = wide(&url.host);
        let connection = Handle::checked(
            unsafe { WinHttpConnect(session.0, host.as_ptr(), url.port, 0) },
            "connect",
        )?;
        let verb = wide("GET");
        let target = wide(&url.target);
        let accept = wide(match resource {
            ResourceKind::Document => "text/html",
            ResourceKind::Image => {
                "image/png,image/svg+xml,image/jpeg,image/gif,image/bmp,image/webp"
            }
            ResourceKind::Stylesheet => "text/css,*/*;q=0.1",
            ResourceKind::Script | ResourceKind::Module => {
                "text/javascript,application/javascript,*/*;q=0.1"
            }
            ResourceKind::Text => "text/plain,application/json,text/html,*/*;q=0.1",
        });
        let accept_types = [accept.as_ptr(), null()];
        let request = Handle::checked(
            unsafe {
                WinHttpOpenRequest(
                    connection.0,
                    verb.as_ptr(),
                    target.as_ptr(),
                    null(),
                    null(),
                    accept_types.as_ptr(),
                    if url.secure { WINHTTP_FLAG_SECURE } else { 0 },
                )
            },
            "open request",
        )?;
        request.option(
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION,
        )?;
        for (name, value) in headers {
            let header = wide(&format!("{name}: {value}"));
            check(
                unsafe {
                    WinHttpAddRequestHeaders(
                        request.0,
                        header.as_ptr(),
                        u32::MAX,
                        WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
                    )
                },
                "add GET request header",
            )?;
        }
        request.option(WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS, 5)?;
        let manual_redirects = matches!(resource, ResourceKind::Text | ResourceKind::Module);
        request.option(
            WINHTTP_OPTION_REDIRECT_POLICY,
            if manual_redirects {
                WINHTTP_OPTION_REDIRECT_POLICY_NEVER
            } else {
                WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP
            },
        )?;
        request.option(
            WINHTTP_OPTION_DECOMPRESSION,
            WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE,
        )?;
        let started = Instant::now();
        check(
            unsafe { WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) },
            "send GET",
        )?;
        check(
            unsafe { WinHttpReceiveResponse(request.0, null_mut()) },
            "receive response",
        )?;
        // WinHTTP has delivered the final response headers at this point.
        // Measure before querying metadata or waiting for the response body.
        let headers_received = (resource == ResourceKind::Document).then(Instant::now);
        let mut status: u32 = 0;
        let mut length = 4;
        check(
            unsafe {
                WinHttpQueryHeaders(
                    request.0,
                    WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                    null(),
                    (&mut status as *mut u32).cast(),
                    &mut length,
                    null_mut(),
                )
            },
            "read HTTP status",
        )?;
        let redirect = manual_redirects && matches!(status, 301 | 302 | 303 | 307 | 308);
        // Only fetch() receives a Response for 4xx/5xx.
        if resource != ResourceKind::Text && !redirect && !(200..300).contains(&status) {
            return Err(LoadError::HttpStatus(status));
        }
        let status_text = query_string(&request, Some(WINHTTP_QUERY_STATUS_TEXT))?;
        let content_type = query_string(&request, Some(WINHTTP_QUERY_CONTENT_TYPE))?;
        let address = query_string(&request, None)?;
        let scheme = if url.secure { "https" } else { "http" };
        let original = format!("{scheme}://{}:{}{}", url.host, url.port, url.target);
        let implicit_port = format!("{scheme}://{}{}", url.host, url.target);
        let redirected = !address.eq_ignore_ascii_case(&original)
            && !address.eq_ignore_ascii_case(&implicit_port);
        let headers = if resource == ResourceKind::Text || redirect {
            parse_exposed_headers(&query_string(
                &request,
                Some(WINHTTP_QUERY_RAW_HEADERS_CRLF),
            )?)
        } else {
            Vec::new()
        };
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 16 * 1024];
        // Only the next approved URL is fetched. Ignore redirect bodies.
        if !redirect {
            loop {
                if started.elapsed()
                    > Duration::from_secs(if resource == ResourceKind::Document {
                        30
                    } else {
                        5
                    })
                {
                    return Err(LoadError::Network("resource read deadline exceeded".into()));
                }
                let mut read = 0;
                check(
                    unsafe {
                        WinHttpReadData(
                            request.0,
                            buffer.as_mut_ptr().cast(),
                            buffer.len() as u32,
                            &mut read,
                        )
                    },
                    "read body",
                )?;
                if read == 0 {
                    break;
                }
                if bytes.len() + read as usize > byte_limit {
                    return Err(match resource {
                        ResourceKind::Document => LoadError::DocumentTooLarge,
                        ResourceKind::Image => LoadError::ImageTooLarge,
                        ResourceKind::Stylesheet => LoadError::StylesheetTooLarge,
                        ResourceKind::Script | ResourceKind::Module | ResourceKind::Text => {
                            LoadError::ScriptTooLarge
                        }
                    });
                }
                bytes.extend_from_slice(&buffer[..read as usize]);
            }
        }
        Ok(Response {
            address,
            document_timing: headers_received.map(|headers_received| crate::HttpResponseTiming {
                headers_received,
                body_finished: Instant::now(),
            }),
            content_type,
            bytes,
            status,
            status_text,
            headers,
            redirected,
        })
    }

    // Expose bounded basic-response headers; never expose Set-Cookie to JS.
    fn parse_exposed_headers(raw: &str) -> Vec<(String, String)> {
        let mut headers: Vec<(String, String)> = Vec::new();
        for line in raw.lines().skip(1).take(128) {
            let Some((name, value)) = line.split_once(':') else {
                continue;
            };
            let name = name.trim().to_ascii_lowercase();
            let value = value.trim();
            if name.is_empty()
                || matches!(name.as_str(), "set-cookie" | "set-cookie2")
                || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                || value.chars().any(|c| c.is_control())
            {
                continue;
            }
            if let Some((_, existing)) = headers.iter_mut().find(|(key, _)| *key == name) {
                if existing.len().saturating_add(value.len()) < 8192 {
                    existing.push_str(", ");
                    existing.push_str(value);
                }
            } else if headers.len() < 64 && value.len() < 8192 {
                headers.push((name, value.to_owned()));
            }
        }
        headers
    }

    fn query_string(request: &Handle, header: Option<u32>) -> Result<String, LoadError> {
        let mut length = 0;
        let query = |buffer: *mut c_void, length: &mut u32| unsafe {
            match header {
                Some(header) => {
                    WinHttpQueryHeaders(request.0, header, null(), buffer, length, null_mut())
                }
                None => WinHttpQueryOption(request.0, WINHTTP_OPTION_URL, buffer, length),
            }
        };
        query(null_mut(), &mut length);
        if length > 64 * 1024 {
            return Err(LoadError::Network("response header budget exceeded".into()));
        }
        if length == 0 {
            // Each caller supplies its own missing-header policy.
            if header.is_some() {
                return Ok(String::new());
            }
            return Err(error("query response URL"));
        }
        let mut buffer = vec![0u16; length as usize / 2 + 1];
        check(
            query(buffer.as_mut_ptr().cast(), &mut length),
            "query response metadata",
        )?;
        let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
        String::from_utf16(&buffer[..end])
            .map_err(|_| LoadError::Network("invalid response metadata".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    fn serve(responses: Vec<Vec<u8>>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::time::{Duration, Instant};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let thread = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for response in responses {
                let started = Instant::now();
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(
                                started.elapsed() < Duration::from_secs(5),
                                "test server timed out"
                            );
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("{error}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut buffer = [0u8; 1024];
                    let count = stream.read(&mut buffer).unwrap();
                    assert!(count > 0 && request.len() < 32 * 1024);
                    request.extend_from_slice(&buffer[..count]);
                }
                requests.push(String::from_utf8(request).unwrap());
                // A bounded loader may close early on an oversized document.
                let _ = stream.write_all(&response);
            }
            requests
        });
        (address, thread)
    }

    #[cfg(windows)]
    fn response(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
        let mut bytes = format!(
            "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n",
            body.len()
        )
        .into_bytes();
        bytes.extend_from_slice(body);
        bytes
    }

    #[test]
    #[cfg(windows)]
    fn text_http_status_and_basic_headers_are_preserved_without_cookies() {
        let (address, server) = serve(vec![response(
            "500 Internal Server Error",
            "Content-Type: text/plain; charset=UTF-8\r\nX-Mixed: value\r\nSet-Cookie: sid=secret\r\n",
            b"FAILURE-BODY",
        )]);
        let loaded = load_text(&format!("{address}/failure"), 1024).unwrap();
        assert_eq!(loaded.status, 500);
        assert_eq!(loaded.status_text, "Internal Server Error");
        assert_eq!(loaded.text, "FAILURE-BODY");
        assert_eq!(loaded.address, format!("{address}/failure"));
        assert!(!loaded.redirected);
        assert!(
            loaded
                .headers
                .iter()
                .any(|(k, v)| k == "x-mixed" && v == "value")
        );
        assert!(loaded.headers.iter().all(|(k, _)| k != "set-cookie"));
        server.join().unwrap();

        // Other resource types retain the earlier strict HTTP status policy.
        let (address, server) = serve(vec![response(
            "404 Not Found",
            "Content-Type: text/html\r\n",
            b"NOT-FOUND",
        )]);
        assert_eq!(
            load(&format!("{address}/missing")),
            Err(LoadError::HttpStatus(404))
        );
        server.join().unwrap();
    }

    #[test]
    #[cfg(windows)]
    fn module_redirect_returns_the_final_import_base_and_decodes_utf8() {
        let body = "\u{feff}export const title = 'Привет';";
        let (address, server) = serve(vec![
            response("302 Found", "Location: ../dist/app.js\r\n", &[0; 128]),
            response(
                "200 OK",
                "Content-Type: Text/JavaScript; charset=windows-1251\r\n",
                body.as_bytes(),
            ),
        ]);
        let (effective, code) = crate::NetworkContext::default()
            .load_module_for_page(&format!("{address}/src/main.js"), &address, body.len())
            .unwrap();
        assert_eq!(effective, format!("{address}/dist/app.js"));
        assert_eq!(code, "export const title = 'Привет';");
        let requests = server.join().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[1].starts_with("GET /dist/app.js "));
    }

    #[test]
    #[cfg(windows)]
    fn module_requires_javascript_mime_success_status_and_valid_bounded_utf8() {
        let network = crate::NetworkContext::default();
        let js = "Content-Type: application/javascript\r\n";
        let (address, server) = serve(vec![
            response("200 OK", "", b"x"),
            response("200 OK", "Content-Type: text/plain\r\n", b"x"),
            response("404 Not Found", js, b"x"),
            response("200 OK", js, b"\xff\xfeX\0"),
            response("200 OK", js, b"12345"),
            response("200 OK", "", b"classic"),
        ]);
        let url = format!("{address}/app.js");
        for error in [
            LoadError::UnsupportedContentType(String::new()),
            LoadError::UnsupportedContentType("text/plain".into()),
            LoadError::HttpStatus(404),
            LoadError::InvalidUtf8 {
                source: url.clone(),
            },
            LoadError::ScriptTooLarge,
        ] {
            assert_eq!(network.load_module_for_page(&url, &address, 4), Err(error));
        }
        assert_eq!(
            network.load_script_for_page(&url, &address, 7).unwrap(),
            "classic"
        );
        server.join().unwrap();
    }

    #[test]
    #[cfg(windows)]
    fn module_checks_origin_and_script_filter_before_each_redirect_request() {
        let foreign = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        foreign.set_nonblocking(true).unwrap();
        let other = format!("http://{}/other.js", foreign.local_addr().unwrap());
        let (address, server) = serve(vec![
            response("302 Found", "Location: /first.js\r\n", b""),
            response(
                "307 Temporary Redirect",
                &format!("Location: {other}\r\n"),
                b"",
            ),
            response("302 Found", "Location: /filtered.js\r\n", b""),
        ]);
        let mut network = crate::NetworkContext::default();
        network
            .request_filter_mut()
            .import_adblock_rules("*filtered.js*$script");
        let url = format!("{address}/start.js");
        for src in [&other, &url] {
            assert!(matches!(
                network.load_module_for_page(src, &address, 128),
                Err(LoadError::InvalidLink(_))
            ));
        }
        assert_eq!(
            foreign.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        let filtered = format!("{address}/filtered.js");
        for src in [&filtered, &url] {
            assert!(matches!(
                network.load_module_for_page(src, &address, 128),
                Err(LoadError::BlockedRequest { url, .. }) if url == filtered
            ));
        }
        assert_eq!(server.join().unwrap().len(), 3);
    }

    #[test]
    #[cfg(windows)]
    fn text_response_uses_final_same_origin_redirect_url_and_status() {
        let (address, server) = serve(vec![
            response("302 Found", "Location: /final\r\n", b""),
            response(
                "201 Created",
                "Content-Type: text/plain\r\nX-Page: final\r\n",
                b"done",
            ),
        ]);
        let loaded = load_text(&format!("{address}/start"), 1024).unwrap();
        assert_eq!(loaded.status, 201);
        assert_eq!(loaded.status_text, "Created");
        assert!(loaded.redirected);
        assert_eq!(loaded.address, format!("{address}/final"));
        assert_eq!(loaded.text, "done");
        assert!(
            loaded
                .headers
                .iter()
                .any(|(k, v)| k == "x-page" && v == "final")
        );
        server.join().unwrap();
    }

    #[test]
    #[cfg(windows)]
    fn manual_text_redirect_checks_every_hop_before_network_io() {
        use std::net::TcpListener;
        let foreign = TcpListener::bind("127.0.0.1:0").unwrap();
        foreign.set_nonblocking(true).unwrap();
        let foreign_url = format!("http://{}/private", foreign.local_addr().unwrap());
        let (address, server) = serve(vec![response(
            "302 Found",
            &format!("Location: {foreign_url}\r\n"),
            b"",
        )]);
        let result = load_text(&format!("{address}/start"), 1024);
        assert!(
            matches!(result, Err(LoadError::InvalidLink(_))),
            "{result:?}"
        );
        server.join().unwrap();
        assert_eq!(
            foreign.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    #[test]
    #[cfg(windows)]
    fn redirect_error_mode_stops_at_first_response() {
        let (address, server) = serve(vec![response("302 Found", "Location: /next\r\n", b"")]);
        let result = load_text_with_options(&format!("{address}/start"), 1024, &[], true);
        assert!(matches!(result, Err(LoadError::Network(_))), "{result:?}");
        let requests = server.join().unwrap();
        assert_eq!(requests.len(), 1);
    }

    #[test]
    #[cfg(windows)]
    fn allowed_same_origin_redirect_preserves_request_headers() {
        let (address, server) = serve(vec![
            response("302 Found", "Location: /final\r\n", b""),
            response("200 OK", "Content-Type: text/plain\r\n", b"final"),
        ]);
        let result = load_text_with_options(
            &format!("{address}/start"),
            1024,
            &[("x-client".into(), "allowed".into())],
            false,
        )
        .unwrap();
        assert!(result.redirected);
        assert_eq!(result.address, format!("{address}/final"));
        assert_eq!(result.text, "final");
        let requests = server.join().unwrap();
        assert!(
            requests
                .iter()
                .all(|r| r.to_ascii_lowercase().contains("\r\nx-client: allowed\r\n"))
        );
    }

    #[test]
    #[cfg(windows)]
    fn caller_headers_are_sent_on_real_winhttp_get() {
        let (address, server) = serve(vec![response(
            "200 OK",
            "Content-Type: text/plain\r\n",
            b"received",
        )]);
        let result = load_text_with_options(
            &format!("{address}/input"),
            1024,
            &[("x-client".into(), "hello".into())],
            false,
        )
        .unwrap();
        assert_eq!(result.text, "received");
        let requests = server.join().unwrap();
        assert!(
            requests[0]
                .to_ascii_lowercase()
                .contains("\r\nx-client: hello\r\n"),
            "request did not carry custom header"
        );
    }

    #[test]
    #[cfg(windows)]
    fn fetches_http_utf8_and_sends_get_without_fragment() {
        let (address, server) = serve(vec![response(
            "200 OK",
            "Content-Type: text/html; charset=UTF-8\r\n",
            "<h1>Привет</h1>".as_bytes(),
        )]);
        let started = std::time::Instant::now();
        let loaded = load(&format!("{address}/page?x=1#fragment")).unwrap();
        let timing = loaded.http_timing.unwrap();
        assert!(started <= timing.headers_received);
        assert!(timing.headers_received <= timing.body_finished);
        assert!(timing.body_finished <= std::time::Instant::now());
        assert_eq!(loaded.text, "<h1>Привет</h1>");
        assert_eq!(loaded.source_kind, SourceKind::Http);
        assert_eq!(loaded.address, format!("{address}/page?x=1"));
        let requests = server.join().unwrap();
        assert!(requests[0].starts_with("GET /page?x=1 HTTP/1.1\r\n"));
        assert!(requests[0].contains("OPBrowser/0.1"));
    }

    #[test]
    #[cfg(windows)]
    fn fetches_stylesheet_with_css_accept_mime_charset_and_limit() {
        let (address, server) = serve(vec![response(
            "200 OK",
            "Content-Type: text/css; charset=windows-1251\r\n",
            b"p{content:'\xcf\xf0'}",
        )]);
        let loaded = load_stylesheet(&format!("{address}/theme.css"), 1024).unwrap();
        assert_eq!(loaded.text, "p{content:'Пр'}");
        assert_eq!(loaded.mime_type, "text/css");
        let requests = server.join().unwrap();
        assert!(requests[0].contains("text/css"));

        let (address, server) = serve(vec![response(
            "200 OK",
            "Content-Type: text/html\r\n",
            b"p{color:red}",
        )]);
        assert_eq!(
            load_stylesheet(&address, 1024),
            Err(LoadError::UnsupportedContentType("text/html".into()))
        );
        server.join().unwrap();

        let (address, server) = serve(vec![response(
            "200 OK",
            "Content-Type: text/css\r\n",
            b"12345",
        )]);
        assert_eq!(
            load_stylesheet(&address, 4),
            Err(LoadError::StylesheetTooLarge)
        );
        server.join().unwrap();
    }

    #[test]
    #[cfg(windows)]
    fn bounds_image_bytes_and_accepts_missing_or_binary_media_types() {
        for headers in [
            "",
            "Content-Type: image/png\r\n",
            "Content-Type: image/svg+xml; charset=utf-8\r\n",
            "Content-Type: image/webp\r\n",
            "Content-Type: application/octet-stream\r\n",
        ] {
            let (address, server) = serve(vec![response("200 OK", headers, b"12345678")]);
            assert_eq!(load_image(&address, 8).unwrap(), b"12345678");
            let requests = server.join().unwrap();
            assert!(requests[0].contains("image/png"));
            assert!(requests[0].contains("image/svg+xml"));
            assert!(requests[0].contains("image/webp"));
        }
        let (address, server) = serve(vec![response(
            "200 OK",
            "Content-Type: image/png\r\n",
            b"123456789",
        )]);
        assert_eq!(load_image(&address, 8), Err(LoadError::ImageTooLarge));
        server.join().unwrap();
    }

    #[test]
    #[cfg(windows)]
    fn fetches_windows1251_from_header_or_meta_and_honors_bom() {
        let body = b"<meta charset=windows-1251><h1>\xcf\xf0\xe8\xe2\xe5\xf2</h1>";
        for headers in [
            "Content-Type: text/html; charset=windows-1251\r\n",
            "Content-Type: text/html\r\n",
        ] {
            let (address, server) = serve(vec![response("200 OK", headers, body)]);
            assert!(load(&address).unwrap().text.contains("<h1>Привет</h1>"));
            server.join().unwrap();
        }
        let (address, server) = serve(vec![response(
            "200 OK",
            "Content-Type: text/html; charset=windows-1251\r\n",
            "\u{feff}<p>UTF-8 Привет</p>".as_bytes(),
        )]);
        assert_eq!(load(&address).unwrap().text, "<p>UTF-8 Привет</p>");
        server.join().unwrap();
    }

    #[test]
    #[cfg(windows)]
    fn follows_relative_redirect_and_does_not_send_cookies() {
        let (address, server) = serve(vec![
            response(
                "302 Found",
                "Location: /final\r\nSet-Cookie: tracking=1\r\n",
                b"",
            ),
            response(
                "200 OK",
                "Content-Type: text/html\r\n",
                b"<p>Redirected</p>",
            ),
        ]);
        let loaded = load(&format!("{address}/start")).unwrap();
        assert_eq!(loaded.address, format!("{address}/final"));
        assert_eq!(loaded.text, "<p>Redirected</p>");
        let requests = server.join().unwrap();
        assert!(requests[1].starts_with("GET /final "));
        assert!(!requests[1].to_ascii_lowercase().contains("\r\ncookie:"));
    }

    #[test]
    #[cfg(windows)]
    fn decodes_gzip_and_chunked_responses() {
        let gzip = [
            0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0x0a, 0xb3, 0xc9, 0x30, 0xb4, 0x4b, 0xce, 0xcf, 0x2d,
            0x28, 0x4a, 0x2d, 0x2e, 0x4e, 0x4d, 0xb1, 0xd1, 0xcf, 0x30, 0xb4, 3, 0, 0x52, 7, 0x2e,
            0x99, 0x13, 0, 0, 0,
        ];
        let (address, server) = serve(vec![response(
            "200 OK",
            "Content-Type: text/html\r\nContent-Encoding: gzip\r\n",
            &gzip,
        )]);
        assert_eq!(load(&address).unwrap().text, "<h1>compressed</h1>");
        server.join().unwrap();
        let (address, server) = serve(vec![b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n8\r\n<p>chunk\r\n5\r\n</p>!\r\n0\r\n\r\n".to_vec()]);
        assert_eq!(load(&address).unwrap().text, "<p>chunk</p>!");
        server.join().unwrap();
    }

    #[test]
    #[cfg(windows)]
    fn rejects_http_errors_binary_content_and_oversized_bodies() {
        for (status, headers, body, expected) in [
            (
                "404 Not Found",
                "Content-Type: text/html\r\n",
                vec![],
                LoadError::HttpStatus(404),
            ),
            (
                "200 OK",
                "Content-Type: image/png\r\n",
                vec![0],
                LoadError::UnsupportedContentType("image/png".into()),
            ),
            (
                "200 OK",
                "Content-Type: text/html\r\n",
                vec![b'a'; MAX_DOCUMENT_BYTES + 1],
                LoadError::DocumentTooLarge,
            ),
        ] {
            let (address, server) = serve(vec![response(status, headers, &body)]);
            assert_eq!(load(&address).unwrap_err(), expected);
            server.join().unwrap();
        }
    }

    #[test]
    #[cfg(windows)]
    fn bounds_redirect_loops() {
        let redirect = response("302 Found", "Location: /loop\r\n", b"");
        let (address, server) = serve(vec![redirect; 6]);
        assert!(matches!(load(&address), Err(LoadError::Network(_))));
        assert_eq!(server.join().unwrap().len(), 6);
    }

    #[test]
    fn parses_ports_queries_fragments_and_utf8_paths() {
        assert_eq!(
            HttpUrl::parse("HTTP://Example.COM:8080?x=1#section").unwrap(),
            HttpUrl {
                secure: false,
                host: "example.com".into(),
                port: 8080,
                target: "/?x=1".into()
            }
        );
        assert_eq!(
            HttpUrl::parse("https://[::1]/тест").unwrap().target,
            "/%D1%82%D0%B5%D1%81%D1%82"
        );
        assert_eq!(HttpUrl::parse("https://example.com").unwrap().port, 443);
    }

    #[test]
    fn rejects_ambiguous_or_malformed_urls() {
        for url in [
            "http:example.com",
            "http:///a",
            "http://a:0",
            "http://a:65536",
            "http://a:-1",
            "http://user:pass@a/",
            "http://a/%xy",
            "http://a/%",
            "http://a/\r\nx",
            "http://a\\b",
            "http://[broken]/",
            "http://тест.рф/",
        ] {
            assert!(HttpUrl::parse(url).is_err(), "{url}");
        }
    }

    #[test]
    fn validates_html_mime_charset_and_utf8() {
        let loaded = decode_document(
            "http://a/".into(),
            "Text/HTML; charset=\"UTF-8\"",
            b"\xef\xbb\xbf<p>Hello</p>".to_vec(),
        )
        .unwrap();
        assert_eq!(loaded.text, "<p>Hello</p>");
        assert!(matches!(
            decode_document("a".into(), "image/png", vec![]),
            Err(LoadError::UnsupportedContentType(_))
        ));
        assert!(matches!(
            decode_document("a".into(), "text/html; charset=unsupported", vec![]),
            Err(LoadError::UnsupportedCharset(_))
        ));
        assert!(matches!(
            decode_document("a".into(), "text/html", vec![255]),
            Err(LoadError::InvalidUtf8 { .. })
        ));
    }
}
