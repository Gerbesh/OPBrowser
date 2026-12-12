use super::*;
use crate::decode;

fn pixel(image: &RasterImage, x: u32, y: u32) -> [u8; 4] {
    let index = ((y * image.width + x) * 4) as usize;
    image.pixels[index..index + 4].try_into().unwrap()
}

fn icon(data: &str) -> RasterImage {
    let source = format!("<svg width='24' height='24' viewBox='0 0 24 24'>{data}</svg>");
    decode(source.as_bytes(), 24 * 24 * 4).unwrap()
}

#[test]
fn circles_use_viewbox_percentages_and_share_the_paint_order_with_paths() {
    // The normalized diagonal is 20, so r=25% resolves to five user units.
    let source = br#"<svg width="28" height="4" viewBox="-14 -2 28 4" fill="blue">
        <circle cx="50%" cy="50%" r="25%"/>
        <path d="M-1 -2h2v4h-2Z" fill="red"/>
        <circle r="0" fill="lime"/>
    </svg>"#;
    let image = decode(source, 28 * 4 * 4).unwrap();
    assert_eq!(pixel(&image, 8, 2), [0; 4]);
    assert_eq!(pixel(&image, 10, 2), [255, 0, 0, 255]);
    assert_eq!(pixel(&image, 14, 2), [0, 0, 255, 255]);
    assert_eq!(pixel(&image, 17, 2), [255, 0, 0, 255]);
}

#[test]
fn circle_tessellation_is_bounded_across_inline_icons() {
    let source = br#"<svg width="24" height="24"><circle cx="12" cy="12" r="8"/></svg>"#;
    let mut budget = SvgBudget {
        points: MAX_POINTS - 4,
        ..SvgBudget::default()
    };
    for _ in 0..2 {
        assert_eq!(
            budget.decode(source, 24 * 24 * 4, [0; 4]),
            Err(ImageError::TooLarge)
        );
    }
    let huge = br#"<svg width="1" height="1"><circle r="1e20"/></svg>"#;
    assert_eq!(decode(huge, 4), Err(ImageError::TooLarge));
}

#[test]
fn round_current_color_strokes_are_antialiased_and_premultiplied_once() {
    let source = br#"<svg width="24" height="24" viewBox="0 0 24 24"
        stroke="currentColor" fill="none" stroke-width="4" stroke-linecap="round" stroke-linejoin="round">
        <path d="M4 4h8a4 4 0 014 4v8a4 4 0 01-4 4H4"/>
    </svg>"#;
    let image = SvgBudget::default()
        .decode(source, 24 * 24 * 4, [200, 100, 50, 128])
        .unwrap();
    assert_eq!(pixel(&image, 8, 4), [25, 50, 100, 128]);
    assert_eq!(pixel(&image, 16, 10), [25, 50, 100, 128]);
    assert_eq!(pixel(&image, 10, 10), [0; 4]);
    assert!(pixel(&image, 2, 4)[3] > 0);
    assert!(
        image
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| (1..128).contains(&p[3]))
    );
    assert!(
        image
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[3] <= 128 && p[..3].iter().all(|v| *v <= p[3]))
    );
    assert_eq!(
        pixel(&decode(source, 24 * 24 * 4).unwrap(), 8, 4),
        [0, 0, 0, 255]
    );
}

#[test]
fn arc_flags_select_the_expected_quarter_or_three_quarters() {
    let probes = [("00", 11, 14), ("01", 14, 11), ("10", 4, 16), ("11", 16, 4)];
    for (flags, _, _) in probes {
        let image = icon(&format!(
            "<path fill='none' stroke='black' stroke-width='2' d='M10 10A6 6 0 {flags}16 16'/>"
        ));
        for (pair, x, y) in probes {
            assert_eq!(
                pixel(&image, x, y)[3] > 128,
                pair == flags,
                "flags={flags} probe={pair}"
            );
        }
    }
}

#[test]
fn implicit_arc_flags_and_relative_subpaths_match_explicit_absolute_paths() {
    let compact = icon("<path d='m4 8a4 4 0 018 0 4 4 0 01-8 0z m12-4 4 0 0 8-4 0z'/>");
    let explicit = icon("<path d='M4 8 A4 4 0 0 1 12 8 A4 4 0 0 1 4 8 Z M16 4 H20 V12 H16 Z'/>");
    assert_eq!(compact, explicit);
    assert_eq!(pixel(&compact, 8, 8)[3], 255);
    assert_eq!(pixel(&compact, 17, 8)[3], 255);
    assert_eq!(pixel(&compact, 4, 4)[3], 0);
    assert_eq!(pixel(&compact, 14, 8)[3], 0);
}

#[test]
fn cubic_quadratic_and_smooth_commands_reflect_the_previous_control() {
    let smooth = icon("<path d='M2 12C2 4 6 4 6 12s4 8 4 0Q12 4 14 12T18 12z'/>");
    let full = icon("<path d='M2 12c0-8 4-8 4 0 0 8 4 8 4 0q2-8 4 0 2 8 4 0z'/>");
    assert_eq!(smooth, full);
    assert_eq!(pixel(&smooth, 4, 10)[3], 255);
    assert_eq!(pixel(&smooth, 8, 14)[3], 255);
    assert_eq!(pixel(&smooth, 12, 10)[3], 255);
    assert_eq!(pixel(&smooth, 16, 14)[3], 255);
}

