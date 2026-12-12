use op_css::{collect_author_styles, compute_styles};
use op_html::parse_document;
use op_layout::{
    ApproximateTextMeasurer, BoxDecoration, ImageResources, LayoutTree,
    layout_document_with_computed_styles_and_metrics,
};

fn layout(html: &str, width: i32) -> LayoutTree {
    let document = parse_document(html);
    let styles = compute_styles(&document, &collect_author_styles(&document).styles);
    layout_document_with_computed_styles_and_metrics(
        &document,
        width,
        &ImageResources::new(),
        &styles,
        &mut ApproximateTextMeasurer,
    )
}

fn rect(tree: &LayoutTree, shade: u8) -> &BoxDecoration {
    let mut boxes = tree.box_decorations.iter().filter(|item| {
        let color = item.background;
        [color.red, color.green, color.blue] == [shade; 3]
    });
    let item = boxes
        .next()
        .unwrap_or_else(|| panic!("missing box {shade:#x}"));
    assert!(
        boxes.next().is_none(),
        "duplicate box {shade:#x} after flex sizing"
    );
    item
}

#[test]
fn absolute_panel_in_a_resized_tab_uses_menu_padding_box_and_static_y() {
    let html = r#"<style>
        nav { display:flex; position:relative; margin-left:43px; padding:4px 8px;
              border:2px solid black; gap:14px; background:#111111 }
        .first { flex:0 0 70px; height:40px }
        .tab { flex:1 1 0%; overflow:hidden; background:#222222 }
        .dropdown { display:contents }
        .button { display:block; height:32px; background:#333333 }
        .panel { position:absolute; left:0; right:0; height:50px; background:#444444 }
        .after { height:8px; background:#555555 }
    </style>
    <body><nav>
        <div class="first"></div>
        <div class="tab"><div class="dropdown">
            <button class="button">Menu</button>
            <div class="panel">Panel</div>
        </div></div>
    </nav><div class="after"></div></body>"#;
    for width in [820, 480] {
        let tree = layout(html, width);
        let menu = rect(&tree, 0x11);
        let tab = rect(&tree, 0x22);
        let button = rect(&tree, 0x33);
        let panel = rect(&tree, 0x44);
        assert_eq!(tab.x, menu.x + 2 + 8 + 70 + 14);
        assert_eq!(tab.height, 40);
        assert_eq!(panel.x, menu.x + 2);
        assert_eq!(panel.width, menu.width - 4);
        assert_eq!(panel.y, button.y + button.height);
        assert_eq!(rect(&tree, 0x55).y, menu.y + menu.height);
        // The clipped tab is between the panel and its containing block.
        // Its own content is clipped, but the menu-wide panel can escape.
        let labels: Vec<_> = tree
            .text_boxes
            .iter()
            .zip(&tree.clips.text)
            .map(|(text, clip)| (text.text.as_str(), clip.is_some()))
            .collect();
        assert_eq!(labels, [("Menu", true), ("Panel", false)]);
    }
}

#[test]
fn nested_static_flex_items_pass_absolute_insets_to_the_outer_positioned_block() {
    let tree = layout(
        r#"<style>
            .host { position:relative; width:420px; height:90px; background:#111111 }
            .row { display:flex; justify-content:flex-end; width:320px; margin-left:34px }
            .group { display:flex; width:220px; justify-content:flex-end }
            .item { width:80px; height:28px; background:#222222 }
            .panel { position:absolute; right:9px; top:6px; width:50%; height:24px;
                     background:#333333 }
            .marker { position:absolute; width:18px; height:10px; background:#444444 }
        </style>
        <body><div class="host"><div class="row"><div class="group">
            <div class="item"><div class="panel"></div><div class="marker"></div></div>
        </div></div></div></body>"#,
        740,
    );
    let host = rect(&tree, 0x11);
    let item = rect(&tree, 0x22);
    let panel = rect(&tree, 0x33);
    let marker = rect(&tree, 0x44);
    assert_eq!(panel.width, host.width / 2);
    assert_eq!(panel.x + panel.width, host.x + host.width - 9);
    assert_eq!(panel.y, host.y + 6);
    assert_eq!((marker.x, marker.y), (item.x, item.y));
}

#[test]
fn relative_inner_box_keeps_its_own_clip_and_fixed_insets_use_the_viewport() {
    let tree = layout(
        r#"<style>
            .row { display:flex; position:relative; width:320px; justify-content:flex-end }
            .item { width:100px }
            .local { position:relative; width:80px; height:20px; overflow:hidden;
                     background:#111111 }
            .panel { position:absolute; left:4px; right:6px; top:8px; height:40px;
                     background:#222222 }
            .pinned { position:fixed; right:7px; top:9px; width:28px; height:12px;
                      background:#333333 }
        </style>
        <body><div class="row"><div class="item">
            <div class="local"><div class="panel"></div><div class="pinned"></div></div>
        </div></div></body>"#,
        740,
    );
    let local = rect(&tree, 0x11);
    let panel = rect(&tree, 0x22);
    let pinned = rect(&tree, 0x33);
    assert_eq!(
        (panel.x, panel.y, panel.width),
        (local.x + 4, local.y + 8, 70)
    );
    let clip = |item: &BoxDecoration| {
        let index = tree.box_decorations.iter().position(|b| b == item).unwrap();
        tree.clips.decorations[index]
    };
    let bounds = clip(panel).expect("relative ancestor clip");
    assert_eq!(
        (bounds.x, bounds.y, bounds.width, bounds.height),
        (local.x, local.y, 80, 20)
    );
    assert_eq!((pinned.x, pinned.y), (740 - 7 - 28, 9));
    assert!(clip(pinned).is_none());
}
