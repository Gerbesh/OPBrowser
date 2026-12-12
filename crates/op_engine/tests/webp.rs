#![cfg(windows)]

use op_engine::Engine;
use op_image::ImageError;
use op_paint::PaintCommand;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

// Two self-generated lossless RGBA pixels, one translucent and one opaque.
const WEBP: &[u8] = b"RIFF\x22\0\0\0WEBPVP8L\x16\0\0\0\
    \x2f\x01\0\0\x10\x0f\x70\x04\xbc\xa3\x5c\x1f\x0a\xfe\x81\xff\xd1\x82\x8c\xe8\x7f\0";

#[test]
fn http_and_data_webp_paint_premultiplied_pixels_or_fall_back_without_a_codec() {
    let payload: String = WEBP.iter().map(|b| format!("%{b:02X}")).collect();
    let html = format!(
        "<body><img src='/tile.webp' alt='remote' width=20>\
         <img src='data:image/webp,{payload}' alt='embedded' width=24>\
         <img src='data:image/webp,RIFF' alt='broken'></body>"
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = format!("http://{}/page", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        for (path, mime, body) in [
            ("/page", "text/html", html.as_bytes()),
            ("/tile.webp", "image/webp", WEBP),
        ] {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline, "missing request for {path}");
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("{e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut lines = BufReader::new(&stream).lines();
            assert_eq!(
                lines.next().unwrap().unwrap(),
                format!("GET {path} HTTP/1.1")
            );
            assert!(lines.any(|line| line.unwrap().is_empty()));
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            ).unwrap();
            stream.write_all(body).unwrap();
        }
    });
    let mut engine = Engine::new();
    let page = engine.navigate(&address, 800, 600).unwrap();
    server.join().unwrap();
    let supported = match op_image::decode(WEBP, 8) {
        Ok(_) => true,
        Err(ImageError::UnsupportedFormat) => false,
        Err(error) => panic!("valid WebP failed to decode: {error}"),
    };
    for list in [
        page.display_list,
        engine.reflow(600, 400).unwrap().display_list,
    ] {
        let mut sizes = Vec::new();
        let mut text = String::new();
        for command in list.commands {
            match command {
                PaintCommand::Image {
                    image,
                    width,
                    height,
                    ..
                } => {
                    assert_eq!((image.width(), image.height()), (2, 1));
                    assert_eq!(image.pixels(), [32, 64, 128, 128, 240, 120, 40, 255]);
                    sizes.push((width, height));
                }
                PaintCommand::Text { text: run, .. } => text.push_str(&run),
                _ => {}
            }
        }
        assert!(text.contains("broken"));
        if supported {
            assert_eq!(sizes, [(20, 10), (24, 12)]);
        } else {
            assert!(sizes.is_empty());
            assert!(text.contains("remote") && text.contains("embedded"));
        }
    }
}
