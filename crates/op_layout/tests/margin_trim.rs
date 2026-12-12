use op_css::{collect_author_styles, compute_styles};
use op_html::parse_document;
use op_layout::{
    ApproximateTextMeasurer, ImageResources, layout_document_with_computed_styles_and_metrics,
};

type Rect = (i32, i32, i32, i32);

fn boxes(html: &str) -> Vec<Rect> {
    let doc = parse_document(html);
    let styles = compute_styles(&doc, &collect_author_styles(&doc).styles);
    let tree = layout_document_with_computed_styles_and_metrics(
        &doc,
        450,
        &ImageResources::new(),
        &styles,
        &mut ApproximateTextMeasurer,
    );
    let host = tree
        .box_decorations
        .iter()
        .find(|r| r.background.red == 17 && r.background.alpha != 0)
        .expect("host");
    let mut list = vec![(0, 0, host.width, host.height)];
    list.extend(
        tree.box_decorations
            .iter()
            .filter(|r| r.background.red == 34 && r.background.alpha != 0)
            .map(|r| (r.x - host.x, r.y - host.y, r.width, r.height)),
    );
    list
}

#[test]
fn trim_wraps_only_after_discounting_the_candidate_end_and_keeps_inner_gaps() {
    let result = boxes(
        r#"<style>section{display:flex;width:110px;gap:4px 10px;flex-wrap:wrap;margin-trim:block inline;background:#111}
    i{display:block;width:50px;height:20px;margin-block:6px 8px;background:#222}
    i:nth-child(odd){margin-inline-start:25px} i:nth-child(even){margin-inline-end:25px}</style>
    <section><i></i><i></i><i></i><i></i></section>"#,
    );
    assert_eq!(
        result,
        [
            (0, 0, 110, 58),
            (0, 0, 50, 20),
            (60, 0, 50, 20),
            (0, 38, 50, 20),
            (60, 38, 50, 20)
        ]
    );
}

#[test]
fn reversed_and_rtl_axes_trim_the_visual_edge_after_ordering() {
    let result = boxes(
        r#"<style>section{display:flex;direction:rtl;flex-direction:row-reverse;width:100px;margin-trim:inline-end;background:#111}
    i{display:block;width:15px;height:20px;margin:0 6px 0 7px;background:#222}
    .late{order:1;width:20px}</style>
    <section><i class="late"></i><i></i></section>"#,
    );
    assert_eq!(result, [(0, 0, 100, 20), (0, 0, 15, 20), (28, 0, 20, 20)]);
}

#[test]
fn column_trim_counts_growth_and_stretches_the_cross_axis() {
    let result = boxes(
        r#"<style>section{display:flex;flex-direction:column;width:100px;height:96px;margin-trim:inline block;background:#111}
    i{display:block;flex:1 1 0px;margin:8px 11px;background:#222}</style>
    <section><i></i><i></i></section>"#,
    );
    assert_eq!(result, [(0, 0, 100, 96), (0, 0, 100, 40), (0, 56, 100, 40)]);
}

#[test]
fn collapse_stops_at_nonempty_content_without_erasing_interior_sibling_spacing() {
    let result = boxes(
        r#"<style>section{display:block;width:100px;margin-trim:block;background:#111}
    i,b{display:block;margin-block:20px 10px}i{height:20px;background:#222}b{height:0}</style>
    <section><b></b><i></i><i></i><b></b></section>"#,
    );
    assert_eq!(result, [(0, 0, 100, 60), (0, 0, 100, 20), (0, 40, 100, 20)]);
}

#[test]
fn inline_grid_shrink_wraps_auto_tracks_after_trimming_the_outer_edges() {
    let result = boxes(
        r#"<style>section{display:inline-grid;grid-template-columns:auto auto;margin-trim:block-start inline;background:#111}
    i{display:block;margin-block-start:10px;margin-inline:3px 4px;width:50px;height:20px;background:#222}</style>
    <section><i></i><i></i><i></i><i></i></section>"#,
    );
    assert_eq!(
        result,
        [
            (0, 0, 107, 50),
            (0, 0, 50, 20),
            (57, 0, 50, 20),
            (0, 30, 50, 20),
            (57, 30, 50, 20)
        ]
    );
}

#[test]
fn intrinsic_width_follows_visual_order_and_preserves_internal_spacing() {
    let result = boxes(
        r#"<style>section{display:inline-flex;margin-trim:inline;gap:7px;background:#111}
    i{display:block;width:40px;height:20px;margin-inline:4px 8px;background:#222}
    i:first-child{order:1;margin-inline:9px 5px}</style>
    <section><i></i><i></i></section>"#,
    );
    assert_eq!(result, [(0, 0, 104, 20), (0, 0, 40, 20), (64, 0, 40, 20)]);
}
