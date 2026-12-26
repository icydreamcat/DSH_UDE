//! Local GPU golden/smoke tests. CI has no GPU, so these are ignored by default:
//! `cargo test -p ude-gpu -- --ignored`.

use std::path::PathBuf;

use ude_core::{
    BevelStyle, BlendMode, CanvasFilter, Document, EffectEntry, FilterEntry, GradientSpec,
    ImageFit, ImageSpec, LayerEffect, LayerKind, LayerSpec, MaskSpec, ParticleSpec, PathSpec,
    PatternKind, TextAlign, TextSpec, Transform,
};
use ude_gpu::GpuRenderer;

fn temp_dir(tag: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("ude-gpu-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&path).expect("temp dir");
    path
}

fn pixel(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let index = ((y * width + x) * 4) as usize;
    [
        rgba[index],
        rgba[index + 1],
        rgba[index + 2],
        rgba[index + 3],
    ]
}

fn assert_near(actual: [u8; 4], expected: [u8; 4], tolerance: u8) {
    for channel in 0..4 {
        let diff = actual[channel].abs_diff(expected[channel]);
        assert!(
            diff <= tolerance,
            "channel {channel}: actual {actual:?}, expected {expected:?}"
        );
    }
}

fn blend_channel(cb: f32, cs: f32, mode: BlendMode) -> f32 {
    match mode {
        BlendMode::Normal => cs,
        BlendMode::Multiply => cb * cs,
        BlendMode::Screen => cb + cs - cb * cs,
        BlendMode::Overlay => {
            if cb <= 0.5 { 2.0 * cb * cs } else { 1.0 - 2.0 * (1.0 - cb) * (1.0 - cs) }
        }
        BlendMode::SoftLight => {
            if cs <= 0.5 {
                cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb)
            } else {
                let d = if cb <= 0.25 {
                    ((16.0 * cb - 12.0) * cb + 4.0) * cb
                } else {
                    cb.sqrt()
                };
                cb + (2.0 * cs - 1.0) * (d - cb)
            }
        }
        _ => cs,
    }
}

fn blend_expected(backdrop: [f32; 3], source: [f32; 3], mode: BlendMode) -> [u8; 3] {
    let mut out = [0u8; 3];
    for channel in 0..3 {
        out[channel] = (blend_channel(backdrop[channel], source[channel], mode) * 255.0).round() as u8;
    }
    out
}

#[test]
#[ignore = "requires a GPU"]
fn renders_srgb_contract_values() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("srgb-contract");

    let mut doc = Document::new(20, 20, "#000000").unwrap();
    let mut gray = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 20.0, 20.0);
    gray.fill = Some("#808080".into());
    doc.add_layer(gray).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render gray");
    assert_near(pixel(&output.rgba, 20, 10, 10), [128, 128, 128, 255], 1);

    let mut doc = Document::new(20, 20, "#000000").unwrap();
    let mut black = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 20.0, 20.0);
    black.fill = Some("#000000".into());
    doc.add_layer(black).unwrap();
    let mut white = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 20.0, 20.0);
    white.fill = Some("#FFFFFF".into());
    white.opacity = 0.5;
    doc.add_layer(white).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render alpha");
    assert_near(pixel(&output.rgba, 20, 10, 10), [128, 128, 128, 255], 1);

    let mut doc = Document::new(20, 20, "#000000").unwrap();
    let mut gray = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 20.0, 20.0);
    gray.fill = Some("#808080".into());
    doc.add_layer(gray).unwrap();
    doc.add_filter(FilterEntry::Plain(CanvasFilter::Levels {
        black: 0.0,
        white: 1.0,
        gamma: 1.0,
    }))
    .expect("filter");
    let output = renderer.render(&doc, 1.0, &base).expect("render levels");
    assert_near(pixel(&output.rgba, 20, 10, 10), [128, 128, 128, 255], 1);

    let mut doc = Document::new(20, 20, "#000000").unwrap();
    let mut gray = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 20.0, 20.0);
    gray.fill = Some("#808080".into());
    gray.effects.push(EffectEntry::Plain(LayerEffect::ColorOverlay {
        color: "#808080".into(),
        opacity: 1.0,
        blend: BlendMode::Normal,
    }));
    doc.add_layer(gray).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render overlay");
    assert_near(pixel(&output.rgba, 20, 10, 10), [128, 128, 128, 255], 1);

    let mut doc = Document::new(20, 20, "#000000").unwrap();
    let mut under = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 20.0, 20.0);
    under.fill = Some("#808080".into());
    doc.add_layer(under).unwrap();
    let mut over = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 20.0, 20.0);
    over.fill = Some("#808080".into());
    over.blend = BlendMode::Multiply;
    doc.add_layer(over).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render multiply");
    assert_near(pixel(&output.rgba, 20, 10, 10), [64, 64, 64, 255], 1);
}

#[test]
#[ignore = "requires a GPU"]
fn blend_modes_match_srgb_reference() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("srgb-blend-modes");
    let backdrop = [128.0 / 255.0; 3];
    let source = [200.0 / 255.0, 50.0 / 255.0, 50.0 / 255.0];
    for mode in [BlendMode::Normal, BlendMode::Multiply, BlendMode::Screen, BlendMode::Overlay, BlendMode::SoftLight] {
        let mut doc = Document::new(20, 20, "#000000").unwrap();
        let mut under = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 20.0, 20.0);
        under.fill = Some("#808080".into());
        doc.add_layer(under).unwrap();
        let mut over = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 20.0, 20.0);
        over.fill = Some("#C83232".into());
        over.blend = mode;
        doc.add_layer(over).unwrap();
        let output = renderer.render(&doc, 1.0, &base).expect("render mode");
        let expected = blend_expected(backdrop, source, mode);
        let actual = pixel(&output.rgba, 20, 10, 10);
        assert_near(actual, [expected[0], expected[1], expected[2], 255], 1);
    }
}

