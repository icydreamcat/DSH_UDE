use std::path::Path;
use ude_core::{BlendMode, CanvasFilter, Document, EffectEntry, FilterEntry, LayerEffect, LayerKind, LayerSpec, StrokePosition};

fn build() -> Document {
    let mut doc = Document::new(640, 360, "#0e0f14").expect("doc");
    for i in 0..40 {
        let x = ((i * 53) % 600) as f32;
        let y = ((i * 37) % 320) as f32;
        let mut spec = LayerSpec::new(LayerKind::Rect, x, y, 70.0, 46.0);
        spec.fill = Some(format!("#{:02x}{:02x}{:02x}", 40 + (i * 19) % 200, 60 + (i * 31) % 180, 90 + (i * 11) % 150));
        let id = doc.add_layer(spec).expect("layer").id.clone();
        if i % 3 == 0 {
            doc.add_effect(&id, EffectEntry::Plain(LayerEffect::ColorOverlay {
                color: "#ff6688".into(), opacity: 0.45, blend: BlendMode::Overlay,
            })).expect("overlay");
        }
        if i % 5 == 0 {
            doc.add_effect(&id, EffectEntry::Plain(LayerEffect::Stroke {
                color: "#33ddff".into(), opacity: 0.8, size: 3.0, position: StrokePosition::Outside, blend: BlendMode::Normal,
            })).expect("stroke");
        }
    }
    doc.add_filter(FilterEntry::Plain(CanvasFilter::Blur { radius: 3.0 })).expect("blur");
    doc.add_filter(FilterEntry::Plain(CanvasFilter::Posterize { levels: 6 })).expect("posterize");
    doc.add_filter(FilterEntry::Plain(CanvasFilter::Vignette { amount: 0.6, radius: 0.4 })).expect("vignette");
    doc
}

fn main() {
    let doc = build();
    let options = ude_service::benchmark::BenchmarkOptions { frames: 3, scale: 1.0 };
    match ude_service::benchmark::run(&doc, Path::new("."), &options) {
        Ok(r) => println!("frames={} mean_ms={:.1} p95_ms={:.1} min={:.1} max={:.1}", r.frames, r.mean_ms, r.p95_ms, r.min_ms, r.max_ms),
        Err(e) => { eprintln!("benchmark failed: {}: {e}", e.code()); std::process::exit(1); }
    }
    let renderer = ude_service::RenderService::new().expect("gpu");
    let request = ude_service::RenderRequest { kind: ude_service::RenderKind::Preview, scale: 1.0, stage: ude_service::RenderStage::Final };
    let out = renderer.render_document(&doc, &request, Path::new(".")).expect("render");
    let image = image::RgbaImage::from_raw(out.width, out.height, out.rgba).expect("image");
    image.save("bench-project.png").expect("save");
    println!("saved {}x{}", out.width, out.height);
}
