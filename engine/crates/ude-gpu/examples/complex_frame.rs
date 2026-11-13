use std::path::Path;
use ude_core::{
    BlendMode, CanvasFilter, Document, EffectEntry, FilterEntry, ImageSpec, LayerEffect, LayerKind,
    LayerSpec, MaskSpec, PathSpec, ParticleSpec, TextSpec,
};
use ude_gpu::GpuRenderer;

fn asset(base: &Path) -> std::path::PathBuf {
    let path = base.join("complex-asset.png");
    if !path.exists() {
        let mut img = image::RgbaImage::new(64, 64);
        for (x, y, p) in img.enumerate_pixels_mut() {
            *p = image::Rgba([(x * 4) as u8, (y * 4) as u8, 180, 255]);
        }
        img.save(&path).expect("asset");
    }
    path
}

fn build(base: &Path) -> Document {
    let mut doc = Document::new(640, 360, "#0e1016").expect("doc");
    asset(base);
    let mut ids = Vec::new();
    for i in 0..24u32 {
        let x = ((i * 71) % 560) as f32;
        let y = ((i * 43) % 280) as f32;
        let ellipse = i % 4 == 0;
        let mut spec = LayerSpec::new(
            if ellipse { LayerKind::Ellipse } else { LayerKind::Rect },
            x,
            y,
            90.0,
            56.0,
        );
        spec.id = Some(format!("shape-{i}"));
        spec.fill = Some(format!(
            "#{:02x}{:02x}{:02x}",
            40 + (i * 13) % 180,
            60 + (i * 29) % 160,
            90 + (i * 7) % 140
        ));
        spec.opacity = 0.55 + (i % 5) as f32 * 0.08;
        spec.blend = if i % 3 == 0 {
            BlendMode::Screen
        } else {
            BlendMode::Normal
        };
        spec.transform.rotation = (i as f32 * 7.0) % 360.0;
        if i % 5 == 0 {
            spec.mask = Some(MaskSpec::Ellipse {
                x,
                y,
                w: 90.0,
                h: 56.0,
                feather: 2.0,
                invert: false,
                opacity: 1.0,
            });
        }
        let id = doc.add_layer(spec).expect("shape").id.clone();
        if i % 4 == 0 {
            doc.add_effect(
                &id,
                EffectEntry::Plain(LayerEffect::ColorOverlay {
                    color: "#ff5577".into(),
                    opacity: 0.35,
                    blend: BlendMode::Overlay,
                }),
            )
            .expect("overlay");
        }
        if i % 7 == 0 {
            doc.add_effect(
                &id,
                EffectEntry::Plain(LayerEffect::Stroke {
                    color: "#33ddff".into(),
                    opacity: 0.9,
                    size: 2.0,
                    position: ude_core::StrokePosition::Outside,
                    blend: BlendMode::Normal,
                }),
            )
            .expect("stroke");
        }
        if i % 9 == 0 {
            doc.add_effect(
                &id,
                EffectEntry::Plain(LayerEffect::DropShadow {
                    color: "#000000".into(),
                    opacity: 0.5,
                    angle: 40.0,
                    distance: 6.0,
                    spread: 1.0,
                    size: 2.0,
                    blend: BlendMode::Normal,
                }),
            )
            .expect("shadow");
        }
        if i % 11 == 0 {
            doc.add_effect(
                &id,
                EffectEntry::Plain(LayerEffect::GradientOverlay {
                    gradient: ude_core::GradientSpec {
                        angle: 30.0,
                        stops: vec!["#ffffff".into(), "#2244ff".into()],
                        scale: 1.0,
                        reverse: false,
                    },
                    opacity: 0.25,
                    blend: BlendMode::Normal,
                }),
            )
            .expect("gradient");
        }
        ids.push(id);
    }

    let mut path = LayerSpec::new(LayerKind::Path, 40.0, 300.0, 560.0, 40.0);
    path.id = Some("wave".into());
    path.path = Some(PathSpec {
        points: vec![[0.0, 0.5], [0.25, 0.1], [0.5, 0.8], [0.75, 0.2], [1.0, 0.5]],
        subpaths: Vec::new(),
        fill: None,
        holes: Vec::new(),
        fill_rule: "evenodd".into(),
        stroke: "#ffcc66".into(),
        width: 3.0,
        closed: false,
        progress: 1.0,
        curves: Vec::new(),
        width_profile: Vec::new(),
        dash: Vec::new(),
    });
    doc.add_layer(path).expect("path");

    let mut particles = LayerSpec::new(LayerKind::Particle, 0.0, 0.0, 640.0, 360.0);
    particles.id = Some("dust".into());
    particles.particle = Some(ParticleSpec {
        count: 400,
        seed: 7,
        colors: vec!["#88ccff".into(), "#ffffff".into()],
        size_min: 0.6,
        size_max: 2.0,
        speed_x: 2.0,
        speed_y: -1.0,
        speed_jitter: 1.0,
        alpha_min: 0.1,
        alpha_max: 0.7,
        wrap: true,
    });
    doc.add_layer(particles).expect("particles");

    let mut image = LayerSpec::new(LayerKind::Image, 470.0, 20.0, 140.0, 140.0);
    image.id = Some("image".into());
    image.image = Some(ImageSpec {
        src: "complex-asset.png".into(),
        fit: ude_core::ImageFit::Cover,
    });
    doc.add_layer(image).expect("image");

    let mut text = LayerSpec::new(LayerKind::Text, 40.0, 30.0, 380.0, 70.0);
    text.id = Some("title".into());
    text.text = Some(TextSpec {
        text: "COMPLEX FRAME 2026".into(),
        size: 38.0,
        font: "Arial".into(),
        weight: 700,
        color: "#ffffff".into(),
        italic: false,
        vertical: false,
        align: ude_core::TextAlign::Left,
        line_height: 1.2,
        runs: Vec::new(),
    });
    doc.add_layer(text).expect("text");

    // nested groups + precomp
    doc.group_layers(
        &ids[0..4].to_vec(),
        Some("inner".into()),
        Some("inner".into()),
    )
    .expect("inner");
    doc.group_layers(
        &["inner".to_string(), ids[4].clone()],
        Some("outer".into()),
        Some("outer".into()),
    )
    .expect("outer");
    doc.group_layers(
        &["outer".to_string(), ids[5].clone(), ids[6].clone()],
        Some("pre".into()),
        Some("pre".into()),
    )
    .expect("pre");
    doc.precomp_from_group("pre").expect("precomp");

    doc.add_filter(FilterEntry::Plain(CanvasFilter::Blur { radius: 2.0 }))
        .expect("blur");
    doc.add_filter(FilterEntry::Plain(CanvasFilter::Posterize { levels: 8 }))
        .expect("posterize");
    doc.add_filter(FilterEntry::Plain(CanvasFilter::FilmGrain {
        intensity: 0.2,
        amount: 0.12,
        seed: 11,
    }))
    .expect("grain");
    doc.add_filter(FilterEntry::Plain(CanvasFilter::Sharpen {
        radius: 1.0,
        amount: 0.3,
    }))
    .expect("sharpen");
    doc.add_filter(FilterEntry::Plain(CanvasFilter::Vignette {
        amount: 0.35,
        radius: 0.6,
    }))
    .expect("vignette");
    doc.add_filter(FilterEntry::Scoped {
        id: None,
        filter: CanvasFilter::HueSaturation {
            hue: 25.0,
            saturation: 0.2,
            lightness: 0.0,
        },
        scope: Some(MaskSpec::Rect {
            x: 0.0,
            y: 0.0,
            w: 320.0,
            h: 360.0,
            corner_radius: 0.0,
            feather: 0.0,
            invert: false,
            opacity: 1.0,
        }),
    })
    .expect("scoped");
    doc
}