#[test]
#[ignore = "requires a GPU"]
fn semi_transparent_group_keeps_backdrop_visible() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("group-srgb-alpha");
    let mut doc = Document::new(100, 100, "#0000FF").unwrap();
    let mut white = LayerSpec::new(LayerKind::Rect, 20.0, 20.0, 60.0, 60.0);
    white.id = Some("white".into());
    white.fill = Some("#FFFFFF".into());
    doc.add_layer(white).unwrap();
    doc.group_layers(&["white".to_string()], Some("g".into()), Some("group".into()))
        .expect("group");
    doc.layers_mut().last_mut().expect("group layer").opacity = 0.5;
    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_near(pixel(&output.rgba, 100, 50, 50), [128, 128, 255, 255], 3);
    assert_near(pixel(&output.rgba, 100, 5, 50), [0, 0, 255, 255], 3);
}

#[test]
#[ignore = "requires a GPU"]
fn renders_rect_and_ellipse_with_blend() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("blend");
    let mut doc = Document::new(200, 150, "#F2F2EC").unwrap();

    let mut rect = LayerSpec::new(LayerKind::Rect, 10.0, 10.0, 120.0, 100.0);
    rect.id = Some("rect".into());
    rect.fill = Some("#C83232".into());
    doc.add_layer(rect).unwrap();

    let mut ellipse = LayerSpec::new(LayerKind::Ellipse, 60.0, 30.0, 100.0, 100.0);
    ellipse.id = Some("dot".into());
    ellipse.fill = Some("#3264C8".into());
    ellipse.blend = BlendMode::Multiply;
    ellipse.opacity = 0.75;
    doc.add_layer(ellipse).unwrap();

    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_eq!((output.width, output.height), (200, 150));
    assert_eq!(output.rgba.len(), 200 * 150 * 4);
    assert_near(pixel(&output.rgba, 200, 5, 5), [242, 242, 236, 255], 2);
    assert_near(pixel(&output.rgba, 200, 20, 20), [200, 50, 50, 255], 3);
    let blended = pixel(&output.rgba, 200, 100, 60);
    assert_ne!(blended, [200, 50, 50, 255]);
    assert!(
        blended[1] < 50,
        "multiply should darken the green channel: {blended:?}"
    );
}

#[test]
#[ignore = "requires a GPU"]
fn fills_self_intersection_by_rule() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("path-rule");
    let star = vec![
        [0.50, 0.02],
        [0.79, 0.62],
        [0.02, 0.28],
        [0.98, 0.28],
        [0.21, 0.62],
    ];
    for (rule, expected_center) in [("evenodd", [0, 0, 0, 255]), ("nonzero", [200, 50, 50, 255])] {
        let mut doc = Document::new(120, 120, "#000000").unwrap();
        let mut shape = LayerSpec::new(LayerKind::Path, 0.0, 0.0, 120.0, 120.0);
        shape.id = Some("star".into());
        shape.path = Some(PathSpec {
            points: star.clone(),
            subpaths: Vec::new(),
        fill: Some("#C83232".into()),
            holes: Vec::new(),
            fill_rule: rule.into(),
            stroke: "#00000000".into(),
            width: 0.0,
            closed: true,
            progress: 1.0,
            curves: Vec::new(),
            width_profile: Vec::new(),
            dash: Vec::new(),
        });
        doc.add_layer(shape).unwrap();
        let output = renderer.render(&doc, 1.0, &base).expect("render");
        assert_near(pixel(&output.rgba, 120, 60, 55), expected_center, 4);
    }
}

#[test]
#[ignore = "requires a GPU"]
fn renders_local_layers_at_half_scale() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("local-half-scale");
    let mut doc = Document::new(200, 100, "#000000").unwrap();

    let mut rect = LayerSpec::new(LayerKind::Rect, 10.0, 10.0, 40.0, 30.0);
    rect.id = Some("rect".into());
    rect.fill = Some("#C83232".into());
    doc.add_layer(rect).unwrap();

    let mut ellipse = LayerSpec::new(LayerKind::Ellipse, 80.0, 10.0, 40.0, 30.0);
    ellipse.id = Some("ellipse".into());
    ellipse.fill = Some("#3264C8".into());
    doc.add_layer(ellipse).unwrap();

    let mut path = LayerSpec::new(LayerKind::Path, 10.0, 55.0, 180.0, 30.0);
    path.id = Some("path".into());
    path.path = Some(PathSpec {
        points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        subpaths: Vec::new(),
        fill: Some("#32A05A".into()),
        holes: Vec::new(),
        fill_rule: "evenodd".into(),
        stroke: "#00000000".into(),
        width: 0.0,
        closed: true,
        progress: 1.0,
        curves: Vec::new(),
        width_profile: Vec::new(),
        dash: Vec::new(),
    });
    doc.add_layer(path).unwrap();

    let output = renderer.render(&doc, 0.5, &base).expect("render");
    assert_eq!((output.width, output.height), (100, 50));
    assert_near(pixel(&output.rgba, 100, 22, 18), [200, 50, 50, 255], 4);
    assert_near(pixel(&output.rgba, 100, 52, 18), [50, 100, 200, 255], 4);
    assert_near(pixel(&output.rgba, 100, 50, 35), [50, 160, 90, 255], 4);
    assert_near(pixel(&output.rgba, 100, 95, 48), [0, 0, 0, 255], 4);
}

