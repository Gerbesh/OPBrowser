//! Bounded external author stylesheet discovery/loading for one prepared document.

use op_dom::{Document, NodeId};
use op_net::{NetworkContext, resolve_stylesheet_source};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const MAX_STYLESHEET_NODES: usize = 64;
// A page can split its base theme and navigation into many small sheets.
// Bound distinct attempts separately from the retained text and time limits.
const MAX_REQUESTS: usize = 48;
const TEXT_BUDGET: usize = 2 * 1024 * 1024;

#[derive(Debug, Default)]
pub(super) struct LoadedStylesheets {
    pub texts: HashMap<NodeId, String>,
    pub addresses: HashMap<NodeId, String>,
}

impl LoadedStylesheets {
    fn insert(&mut self, node: NodeId, sheet: &op_net::LoadedStylesheet) {
        self.texts.insert(node, sheet.text.clone());
        self.addresses.insert(node, sheet.address.clone());
    }
}

#[derive(Debug)]
pub(super) struct ColorProfile {
    pub(super) sheet: NodeId,
    name: String,
    bytes: Vec<u8>,
}

/// Load bounded CSS @color-profile resources from inline and linked sheets.
/// URLs are resolved from the stylesheet's own address. No arbitrary file
/// reads bypass the normal network request filter.
pub(super) fn load_color_profiles(
    network: &NetworkContext,
    document: &Document,
    document_address: &str,
    linked: &LoadedStylesheets,
) -> Vec<ColorProfile> {
    const MAX_PROFILES: usize = 8;
    const MAX_PROFILE_BYTES: usize = 1024 * 1024;
    let mut profiles = Vec::new();
    let mut remaining = MAX_PROFILE_BYTES;
    let mut requests = 0usize;
    let mut stack = vec![document.root()];
    let mut visited = 0usize;
    while let Some(id) = stack.pop() {
        visited += 1;
        if visited > 20_000 {
            break;
        }
        let css = if let Some(element) = document.element(id) {
            if element.tag_name == "template" {
                continue;
            }
            if element.tag_name.eq_ignore_ascii_case("style")
                && is_css_type(element)
                && attribute(element, "media").is_none_or(op_css::media_may_match_screen)
            {
                let mut text = String::new();
                let mut children = document
                    .children(id)
                    .iter()
                    .copied()
                    .rev()
                    .collect::<Vec<_>>();
                while let Some(child) = children.pop() {
                    if let Some(node) = document.node(child)
                        && let op_dom::NodeKind::Text(value) = &node.kind
                    {
                        text.push_str(value);
                    }
                    children.extend(document.children(child).iter().rev().copied());
                    if text.len() > 1024 * 1024 {
                        break;
                    }
                }
                Some((text, document_address))
            } else {
                linked.texts.get(&id).map(|text| {
                    (
                        text.clone(),
                        linked
                            .addresses
                            .get(&id)
                            .map_or(document_address, String::as_str),
                    )
                })
            }
        } else {
            None
        };
        if let Some((css, stylesheet_base)) = css {
            for (name, source) in op_css::parse_color_profiles(&css) {
                if requests >= MAX_PROFILES || remaining == 0 {
                    break;
                }
                let Ok(url) = op_net::resolve_image_source(Some(stylesheet_base), &source) else {
                    continue;
                };
                requests += 1;
                if let Ok(bytes) = network.load_image_for_page(
                    &url,
                    Some(document_address),
                    remaining.min(MAX_PROFILE_BYTES),
                ) {
                    remaining = remaining.saturating_sub(bytes.len());
                    // Keep duplicate names in source order. A later sheet can
                    // become inactive after a resize or media attribute change.
                    profiles.push(ColorProfile {
                        sheet: id,
                        name,
                        bytes,
                    });
                }
            }
        }
        stack.extend(document.children(id).iter().rev().copied());
    }
    profiles
}

fn active_color_profiles<'a>(
    profiles: &'a [ColorProfile],
    document: &Document,
    (width, height): (i32, i32),
) -> HashMap<&'a str, &'a [u8]> {
    let mut active = HashMap::new();
    for profile in profiles {
        let Some(element) = document.element(profile.sheet) else {
            continue;
        };
        // A detached sheet may still have a live JavaScript handle.
        let connected = std::iter::successors(Some(profile.sheet), |id| document.node(*id)?.parent)
            .any(|id| id == document.root());
        if connected
            && is_css_type(element)
            && (!element.tag_name.eq_ignore_ascii_case("link")
                || is_enabled_stylesheet_link(element))
            && attribute(element, "media")
                .is_none_or(|value| op_css::media_matches_screen(value, width, height))
        {
            active.insert(profile.name.as_str(), profile.bytes.as_slice());
        }
    }
    active
}

