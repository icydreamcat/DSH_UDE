use std::path::Path;
use ude_core::{BlendMode, Document, EffectEntry, LayerEffect, LayerKind, LayerSpec, StrokePosition};
use ude_gpu::GpuRenderer;

fn main() {
    let mut doc = Document::new(1200, 240, "#101014").expect("doc");
    let mut left = LayerSpec::new(LayerKind::Rect, 60.0, 70.0, 120.0, 100.0);
    left.fill = Some("#ffffff".to_string());
    let left_id = doc.add_layer(left).expect("left").id.clone();
    doc.add_effect(&left_id, EffectEntry::Plain(LayerEffect::ColorOverlay {
        color: "#ff3355".into(), opacity: 0.85, blend: BlendMode::Normal,
    })).expect("overlay");

    let mut right = LayerSpec::new(LayerKind::Rect, 300.0, 70.0, 120.0, 100.0);
    right.fill = Some("#ffffff".to_string());
    let right_id = doc.add_layer(right).expect("right").id.clone();
    doc.add_effect(&right_id, EffectEntry::Plain(LayerEffect::Stroke {
        color: "#33ddff".into(), opacity: 1.0, size: 8.0, position: StrokePosition::Outside, blend: BlendMode::Normal,
    })).expect("stroke");

    let mut shadow = LayerSpec::new(LayerKind::Rect, 540.0, 70.0, 120.0, 100.0);
    shadow.fill = Some("#ffffff".to_string());
    let shadow_id = doc.add_layer(shadow).expect("shadow").id.clone();
    doc.add_effect(&shadow_id, EffectEntry::Plain(LayerEffect::DropShadow {
        color: "#ffaa33".into(), opacity: 0.9, angle: 35.0, distance: 12.0, spread: 0.0, size: 3.0, blend: BlendMode::Normal,
    })).expect("shadow");

    let mut glow = LayerSpec::new(LayerKind::Rect, 780.0, 70.0, 120.0, 100.0);
    glow.fill = Some("#ffffff".to_string());
    let glow_id = doc.add_layer(glow).expect("glow").id.clone();
    doc.add_effect(&glow_id, EffectEntry::Plain(LayerEffect::OuterGlow {
        color: "#66ff88".into(), opacity: 0.9, spread: 2.0, size: 4.0, blend: BlendMode::Normal,
    })).expect("glow");

    let mut inner = LayerSpec::new(LayerKind::Rect, 1020.0, 70.0, 120.0, 100.0);
    inner.fill = Some("#ffffff".to_string());
    let inner_id = doc.add_layer(inner).expect("inner").id.clone();
    doc.add_effect(&inner_id, EffectEntry::Plain(LayerEffect::InnerGlow {
        color: "#4488ff".into(), opacity: 0.9, choke: 2.0, size: 4.0, blend: BlendMode::Normal,
    })).expect("inner glow");

    let renderer = GpuRenderer::new().expect("gpu");
    let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
    let image = image::RgbaImage::from_raw(out.width, out.height, out.rgba).expect("image");
    image.save("gpu-effects-demo.png").expect("save");
    println!("{}x{} renderer={} submit={}", out.width, out.height, out.report.renderer, out.report.submit_count);
}