#[test]
#[ignore = "requires a GPU"]
fn renders_path_with_hole() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("path-hole");
    let mut doc = Document::new(120, 120, "#000000").unwrap();
    let mut ring = LayerSpec::new(LayerKind::Path, 0.0, 0.0, 120.0, 120.0);
    ring.id = Some("ring".into());
    ring.path = Some(PathSpec {
        points: vec![[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]],
        subpaths: Vec::new(),
        fill: Some("#C83232".into()),
        holes: vec![vec![[0.35, 0.35], [0.65, 0.35], [0.65, 0.65], [0.35, 0.65]]],
        fill_rule: "evenodd".into(),
        stroke: "#00000000".into(),
        width: 0.0,
        closed: true,
        progress: 1.0,
        curves: Vec::new(),
        width_profile: Vec::new(),
        dash: Vec::new(),
    });
    doc.add_layer(ring).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_near(pixel(&output.rgba, 120, 60, 60), [0, 0, 0, 255], 3);
    assert_near(pixel(&output.rgba, 120, 20, 60), [200, 50, 50, 255], 3);
}

#[test]
#[ignore = "requires a GPU"]
fn renders_path_with_hole_nonzero_reverse() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("path-hole-nonzero");
    let mut doc = Document::new(120, 120, "#000000").unwrap();
    let mut ring = LayerSpec::new(LayerKind::Path, 0.0, 0.0, 120.0, 120.0);
    ring.id = Some("ring-nonzero".into());
    ring.path = Some(PathSpec {
        points: vec![[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]],
        subpaths: Vec::new(),
        fill: Some("#C83232".into()),
        // Reverse the outer contour winding so nonzero subtracts the hole.
        holes: vec![vec![[0.35, 0.35], [0.35, 0.65], [0.65, 0.65], [0.65, 0.35]]],
        fill_rule: "nonzero".into(),
        stroke: "#00000000".into(),
        width: 0.0,
        closed: true,
        progress: 1.0,
        curves: Vec::new(),
        width_profile: Vec::new(),
        dash: Vec::new(),
    });
    doc.add_layer(ring).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_near(pixel(&output.rgba, 120, 60, 60), [0, 0, 0, 255], 3);
    assert_near(pixel(&output.rgba, 120, 20, 60), [200, 50, 50, 255], 3);
}

#[test]
#[ignore = "requires a GPU"]
fn gpu_mask_and_scopes_take_one_submit() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("gpu-mask-scope");
    let mut doc = Document::new(64, 64, "#000000").unwrap();
    let mut plate = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 64.0, 64.0);
    plate.id = Some("plate".into());
    plate.fill = Some("#808080".into());
    plate.mask = Some(MaskSpec::Rect {
        x: 8.0,
        y: 8.0,
        w: 48.0,
        h: 48.0,
        corner_radius: 4.0,
        feather: 2.0,
        invert: false,
        opacity: 1.0,
    });
    plate.effects.push(EffectEntry::Scoped {
        id: Some("overlay".into()),
        effect: LayerEffect::ColorOverlay {
            color: "#FF0000".into(),
            opacity: 1.0,
            blend: BlendMode::Normal,
        },
        scope: Some(MaskSpec::Ellipse {
            x: 16.0,
            y: 16.0,
            w: 32.0,
            h: 32.0,
            feather: 0.0,
            invert: false,
            opacity: 1.0,
        }),
    });
    doc.add_layer(plate).unwrap();
    doc.add_filter(FilterEntry::Scoped {
        id: Some("posterize".into()),
        filter: CanvasFilter::Posterize { levels: 2 },
        scope: Some(MaskSpec::Rect {
            x: 8.0,
            y: 8.0,
            w: 48.0,
            h: 48.0,
            corner_radius: 0.0,
            feather: 0.0,
            invert: false,
            opacity: 1.0,
        }),
    })
    .expect("filter");

    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_eq!(output.report.submit_count, 1);
    assert_eq!(pixel(&output.rgba, 64, 2, 2), [0, 0, 0, 255]);
    let center = pixel(&output.rgba, 64, 32, 32);
    assert_eq!(center[3], 255);
    assert_ne!(center, [0, 0, 0, 255]);
}

#[test]
#[ignore = "requires a GPU"]
fn mask_variants_scale_with_review() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("mask-scale");
    let variants = [
        MaskSpec::Rect { x: 20.0, y: 20.0, w: 60.0, h: 60.0, corner_radius: 8.0, feather: 4.0, invert: false, opacity: 1.0 },
        MaskSpec::Ellipse { x: 20.0, y: 20.0, w: 60.0, h: 60.0, feather: 4.0, invert: true, opacity: 0.8 },
        MaskSpec::Path { points: vec![[20.0, 20.0], [80.0, 20.0], [50.0, 80.0]], feather: 2.0, invert: false, opacity: 1.0 },
    ];
    for (index, mask) in variants.into_iter().enumerate() {
        let inverted = index == 1;
        let mut doc = Document::new(100, 100, "#000000").unwrap();
        let mut plate = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 100.0, 100.0);
        plate.id = Some("plate".into());
        plate.fill = Some("#FFFFFF".into());
        plate.mask = Some(mask);
        doc.add_layer(plate).unwrap();
        let output = renderer.render(&doc, 0.5, &base).expect("render");
        assert_eq!(output.report.submit_count, 1);
        let outside = if inverted { [204, 204, 204, 255] } else { [0, 0, 0, 255] };
        assert_near(pixel(&output.rgba, 50, 2, 2), outside, 2);
    }
}

