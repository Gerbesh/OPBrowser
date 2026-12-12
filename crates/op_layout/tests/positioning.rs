use op_css::{collect_author_styles, compute_styles};
use op_html::parse_document;
use op_layout::{
    ApproximateTextMeasurer, BoxDecoration, GeneratedImageResources, ImageResources, LayoutTree,
    layout_document_with_axis_scrolling,
};
use std::collections::HashMap;

fn layout(html: &str, left: i32, top: i32) -> LayoutTree {
    let doc = parse_document(html);
    let styles = compute_styles(&doc, &collect_author_styles(&doc).styles);
    let mut x = HashMap::new();
    let mut y = HashMap::new();
    let mut nodes = vec![doc.root()];
    while let Some(node) = nodes.pop() {
        if doc.element(node).is_some_and(|e| {
            e.attributes
                .iter()
                .any(|a| a.name == "id" && a.value == "scroller")
        }) {
            x.insert(node.index(), left);
            y.insert(node.index(), top);
        }
        nodes.extend(doc.children(node));
    }
    let images = ImageResources::new();
    layout_document_with_axis_scrolling(
        &doc,
        800,
        600,
        (&images, &images),
        &GeneratedImageResources::default(),
        (&styles, &y, &x),
        &mut ApproximateTextMeasurer,
    )
}

fn rect(page: &LayoutTree, shade: u8) -> &BoxDecoration {
    page.box_decorations
        .iter()
        .find(|item| {
            let c = item.background;
            [c.red, c.green, c.blue] == [shade; 3]
        })
        .unwrap_or_else(|| panic!("missing box {shade:x}"))
}

#[test]
fn body_css_replaces_only_the_declared_page_offsets() {
    for (css, expected) in [
        ("", (32, 28, 736, 72)),
        ("margin:0", (0, 0, 800, 20)),
        ("--g:5%; margin:0 var(--g)", (40, 0, 720, 20)),
        ("direction:rtl;margin-inline-start:5px", (32, 28, 763, 72)),
        ("margin:unknown", (32, 28, 736, 72)),
    ] {
        let page = layout(
            &format!("<body style='{css}'><div style='height:20px;background:#111'></div></body>"),
            0,
            0,
        );
        let b = rect(&page, 17);
        assert_eq!((b.x, b.y, b.width, page.content_height), expected, "{css}");
    }
}

#[test]
fn absolute_descendants_cross_static_floats_to_the_nearest_positioned_inline() {
    for (float_style, expected) in [("", (7, 57)), ("position:relative;", (7, 40))] {
        let page = layout(
            &format!(
                "<body style='margin:0'><div><span style='position:relative;left:7px;padding-left:57px'><div style='float:left;width:40px;{float_style}'><div style='position:absolute;left:0;right:0;top:0;height:20px;background:#111'></div></div></span></div></body>"
            ),
            0,
            0,
        );
        let b = rect(&page, 17);
        assert_eq!((b.x, b.width), expected, "{float_style}");
    }
}

#[test]
fn a_table_cell_bottom_edge_is_not_a_line_box_in_its_parent() {
    let render = |contents: &str| {
        layout(
            &format!(
                "<div style='display:inline-block;width:110px;height:130px;background:#111'>{contents}</div><div>after</div>"
            ),
            0,
            0,
        )
    };
    let empty = render("");
    for cell in [
        "<div style='width:34px;height:24px'></div>",
        "<div style='position:absolute;width:34px;height:24px'>label</div>",
    ] {
        let page = render(&format!(
            "<table><tbody style='position:relative;left:10px'><tr><td>{cell}</td></tr></tbody></table>"
        ));
        assert_eq!(rect(&page, 17).y, rect(&empty, 17).y);
        assert_eq!(
            page.text_boxes.last().unwrap().y,
            empty.text_boxes.last().unwrap().y
        );
    }
}

