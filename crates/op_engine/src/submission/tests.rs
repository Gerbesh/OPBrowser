use super::*;
use crate::{Engine, NativeKeyboardInput, RenderedPage};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::time::Duration;

fn enter(engine: &mut Engine) -> Result<Option<RenderedPage>, LoadError> {
    engine.keyboard_event(
        NativeKeyboardInput {
            key: "Enter",
            code: "Enter",
            down: true,
            ctrl: false,
            shift: false,
            repeat: false,
        },
        640,
        400,
    )
}

fn find(doc: &Document, key: &str) -> NodeId {
    tree(doc, doc.root())
        .find(|&n| attr(doc, n, "id") == Some(key))
        .unwrap()
}

fn point(engine: &Engine, key: &str) -> (i32, i32) {
    let page = engine.active_document.as_ref().unwrap();
    let node = find(&page.document, key);
    let r = page
        .hit_regions
        .iter()
        .find(|r| r.node == node && r.width > 0 && r.height > 0)
        .unwrap();
    (r.x + 2, r.y + 2)
}

#[test]
fn form_limit_counts_encoded_values_and_separators() {
    let mut data = String::new();
    append(&mut data, "q", &"a".repeat(64 * 1024 - 2)).unwrap();
    assert_eq!(data.len(), 64 * 1024);
    assert_eq!(append(&mut data, "x", ""), Err(LoadError::FormTooLarge));
    let mut data = String::new();
    let expanded = "a".repeat(64 * 1024 - 4) + "%";
    assert_eq!(
        append(&mut data, "q", &expanded),
        Err(LoadError::FormTooLarge)
    );
    let mut data = String::new();
    let name = "n".repeat(64 * 1024);
    assert_eq!(append(&mut data, &name, ""), Err(LoadError::FormTooLarge));
}

#[test]
fn successful_controls_in_tree_order_encode_utf8_crlf_and_repeated_names() {
    let mut engine = Engine::new();
    engine.set_html_page(r#"
        <input form=f name=external value=first><form id=f action="/find?old=yes#top">
        <input name=q value="З +~*"><input name=readonly readonly value=x>
        <input type=checkbox name=on checked><input type=radio name=off>
        <fieldset disabled><legend><input name=legend value=ok></legend><input name=ignore></fieldset>
        <textarea name=t>a
b</textarea><select multiple name=s><option selected value=1>A</option>
        <option selected disabled value=2>B</option><option selected> C   D </option></select>
        <button id=go name=which value=go>Go</button><button name=other>Other</button>
        <input name=missing form=elsewhere><input type=hidden name=h value=ok></form>"#,640,400);
    let doc = &engine.active_document.as_ref().unwrap().document;
    let a = activation(doc, find(doc, "go"), false).unwrap();
    let s = a
        .serialize(doc, "http://127.0.0.1:1234/page")
        .unwrap()
        .unwrap();
    assert_eq!(
        s.url,
        "http://127.0.0.1:1234/find?external=first&q=%D0%97+%2B%7E*&readonly=x&on=on&legend=ok&t=a%0D%0Ab&s=1&s=C+D&which=go&h=ok#top"
    );
    assert_eq!(s.body, None);
}

#[test]
fn disabled_buttons_and_multiple_inputs_block_implicit_submission() {
    for html in [
        "<form><input id=q><input></form>",
        "<form><input id=q><button disabled>x</button><button>y</button></form>",
        "<form><fieldset disabled><input id=q></fieldset></form>",
    ] {
        let mut engine = Engine::new();
        engine.set_html_page(html, 640, 400);
        let doc = &engine.active_document.as_ref().unwrap().document;
        assert!(activation(doc, find(doc, "q"), true).is_none());
    }
}

#[test]
fn click_and_submit_are_cancelable_and_receive_the_live_submitter() {
    for (event, expected) in [("click", "c"), ("submit", "cs")] {
        let mut engine = Engine::new();
        let html = format!(
            r#"<form id=f><input id=q><button id=b>Go</button></form>
        <script>
        var b=document.getElementById('b'), f=document.getElementById('f'), q=document.getElementById('q');
        b.addEventListener('click',function(e){{q.value='c';if('{event}'==='click')e.preventDefault();}});
        f.addEventListener('submit',function(e){{if(e.submitter===b&&e.target===f&&e.cancelable)q.value+='s';e.preventDefault();}});
        </script>"#
        );
        engine.set_html_page(&html, 640, 400);
        engine.focus_next(false, 640, 400);
        enter(&mut engine).unwrap().unwrap();
        let doc = &engine.active_document.as_ref().unwrap().document;
        assert_eq!(attr(doc, find(doc, "q"), "value"), Some(expected));
        assert!(engine.navigation().entries().is_empty());
    }
}

#[test]
fn changed_cross_origin_action_cannot_submit() {
    let mut engine = Engine::new();
    engine.set_html_page(r#"<form id=f><input name=q></form><script>
    var f=document.getElementById('f');f.addEventListener('submit',function(){f.setAttribute('action','http://127.0.0.1:1/leak')});
    </script>"#,640,400);
    engine.active_document.as_mut().unwrap().address = "http://127.0.0.1:2/page".into();
    engine.focus_next(false, 640, 400);
    assert!(matches!(enter(&mut engine), Err(LoadError::InvalidLink(_))));
    assert!(engine.navigation().entries().is_empty());
}

#[test]
fn loopback_get_by_enter_and_post_by_pointer_use_the_current_control_values() {
    for post in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let (send, recv) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let button = if post {
                "formmethod='POST' formaction='/save?via=button'"
            } else {
                ""
            };
            let source = format!(
                r#"<form action='/search?stale=yes'><input id=q name=q><button id=b style='display:block;width:130px;height:40px' name=send value=ok {button}>Search</button></form>"#
            );
            for body in [source.as_str(), "<h1>Done</h1>"] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut reader = BufReader::new(&socket);
                let mut request = String::new();
                reader.read_line(&mut request).unwrap();
                let mut headers = String::new();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    if let Some(size) = lower.strip_prefix("content-length:") {
                        length = size.trim().parse::<usize>().unwrap();
                    }
                    headers.push_str(&lower);
                }
                let mut bytes = vec![0; length];
                reader.read_exact(&mut bytes).unwrap();
                send.send((request, headers, String::from_utf8(bytes).unwrap()))
                    .unwrap();
                write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
            }
        });
        let mut engine = Engine::new();
        engine
            .navigate(&format!("{origin}/start"), 640, 400)
            .unwrap();
        engine.focus_next(false, 640, 400);
        engine.text_input("a b+", 640, 400);
        let page = if post {
            let (x, y) = point(&engine, "b");
            engine.click_at(x, y, 640, 400).unwrap()
        } else {
            enter(&mut engine).unwrap().unwrap()
        };
        assert!(
            recv.recv_timeout(Duration::from_secs(3))
                .unwrap()
                .0
                .starts_with("GET /start ")
        );
        let (request, headers, body) = recv.recv_timeout(Duration::from_secs(3)).unwrap();
        if post {
            assert!(request.starts_with("POST /save?via=button "), "{request}");
            assert!(headers.contains("application/x-www-form-urlencoded"));
            assert_eq!(body, "q=a+b%2B&send=ok");
            assert_eq!(page.address, format!("{origin}/save?via=button"));
        } else {
            assert!(
                request.starts_with("GET /search?q=a+b%2B&send=ok "),
                "{request}"
            );
            assert!(body.is_empty());
        }
        assert_eq!(engine.navigation().entries().len(), 2);
        worker.join().unwrap();
    }
}