#[test]
#[ignore = "requires a GPU"]
fn fill_opacity_zero_clears_un_effected_interior() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("fill-opacity");
    let mut doc = Document::new(100, 100, "#00000000").unwrap();
    let mut rect = LayerSpec::new(LayerKind::Rect, 20.0, 20.0, 60.0, 60.0);
    rect.fill = Some("#FFFFFF".into());
    rect.fill_opacity = 0.0;
    doc.add_layer(rect).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_eq!(pixel(&output.rgba, 100, 50, 50)[3], 0);
}

#[test]
#[ignore = "requires a GPU"]
fn invalid_scale_does_not_poison_the_next_render() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("invalid-scale");
    let mut doc = Document::new(20, 20, "#000000").unwrap();
    let mut rect = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 20.0, 20.0);
    rect.id = Some("rect".into());
    rect.fill = Some("#C83232".into());
    doc.add_layer(rect).unwrap();

    assert!(renderer.render(&doc, 0.0, &base).is_err());
    let output = renderer.render(&doc, 1.0, &base).expect("render after failed scale");
    assert_near(pixel(&output.rgba, 20, 10, 10), [200, 50, 50, 255], 3);
}

#[test]
#[ignore = "requires a GPU"]
fn group_preserves_backdrop_alpha() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("group-alpha");
    let mut doc = Document::new(200, 100, "#0000FF").unwrap();
    let mut red = LayerSpec::new(LayerKind::Rect, 20.0, 20.0, 60.0, 60.0);
    red.id = Some("red".into());
    red.fill = Some("#FF0000".into());
    doc.add_layer(red).unwrap();
    doc.group_layers(&["red".to_string()], Some("g".into()), Some("group".into()))
        .expect("group");
    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_near(pixel(&output.rgba, 200, 5, 5), [0, 0, 255, 255], 3);
    assert_near(pixel(&output.rgba, 200, 40, 40), [255, 0, 0, 255], 3);
}

#[test]
#[ignore = "requires a GPU"]
fn renders_skew_and_perspective() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("skew-perspective");
    let mut doc = Document::new(200, 200, "#000000").unwrap();
    let mut card = LayerSpec::new(LayerKind::Rect, 40.0, 60.0, 120.0, 80.0);
    card.id = Some("card".into());
    card.fill = Some("#C83232".into());
    card.transform.skew_x = 20.0;
    card.transform.perspective_x = 0.35;
    doc.add_layer(card).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_near(pixel(&output.rgba, 200, 100, 100), [200, 50, 50, 255], 4);
}

#[test]
#[ignore = "requires a GPU"]
fn renders_filled_path() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("filled-path");
    let mut doc = Document::new(120, 120, "#000000").unwrap();
    let mut shape = LayerSpec::new(LayerKind::Path, 0.0, 0.0, 120.0, 120.0);
    shape.id = Some("tri".into());
    shape.path = Some(PathSpec {
        points: vec![[0.5, 0.1], [0.9, 0.9], [0.1, 0.9]],
        subpaths: Vec::new(),
        fill: Some("#C83232".into()),
        holes: Vec::new(),
        fill_rule: "evenodd".into(),
        stroke: "#00000000".into(),
        width: 0.0,
        closed: true,
        progress: 1.0,
        curves: Vec::new(),
        width_profile: Vec::new(),
        dash: Vec::new(),
    });
    doc.add_layer(shape).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_near(pixel(&output.rgba, 120, 60, 70), [200, 50, 50, 255], 4);
    assert_near(pixel(&output.rgba, 120, 5, 5), [0, 0, 0, 255], 3);
}

#[test]
#[ignore = "requires a GPU"]
fn renders_rounded_rect_corners() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("rounded");
    let mut doc = Document::new(120, 120, "#000000").unwrap();
    let mut card = LayerSpec::new(LayerKind::Rect, 20.0, 20.0, 80.0, 80.0);
    card.id = Some("card".into());
    card.fill = Some("#C83232".into());
    card.corner_radius = 30.0;
    doc.add_layer(card).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_near(pixel(&output.rgba, 120, 21, 21), [0, 0, 0, 255], 3);
    assert_near(pixel(&output.rgba, 120, 60, 60), [200, 50, 50, 255], 3);
}

#[test]
#[ignore = "requires a GPU"]
fn renders_glass_filter_pass_inside_scope() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("glass");
    let mut doc = Document::new(120, 80, "#000000").unwrap();
    let mut field = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 120.0, 80.0);
    field.id = Some("field".into());
    field.fill = Some("#202040".into());
    doc.add_layer(field).unwrap();
    doc.add_filter(FilterEntry::Scoped {
        id: Some("glass".into()),
        filter: CanvasFilter::Glass {
            blur: 6.0,
            tint: "#EAF3FF".into(),
            fill: 0.2,
            reflection: 0.2,
        },
        scope: Some(MaskSpec::Rect {
            x: 30.0,
            y: 20.0,
            w: 60.0,
            h: 40.0,
            corner_radius: 12.0,
            feather: 0.0,
            invert: false,
            opacity: 1.0,
        }),
    })
    .unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_eq!(output.report.filter_count, 1);
    assert!(pixel(&output.rgba, 120, 5, 5) != pixel(&output.rgba, 120, 60, 40));
}

