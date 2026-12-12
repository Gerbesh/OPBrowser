use op_engine::Engine;
use op_paint::{DisplayList, PaintCommand};

fn has_text(list: &DisplayList, needle: &str) -> bool {
    list.commands
        .iter()
        .any(|cmd| matches!(cmd, PaintCommand::Text {text,..} if text.contains(needle)))
}

#[test]
fn shadow_button_inherits_vars_paints_icon_and_takes_focus() {
    let mut engine = Engine::new();
    let page = engine.set_html_page(
        r#"<style>button { display:none !important } x-find { --ink: #1248a0 }
            template { display:block }</style><body>
            <template><button>Hidden</button></template>
            <x-find><!-- open -->
            <template shadowrootmode="open">
                <style>
                    button { display:flex; color:var(--ink); width:92px }
                    button:focus-visible { background:#12882a }
                </style>
                <button>Find<svg width="24" height="24" viewBox="0 0 24 24"
                    fill="none" stroke="currentColor" stroke-width="2">
                    <circle cx="10" cy="10" r="7"/><path d="M15 15 L21 21"/>
                </svg></button>
            </template></x-find>
            <button>Outside</button>"#,
        640,
        320,
    );
    let highlighted = |list: &DisplayList| {
        list.commands.iter().any(|cmd| {
            matches!(cmd,
        PaintCommand::FillRect {color,..} if (color.r,color.g,color.b)==(18,136,42))
        })
    };
    assert!(!has_text(&page, "Hidden") && !has_text(&page, "Outside"));
    assert!(!highlighted(&page));
    assert!(page.commands.iter().any(|cmd| matches!(cmd,
        PaintCommand::Text {text,color,..} if text.contains("Find") && (color.r,color.g,color.b)==(18,72,160))));
    assert_eq!(
        page.commands
            .iter()
            .filter(|cmd| matches!(
                cmd,
                PaintCommand::Image {
                    width: 24,
                    height: 24,
                    ..
                }
            ))
            .count(),
        1
    );
    let focused = engine.focus_next(false, 640, 320).unwrap();
    assert!(highlighted(&focused.display_list));
}

#[test]
fn template_scripts_and_linked_styles_do_not_run_or_change_the_page() {
    let mut engine = Engine::new();
    let page = engine
        .navigate(
            "data:text/html,<body><div id='status'>Original</div>\
        <template><style>body{display:none}</style>\
        <link rel=stylesheet href='data:text/css,body{display:none}'>\
        <script>document.getElementById('status').textContent='Changed'</script></template>\
        <x-menu><template shadowrootmode=open><slot>Fallback</slot></template>Light</x-menu>",
            640,
            320,
        )
        .unwrap();
    assert!(has_text(&page.display_list, "Original"));
    assert!(has_text(&page.display_list, "Light"));
    assert!(!has_text(&page.display_list, "Fallback"));
    assert_eq!(engine.active_script_report().unwrap().executed, 0);
}

#[test]
fn keyboard_focus_opens_menu_keeps_panel_visible_and_closes_on_exit() {
    let mut engine = Engine::new();
    let page = engine.set_html_page(
        r#"<style>
        nav { display:flex; position:relative; width:400px }
        x-menu { display:contents }
        x-menu:not([loaded],:focus-within) [slot=panel] { display:none }
        [slot=panel] { position:absolute; left:0; right:0; background:#123456 }
        button { display:flex }
        </style><body><nav>
            <div>Logo</div><div><x-menu>
            <button>Topics</button><div slot="panel"><a href="notes.html">Notes</a></div>
            </x-menu></div><a href="help.html">Help</a></nav>"#,
        640,
        320,
    );
    assert!(!has_text(&page, "Notes"));
    let menu = engine.focus_next(false, 640, 320).unwrap();
    assert!(has_text(&menu.display_list, "Notes"));
    assert!(menu.display_list.commands.iter().any(|cmd| matches!(
        cmd, PaintCommand::FillRect {color, width:400,..}
            if (color.r,color.g,color.b) == (18,52,86)
    )));
    let link = engine.focus_next(false, 640, 320).unwrap();
    assert!(has_text(&link.display_list, "Notes"));
    let out = engine.focus_next(false, 640, 320).unwrap();
    assert!(!has_text(&out.display_list, "Notes"));
    assert!(has_text(&out.display_list, "Help"));
    let (x, y) = out
        .display_list
        .commands
        .iter()
        .find_map(|cmd| match cmd {
            PaintCommand::Text { text, x, y, .. } if text == "Topics" => Some((x + 1, y + 1)),
            _ => None,
        })
        .unwrap();
    let clicked = engine
        .click_at(x, y, 640, 320)
        .expect("button receives focus");
    assert!(has_text(&clicked.display_list, "Notes"));
}

#[test]
fn responsive_hosts_keep_their_own_icons_on_resize() {
    let mut engine = Engine::new();
    let page = engine.set_html_page(
        r#"<style>
        .wide { display:none }
        @media (min-width:500px) { .wide { display:block } .compact { display:none } }
        </style><body>
        <x-find class="wide"><template shadowrootmode="open"><button>
        <svg width="24" height="24"><circle cx="12" cy="12" r="9"/></svg>
        </button></template></x-find>
        <x-find class="compact"><template shadowrootmode="open"><button>
        <svg width="16" height="16"><circle cx="8" cy="8" r="6"/></svg>
        </button></template></x-find>"#,
        640,
        320,
    );
    let widths = |list: &DisplayList| {
        list.commands
            .iter()
            .filter_map(|cmd| match cmd {
                PaintCommand::Image { width, .. } => Some(*width),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(widths(&page), [24]);
    assert_eq!(widths(&engine.reflow(390, 320).unwrap().display_list), [16]);
    assert_eq!(widths(&engine.reflow(640, 320).unwrap().display_list), [24]);
}

#[test]
fn menu_link_navigates_at_its_painted_position_after_resize() {
    let mut engine = Engine::new();
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/css/declarative-controls.html");
    let initial = engine.navigate(source.to_str().unwrap(), 840, 480).unwrap();
    assert!(
        !initial.display_list.commands.iter().any(|cmd| matches!(cmd,
            PaintCommand::Text {links,..} if !links.is_empty()))
    );
    engine.focus_next(false, 840, 480).unwrap();
    engine.focus_next(false, 840, 480).unwrap();
    let compact = engine.reflow(390, 480).unwrap();
    let (x, y) = compact
        .display_list
        .commands
        .iter()
        .find_map(|cmd| match cmd {
            PaintCommand::Text { x, y, links, .. }
                if links.iter().any(|l| l.href == "vector-icons.html") =>
            {
                Some((x + 1, y + 1))
            }
            _ => None,
        })
        .expect("visible link in the open panel");
    let destination = engine
        .activate_link_at("vector-icons.html", x, y, 390, 480)
        .unwrap()
        .unwrap();
    assert!(engine.navigation().can_go_back());
    assert!(has_text(&destination.display_list, "Along the headland"));
}
