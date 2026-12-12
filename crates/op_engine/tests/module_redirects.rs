#![cfg(windows)]

use op_engine::Engine;
use op_paint::PaintCommand;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

#[test]
fn redirected_entry_resolves_relative_imports_from_its_response_url() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/index.html", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(8);
        for (path, status, headers, body) in [
            (
                "/index.html",
                "200 OK",
                "Content-Type: text/html",
                "<body><script type=module src='entry.js'></script><p id='out'>pending</p><script type=module src='./entry.js'></script>",
            ),
            ("/entry.js", "302 Found", "Location: /nested/view.js", ""),
            (
                "/nested/view.js",
                "200 OK",
                "Content-Type: text/javascript",
                "import {display} from './labels.js'; display();",
            ),
            (
                "/nested/labels.js",
                "200 OK",
                "Content-Type: application/javascript",
                "export function display(){document.getElementById('out').textContent='visible'}",
            ),
        ] {
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(e) => panic!("missing {path}: {e}"),
                }
            };
            socket.set_nonblocking(false).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(4)))
                .unwrap();
            let mut lines = BufReader::new(&socket).lines();
            assert!(
                lines
                    .next()
                    .unwrap()
                    .unwrap()
                    .starts_with(&format!("GET {path} "))
            );
            for line in lines {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            write!(socket,"HTTP/1.1 {status}\r\n{headers}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    let mut engine = Engine::new();
    let page = engine.navigate(&address, 640, 320).unwrap();
    server.join().unwrap();
    let r = engine.active_script_report().unwrap();
    assert_eq!(
        (r.executed, r.failed, r.skipped),
        (2, 0, 0),
        "{:?}",
        engine.active_script_diagnostics()
    );
    assert!(
        page.display_list
            .commands
            .iter()
            .any(|cmd| matches!(cmd, PaintCommand::Text {text,..} if text=="visible"))
    );
}