#[test]
#[ignore = "requires a GPU"]
fn renders_add_blend_lifts_background() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("add-blend");
    let mut doc = Document::new(100, 100, "#000000").unwrap();
    let mut under = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 100.0, 100.0);
    under.id = Some("under".into());
    under.fill = Some("#202020".into());
    doc.add_layer(under).unwrap();
    let mut over = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 100.0, 100.0);
    over.id = Some("over".into());
    over.fill = Some("#804020".into());
    over.blend = BlendMode::Add;
    doc.add_layer(over).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render");
    let lit = pixel(&output.rgba, 100, 50, 50);
    assert_near(lit, [160, 96, 64, 255], 2);
}

#[test]
#[ignore = "requires a GPU"]
fn renders_path_mask() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("path-mask");
    let mut doc = Document::new(200, 150, "#000000").unwrap();
    let mut rect = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 200.0, 150.0);
    rect.id = Some("field".into());
    rect.fill = Some("#FFFFFF".into());
    rect.mask = Some(MaskSpec::Path {
        points: vec![[20.0, 130.0], [100.0, 20.0], [180.0, 130.0]],
        feather: 0.0,
        invert: false,
        opacity: 1.0,
    });
    doc.add_layer(rect).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render");
    let inside = pixel(&output.rgba, 200, 100, 100);
    let outside = pixel(&output.rgba, 200, 10, 10);
    assert!(inside[0] > 200, "inside should be visible: {inside:?}");
    assert!(outside[0] < 20, "outside should be masked: {outside:?}");
}

#[test]
#[ignore = "requires a GPU"]
fn renders_path_progress() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("path");
    let mut doc = Document::new(200, 150, "#05070A").unwrap();
    let mut path = LayerSpec::new(LayerKind::Path, 0.0, 0.0, 200.0, 150.0);
    path.id = Some("line".into());
    path.path = Some(PathSpec {
        points: vec![[0.1, 0.8]],
        subpaths: Vec::new(),
        fill: None,
        holes: Vec::new(),
        fill_rule: "evenodd".into(),
        stroke: "#FFFFFF".into(),
        width: 4.0,
        closed: false,
        progress: 1.0,
        curves: vec![
            [0.2, 0.2, 0.4, 0.2, 0.5, 0.7],
            [0.6, 0.9, 0.8, 0.2, 0.9, 0.4],
        ],
        width_profile: vec![1.5, 0.6, 1.2, 0.8],
        dash: vec![12.0, 6.0],
    });
    doc.add_layer(path).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render");
    let lit = output
        .rgba
        .chunks_exact(4)
        .filter(|pixel| pixel[0] > 10 || pixel[1] > 10 || pixel[2] > 10)
        .count();
    assert!(lit > 50, "path should draw visible pixels: {lit}");
    assert_eq!(output.report.layer_count, 1);
}

#[test]
#[ignore = "requires a GPU"]
fn renders_batched_particles() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("particles");
    let mut doc = Document::new(200, 150, "#05070A").unwrap();
    let mut field = LayerSpec::new(LayerKind::Particle, 0.0, 0.0, 200.0, 150.0);
    field.id = Some("field".into());
    field.transform.rotation = 12.0;
    field.transform.scale_x = 1.1;
    field.transform.scale_y = 0.9;
    field.particle = Some(ParticleSpec {
        count: 50_000,
        seed: 7,
        colors: vec!["#BFE8FF".into(), "#FFD59A".into()],
        size_min: 1.0,
        size_max: 3.0,
        speed_x: 0.0,
        speed_y: -0.02,
        speed_jitter: 0.25,
        alpha_min: 0.35,
        alpha_max: 1.0,
        wrap: true,
    });
    doc.add_layer(field).unwrap();

    let first = renderer.render(&doc, 1.0, &base).expect("render");
    let second = renderer.render(&doc, 1.0, &base).expect("render");
    assert_eq!(first.rgba, second.rgba, "same seed must be deterministic");
    assert_eq!(first.report.layer_count, 1);
    assert_eq!(first.report.visible_layer_count, 1);
    let lit = first
        .rgba
        .chunks_exact(4)
        .filter(|pixel| pixel[0] > 10 || pixel[1] > 10 || pixel[2] > 10)
        .count();
    assert!(
        lit > 1000,
        "particle field should produce visible pixels: {lit}"
    );
}

#[test]
#[ignore = "requires a GPU"]
fn all_blend_modes_render() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("modes");
    for mode in BlendMode::ALL {
        let mut doc = Document::new(200, 150, "#F2F2EC").unwrap();
        let mut rect = LayerSpec::new(LayerKind::Rect, 10.0, 10.0, 120.0, 100.0);
        rect.fill = Some("#C83232".into());
        doc.add_layer(rect).unwrap();
        let mut ellipse = LayerSpec::new(LayerKind::Ellipse, 60.0, 30.0, 100.0, 100.0);
        ellipse.fill = Some("#3264C8".into());
        ellipse.blend = mode;
        doc.add_layer(ellipse).unwrap();
        let output = renderer.render(&doc, 1.0, &base).expect("render");
        let centre = pixel(&output.rgba, 200, 100, 60);
        assert_eq!(centre[3], 255, "{mode:?} lost alpha");
        assert_ne!(centre, [242, 242, 236, 255], "{mode:?} drew nothing");
    }
}