pub(super) fn apply_color_profiles(
    profiles: &[ColorProfile],
    document: &Document,
    viewport: (i32, i32),
    styles: &mut op_css::StyleMap,
) {
    let active = active_color_profiles(profiles, document, viewport);
    if active.is_empty() {
        return;
    }
    let mut converted = HashMap::new();
    styles.resolve_custom_profile_colors(|name, channels| {
        let profile = *active.get(name)?;
        *converted
            .entry((name.to_owned(), channels))
            .or_insert_with(|| op_image::convert_icc_rgb(profile, channels).ok())
    });
}

pub(super) fn load(network: &NetworkContext, document: &Document, base: &str) -> LoadedStylesheets {
    load_with_text_budget(network, document, base, TEXT_BUDGET)
}

fn load_with_text_budget(
    network: &NetworkContext,
    document: &Document,
    base: &str,
    mut remaining: usize,
) -> LoadedStylesheets {
    let started = Instant::now();
    let mut linked = LoadedStylesheets::default();
    let mut cache: HashMap<String, Option<op_net::LoadedStylesheet>> = HashMap::new();
    let mut nodes = 0usize;
    let mut requests = 0usize;
    // Each duplicate link needs its own cascade position. Bound those text
    // copies separately so they cannot crowd out later distinct resources.
    let mut duplicate_bytes = remaining;

    let mut stack = vec![document.root()];
    while let Some(node) = stack.pop() {
        if document
            .element(node)
            .is_some_and(|el| el.tag_name == "template")
        {
            continue;
        }
        if let Some(element) = document.element(node)
            && element.tag_name.eq_ignore_ascii_case("link")
            && is_active_stylesheet_link(element)
        {
            nodes += 1;
            if nodes > MAX_STYLESHEET_NODES {
                break;
            }

            let Some(href) = attribute(element, "href") else {
                stack.extend(document.children(node).iter().rev());
                continue;
            };
            let Ok(source) = resolve_stylesheet_source(Some(base), href) else {
                stack.extend(document.children(node).iter().rev());
                continue;
            };

            if let Some(Some(css)) = cache.get(&source) {
                if let Some(left) = duplicate_bytes.checked_sub(css.text.len()) {
                    duplicate_bytes = left;
                    linked.insert(node, css);
                }
                stack.extend(document.children(node).iter().rev());
                continue;
            }
            if cache.contains_key(&source)
                || requests >= MAX_REQUESTS
                || remaining == 0
                || started.elapsed() > Duration::from_secs(10)
            {
                stack.extend(document.children(node).iter().rev());
                continue;
            }

            requests += 1;
            let css = network
                .load_stylesheet_for_page(&source, Some(base), remaining)
                .ok()
                .and_then(|loaded| {
                    // Legacy decoding can expand a response. Only charge text
                    // that fits, so a later smaller sheet can still be used.
                    remaining = remaining.checked_sub(loaded.text.len())?;
                    Some(loaded)
                });

            if let Some(css) = &css {
                linked.insert(node, css);
            }
            cache.insert(source, css);
        }

        stack.extend(document.children(node).iter().rev());
    }

    linked
}

fn is_active_stylesheet_link(element: &op_dom::ElementData) -> bool {
    // Keep sheets that can become active after a resize. The cascade checks
    // the actual viewport each time it processes the cached text.
    is_enabled_stylesheet_link(element)
        && is_css_type(element)
        && attribute(element, "media").is_none_or(op_css::media_may_match_screen)
}

fn is_enabled_stylesheet_link(element: &op_dom::ElementData) -> bool {
    if attribute(element, "disabled").is_some() {
        return false;
    }

    let Some(rel) = attribute(element, "rel") else {
        return false;
    };
    let mut stylesheet = false;
    for token in rel.split_ascii_whitespace() {
        if token.eq_ignore_ascii_case("alternate") {
            return false;
        }
        if token.eq_ignore_ascii_case("stylesheet") {
            stylesheet = true;
        }
    }
    stylesheet
}

