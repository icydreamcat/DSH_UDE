use std::path::Path;
use ude_core::{
    BlendMode, CanvasFilter, Document, EffectEntry, FilterEntry, ImageFit, ImageSpec, LayerEffect,
    LayerKind, LayerSpec, TextSpec,
};
use ude_gpu::GpuRenderer;

fn main() {
    let base = std::env::temp_dir().join("ude-clean-frame");
    std::fs::create_dir_all(&base).unwrap();
    let asset = base.join("asset.png");
    let mut img = image::RgbaImage::new(256, 256);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let u = x as f32 / 255.0;
        let v = y as f32 / 255.0;
        *p = image::Rgba([(40.0 + 180.0 * u) as u8, (80.0 + 120.0 * v) as u8, (220.0 - 80.0 * u) as u8, 255]);
    }
    img.save(&asset).unwrap();

    let mut doc = Document::new(480, 270, "#0b0d12").unwrap();
    let colors = ["#e85d75", "#4d9de0", "#f4b942", "#6a4c93", "#2ec4b6", "#ff8c42"];
    let mut cards = Vec::new();
    for i in 0..6u32 {
        let col = i % 3;
        let row = i / 3;
        let mut spec = LayerSpec::new(LayerKind::Rect, 30.0 + col as f32 * 140.0, 70.0 + row as f32 * 80.0, 110.0, 52.0);
        spec.corner_radius = 10.0;
        spec.fill = Some(colors[i as usize].into());
        spec.id = Some(format!("card-{i}"));
        let id = doc.add_layer(spec).unwrap().id.clone();
        doc.add_effect(&id, EffectEntry::Plain(LayerEffect::Stroke {
            color: "#ffffff".into(), opacity: 0.5, size: 1.5,
            position: ude_core::StrokePosition::Outside, blend: BlendMode::Normal,
        })).unwrap();
        cards.push(id);
    }
    doc.group_layers(&cards[0..3].to_vec(), Some("top".into()), Some("top".into())).unwrap();
    doc.group_layers(&cards[3..6].to_vec(), Some("bottom".into()), Some("bottom".into())).unwrap();
    doc.precomp_from_group("bottom").unwrap();

    let mut title = LayerSpec::new(LayerKind::Text, 30.0, 20.0, 340.0, 40.0);
    title.text = Some(TextSpec {
        text: "CLEAN FRAME".into(), size: 28.0, font: "Arial".into(), weight: 700,
        color: "#ffffff".into(), italic: false, vertical: false,
        align: ude_core::TextAlign::Left, line_height: 1.2, runs: Vec::new(),
    });
    doc.add_layer(title).unwrap();

    let mut image = LayerSpec::new(LayerKind::Image, 400.0, 180.0, 56.0, 56.0);
    image.image = Some(ImageSpec { src: "asset.png".into(), fit: ImageFit::Cover });
    doc.add_layer(image).unwrap();

    if std::env::var_os("UDE_CLEAN_PLAIN").is_none() {
        doc.add_filter(FilterEntry::Plain(CanvasFilter::Blur { radius: 1.0 })).unwrap();
        doc.add_filter(FilterEntry::Plain(CanvasFilter::Posterize { levels: 12 })).unwrap();
        doc.add_filter(FilterEntry::Plain(CanvasFilter::FilmGrain { intensity: 0.15, amount: 0.08, seed: 5 })).unwrap();
        doc.add_filter(FilterEntry::Plain(CanvasFilter::Vignette { amount: 0.25, radius: 0.7 })).unwrap();
    }

    let renderer = GpuRenderer::new().unwrap();
    let scale = if std::env::var_os("UDE_CLEAN_4K").is_some() { 4.0 } else { 1.0 };
    let a = renderer.render(&doc, scale, &base).unwrap();
    let b = renderer.render(&doc, scale, &base).unwrap();
    assert_eq!(a.rgba, b.rgba);
    let out = std::env::var("UDE_CLEAN_OUT").unwrap_or_else(|_| base.join("clean.png").display().to_string());
    image::RgbaImage::from_raw(a.width, a.height, a.rgba).unwrap().save(&out).unwrap();
    println!("saved {out} submit={} layers={}", a.report.submit_count, doc.flatten_layers().len());
}