#[test]
#[ignore = "requires a GPU"]
fn renders_drop_shadow_effect() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("shadow");
    let mut doc = Document::new(200, 150, "#FFFFFF").unwrap();
    let mut rect = LayerSpec::new(LayerKind::Rect, 60.0, 40.0, 80.0, 60.0);
    rect.id = Some("plate".into());
    rect.fill = Some("#C83232".into());
    rect.effects
        .push(EffectEntry::Plain(LayerEffect::DropShadow {
            color: "#000000".into(),
            opacity: 0.8,
            angle: 135.0,
            distance: 10.0,
            spread: 0.0,
            size: 6.0,
            blend: BlendMode::Normal,
        }));
    doc.add_layer(rect).unwrap();

    let output = renderer.render(&doc, 1.0, &base).expect("render");
    let shape = pixel(&output.rgba, 200, 100, 70);
    assert_eq!(shape, [200, 50, 50, 255]);
    let shadow = pixel(&output.rgba, 200, 55, 35);
    assert!(
        shadow[0] < 250 && shadow[1] < 250 && shadow[2] < 250,
        "shadow pixel should be darker than white: {shadow:?}"
    );
}

#[test]
#[ignore = "requires a GPU"]
fn renders_advanced_layer_effects() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("advanced-effects");
    let mut doc = Document::new(220, 160, "#F2F2EC").unwrap();
    let mut rect = LayerSpec::new(LayerKind::Rect, 40.0, 40.0, 140.0, 80.0);
    rect.id = Some("plate".into());
    rect.fill = Some("#808080".into());
    rect.effects
        .push(EffectEntry::Plain(LayerEffect::GradientOverlay {
            gradient: GradientSpec {
                angle: 45.0,
                stops: vec!["#B45A3C".into(), "#20241C".into()],
                scale: 1.0,
                reverse: false,
            },
            opacity: 0.8,
            blend: BlendMode::Normal,
        }));
    rect.effects.push(EffectEntry::Plain(LayerEffect::Bevel {
        style: BevelStyle::InnerBevel,
        depth: 1.0,
        size: 6.0,
        soften: 1.0,
        angle: 135.0,
        altitude: 45.0,
        highlight: "#FFFFFF".into(),
        highlight_opacity: 0.8,
        shadow: "#000000".into(),
        shadow_opacity: 0.6,
        blend: BlendMode::Normal,
    }));
    rect.effects.push(EffectEntry::Plain(LayerEffect::Satin {
        color: "#FFFFFF".into(),
        opacity: 0.3,
        angle: 135.0,
        distance: 6.0,
        size: 5.0,
        invert: false,
        blend: BlendMode::Screen,
    }));
    rect.effects
        .push(EffectEntry::Plain(LayerEffect::PatternOverlay {
            pattern: PatternKind::Dots,
            size: 8.0,
            ink: "#000000".into(),
            ground: "#00000000".into(),
            opacity: 0.2,
            scale: 1.0,
            blend: BlendMode::Multiply,
        }));
    doc.add_layer(rect).unwrap();

    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_eq!((output.width, output.height), (220, 160));
    let centre = pixel(&output.rgba, 220, 110, 80);
    assert_eq!(centre[3], 255);
    assert_ne!(centre, [242, 242, 236, 255]);
}

#[test]
#[ignore = "requires a GPU"]
fn renders_mask_and_scoped_effect() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("mask-scope");
    let mut doc = Document::new(120, 100, "#FFFFFF").unwrap();
    let mut rect = LayerSpec::new(LayerKind::Rect, 20.0, 20.0, 80.0, 60.0);
    rect.id = Some("plate".into());
    rect.fill = Some("#C83232".into());
    rect.mask = Some(MaskSpec::Rect {
        x: 20.0,
        y: 20.0,
        w: 40.0,
        h: 60.0,
        corner_radius: 0.0,
        feather: 0.0,
        invert: false,
        opacity: 1.0,
    });
    rect.effects.push(EffectEntry::Scoped {
        id: Some("fx-plate-1".into()),
        effect: LayerEffect::ColorOverlay {
            color: "#0000FF".into(),
            opacity: 1.0,
            blend: BlendMode::Normal,
        },
        scope: Some(MaskSpec::Rect {
            x: 20.0,
            y: 20.0,
            w: 40.0,
            h: 60.0,
            corner_radius: 0.0,
            feather: 0.0,
            invert: false,
            opacity: 1.0,
        }),
    });
    doc.add_layer(rect).unwrap();

    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_eq!(pixel(&output.rgba, 120, 30, 50), [0, 0, 255, 255]);
    assert_eq!(pixel(&output.rgba, 120, 80, 50), [255, 255, 255, 255]);
}

#[test]
#[ignore = "requires a GPU"]
fn renders_rotated_layer() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("transform");
    let mut doc = Document::new(120, 100, "#FFFFFF").unwrap();
    let mut rect = LayerSpec::new(LayerKind::Rect, 40.0, 40.0, 40.0, 20.0);
    rect.id = Some("plate".into());
    rect.fill = Some("#C83232".into());
    rect.transform = Transform {
        rotation: 90.0,
        ..Transform::default()
    };
    doc.add_layer(rect).unwrap();

    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_eq!(pixel(&output.rgba, 120, 60, 35), [200, 50, 50, 255]);
    assert_eq!(pixel(&output.rgba, 120, 45, 50), [255, 255, 255, 255]);
}