#[test]
fn fill_implicitly_closes_subpaths_and_applies_the_selected_winding_rule() {
    for (rule, inner, expected) in [
        ("nonzero", "M6 6h8v8h-8", 255),
        ("evenodd", "M6 6h8v8h-8", 0),
        ("nonzero", "M6 6v8h8v-8", 0),
    ] {
        let image = icon(&format!(
            "<g fill='red' fill-rule='{rule}'><path d='M2 2H18V18H2 {inner}'/></g>"
        ));
        assert_eq!(pixel(&image, 3, 3), [0, 0, 255, 255]);
        assert_eq!(pixel(&image, 10, 10)[3], expected);
    }
}

#[test]
fn paths_and_rectangles_composite_in_source_order_across_groups_and_viewbox() {
    let data = br##"<svg width="20" height="20" viewBox="-5 -5 10 10" fill="red">
        <rect x="-5" y="-5" width="100%" height="100%"/>
        <g fill="currentColor" color="#00f" fill-opacity="0.5">
          <path d="M-3 -3L3 -3 3 3-3 3Z"/>
        </g>
        <rect fill="lime" x="-1" y="-1" width="2" height="2"/>
        <defs><path d="M-5-5h10v10h-10z"/></defs>
        <!-- <rect fill='black' width='100%' height='100%'/> -->
    </svg>"##;
    let image = decode(data, 1600).unwrap();
    assert_eq!(pixel(&image, 2, 2), [0, 0, 255, 255]);
    assert_eq!(pixel(&image, 5, 5), [128, 0, 127, 255]);
    assert_eq!(pixel(&image, 10, 10), [0, 255, 0, 255]);
    assert_eq!(pixel(&image, 16, 16), [0, 0, 255, 255]);
}

#[test]
fn malformed_path_tokens_and_non_ascii_input_are_bounded() {
    for path in [
        "Z",
        "M2",
        "M0 0L",
        "M0 0Z3 4",
        "M2 2a2 2 0 2 0 3 4",
        "m1e999 0",
        "M0 0h🙂",
        "L2 3",
        "M0 0c1 2 3",
    ] {
        let data = format!("<svg width='8' height='8'><path d='{path}'/></svg>");
        assert!(decode(data.as_bytes(), 256).is_err(), "{path}");
    }
    let source = format!("<svg width='1' height='1'>{}🙂</svg>", " ".repeat(997));
    assert!(decode(source.as_bytes(), 4).is_ok());
    assert!(decode(b"<svg viewBox='0 0 NaN 12'></svg>", 1024).is_err());
    assert!(decode(b"<svg><g></svg>", 300 * 150 * 4).is_err());
}

#[test]
fn inline_svg_obeys_byte_pixel_dimension_nesting_and_geometry_budgets() {
    let check = |data: &str| SvgBudget::default().decode(data.as_bytes(), 4096 * 8 * 4, [0; 4]);
    assert_eq!(
        check(&" ".repeat(MAX_ENCODED_BYTES + 1)),
        Err(ImageError::TooLarge)
    );
    assert_eq!(
        check("<svg width='4097' height='1'/>"),
        Err(ImageError::TooLarge)
    );
    assert_eq!(
        check("<svg width='4096' height='9'/>"),
        Err(ImageError::TooLarge)
    );
    let large = |body: &str| format!("<svg width='8' height='4096'>{body}</svg>");
    for body in [
        "<g>".repeat(MAX_DEPTH),
        "<path/>".repeat(MAX_SHAPES + 1),
        format!("<path d='M0 0{}'/>", "h1".repeat(MAX_COMMANDS)),
        "<path d='M0 0C0 1e8 1e8 0 0 0'/>".into(),
        format!("<path d='M0 0{}'/>", "L1 4096 0 0".repeat(2200)),
    ] {
        assert_eq!(check(&large(&body)), Err(ImageError::TooLarge));
    }
}

#[test]
fn svg_batch_retains_geometry_and_scan_costs_across_decodes() {
    let source = br#"<svg width="4" height="4"><path d="M0 0H4V4Z"/></svg>"#;
    let mut batch = SvgBudget::default();
    batch.decode(source, 64, [0; 4]).unwrap();
    let costs = (batch.commands, batch.points, batch.edges, batch.work);
    assert!(costs.0 > 0 && costs.1 > 0 && costs.2 > 0 && costs.3 > 0);
    batch.work = MAX_WORK - costs.3;
    batch.decode(source, 64, [0; 4]).unwrap();
    assert_eq!(batch.work, MAX_WORK);
    assert_eq!(batch.commands, costs.0 * 2);
    assert!(matches!(
        batch.decode(source, 64, [0; 4]),
        Err(ImageError::TooLarge)
    ));
}