fn main() {
    let base = std::env::temp_dir().join("ude-complex-frame");
    std::fs::create_dir_all(&base).expect("base");
    let mut doc = build(&base);
    if std::env::var_os("UDE_COMPLEX_NO_FILTERS").is_some() {
        doc.composition.filters.clear();
        doc.composition.filter_keyframes.clear();
    }
    let renderer = GpuRenderer::new().expect("gpu");
    let a = renderer.render(&doc, 1.0, &base).expect("render a");
    let b = renderer.render(&doc, 1.0, &base).expect("render b");
    assert_eq!(a.rgba, b.rgba, "two renders must be byte-identical");
    assert_eq!(a.width, 640);
    assert_eq!(a.height, 360);
    let alpha = a.rgba.chunks(4).filter(|p| p[3] > 0).count();
    if std::env::var_os("UDE_COMPLEX_NO_FILTERS").is_none() {
        assert!(alpha > 640 * 360 / 2, "too few visible pixels: {alpha}");
    }
    let image = image::RgbaImage::from_raw(a.width, a.height, a.rgba.clone()).expect("image");
    let out = base.join("complex-frame.png");
    image.save(&out).expect("save");
    println!(
        "complex: {}x{} layers={} alpha={} submit={} elapsed={}ms",
        a.width,
        a.height,
        doc.flatten_layers().len(),
        alpha,
        a.report.submit_count,
        a.report.elapsed_ms
    );
    println!("saved {}", out.display());
}