#[test]
#[ignore = "requires a GPU"]
fn image_and_path_caches_hit_on_second_frame() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("cache-hit");
    let asset = base.join("asset.png");
    image::RgbaImage::from_pixel(4, 4, image::Rgba([12, 200, 40, 255]))
        .save(&asset)
        .expect("asset");
    let mut doc = Document::new(64, 64, "#FFFFFF").unwrap();
    let mut image_layer = LayerSpec::new(LayerKind::Image, 0.0, 0.0, 32.0, 32.0);
    image_layer.image = Some(ImageSpec { src: "asset.png".into(), fit: ImageFit::Stretch });
    doc.add_layer(image_layer).unwrap();
    let mut path_layer = LayerSpec::new(LayerKind::Path, 0.0, 0.0, 64.0, 64.0);
    path_layer.path = Some(PathSpec {
        points: vec![[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]],
        subpaths: Vec::new(),
        fill: Some("#C83232".into()),
        holes: Vec::new(),
        fill_rule: "evenodd".into(),
        stroke: "#00000000".into(),
        width: 0.0,
        closed: true,
        progress: 1.0,
        curves: Vec::new(),
        width_profile: Vec::new(),
        dash: Vec::new(),
    });
    doc.add_layer(path_layer).unwrap();
    let first = renderer.render(&doc, 1.0, &base).expect("first");
    let second = renderer.render(&doc, 1.0, &base).expect("second");
    assert_eq!(first.rgba, second.rgba);
    assert!(renderer.image_cache_hits() > 0);
    assert!(renderer.path_cache_hits() > 0);
}

#[test]
#[ignore = "requires a GPU"]
fn scene3d_atlas_cache_hits_on_camera_change() {
    use std::collections::BTreeMap;
    use ude_scene3d::{
        Camera, Environment, Light, MaterialGraph, MaterialNode, MaterialNodeKind, Object,
        RenderSettings, Scene3d,
    };
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("scene3d-atlas-cache");
    let tex = base.join("panel.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([220, 80, 40, 255]))
        .save(&tex)
        .expect("tex");
    let graph = MaterialGraph {
        output: 2,
        nodes: vec![
            MaterialNode {
                id: 1,
                kind: MaterialNodeKind::Texture {
                    src: "panel.png".into(),
                    scale: [1.0, -1.0],
                },
                inputs: BTreeMap::new(),
            },
            MaterialNode {
                id: 2,
                kind: MaterialNodeKind::Output,
                inputs: BTreeMap::from([("base_color".into(), 1)]),
            },
        ],
    };
    let make_doc = |cam_x: f32| {
        let mut doc = Document::new(64, 64, "#0B0D12").unwrap();
        let mut layer = LayerSpec::new(LayerKind::Scene3d, 0.0, 0.0, 64.0, 64.0);
        layer.scene3d = Some(Scene3d {
            camera: Camera {
                position: [cam_x, 1.0, 3.5],
                target: [0.0, 0.5, 0.0],
                up: [0.0, 1.0, 0.0],
                fov: 45.0,
                near: 0.1,
                far: 40.0,
                keyframes: Vec::new(),
            },
            light: Light::default(),
            objects: vec![Object {
                shape: "box".into(),
                position: [0.0, 0.5, 0.0],
                rotation: [0.0, 0.0, 0.0],
                size: [1.0, 1.0, 1.0],
                color: "#FFFFFF".into(),
                reflectivity: 0.0,
                emissive: 0.0,
                material: None,
                material_graph: Some(graph.clone()),
            }],
            background: "#0B0D12".into(),
            render: RenderSettings {
                mode: "raytrace".into(),
                quality: "draft".into(),
                ..RenderSettings::default()
            },
            environment: Environment::default(),
        });
        doc.add_layer(layer).unwrap();
        doc
    };
    let before = renderer.scene3d_atlas_cache_hits();
    renderer.render(&make_doc(0.0), 1.0, &base).expect("first");
    renderer.render(&make_doc(1.5), 1.0, &base).expect("second");
    assert_eq!(renderer.scene3d_atlas_cache_hits(), before + 1);
}

#[test]
#[ignore = "requires a GPU"]
fn analytical_masks_do_not_upload_coverage() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("sdf-no-upload");
    for mask in [
        MaskSpec::Rect { x: 8.0, y: 8.0, w: 40.0, h: 40.0, corner_radius: 6.0, feather: 2.0, invert: false, opacity: 1.0 },
        MaskSpec::Ellipse { x: 8.0, y: 8.0, w: 40.0, h: 40.0, feather: 2.0, invert: true, opacity: 0.8 },
    ] {
        let mut doc = Document::new(64, 64, "#000000").unwrap();
        let mut layer = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 64.0, 64.0);
        layer.fill = Some("#FFFFFF".into());
        layer.mask = Some(mask);
        doc.add_layer(layer).unwrap();
        let before = renderer.mask_uploads();
        renderer.render(&doc, 0.5, &base).expect("render");
        assert_eq!(renderer.mask_uploads(), before);
    }
}

