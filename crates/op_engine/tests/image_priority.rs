#![cfg(windows)]

use op_engine::Engine;
use op_paint::{PaintCommand, RasterImage};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, mpsc};
use std::time::Duration;

// Keep serving until reflow finishes to observe even an unexpected extra request.
fn navigate(html: &str) -> (Vec<String>, Vec<Arc<RasterImage>>) {
    let html = html.to_owned();
    let png = include_bytes!("../../../examples/images/colors.png");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = format!("http://{}/page", listener.local_addr().unwrap());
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
            assert!(lines.any(|line| line.unwrap().is_empty()));
            let (mime, body) = if path == "/page" {
                ("text/html", html.as_bytes())
            } else {
                paths.push(path.to_owned());
                ("image/png", png.as_slice())
            };
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            ).unwrap();
            stream.write_all(body).unwrap();
        }
        paths
    });
    let mut engine = Engine::new();
    let page = engine.navigate(&address, 800, 600).unwrap();
    engine.reflow(640, 480).unwrap();
    drop(active);
    let images = page
        .display_list
        .commands
        .into_iter()
        .filter_map(|command| {
            if let PaintCommand::Image { image, .. } = command {
                Some(image)
            } else {
                None
            }
        })
        .collect();
    (server.join().unwrap(), images)
}

#[test]
fn priorities_are_stable_across_dom_and_default_css_resources() {
    let (paths, _) = navigate(
        "<style>
            div { background-image:url(bg.png) }
            div::before { content:url(before.png) }
            div::after { content:url(after.png) }
         </style><body>
         <img src='later.png' fetchpriority=low>
         <img src='normal.png'>
         <div fetchpriority=high><img src='inside.png' fetchpriority=auto></div>
         <img src='invalid.png' fetchpriority=urgent>
         <img src='first.png' fetchpriority=HiGh>
         <img src='last.png' fetchpriority=LoW>",
    );
    assert_eq!(
        paths,
        [
            "/first.png",
            "/normal.png",
            "/before.png",
            "/bg.png",
            "/inside.png",
            "/after.png",
            "/invalid.png",
            "/later.png",
        ]
    );
}

#[test]
fn high_priority_respects_hidden_subtrees_cache_and_request_limit() {
    let (paths, images) = navigate(
        "<body>
         <img hidden src='hidden.png' fetchpriority=high>
         <div style='display:none'><img src='nested.png' fetchpriority=high></div>
         <template><img src='template.png' fetchpriority=high></template>
         <img src='hero.png' fetchpriority=low>
         <img src='low.png' fetchpriority=low>
         <img src='a'><img src='b'><img src='c'><img src='d'>
         <img src='e'><img src='f'><img src='g'><img src='h'>
         <img src='first.png' fetchpriority=high>
         <img src='./hero.png' fetchpriority=high>",
    );
    assert_eq!(
        paths,
        [
            "/first.png",
            "/hero.png",
            "/a",
            "/b",
            "/c",
            "/d",
            "/e",
            "/f"
        ]
    );
    assert_eq!(images.len(), 9);
    assert!(Arc::ptr_eq(&images[0], &images[8]));
}

#[test]
fn high_priority_cannot_bypass_the_reference_limit() {
    let (paths, images) = navigate(&format!(
        "<body>{}<img src='overflow.png' fetchpriority=high>",
        "<img src='shared.png'>".repeat(32)
    ));
    assert_eq!(paths, ["/shared.png"]);
    assert_eq!(images.len(), 32);
}
