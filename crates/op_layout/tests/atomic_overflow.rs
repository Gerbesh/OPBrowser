use op_css::{collect_author_styles, compute_styles};
use op_dom::NodeId;
use op_html::parse_document;
use op_image::RasterImage;
use op_layout::{
    ApproximateTextMeasurer, ClipRect, GeneratedImageResources, ImageResources, LayoutTree,
    layout_document_with_axis_scrolling,
};
use std::collections::HashMap;
use std::sync::Arc;

fn layout(html: &str, scroll: (i32, i32)) -> (LayoutTree, HashMap<String, NodeId>) {
    let document = parse_document(html);
    let styles = compute_styles(&document, &collect_author_styles(&document).styles);
    let mut ids = HashMap::new();
    let mut images = ImageResources::new();
    let mut stack = vec![document.root()];
    while let Some(node) = stack.pop() {
        stack.extend(document.children(node));
        if let Some(element) = document.element(node) {
            if let Some(id) = element.attributes.iter().find(|a| a.name == "id") {
                ids.insert(id.value.clone(), node);
            }
            if element.tag_name == "img" {
                let image = RasterImage::from_premultiplied_bgra(1, 1, vec![255; 4]).unwrap();
                images.insert(node, Arc::new(image));
            }
        }
    }
    let mut top = HashMap::new();
    let mut left = HashMap::new();
    if let Some(outer) = ids.get("outer") {
        left.insert(outer.index(), scroll.0);
        top.insert(outer.index(), scroll.1);
    }
    let page = layout_document_with_axis_scrolling(
        &document,
        640,
        480,
        (&images, &ImageResources::new()),
        &GeneratedImageResources::new(),
        (&styles, &top, &left),
        &mut ApproximateTextMeasurer,
    );
    (page, ids)
}

fn text_clip(page: &LayoutTree, text: &str) -> Option<ClipRect> {
    let index = page
        .text_boxes
        .iter()
        .position(|b| b.text == text)
        .unwrap_or_else(|| {
            panic!(
                "missing {text:?} in {:?}",
                page.text_boxes.iter().map(|b| &b.text).collect::<Vec<_>>()
            )
        });
    page.clips.text[index]
}

#[test]
fn collapsed_descendants_clip_only_their_ink_and_keep_full_focus_bounds() {
    for display in ["flex", "inline-flex", "inline-block", "inline-table"] {
        let content = "<div style='width:250px'>
            <div style='max-height:0;overflow:hidden'>
              <a id='hidden' href='a' style='display:block;height:24px'>Filter</a>
            </div><div>Article</div></div>";
        let wrapper = if display == "inline-table" {
            format!("<table style='display:inline-table'><tr><td>{content}</td></tr></table>")
        } else {
            format!("<div style='display:{display}'>{content}</div>")
        };
        let (page, ids) = layout(
            &format!("<body><div>Before</div>{wrapper}<div>After</div>"),
            (0, 0),
        );
        assert_eq!(text_clip(&page, "Filter").unwrap().height, 0, "{display}");
        for text in ["Before", "Article", "After"] {
            assert_eq!(text_clip(&page, text), None, "{display} {text}");
        }
        let hidden = ids["hidden"];
        assert!(
            page.click_regions
                .iter()
                .filter(|r| r.node == hidden)
                .all(|r| r.height == 0)
        );
        assert!(
            page.focus_regions
                .iter()
                .any(|r| r.node == hidden && r.height == 24)
        );
    }
}

#[test]
fn nested_atomic_clips_follow_local_offsets_for_ink_hits_and_scrollbars() {
    let html = "<body style='margin:0'>
        <div style='height:14px;overflow:auto;background:green'><img width=8 height=8>Before</div>
        <div style='display:flex;position:relative;left:11px;top:7px;gap:6px'>
          <div style='width:80px'>First</div>
          <div style='width:200px'>
            <div id='outer' style='width:72px;height:24px;overflow:auto'>
              <div style='width:150px;height:64px'>
                <div id='inner' style='display:inline-block;vertical-align:top;overflow:auto;
                           width:90px;height:30px;margin:6px 0 0 12px;background:yellow'>
                  <a id='link' href='next' style='display:block;width:130px;height:50px;background:red'>
                    <img width=20 height=20>Inside</a>
                </div>
              </div>
            </div>
          </div>
        </div><div>After</div>";
    for (dx, dy) in [(0, 0), (22, 14)] {
        let (page, ids) = layout(html, (dx, dy));
        let port = |id: &str| {
            page.scroll_containers
                .iter()
                .find(|port| port.node == ids[id])
                .unwrap()
        };
        let outer = port("outer");
        let inner = port("inner");
        assert_eq!(
            (outer.rect.x, outer.rect.y),
            (32 + 11 + 80 + 6, 28 + 14 + 7)
        );
        assert_eq!((outer.scroll_left, outer.scroll_top), (dx, dy));
        assert_eq!(inner.rect.x, outer.rect.x + 12 - dx);
        assert_eq!(inner.rect.y, outer.rect.y + 6 - dy);
        assert_eq!(inner.clip, Some(outer.rect));
        let visible = outer.rect.intersect(inner.rect);
        assert_eq!(text_clip(&page, "Inside"), Some(visible));
        assert_eq!(text_clip(&page, "First"), None);
        assert_eq!(text_clip(&page, "After"), None);
        let red = page
            .box_decorations
            .iter()
            .position(|b| {
                b.background.red == 255 && b.background.green == 0 && b.background.alpha == 255
            })
            .unwrap();
        assert_eq!(page.clips.decorations[red], Some(visible));
        assert_eq!(page.clips.images[1], Some(visible));
        assert_ne!(page.clips.images[0], Some(visible));
        let link = page
            .click_regions
            .iter()
            .find(|r| r.node == ids["link"])
            .unwrap();
        assert_eq!(
            (link.x, link.y, link.width, link.height),
            (visible.x, visible.y, visible.width, visible.height)
        );
        let focus = page
            .focus_regions
            .iter()
            .find(|r| r.node == ids["link"])
            .unwrap();
        assert_eq!((focus.width, focus.height), (130, 50));
    }
}