#[test]
fn physical_insets_and_sizes_use_the_actual_padding_box_for_mixed_calc() {
    for width in [140, 320] {
        let page=layout(&format!("<div style='position:relative;width:{width}px;height:80px;padding:10px;background:#111'>
          <div style='position:absolute;--gap:12px;left:calc(50% - var(--gap));top:calc(30% - 5px);
          width:calc(50% + 4px);height:calc(100% - 28px);background:#222'></div></div>"),0,0);
        let outer = rect(&page, 17);
        let child = rect(&page, 34);
        assert_eq!(child.x - outer.x, (width + 20) / 2 - 12);
        assert_eq!(child.y - outer.y, 25);
        assert_eq!(child.width, (width + 20) / 2 + 4);
        assert_eq!(child.height, 72);
    }
}

#[test]
fn sticky_moves_ink_and_hits_in_both_axes_without_displacing_siblings() {
    let html="<div id=scroller style='width:180px;height:90px;overflow:auto;background:#111'>
        <div style='height:20px'></div>
        <div style='position:sticky;left:10px;top:10%;width:40px;height:24px;background:#222'>go</div>
        <div style='height:250px;width:350px;background:#333'></div></div>";
    let initial = layout(html, 0, 0);
    let moved = layout(html, 70, 50);
    let outer = rect(&moved, 17);
    let pin = rect(&moved, 34);
    assert_eq!((pin.x - outer.x, pin.y - outer.y), (10, 9));
    assert_eq!(rect(&initial, 34).y - outer.y, 20);
    assert_eq!(rect(&moved, 51).y, rect(&initial, 51).y - 50);
    assert_eq!(
        moved.text_boxes[0].y - pin.y,
        initial.text_boxes[0].y - rect(&initial, 34).y
    );
    assert_eq!(moved.scroll_containers[0].max_scroll_top, 204);
    assert!(
        moved
            .click_regions
            .iter()
            .any(|hit| hit.x == pin.x && hit.y == pin.y && hit.width == 40 && hit.height == 24)
    );
    assert!(pin.paint_key.is_some());
}

#[test]
fn sticky_is_constrained_to_parent_and_nearest_scrollport() {
    let page=layout("<div id=scroller style='width:200px;height:100px;overflow:auto;background:#111'>
        <div style='height:120px'><div style='position:sticky;top:40px;height:30px;background:#222'></div></div>
        <div style='overflow:hidden;height:60px;background:#333'>
        <div style='height:80px'></div><div style='position:sticky;bottom:5px;height:15px;background:#444'></div></div>
        <div style='height:150px'></div></div>",0,80);
    assert_eq!(rect(&page, 34).y - rect(&page, 17).y, 10);
    assert_eq!(rect(&page, 68).y - rect(&page, 51).y, 40);
}

#[test]
fn relative_block_hit_area_translates_once_with_the_border_box() {
    let page = layout(
        "<div style='position:relative;width:35px;height:23px;background:#222;left:19px;top:12px'></div>",
        0,
        0,
    );
    let b = rect(&page, 34);
    assert!(
        page.click_regions
            .iter()
            .any(|hit| hit.width == 35 && hit.height == 23 && hit.x == b.x && hit.y == b.y)
    );
}

#[test]
fn absolute_dropdown_uses_its_resolved_content_box_once() {
    let dropdown = |size: &str| {
        let html = format!(
            r#"<style>body{{margin:0}}div{{position:relative;width:210px;height:80px}}
        select{{position:absolute;box-sizing:border-box;left:5px;top:5px;{size}}}</style>
        <div><select><option>Paris</option></select></div>"#
        );
        let page = layout(&html, 0, 0);
        let item = |s: &str| {
            let text = page.text_boxes.iter().find(|t| t.text == s).unwrap();
            (text.x, text.y, text.width, text.height)
        };
        (item("Paris"), item("▾"))
    };
    let expected = dropdown("width:200px;height:70px");
    assert_eq!(dropdown("right:5px;bottom:5px"), expected);
    assert_eq!(
        dropdown("width:calc(100% - 10px);height:calc(100% - 10px)"),
        expected
    );
    let (_, (x, y, w, _)) = expected;
    assert!(x + w >= 199 && y > 20, "{expected:?}");
}
