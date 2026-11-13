use std::path::Path;
use ude_core::{
    CanvasFilter, Document, FilterEntry, ImageFit, ImageSpec, LayerKind, LayerSpec, PathSpec,
    TextSpec,
};
use ude_gpu::GpuRenderer;

fn rounded_points(w: f32, h: f32, radius: f32) -> Vec<[f32; 2]> {
    let r = radius.min(w * 0.5).min(h * 0.5);
    let steps = 10;
    let mut pts = Vec::new();
    for (cx, cy, start) in [
        (r, r, std::f32::consts::PI),
        (w - r, r, 1.5 * std::f32::consts::PI),
        (w - r, h - r, 0.0),
        (r, h - r, 0.5 * std::f32::consts::PI),
    ] {
        for i in 0..=steps {
            let a = start + (i as f32 / steps as f32) * std::f32::consts::FRAC_PI_2;
            pts.push([(cx + r * a.cos()) / w, (cy + r * a.sin()) / h]);
        }
    }
    pts
}

fn card(doc: &mut Document, id: &str, x: f32, y: f32, w: f32, h: f32, radius: f32, fill: &str, stroke: &str, stroke_w: f32) {
    let mut spec = LayerSpec::new(LayerKind::Path, x, y, w, h);
    spec.id = Some(id.into());
    spec.path = Some(PathSpec {
        points: rounded_points(w, h, radius),
        subpaths: Vec::new(), fill: Some(fill.into()), holes: Vec::new(),
        fill_rule: "evenodd".into(), stroke: stroke.into(), width: stroke_w,
        closed: true, progress: 1.0, curves: Vec::new(), width_profile: Vec::new(), dash: Vec::new(),
    });
    doc.add_layer(spec).expect("card path");
}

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
        let x = 30.0 + col as f32 * 140.0;
        let y = 70.0 + row as f32 * 80.0;
        let id = format!("card-{i}");
        card(&mut doc, &id, x, y, 110.0, 52.0, 10.0, colors[i as usize], "#ffffff", 1.5);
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
