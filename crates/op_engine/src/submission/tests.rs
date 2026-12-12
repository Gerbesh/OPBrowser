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
                r#"<form action='/search?stale=yes'><input id=q name=q><input id=notify type=checkbox name=notify><input type=radio name=group value=left checked><input id=right type=radio name=group value=right><button id=b style='display:block;width:130px;height:40px' name=send value=ok {button}>Search</button></form>"#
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
        for id in ["notify", "right"] {
            let (x, y) = point(&engine, id);
            engine.try_click_at(x, y, 640, 400).unwrap().unwrap();
        }
        let (x, y) = point(&engine, "q");
        engine.try_click_at(x, y, 640, 400).unwrap().unwrap();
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
            assert_eq!(body, "q=a+b%2B&notify=on&group=right&send=ok");
            assert_eq!(page.address, format!("{origin}/save?via=button"));
        } else {
            assert!(
                request.starts_with("GET /search?q=a+b%2B&notify=on&group=right&send=ok "),
                "{request}"
            );
            assert!(body.is_empty());
        }
        assert_eq!(engine.navigation().entries().len(), 2);
        worker.join().unwrap();
    }
}

fn press(engine: &mut Engine, key: &str) -> Option<RenderedPage> {
    engine
        .keyboard_event(
            NativeKeyboardInput {
                key,
                code: if key == " " { "Space" } else { key },
                down: true,
                repeat: false,
                ctrl: false,
                shift: false,
            },
            640,
            400,
        )
        .unwrap()
}

fn click(engine: &mut Engine, key: &str) -> Option<RenderedPage> {
    let (x, y) = point(engine, key);
    engine.try_click_at(x, y, 640, 400).unwrap()
}

fn state(engine: &Engine, key: &str) -> bool {
    let doc = &engine.active_document.as_ref().unwrap().document;
    doc.element(find(doc, key)).unwrap().is_checked()
}

fn read(engine: &Engine, key: &str) -> String {
    let doc = &engine.active_document.as_ref().unwrap().document;
    attr(doc, find(doc, key), "value")
        .unwrap_or_default()
        .into()
}

#[test]
fn checkbox_paints_real_glyph_and_changes_live_state_on_label_and_space() {
    use op_paint::{DisplayList, PaintCommand};
    let mut engine = Engine::new();
    let display = engine.set_html_page(
        r#"<style>input:checked{width:24px}</style>
        <input id=c type=CHECKBOX><label for=c id=l>Click label</label>"#,
        640,
        400,
    );
    let glyph = |list: &DisplayList| {
        list.commands
            .iter()
            .find_map(|op| match op {
                PaintCommand::Image { width, image, .. } => Some((*width, image.pixels().to_vec())),
                _ => None,
            })
            .expect("control image")
    };
    let (w, before) = glyph(&display);
    assert_eq!(w, 18);
    assert!(!state(&engine, "c"));
    let after = click(&mut engine, "l").unwrap();
    assert!(state(&engine, "c"));
    let (w, selected) = glyph(&after.display_list);
    assert_eq!(w, 24);
    assert_ne!(before, selected);
    let again = press(&mut engine, " ").unwrap();
    assert_eq!(before, glyph(&again.display_list).1);
    assert!(!state(&engine, "c"));
}

