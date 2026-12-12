//! Drive the server in examples/php/routes with real OPBrowser navigation.
//! Only a loopback port is accepted. No data leaves this computer.
use op_engine::{Engine, RenderedPage};
use op_paint::PaintCommand;

fn visible(page: &RenderedPage, expected: &str) {
    let painted = page
        .display_list
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            PaintCommand::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        painted.contains(expected),
        "missing {expected:?} in {painted:?}"
    );
}

fn send(engine: &mut Engine, text: &str) -> RenderedPage {
    engine
        .focus_next(false, 1000, 700)
        .expect("focus form field");
    engine.text_input(text, 1000, 700).expect("edit form field");
    engine
        .activate_focused(1000, 700)
        .expect("submit form")
        .expect("new page")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port = std::env::args()
        .nth(1)
        .ok_or("expected loopback port")?
        .parse::<u16>()?;
    let url = format!("http://127.0.0.1:{port}/index.php");
    let mut engine = Engine::new();
    let page = engine.navigate(&url, 1000, 700)?;
    visible(&page, "Выходной у воды");
    let get = send(&mut engine, "Маяк + море");
    assert!(get.address.contains("?place=%D0%9C") && get.address.contains("+%2B+"));
    visible(&get, "Маяк + море");
    let post = send(&mut engine, "Кофе & чай");
    assert_eq!(post.address, url);
    visible(&post, "Маяк + море");
    visible(&post, "Кофе & чай");
    visible(&post, "Заметка к прогулке");
    let reload = engine.reload(1000, 700)?.expect("reload GET");
    assert_eq!(reload.address, url);
    visible(&reload, "Где встретимся?");
    println!("PHP forms passed: GET, POST, UTF-8, hidden controls, reload without POST");
    Ok(())
}
