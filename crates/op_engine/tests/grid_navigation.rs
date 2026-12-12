use op_engine::Engine;
use op_paint::{DisplayList, PaintCommand};

fn background(list: &DisplayList, shade: u8) -> (i32, i32, i32, i32) {
    let mut boxes = list.commands.iter().filter_map(|command| match command {
        PaintCommand::FillRect {
            x,
            y,
            width,
            height,
            color,
        } if [color.r, color.g, color.b] == [shade; 3] => Some((*x, *y, *width, *height)),
        _ => None,
    });
    let rect = boxes
        .next()
        .unwrap_or_else(|| panic!("missing background {shade:#x}"));
    assert!(boxes.next().is_none(), "duplicate background {shade:#x}");
    rect
}

#[test]
fn media_reflow_rebuilds_grid_tracks_and_moves_the_following_block() {
    let mut engine = Engine::new();
    let wide = engine.set_html_page(
        r#"<style>
            nav { display:grid; grid-template-columns:min-content 1fr min-content;
                  gap:12px 10px; column-gap:20px; align-items:center;
                  justify-items:center; background:#111111 }
            .group { display:contents }
            .brand { width:48px; height:40px; background:#222222 }
            .menu { width:80px; height:20px; background:#333333 }
            .user { width:32px; height:24px; background:#444444 }
            .after { height:4px; background:#555555 }
            @media (max-width:480px) {
                nav { grid-template-columns:min-content 1fr }
                .menu { justify-self:start }
            }
        </style>
        <body><nav>
            <div class="brand"></div>
            <div class="group">
                <div class="menu"></div>
                <div class="user"></div>
            </div>
        </nav><div class="after"></div></body>"#,
        800,
        320,
    );
    let (x, y, width, height) = background(&wide, 0x11);
    assert_eq!(height, 40);
    assert_eq!(background(&wide, 0x22), (x, y, 48, 40));
    let middle = width - 48 - 32 - 2 * 20;
    assert_eq!(
        background(&wide, 0x33),
        (x + 48 + 20 + (middle - 80) / 2, y + 10, 80, 20)
    );
    assert_eq!(background(&wide, 0x44), (x + width - 32, y + 8, 32, 24));
    assert_eq!(background(&wide, 0x55), (x, y + 40, width, 4));

    let narrow = engine.reflow(480, 320).unwrap().display_list;
    let (x, y, narrow_width, height) = background(&narrow, 0x11);
    assert_eq!(width - narrow_width, 320);
    assert_eq!(height, 40 + 12 + 24);
    assert_eq!(background(&narrow, 0x22), (x, y, 48, 40));
    assert_eq!(background(&narrow, 0x33), (x + 48 + 20, y + 10, 80, 20));
    assert_eq!(background(&narrow, 0x44), (x + 8, y + 40 + 12, 32, 24));
    assert_eq!(background(&narrow, 0x55), (x, y + height, narrow_width, 4));
    assert_eq!(engine.reflow(800, 320).unwrap().display_list, wide);
}

#[test]
fn auto_rows_share_extra_height_and_stretch_within_item_limits() {
    let list = Engine::new().set_html_page(
        r#"<style>
            .grid { display:grid; width:220px; height:112px;
                    grid-template-columns:80px 120px; gap:12px 20px;
                    align-content:stretch; align-items:stretch; background:#111111 }
            .short { height:20px; background:#222222 }
            .fill { margin:3px 4px 5px 6px; background:#333333 }
            .capped { margin:2px 6px; max-height:34px; background:#444444 }
            .tall { height:40px; background:#555555 }
        </style>
        <div class="grid">
            <div class="short"></div><div class="fill"></div>
            <div class="capped"></div><div class="tall"></div>
        </div>"#,
        500,
        320,
    );
    let (x, y, width, height) = background(&list, 0x11);
    assert_eq!((width, height), (220, 112));
    // The 40px left after the intrinsic rows and gap adds 20px to each row.
    assert_eq!(background(&list, 0x22), (x, y, 80, 20));
    assert_eq!(background(&list, 0x33), (x + 106, y + 3, 110, 32));
    assert_eq!(background(&list, 0x44), (x + 6, y + 54, 68, 34));
    assert_eq!(background(&list, 0x55), (x + 100, y + 52, 120, 40));
}

#[test]
fn rtl_places_the_first_track_on_the_right_and_reverses_inline_alignment() {
    let list = Engine::new().set_html_page(
        r#"<style>
            .grid { display:grid; direction:rtl; width:240px;
                    grid-template-columns:80px 120px; gap:10px 12px;
                    justify-items:start; background:#111111 }
            .first { width:20px; height:18px; margin-right:6px; background:#222222 }
            .second { width:28px; height:18px; margin-left:8px;
                      justify-self:end; background:#333333 }
            .third { width:30px; height:14px; margin:0 auto; background:#444444 }
        </style>
        <div class="grid">
            <div class="first"></div><div class="second"></div><div class="third"></div>
        </div>"#,
        500,
        320,
    );
    let (x, y, width, height) = background(&list, 0x11);
    assert_eq!((width, height), (240, 42));
    assert_eq!(background(&list, 0x22), (x + 240 - 6 - 20, y, 20, 18));
    assert_eq!(background(&list, 0x33), (x + 28 + 8, y, 28, 18));
    assert_eq!(background(&list, 0x44), (x + 160 + 25, y + 28, 30, 14));
}

#[test]
fn ordered_full_row_spans_centered_tracks_after_a_partial_row() {
    let list = Engine::new().set_html_page(
        r#"<style>
            .grid { display:grid; width:260px; grid-template-columns:80px 100px;
                    gap:6px 20px; justify-content:center; background:#111111 }
            .first { order:-1; height:18px; background:#222222 }
            .banner { grid-column:1/-1; height:14px; background:#333333 }
            .left { order:1; height:10px; background:#444444 }
            .right { order:1; height:22px; background:#555555 }
        </style>
        <div class="grid">
            <div class="left"></div><div class="banner"></div>
            <div class="first"></div><div class="right"></div>
        </div>"#,
        500,
        320,
    );
    let (x, y, width, height) = background(&list, 0x11);
    assert_eq!((width, height), (260, 66));
    assert_eq!(background(&list, 0x22), (x + 30, y, 80, 18));
    assert_eq!(background(&list, 0x33), (x + 30, y + 24, 200, 14));
    assert_eq!(background(&list, 0x44), (x + 30, y + 44, 80, 10));
    assert_eq!(background(&list, 0x55), (x + 130, y + 44, 100, 22));
}

#[test]
fn end_alignment_in_the_second_row_moves_both_child_ink_and_its_clip() {
    let list = Engine::new().set_html_page(
        r#"<style>
            .grid { display:grid; grid-template-columns:80px 90px;
                    gap:8px 10px; align-items:end; background:#111111 }
            .banner { grid-column:1/-1; height:20px }
            .tall { height:42px }
            .window { width:80px; height:16px; overflow:hidden; background:#222222 }
            .ink { width:132px; height:36px; background:#333333 }
        </style>
        <div class="grid">
            <div class="banner"></div><div class="tall"></div>
            <div class="window"><div class="ink"></div></div>
        </div>"#,
        500,
        320,
    );
    let (x, y, _, height) = background(&list, 0x11);
    assert_eq!(height, 70);
    let window = background(&list, 0x22);
    assert_eq!(window, (x + 90, y + 54, 80, 16));
    let (clip, left, top) = list
        .commands
        .iter()
        .find_map(|command| {
            let PaintCommand::Clipped { rect, command } = command else {
                return None;
            };
            match command.as_ref() {
                PaintCommand::FillRect {
                    x,
                    y,
                    width: 132,
                    height: 36,
                    color,
                } if color.r == 0x33 => Some((rect, *x, *y)),
                _ => None,
            }
        })
        .expect("clipped child background");
    assert_eq!((clip.x, clip.y, clip.width, clip.height), window);
    assert_eq!((left, top), (clip.x, clip.y));
}

#[test]
fn auto_columns_keep_their_preferred_width_under_center_justification() {
    let list = Engine::new().set_html_page(
        r#"<style>.grid {display:grid; grid-template-columns:auto auto; justify-content:center;
                  gap:10px; width:240px; background:#111111}
            .a {width:50px; height:40px; background:#222222}
            .b {width:80px; overflow:hidden; background:#333333}
            .child {width:90px; height:12px; background:#444444}
        </style><div class="grid"><div class="a"></div><div class="b"><div class="child"></div></div></div>"#,
        500, 300,
    );
    let (x, y, _, _) = background(&list, 0x11);
    assert_eq!(background(&list, 0x22), (x + 50, y, 50, 40));
    assert_eq!(background(&list, 0x33), (x + 110, y, 80, 40));
    assert!(list.commands.iter().any(|command| matches!(command,
        PaintCommand::Clipped { rect, .. } if (rect.x, rect.y, rect.width, rect.height) == (x + 110,y,80,40)
    )));
}

#[test]
fn unsupported_placement_keeps_the_entire_content_in_block_flow() {
    for unsupported in [
        "grid-template-rows:1fr 2fr",
        "grid-auto-flow:dense",
        "grid-template-areas:'a b'",
    ] {
        let list = Engine::new().set_html_page(
            &format!(
                "<style>section{{display:grid;grid-template-columns:1fr 1fr;{unsupported}}}
                div{{height:20px}} .a{{background:#111111}} .b{{background:#222222}}</style>
                <section><div class='a'></div><div class='b'></div></section>"
            ),
            500,
            300,
        );
        let (x, y, width, _) = background(&list, 0x11);
        assert_eq!(
            background(&list, 0x22),
            (x, y + 20, width, 20),
            "{unsupported}"
        );
    }
}

#[test]
fn min_content_reserves_both_inline_icons_and_the_unwrapped_label() {
    let list = Engine::new().set_html_page(
        r#"<style>nav {display:grid; grid-template-columns:min-content 1fr; column-gap:10px}
            a {white-space:nowrap; background:#222222}
            .rest {background:#333333; height:24px}
        </style><body><nav><a href='target'><svg width='22' height='20'><path d='M0 0H22V20Z'/></svg>Fieldwork<svg width='14' height='16'><path d='M0 0H14V16Z'/></svg></a><div class='rest'></div></nav></body>"#,
        500, 300,
    );
    let (left, _, width, _) = background(&list, 0x22);
    let (next, _, _, _) = background(&list, 0x33);
    let icons: Vec<_> = list
        .commands
        .iter()
        .filter_map(|command| match command {
            PaintCommand::Image { x, width, .. } => Some((*x, *width)),
            _ => None,
        })
        .collect();
    assert_eq!(icons.len(), 2);
    assert_eq!(icons[0], (left, 22));
    assert_eq!(icons[1], (left + width - 14, 14));
    assert!(width > 36);
    assert_eq!(next, left + width + 10);
}

#[test]
fn linked_svg_and_text_keep_distinct_grid_hit_targets_after_resize() {
    // Relative navigation needs a document address, so use a local page.
    struct Fixture(std::path::PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            for name in ["index.html", "home.html", "guides.html", "help.html"] {
                let _ = std::fs::remove_file(self.0.join(name));
            }
            let _ = std::fs::remove_dir(&self.0);
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("opbrowser-grid-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let fixture = Fixture(path);
    let index = fixture.0.join("index.html");
    std::fs::write(
        &index,
        r#"<style>
            nav { display:grid; grid-template-columns:min-content 1fr min-content;
                  column-gap:18px; justify-items:center; align-items:center; background:#111111 }
            .brand { display:flex }
            .group { display:contents }
            .guides { background:#333333 }
            .help { background:#444444 }
        </style>
        <body><nav>
            <a class="brand" href="home.html"><svg width="32" height="24" viewBox="0 0 32 24"
                fill="currentColor"><path d="M0 0H32V24H0Z"/></svg></a>
            <div class="group">
                <a class="guides" href="guides.html">Guides</a>
                <a class="help" href="help.html">Help</a>
            </div>
        </nav></body>"#,
    )
    .unwrap();
    let mut engine = Engine::new();
    engine.navigate(index.to_str().unwrap(), 800, 320).unwrap();
    let list = engine.reflow(420, 320).unwrap().display_list;
    let (x, y, width, height) = background(&list, 0x11);
    let (logo_x, logo_y) = list
        .commands
        .iter()
        .find_map(|command| match command {
            PaintCommand::Image {
                x,
                y,
                width: 32,
                height: 24,
                href: Some(href),
                ..
            } if href == "home.html" => Some((*x, *y)),
            _ => None,
        })
        .expect("linked SVG logo");
    assert_eq!((logo_x, logo_y), (x, y + (height - 24) / 2));
    let (guides_x, guides_y, guides_width, _) = background(&list, 0x33);
    let (help_x, help_y, help_width, _) = background(&list, 0x44);
    assert!(guides_width > 0 && help_width > 0);
    assert!(logo_x + 32 + 18 <= guides_x);
    assert!(guides_x + guides_width + 18 <= help_x);
    assert_eq!(help_x + help_width, x + width);
    assert_eq!(guides_y, help_y);
    assert_eq!(
        guides_x,
        x + 32 + (width - 32 - help_width - guides_width) / 2
    );

    for (href, label, left) in [
        ("guides.html", "Guides", guides_x),
        ("help.html", "Help", help_x),
    ] {
        let painted = list.commands.iter().any(|command| {
            let PaintCommand::Text { x, text, links, .. } = command else {
                return false;
            };
            *x == left
                && text == label
                && links
                    .iter()
                    .any(|span| span.href == href && &text[span.start..span.end] == label)
        });
        assert!(painted, "painted link for {label}");
    }

    // Click the rightmost link first, before back navigation rebuilds the hit regions.
    for (href, left, top) in [
        ("help.html", help_x, help_y),
        ("guides.html", guides_x, guides_y),
        ("home.html", logo_x, logo_y),
    ] {
        std::fs::write(fixture.0.join(href), format!("<p>{href}</p>")).unwrap();
        let target = engine
            .activate_link_at(href, left + 2, top + 2, 420, 320)
            .unwrap()
            .expect("link should navigate");
        assert!(
            target
                .display_list
                .commands
                .iter()
                .any(|command| matches!(command,
                    PaintCommand::Text { text, .. } if text == href
                )),
            "destination for {href}"
        );
        assert_eq!(
            engine.go_back(420, 320).unwrap().unwrap().display_list,
            list
        );
    }
}
