#![cfg(windows)]

use op_engine::Engine;
use op_paint::{Color, DisplayList, PaintCommand};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::Duration;

const HTML: &str = r#"<link rel="stylesheet" href="/theme.css"><body>
    <a id="green" href="/two">Two</a>
    <div><a id="red" href="http://127.0.0.1/one">One</a><span>Tail</span></div>
    <a id="missing" href="/three">Three</a>"#;

const CSS: &str = r#"
    body { margin:0 }
    a { --icon:url(relative.svg); color:blue; text-decoration:none }
    #red { color:#ff000080; position:relative; padding-right:20px }
    #red::after { position:absolute }
    #disabled::after { pointer-events:none; position:absolute }
    #green { color:#00ff00; background:white; display:flex; width:160px; height:40px;
             justify-content:space-between; align-items:center }
    #missing { --icon:url(missing.svg) }
    a::after {
        content:"\200b" " (external)"; content:"\200b"/" (external)";
        display:inline-block; width:12px; height:12px; margin-inline:.25rem;
        background-color:currentColor; mask-image:var(--icon); mask-size:cover
    }"#;

const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12">
    <path d="M2 2 L10 2 L10 6 L6 6 L6 10 L2 10 Z"/>
</svg>"#;

// Keep the listener alive through reflow so even a redundant fetch is observable.
fn loopback(run: impl FnOnce(&str)) -> Vec<String> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (active, done) = mpsc::channel::<()>();
    let server = std::thread::spawn(move || {
        let mut paths = Vec::new();
        loop {
            let mut stream = match listener.accept() {
                Ok((stream, _)) => stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if done.recv_timeout(Duration::from_millis(5))
                        != Err(mpsc::RecvTimeoutError::Timeout)
                    {
                        break;
                    }
                    continue;
                }
                Err(e) => panic!("{e}"),
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut lines = BufReader::new(&stream).lines();
            let request = lines.next().unwrap().unwrap();
            let path = request.split_ascii_whitespace().nth(1).unwrap();
            for line in lines {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            paths.push(path.to_owned());
            let (status, header, body) = match path {
                "/docs/page" => ("200 OK", "Content-Type: text/html", HTML),
                "/icons" => (
                    "200 OK",
                    "Content-Type: text/html",
                    r#"
                    <link rel="stylesheet" href="/assets/theme.css"><body>
                    <a id="green" href="/flex"></a>
                    <div><a id="red" style="padding:0" href="/absolute">Go</a></div>
                    <a id="disabled" href="/blocked"></a>"#,
                ),
                "/flex" | "/absolute" | "/blocked" => ("200 OK", "Content-Type: text/html", "Done"),
                "/theme.css" => ("302 Found", "Location: /assets/theme.css", ""),
                "/assets/theme.css" => ("200 OK", "Content-Type: text/css", CSS),
                "/assets/relative.svg" => ("200 OK", "Content-Type: image/svg+xml", SVG),
                _ => ("404 Not Found", "Content-Type: text/plain", "missing"),
            };
            write!(
                stream,
                "HTTP/1.1 {status}\r\n{header}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
        paths.sort();
        paths
    });
    run(&base);
    drop(active);
    server.join().unwrap()
}

fn assert_no_solid_icons(list: &DisplayList) {
    assert!(
        !list.commands.iter().any(|command| matches!(command,
            PaintCommand::FillRect { color, .. } if *color != Color::WHITE
        )),
        "{:?}",
        list.commands
    );
}

fn assert_tinted_icons(list: &DisplayList) {
    assert_no_solid_icons(list);
    let (flex_x, flex_y) = list
        .commands
        .iter()
        .find_map(|command| match command {
            PaintCommand::FillRect {
                x,
                y,
                width: 160,
                height: 40,
                ..
            } => Some((*x, *y)),
            _ => None,
        })
        .expect("flex link background");
    let tail_x = list
        .commands
        .iter()
        .find_map(|command| match command {
            PaintCommand::Text { text, x, .. } if text == "Tail" => Some(*x),
            _ => None,
        })
        .expect("text following the absolute icon");
    let mut targets = Vec::new();
    for command in &list.commands {
        match command {
            PaintCommand::Image {
                image,
                x,
                y,
                width,
                height,
                href,
                ..
            } => {
                assert_eq!((*width, *height), (12, 12));
                assert_eq!((image.width(), image.height()), (12, 12));
                let target = href.as_deref().expect("mask should retain its link");
                targets.push(target);
                let expected = match target {
                    "http://127.0.0.1/one" => {
                        // The absolute box uses the link's existing 20px of padding.
                        // Its 4px left margin leaves 16px until the following text.
                        assert_eq!(*x + 16, tail_x);
                        [0, 0, 128, 128]
                    }
                    "/two" => {
                        // The 12px icon is centered in 40px and has a 4px end margin.
                        assert_eq!((*x - flex_x, *y - flex_y), (160 - 12 - 4, (40 - 12) / 2));
                        [0, 255, 0, 255]
                    }
                    other => panic!("unexpected mask target {other:?}"),
                };
                let bgra = |x: usize, y: usize| {
                    let start = 4 * (12 * y + x);
                    &image.pixels()[start..start + 4]
                };
                assert_eq!(bgra(4, 4), expected);
                // This point is inside the path bounds but outside the filled L.
                assert_eq!(bgra(8, 8), [0; 4]);
            }
            PaintCommand::Text { text, .. } => assert!(!text.contains("external")),
            _ => {}
        }
    }
    assert_eq!(targets, ["/two", "http://127.0.0.1/one"]);
}

#[test]
fn redirected_sheet_mask_loads_once_and_repaints_each_link_in_its_own_color() {
    let paths = loopback(|base| {
        let mut engine = Engine::new();
        let page = engine
            .navigate(&format!("{base}/docs/page"), 800, 600)
            .unwrap();
        assert_tinted_icons(&page.display_list);
        assert_tinted_icons(&engine.reflow(240, 400).unwrap().display_list);
        assert_eq!(
            engine.reflow(800, 600).unwrap().display_list,
            page.display_list
        );
    });
    assert_eq!(
        paths,
        [
            "/assets/missing.svg",
            "/assets/relative.svg",
            "/assets/theme.css",
            "/docs/page",
            "/theme.css"
        ]
    );
}

#[test]
fn generated_icons_activate_their_dom_owner_at_final_coordinates() {
    let paths = loopback(|base| {
        for href in ["/flex", "/absolute", "/blocked"] {
            let mut engine = Engine::new();
            let page = engine.navigate(&format!("{base}/icons"), 800, 600).unwrap();
            let (x, y) = page
                .display_list
                .commands
                .iter()
                .find_map(|command| match command {
                    PaintCommand::Image {
                        x,
                        y,
                        href: Some(target),
                        ..
                    } if target == href => Some((x + 4, y + 4)),
                    _ => None,
                })
                .expect("generated icon");
            engine.activate_link_at(href, x, y, 800, 600).unwrap();
            assert_eq!(
                engine.navigation().can_go_back(),
                href != "/blocked",
                "{href}"
            );
        }
    });
    assert!(paths.iter().any(|path| path == "/flex"));
    assert!(paths.iter().any(|path| path == "/absolute"));
    assert!(!paths.iter().any(|path| path == "/blocked"));
}

#[test]
fn embedded_page_does_not_fetch_external_masks_or_paint_their_background() {
    let paths = loopback(|base| {
        let html = format!(
            "<style>a::after {{ content:''; display:inline-block; width:12px; height:12px;
                background:blue; mask-image:url({base}/assets/relative.svg) }}</style>
             <a href='/one'>Embedded</a>"
        );
        let list = Engine::new().set_html_page(&html, 400, 200);
        assert_no_solid_icons(&list);
        assert!(
            !list
                .commands
                .iter()
                .any(|cmd| matches!(cmd, PaintCommand::Image { .. }))
        );
        assert!(list.commands.iter().any(
            |cmd| matches!(cmd, PaintCommand::Text { text, .. } if text.contains("Embedded"))
        ));
    });
    assert!(paths.is_empty(), "{paths:?}");
}