#[test]
#[ignore = "requires a GPU"]
fn psd_export_reads_back_with_layers() {
    use ude_encode::psd::{PsdLayerInput, write_psd};

    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("psd");
    let mut doc = Document::new(160, 100, "#F2F2EC").unwrap();

    let mut rect = LayerSpec::new(LayerKind::Rect, 10.0, 10.0, 80.0, 50.0);
    rect.id = Some("plate".into());
    rect.fill = Some("#C83232".into());
    doc.add_layer(rect).unwrap();

    let mut text = LayerSpec::new(LayerKind::Text, 10.0, 65.0, 140.0, 30.0);
    text.id = Some("caption".into());
    text.text = Some(TextSpec {
        text: "PSD".into(),
        size: 20.0,
        font: "Arial".into(),
        weight: 600,
        color: "#20241C".into(),
        italic: false,
        vertical: false,
        align: TextAlign::Left,
        line_height: 1.2,
        runs: Vec::new(),
    });
    doc.add_layer(text).unwrap();

    let mut ellipse = LayerSpec::new(LayerKind::Ellipse, 100.0, 20.0, 40.0, 40.0);
    ellipse.id = Some("dot".into());
    ellipse.fill = Some("#3264C8".into());
    doc.add_layer(ellipse).unwrap();

    let composite = renderer.render(&doc, 1.0, &base).expect("render");
    let mut layers = Vec::new();
    for layer in doc.layers() {
        if let Some(rendered) = renderer
            .render_layer(&doc, layer, &base)
            .expect("layer render")
        {
            layers.push(PsdLayerInput {
                name: layer.name.clone(),
                x: rendered.x as i32,
                y: rendered.y as i32,
                width: rendered.width,
                height: rendered.height,
                rgba: rendered.rgba,
                opacity: layer.opacity,
                visible: layer.visible,
                blend: layer.blend,
            });
        }
    }
    let bytes = write_psd(160, 100, &layers, &composite.rgba).expect("psd write");
    let psd = psd::Psd::from_bytes(&bytes).expect("psd readback");
    assert_eq!(psd.width(), 160);
    assert_eq!(psd.height(), 100);
    assert_eq!(psd.layers().len(), 3);
    let names: Vec<&str> = psd.layers().iter().map(|layer| layer.name()).collect();
    assert!(names.contains(&"plate"));
    assert!(names.contains(&"caption"));
    assert!(names.contains(&"dot"));
    let psd_composite = psd.rgba();
    assert_eq!(psd_composite.len(), composite.rgba.len());
    for (index, (psd_pixel, png_pixel)) in psd_composite.chunks(4).zip(composite.rgba.chunks(4)).enumerate() {
        for channel in 0..4 {
            assert!(
                psd_pixel[channel].abs_diff(png_pixel[channel]) <= 1,
                "pixel {index} channel {channel}: psd {:?} png {:?}",
                psd_pixel,
                png_pixel
            );
        }
    }
}

#[test]
#[ignore = "requires a GPU"]
fn renders_text_layer() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("text");
    let mut doc = Document::new(360, 110, "#FFFFFF").unwrap();
    let mut layer = LayerSpec::new(LayerKind::Text, 12.0, 12.0, 330.0, 80.0);
    layer.id = Some("title".into());
    layer.text = Some(TextSpec {
        text: "UDE 文字渲染".into(),
        size: 34.0,
        font: "Microsoft YaHei".into(),
        weight: 600,
        color: "#20241C".into(),
        italic: false,
        vertical: false,
        align: TextAlign::Left,
        line_height: 1.2,
        runs: Vec::new(),
    });
    doc.add_layer(layer).unwrap();

    let output = renderer.render(&doc, 1.0, &base).expect("render");
    let (pixels, _) = output.rgba.as_chunks::<4>();
    let dark = pixels
        .iter()
        .filter(|pixel| pixel[0] < 80 && pixel[1] < 80 && pixel[2] < 80)
        .count();
    assert!(dark > 100, "text produced only {dark} dark pixels");
    assert_near(pixel(&output.rgba, 360, 350, 100), [255, 255, 255, 255], 1);
}

#[test]
#[ignore = "requires a GPU"]
fn renders_image_layer() {
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("image");
    let asset = base.join("asset.png");
    let image = image::RgbaImage::from_pixel(4, 4, image::Rgba([12, 200, 40, 255]));
    image.save(&asset).expect("save asset");

    let mut doc = Document::new(20, 20, "#FFFFFF").unwrap();
    let mut layer = LayerSpec::new(LayerKind::Image, 0.0, 0.0, 20.0, 20.0);
    layer.id = Some("img".into());
    layer.image = Some(ImageSpec {
        src: "asset.png".into(),
        fit: ImageFit::Stretch,
    });
    doc.add_layer(layer).unwrap();

    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_near(pixel(&output.rgba, 20, 10, 10), [12, 200, 40, 255], 2);
}

#[test]
#[ignore = "requires a GPU"]
fn renders_per_subpath_paint() {
    use ude_core::VectorSubpath;
    let renderer = GpuRenderer::new().expect("gpu");
    let base = temp_dir("subpath-paint");
    let mut doc = Document::new(100, 100, "#FFFFFF").unwrap();
    let mut spec = LayerSpec::new(LayerKind::Path, 0.0, 0.0, 100.0, 100.0);
    spec.id = Some("multi".into());
    spec.path = Some(PathSpec {
        points: vec![[0.0,0.0],[0.45,0.0],[0.45,1.0],[0.0,1.0]],
        subpaths: vec![
            VectorSubpath { points: vec![[0.55,0.0],[1.0,0.0],[1.0,1.0],[0.55,1.0]], fill: Some("#0000FF".into()), ..Default::default() },
        ],
        fill: Some("#FF0000".into()),
        holes: Vec::new(),
        fill_rule: "nonzero".into(),
        stroke: "#00000000".into(),
        width: 0.0,
        closed: true,
        progress: 1.0,
        curves: Vec::new(),
        width_profile: Vec::new(),
        dash: Vec::new(),
    });
    doc.add_layer(spec).unwrap();
    let output = renderer.render(&doc, 1.0, &base).expect("render");
    assert_near(pixel(&output.rgba, 100, 20, 50), [255, 0, 0, 255], 4);
    assert_near(pixel(&output.rgba, 100, 80, 50), [0, 0, 255, 255], 4);
}