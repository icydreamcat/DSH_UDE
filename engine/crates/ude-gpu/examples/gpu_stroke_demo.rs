use std::path::Path;
use ude_core::{BlendMode, Document, EffectEntry, LayerEffect, LayerKind, LayerSpec, StrokePosition};
use ude_gpu::GpuRenderer;

fn main() {
    let mut doc = Document::new(600, 200, "#101014").expect("doc");
    let items = [
        (40.0, "#ff4466", StrokePosition::Outside),
        (230.0, "#33ddff", StrokePosition::Inside),
        (420.0, "#66ff88", StrokePosition::Center),
    ];
    for (x, color, position) in items {
        let mut spec = LayerSpec::new(LayerKind::Rect, x, 50.0, 120.0, 100.0);
        spec.fill = Some("#ffffff".to_string());
        let id = doc.add_layer(spec).expect("layer").id.clone();
        doc.add_effect(&id, EffectEntry::Plain(LayerEffect::Stroke {
            color: color.into(), opacity: 1.0, size: 10.0, position, blend: BlendMode::Normal,
        })).expect("stroke");
    }
    let renderer = GpuRenderer::new().expect("gpu");
    let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
    let image = image::RgbaImage::from_raw(out.width, out.height, out.rgba).expect("image");
    image.save("gpu-stroke-demo.png").expect("save");
    println!("submit={}", out.report.submit_count);
}
