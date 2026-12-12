use op_css::{collect_author_styles, compute_styles};
use op_html::parse_document;
use op_layout::{
    ApproximateTextMeasurer, BoxDecoration, ImageResources, LayoutTree,
    layout_document_with_computed_styles_and_metrics,
};

fn layout(html: &str) -> LayoutTree {
    let document = parse_document(html);
    let styles = compute_styles(&document, &collect_author_styles(&document).styles);
    layout_document_with_computed_styles_and_metrics(
        &document,
        600,
        &ImageResources::new(),
        &styles,
        &mut ApproximateTextMeasurer,
    )
}

fn background(tree: &LayoutTree, shade: u8) -> &BoxDecoration {
    tree.box_decorations
        .iter()
        .find(|item| {
            let color = item.background;
            [color.red, color.green, color.blue] == [shade; 3]
        })
        .unwrap_or_else(|| panic!("missing background {shade:#x}"))
}

#[test]
fn column_flex_item_encloses_floats_before_ancestor_overflow_clipping() {
    let tree = layout(
        r#"<style>
            body { overflow-y:scroll }
            .page { display:flex; flex-direction:column; width:400px; background:#111111 }
            .header { height:32px }
            .columns { flex:1; background:#222222 }
            .side { float:right; width:120px; height:72px; background:#333333 }
            .feed { float:left; width:280px; height:154px; background:#444444 }
            .footer { height:18px; background:#555555 }
        </style>
        <body><div class="page">
            <div class="header"></div>
            <div class="columns">
                <div class="side"></div><div class="feed">Feed</div>
            </div>
            <div class="footer"></div>
        </div></body>"#,
    );
    let page = background(&tree, 0x11);
    let columns = background(&tree, 0x22);
    let side = background(&tree, 0x33);
    let feed = background(&tree, 0x44);
    let footer = background(&tree, 0x55);
    assert_eq!(columns.height, 154);
    assert_eq!(columns.y, page.y + 32);
    assert_eq!((feed.y, side.y), (columns.y, columns.y));
    assert_eq!((feed.width, side.width), (280, 120));
    assert_eq!(feed.x + feed.width, side.x);
    assert_eq!(footer.y, feed.y + feed.height);
    assert_eq!(page.height, 32 + 154 + 18);

    let index = tree
        .text_boxes
        .iter()
        .position(|t| t.text == "Feed")
        .unwrap();
    let text = &tree.text_boxes[index];
    let clip = tree.clips.text[index].expect("ancestor overflow clip");
    assert!(text.y >= clip.y && text.y + text.height <= clip.y + clip.height);
}

#[test]
fn row_flex_items_include_floated_descendant_margins_and_respect_max_height() {
    for display in ["block", "inline", "list-item"] {
        let tree = layout(&format!(
            r#"<style>
                .row {{ display:flex; align-items:flex-start; background:#111111 }}
                .cell {{ display:{display}; width:120px; background:#222222 }}
                .limited {{ width:100px; max-height:42px; background:#333333 }}
                .float {{ float:left; width:60px; height:80px; margin-bottom:6px }}
                .after {{ height:8px; background:#444444 }}
            </style>
            <body><div class="row">
                <div class="cell"><div class="float"></div></div>
                <div class="limited"><div class="float"></div></div>
            </div><div class="after"></div></body>"#
        ));
        let row = background(&tree, 0x11);
        assert_eq!(background(&tree, 0x22).height, 86, "{display}");
        assert_eq!(background(&tree, 0x33).height, 42, "{display}");
        assert_eq!(row.height, 86, "{display}");
        assert_eq!(background(&tree, 0x44).y, row.y + 86, "{display}");
    }
}

#[test]
fn opposing_floats_resolve_percentages_against_the_same_containing_block() {
    for (first, second) in [("left", "right"), ("right", "left")] {
        let tree = layout(&format!(
            r#"<style>
                .columns {{ display:flow-root; width:400px; background:#111111 }}
                .left {{ float:left; width:70%; box-sizing:border-box; padding-right:5%;
                         height:64px; background:#222222 }}
                .right {{ float:right; width:25%; margin-left:5%; height:40px; background:#333333 }}
                .child {{ height:10px; background:#444444 }}
            </style>
            <body><div class="columns">
                <div class="{first}"><div class="child"></div></div>
                <div class="{second}"><div class="child"></div></div>
            </div></body>"#
        ));
        let parent = background(&tree, 0x11);
        let left = background(&tree, 0x22);
        let right = background(&tree, 0x33);
        assert_eq!((left.width, right.width), (280, 100), "first: {first}");
        assert_eq!((left.x, right.x), (parent.x, parent.x + 300));
        assert_eq!((left.y, right.y), (parent.y, parent.y));
        assert!(
            tree.box_decorations.iter().any(|item| {
                item.background.red == 0x44 && item.x == left.x && item.width == 260
            })
        );
    }
}

#[test]
fn rounding_half_pixel_float_widths_keeps_the_pair_on_one_line() {
    let tree = layout(
        r#"<style>
            .columns { display:flow-root; width:401px; background:#111111 }
            .left { float:left; width:50%; height:24px; background:#222222 }
            .right { float:right; width:50%; height:24px; background:#333333 }
        </style>
        <body><div class="columns"><div class="left"></div><div class="right"></div></div></body>"#,
    );
    let left = background(&tree, 0x22);
    let right = background(&tree, 0x33);
    assert_eq!(left.y, right.y);
    assert_eq!(left.x + left.width, right.x);
    assert_eq!(left.width + right.width, 401);
}

#[test]
fn percentage_float_that_cannot_fit_moves_below_the_previous_float() {
    let tree = layout(
        r#"<style>
            .columns { display:flow-root; width:400px; background:#111111 }
            .left { float:left; width:60%; height:32px; background:#222222 }
            .right { float:right; width:50%; height:20px; background:#333333 }
        </style>
        <body><div class="columns"><div class="left"></div><div class="right"></div></div></body>"#,
    );
    let parent = background(&tree, 0x11);
    let left = background(&tree, 0x22);
    let right = background(&tree, 0x33);
    assert_eq!((left.width, right.width), (240, 200));
    assert_eq!((right.x, right.y), (parent.x + 200, left.y + 32));
    assert_eq!(parent.height, 52);
}