#[test]
fn native_and_script_clicks_use_live_checkedness_and_can_be_canceled() {
    let mut engine = Engine::new();
    engine.set_html_page(r#"<input type=checkbox id=c checked><input id=log>
        <script>var c=document.getElementById('c'),log=document.getElementById('log');
        c.addEventListener('click',function(e){
            log.value+=e.isTrusted?'T':'S';
            log.value+=c.checked?'1':'0';
            if(!e.isTrusted)e.preventDefault();
        });
        document.addEventListener('input',function(e){if(e.target===c&&!e.cancelable)log.value+='i';});
        c.addEventListener('change',function(e){if(e.isTrusted&&!e.cancelable)log.value+='C';});
        c.click();
        if(c.checked&&c.defaultChecked&&c.value==='on') log.value+='D';
        </script>"#,640,400);
    assert_eq!(read(&engine, "log"), "S0D");
    assert!(state(&engine, "c"));
    click(&mut engine, "c").unwrap();
    assert!(!state(&engine, "c"));
    assert_eq!(read(&engine, "log"), "S0DT0iC");
    let doc = &engine.active_document.as_ref().unwrap().document;
    assert_eq!(attr(doc, find(doc, "c"), "checked"), Some(""));
    press(&mut engine, " ").unwrap();
    assert!(state(&engine, "c"));
    assert_eq!(read(&engine, "log"), "S0DT0iCT1iC");
}

#[test]
fn radios_group_by_form_and_name_arrow_keys_skip_disabled_and_wrap() {
    for js in ["", "<script>var on=true;</script>"] {
        let mut engine = Engine::new();
        engine.set_html_page(
            &format!(
                r#"<form id=f>
        <input type=radio name=g id=a checked><input type=radio name=g id=b disabled>
        <input type=radio name=g id=c checked></form><input type=radio name=g form=f id=d>
        <form><input type=radio name=g id=other checked></form>{js}"#
            ),
            640,
            400,
        );
        assert!(!state(&engine, "a"));
        assert!(state(&engine, "c"));
        engine.focus_next(false, 640, 400).unwrap();
        press(&mut engine, "ArrowRight").unwrap();
        assert!(state(&engine, "d"));
        assert!(!state(&engine, "c"));
        assert!(state(&engine, "other"));
        press(&mut engine, "ArrowRight").unwrap();
        assert!(state(&engine, "a"));
        press(&mut engine, "ArrowDown").unwrap();
        assert!(!state(&engine, "a"));
        assert!(!state(&engine, "b"));
        assert!(state(&engine, "c"));
        let _ = click(&mut engine, "b");
        assert!(!state(&engine, "b"));
        assert!(state(&engine, "c"));
    }
}

#[test]
fn script_selection_unchecks_peers_without_events_and_canceled_activation_restores_group() {
    let mut engine = Engine::new();
    engine.set_html_page(r#"<form>
    <input type=radio id=a name=g checked>
    <input type=radio id=b name=g><input id=log>
    </form>
    <script>
    var a=document.getElementById('a'),b=document.getElementById('b'),log=document.getElementById('log');
    a.addEventListener('click',function(e){if(a.checked&&!b.checked)log.value+='p';e.preventDefault();});
    b.addEventListener('change',function(){log.value+='c';});
    b.checked=true;
    if(!a.checked&&a.defaultChecked&&b.checked&&!b.hasAttribute('checked'))log.value+='s';
    </script>"#,640,400);
    assert_eq!(read(&engine, "log"), "s");
    click(&mut engine, "a").unwrap();
    assert_eq!(read(&engine, "log"), "sp");
    assert!(state(&engine, "b"));
    assert!(!state(&engine, "a"));
    click(&mut engine, "b").unwrap();
    assert_eq!(read(&engine, "log"), "sp");
}

#[test]
fn required_invalid_focus_precedes_submit_and_message_disappears_on_input() {
    let mut engine = Engine::new();
    engine.set_html_page(r#"<form id=f>
        <input id=q required><input type=checkbox id=c required>
        <input id=log><button id=b>Go</button></form>
        <script>
        var f=document.getElementById('f'),log=document.getElementById('log');
        f.addEventListener('invalid',function(e){if(e.cancelable&&!e.bubbles&&e.target.required)log.value+=e.target.id;},true);
        f.addEventListener('submit',function(e){log.value+='S';e.preventDefault();});
        </script>"#,640,400);
    let p = click(&mut engine, "b").unwrap();
    assert_eq!(read(&engine, "log"), "qc");
    assert!(
        p.display_list
            .commands
            .iter()
            .any(|c| matches!(c,op_paint::PaintCommand::Text{text,..} if text=="Заполните поле"))
    );
    engine.text_input("ok", 640, 400).unwrap();
    assert_eq!(read(&engine, "q"), "ok");
    assert!(
        engine
            .active_document
            .as_ref()
            .unwrap()
            .invalid_field
            .is_none()
    );
    let p = enter(&mut engine).unwrap().unwrap();
    assert_eq!(read(&engine, "log"), "qcc");
    assert!(
        p.display_list
            .commands
            .iter()
            .any(|c| matches!(c,op_paint::PaintCommand::Text{text,..} if text=="Сделайте выбор"))
    );
    press(&mut engine, " ").unwrap();
    click(&mut engine, "b").unwrap();
    assert_eq!(read(&engine, "log"), "qccS");
}

#[test]
fn invalid_cancel_suppresses_feedback_and_only_explicit_overrides_skip_validation() {
    for (form, button, result) in [
        ("", "", "i"),
        ("novalidate", "", "s"),
        ("", "formnovalidate", "s"),
    ] {
        let mut engine = Engine::new();
        engine.set_html_page(&format!(r#"<form id=f {form}>
        <input id=q><input id=log><button id=b {button}>Go</button></form>
        <script>var f=document.getElementById('f'),log=document.getElementById('log'),q=document.getElementById('q');
        q.required=true;
        q.addEventListener('invalid',function(e){{log.value+='i';e.preventDefault();}});
        f.addEventListener('submit',function(e){{log.value+='s';e.preventDefault();}});</script>"#),640,400);
        click(&mut engine, "b").unwrap();
        assert_eq!(read(&engine, "log"), result);
        assert!(
            engine
                .active_document
                .as_ref()
                .unwrap()
                .invalid_field
                .is_none()
        );
    }
}

#[test]
fn required_radio_checks_group_and_ignores_disabled_readonly_and_hidden_fields() {
    let mut engine = Engine::new();
    engine.set_html_page(
        r#"<form id=f>
      <input required disabled><input required readonly><input required type=hidden>
      <input type=radio name=g id=a><input type=radio name=g id=b required>
      <input id=log><button id=go>OK</button></form>
      <script>var f=document.getElementById('f'),log=document.getElementById('log');
      f.addEventListener('submit',function(e){log.value='ok';e.preventDefault();});
      </script>"#,
        640,
        400,
    );
    click(&mut engine, "go").unwrap();
    assert_eq!(read(&engine, "log"), "");
    click(&mut engine, "a").unwrap();
    click(&mut engine, "go").unwrap();
    assert_eq!(read(&engine, "log"), "ok");
}

#[test]
fn choices_example_works_offline_by_label_and_keyboard() {
    let mut engine = Engine::new();
    engine.set_html_page(
        include_str!("../../../../examples/forms/choices.html"),
        640,
        400,
    );
    assert_eq!(engine.active_title().as_deref(), Some("Прогулка на катере"));
    let first = click(&mut engine, "plan").unwrap();
    assert!(
        first
            .display_list
            .commands
            .iter()
            .any(|c| matches!(c,op_paint::PaintCommand::Text{text,..} if text=="Сделайте выбор"))
    );
    press(&mut engine, "ArrowDown").unwrap();
    press(&mut engine, "Tab").unwrap();
    press(&mut engine, " ").unwrap();
    press(&mut engine, "Tab").unwrap();
    press(&mut engine, " ").unwrap();
    press(&mut engine, "Tab").unwrap();
    press(&mut engine, "ArrowDown").unwrap();
    press(&mut engine, "Tab").unwrap();
    let result = enter(&mut engine).unwrap().unwrap();
    let painted = result
        .display_list
        .commands
        .iter()
        .filter_map(|command| match command {
            op_paint::PaintCommand::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        painted.contains("17:45") && painted.contains("маяка") && painted.contains("наушники"),
        "{painted}"
    );
    assert!(engine.navigation().entries().is_empty());
}

#[test]
fn dropdown_collapses_menus_and_updates_value_events_and_submission() {
    use op_paint::{DisplayList, PaintCommand};
    let mut engine = Engine::new();
    let display = engine.set_html_page(
        r#"<form id=f>
        <select id=s required name=region><option selected value="">Region
        <optgroup disabled><option>Blocked</optgroup>
        <option value=nl label="Amsterdam">Invisible<option value=fr>Paris</select>
        <input id=log><button id=b>Go</button></form>
        <script>
        var f=document.getElementById('f'),log=document.getElementById('log');
        f.addEventListener('input',function(e){log.value+=e.target.value;});
        f.addEventListener('change',function(e){log.value+=e.target.selectedIndex;});
        </script>"#,
        640,
        400,
    );
    let has = |list: &DisplayList, expected: &str| {
        list.commands
            .iter()
            .any(|op| matches!(op,PaintCommand::Text{text,..} if text==expected))
    };
    assert!(has(&display, "Region") && has(&display, "▾"));
    assert!(!has(&display, "Blocked") && !has(&display, "Paris"));
    click(&mut engine, "b").unwrap();
    assert!(
        engine
            .active_document
            .as_ref()
            .unwrap()
            .invalid_field
            .is_some()
    );
    let p = press(&mut engine, "ArrowDown").unwrap();
    assert!(has(&p.display_list, "Amsterdam"));
    assert_eq!(read(&engine, "log"), "nl2");
    click(&mut engine, "s");
    let menu = engine.take_select_menu().unwrap();
    assert_eq!(menu.selected, Some(2));
    assert!(menu.options[1].disabled);
    assert_eq!(menu.options[2].label, "Amsterdam");
    assert!(engine.take_select_menu().is_none());
    assert!(engine.choose_option(1, 640, 400).is_none());
    click(&mut engine, "s");
    engine.take_select_menu().unwrap();
    let p = engine.choose_option(3, 640, 400).unwrap();
    assert!(has(&p.display_list, "Paris"));
    press(&mut engine, "ArrowDown");
    assert_eq!(read(&engine, "log"), "nl2fr3");
    let doc = &engine.active_document.as_ref().unwrap().document;
    let a = activation(doc, find(doc, "b"), false).unwrap();
    assert_eq!(
        a.serialize(doc, "http://127.0.0.1/page")
            .unwrap()
            .unwrap()
            .url,
        "http://127.0.0.1/page?region=fr"
    );
}

#[test]
fn dropdown_keeps_page_compact_and_navigation_discards_pending_menu() {
    let mut engine = Engine::new();
    let html = format!(
        "<select style='display:block;width:125px' id=s><option>All Regions</option>{}</select><button id=b>First result</button>",
        "<option>Country</option>".repeat(120)
    );
    engine.set_html_page(&html, 360, 400);
    assert!(point(&engine, "b").1 < 90);
    click(&mut engine, "s");
    assert_eq!(engine.take_select_menu().unwrap().options.len(), 121);
    engine.set_html_page(&html, 360, 400);
    assert!(engine.choose_option(3, 360, 400).is_none());
    assert!(engine.take_select_menu().is_none());
}

#[test]
fn dropdown_disabled_controls_keep_labels_and_prevented_events_do_not_change_selection() {
    let mut engine = Engine::new();
    let list = engine.set_html_page(
        r#"<select disabled id=d><option>Disabled</select>
        <select id=s><option>One<option>Two</select>
        <script>
        var s=document.getElementById('s');
        s.addEventListener('click',function(e){e.preventDefault();});
        s.addEventListener('keydown',function(e){if(e.key==='ArrowDown')e.preventDefault();});
        </script>"#,
        640,
        400,
    );
    assert!(
        list.commands
            .iter()
            .any(|op| matches!(op,op_paint::PaintCommand::Text{text,..} if text=="Disabled"))
    );
    click(&mut engine, "d");
    assert!(engine.take_select_menu().is_none());
    click(&mut engine, "s");
    assert!(engine.take_select_menu().is_none());
    press(&mut engine, "ArrowDown");
    press(&mut engine, " ");
    let menu = engine.take_select_menu().unwrap();
    assert_eq!(menu.selected, Some(0));
    assert_eq!(menu.options[0].label, "One");
}
