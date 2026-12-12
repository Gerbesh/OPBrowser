use op_css::{collect_author_styles, compute_styles};
use op_html::parse_document;
use op_image::RasterImage;
use op_layout::{
    ApproximateTextMeasurer, BoxDecoration, ImageResources, LayoutTree,
    layout_document_with_computed_styles_and_metrics,
};
use std::sync::Arc;

fn layout(html: &str, width: i32) -> LayoutTree {
    let doc = parse_document(html);
    let computed = compute_styles(&doc, &collect_author_styles(&doc).styles);
    let mut images = ImageResources::new();
    for node in (0..doc.len()).filter_map(|index| doc.node_id(index)) {
        if doc.element(node).is_some_and(|e| e.tag_name == "img") {
            images.insert(
                node,
                Arc::new(RasterImage::from_premultiplied_bgra(4, 5, vec![255; 80]).unwrap()),
            );
        }
    }
    layout_document_with_computed_styles_and_metrics(
        &doc,
        width,
        &images,
        &computed,
        &mut ApproximateTextMeasurer,
    )
}

fn background(layout: &LayoutTree, red: u8) -> &BoxDecoration {
    layout
        .box_decorations
        .iter()
        .find(|b| b.background.red == red)
        .unwrap()
}

#[test]
fn static_svg_reserves_the_clipped_absolute_image_area_across_widths() {
    let html = r#"<style>
        .crop { max-height:450px; overflow:hidden; background:#110000 }
        figure { position:relative; margin:0; line-height:0; overflow:hidden; background:#220000 }
        svg { max-width:100% }
        .overlay { position:absolute; top:0; right:0; bottom:0; left:0 }
        a { display:block }
        a, img { width:100%; height:100% }
        footer { background:#330000; height:12px }
    </style><body><div class="crop"><figure>
        <svg aria-hidden="true" width="640" height="100%" viewBox="0 0 640 800">
            <rect width="640" height="800"/>
        </svg>
        <div class="overlay"><a><img></a></div>
    </figure></div><footer></footer></body>"#;
    for (width, height) in [(640, 800), (320, 400), (240, 300)] {
        let tree = layout(html, width + 64);
        let crop = background(&tree, 0x11);
        let frame = background(&tree, 0x22);
        let footer = background(&tree, 0x33);
        assert_eq!((frame.width, frame.height), (width, height));
        assert_eq!(crop.height, height.min(450));
        assert_eq!(footer.y, crop.y + crop.height);
        assert_eq!(tree.image_boxes.len(), 1);
        let image = &tree.image_boxes[0];
        assert_eq!((image.width, image.height), (width, height));
        let clip = tree.clips.images[0].unwrap();
        assert_eq!((clip.x, clip.y), (image.x, image.y));
        assert_eq!((clip.width, clip.height), (width, height.min(450)));
    }
}

#[test]
fn empty_svg_uses_css_before_attributes_and_retains_its_viewbox_ratio_without_pixels() {
    let tree = layout(
        r#"<style>
            svg { display:block; background:#110000; width:50% }
            svg + svg { display:inline-block; background:#220000; width:80px }
        </style><body>
        <svg width="20px" viewBox="-4, 0, 4.5, 3"></svg>
        <svg viewBox="0 0 2 1"></svg>
        </body>"#,
        544,
    );
    assert!(tree.image_boxes.is_empty());
    let block = background(&tree, 0x11);
    let inline = background(&tree, 0x22);
    assert_eq!((block.width, block.height), (240, 160));
    assert_eq!((inline.width, inline.height), (80, 40));
}

#[test]
fn malformed_viewboxes_and_text_content_do_not_become_blank_images() {
    for viewbox in ["0 0 2", "0 0 -2 1", "0 0 2 0", "0 0 NaN 1", "0 0 2 1 4"] {
        let tree = layout(
            &format!(
                "<style>section{{line-height:0;min-height:1px;background:#110000}}</style><body>
             <section><svg width='200' viewBox='{viewbox}'></svg></section></body>"
            ),
            480,
        );
        assert_eq!(background(&tree, 0x11).height, 1);
    }
    let tree = layout(
        "<body><svg viewBox='0 0 4 5'><text>Kept</text></svg></body>",
        480,
    );
    assert!(tree.text_boxes.iter().any(|b| b.text == "Kept"));
}