fn is_css_type(element: &op_dom::ElementData) -> bool {
    attribute(element, "type").is_none_or(|value| {
        value.trim().is_empty() || value.trim().eq_ignore_ascii_case("text/css")
    })
}

fn attribute<'a>(element: &'a op_dom::ElementData, name: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
        .map(|attribute| attribute.value.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_html::parse_document;

    fn first_link(document: &Document) -> NodeId {
        let mut stack = vec![document.root()];
        while let Some(node) = stack.pop() {
            if document
                .element(node)
                .is_some_and(|element| element.tag_name == "link")
            {
                return node;
            }
            stack.extend(document.children(node).iter().rev());
        }
        panic!("expected link");
    }

    #[test]
    fn late_stylesheets_reach_paint_without_exceeding_the_request_limit() {
        let mut html = String::from("<style>.panel{display:none}</style>");
        for index in 1..=MAX_REQUESTS + 1 {
            let css = match index {
                26 => "@media (width>=48rem){.panel{display:block}}".to_owned(),
                MAX_REQUESTS => ".panel{color:blue}".to_owned(),
                n if n > MAX_REQUESTS => ".panel{display:none}".to_owned(),
                _ => format!(".unused{index}{{display:none}}"),
            };
            html.push_str(&format!(
                "<link rel='stylesheet' href='data:text/css,{css}'>"
            ));
        }
        // A cache hit remains available even after the last allowed request.
        html.push_str("<link rel='stylesheet' href='data:text/css,.unused1{display:none}'>");
        html.push_str("<p class='panel'>Panel</p>");
        let mut engine = crate::Engine::new();
        let page = engine
            .navigate(&format!("data:text/html,{html}"), 768, 480)
            .unwrap();
        assert_eq!(
            engine
                .active_document
                .as_ref()
                .unwrap()
                .linked_stylesheet_texts
                .len(),
            MAX_REQUESTS + 1
        );
        assert!(page.display_list.commands.iter().any(|cmd| matches!(
            cmd, op_paint::PaintCommand::Text { text, color, .. }
                if text == "Panel" && (color.r, color.g, color.b) == (0, 0, 255)
        )));
        let narrow = engine.reflow(767, 480).unwrap();
        assert!(!narrow.display_list.commands.iter().any(|cmd| matches!(
            cmd, op_paint::PaintCommand::Text { text, .. } if text == "Panel"
        )));
    }

    #[test]
    fn duplicate_links_are_bounded_by_bytes_and_node_count() {
        let link = "<link rel=stylesheet href='data:text/css,a{}'>";
        let document = parse_document(&link.repeat(MAX_STYLESHEET_NODES + 1));
        let network = NetworkContext::default();
        let load =
            |budget| load_with_text_budget(&network, &document, "https://example.test/", budget);
        assert_eq!(load(6).texts.len(), 3);
        assert_eq!(load(TEXT_BUDGET).texts.len(), MAX_STYLESHEET_NODES);
    }

    #[test]
    fn oversized_decoded_sheet_leaves_room_for_smaller_late_styles() {
        let document = parse_document(
            "<link rel='stylesheet' href='data:text/css,a{}'>\
             <link rel='stylesheet' href='data:text/css;charset=windows-1252,%80%80'>\
             <link rel='stylesheet' href='data:text/css,b{}'>\
             <link rel='stylesheet' href='data:text/css,c{}'>\
             <link rel='stylesheet' href='data:text/css,a{}'>",
        );
        // Two Windows-1252 euro signs take six UTF-8 bytes after decoding.
        let sheets = load_with_text_budget(
            &NetworkContext::default(),
            &document,
            "https://example.test/",
            6,
        );
        let mut texts: Vec<_> = sheets.texts.values().map(String::as_str).collect();
        texts.sort_unstable();
        assert_eq!(texts, ["a{}", "a{}", "b{}"]);
    }

    #[test]
    fn last_active_profile_wins_across_resize_and_sheet_removal() {
        let mut document = parse_document(
            r#"<style>@color-profile --accent { src: url("data:image/png,%01") }</style>
               <link rel="stylesheet" media="(min-width: 600px)" href="wide.css">
               <style media="print">@color-profile --accent { src: url("data:image/png,%03") }</style>"#,
        );
        let link = first_link(&document);
        let mut linked = LoadedStylesheets::default();
        linked.texts.insert(
            link,
            r#"@color-profile --accent { src: url("data:image/png,%02") }"#.into(),
        );
        // Distinct payloads exercise resource selection independently of ICC conversion.
        let profiles = load_color_profiles(
            &NetworkContext::default(),
            &document,
            "https://example.test/",
            &linked,
        );
        assert_eq!(profiles.len(), 2);
        let selected = |document: &Document, width| {
            active_color_profiles(&profiles, document, (width, 500))["--accent"][0]
        };
        assert_eq!(selected(&document, 599), 1);
        assert_eq!(selected(&document, 600), 2);
        assert_eq!(selected(&document, 599), 1);
        document
            .element_mut(link)
            .unwrap()
            .attributes
            .retain(|attr| attr.name != "media");
        assert_eq!(selected(&document, 599), 2);
        let parent = document.node(link).unwrap().parent.unwrap();
        document.remove_child(parent, link).unwrap();
        assert_eq!(selected(&document, 600), 1);
    }

    #[test]
    fn redirected_stylesheets_retain_effective_bases_through_cache_and_reflow() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut paths = Vec::new();
            for index in 0..3 {
                let started = Instant::now();
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(started.elapsed() < Duration::from_secs(5));
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("{error}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut request = String::new();
                while !request.ends_with("\r\n\r\n") {
                    let mut buffer = [0; 1024];
                    let count = stream.read(&mut buffer).unwrap();
                    assert!(count > 0 && request.len() < 32 * 1024);
                    request.push_str(std::str::from_utf8(&buffer[..count]).unwrap());
                }
                paths.push(request.lines().next().unwrap().to_owned());
                if index == 1 {
                    write!(stream, "HTTP/1.1 302 Found\r\nLocation: /assets/theme.css\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                } else {
                    let (mime, body) = if index == 0 {
                        (
                            "text/html",
                            "<link rel='stylesheet' href='/theme.css'><link rel='stylesheet' href='/theme.css'><p>Styled</p>",
                        )
                    } else {
                        ("text/css", "p { color:red }")
                    };
                    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                }
            }
            paths
        });
        let mut engine = crate::Engine::new();
        let original = engine
            .navigate(&format!("{address}/index.html"), 800, 600)
            .unwrap()
            .display_list;
        let prepared = engine.active_document.as_ref().unwrap();
        assert_eq!(prepared.stylesheet_addresses.len(), 2);
        for node in prepared.stylesheet_addresses.keys() {
            assert_eq!(
                engine.active_stylesheet_address(*node),
                Some(format!("{address}/assets/theme.css").as_str())
            );
        }
        engine.reflow(300, 600).unwrap();
        assert_eq!(engine.reflow(800, 600).unwrap().display_list, original);
        assert_eq!(
            server.join().unwrap(),
            [
                "GET /index.html HTTP/1.1",
                "GET /theme.css HTTP/1.1",
                "GET /assets/theme.css HTTP/1.1"
            ]
        );
    }

    #[test]
    fn recognizes_only_active_screen_stylesheet_links() {
        for (attributes, expected) in [
            ("rel='stylesheet' href='a.css'", true),
            ("rel='STYLESHEET' media='screen' href='a.css'", true),
            ("rel='stylesheet' media='all' href='a.css'", true),
            ("rel='stylesheet' media=' ' href='a.css'", true),
            (
                "rel='stylesheet' media='screen and (min-width: 2048px)'",
                true,
            ),
            ("rel='stylesheet' media='print, (max-width: 400px)'", true),
            ("rel='stylesheet' media='not print'", true),
            (
                "rel='stylesheet' media='print and (min-width: 400px)'",
                false,
            ),
            ("rel='stylesheet' media='(unsupported-feature: 1px)'", false),
            (
                "rel='stylesheet' media='(min-width: 200px)' disabled",
                false,
            ),
            ("rel='alternate stylesheet' href='a.css'", false),
            ("rel='stylesheet' disabled href='a.css'", false),
            ("rel='stylesheet' media='print' href='a.css'", false),
            ("rel='icon' href='a.css'", false),
            ("rel='stylesheet' type='text/plain' href='a.css'", false),
        ] {
            let document = parse_document(&format!("<link {attributes}><p>x</p>"));
            let link = first_link(&document);
            assert_eq!(
                is_active_stylesheet_link(document.element(link).unwrap()),
                expected,
                "{attributes}"
            );
        }
    }
}
