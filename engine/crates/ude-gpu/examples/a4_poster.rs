use std::path::Path;
use ude_core::{
    BlendMode, CanvasFilter, Document, EffectEntry, FilterEntry, GradientSpec, LayerEffect,
    LayerKind, LayerSpec, PathSpec, StrokePosition, TextSpec,
};
use ude_gpu::GpuRenderer;

const W: u32 = 2480;
const H: u32 = 3508;
const INK: &str = "#070A12";

fn text(doc: &mut Document, id: &str, x: f32, y: f32, w: f32, h: f32, value: &str, size: f32, color: &str, font: &str, weight: u16) {
    let mut spec = LayerSpec::new(LayerKind::Text, x, y, w, h);
    spec.id = Some(id.into());
    spec.text = Some(TextSpec {
        text: value.into(), size, font: font.into(), weight, color: color.into(),
        italic: false, vertical: false, align: ude_core::TextAlign::Left,
        line_height: 1.12, runs: Vec::new(),
    });
    doc.add_layer(spec).expect("text");
}

fn rect(doc: &mut Document, id: &str, x: f32, y: f32, w: f32, h: f32, fill: &str, radius: f32, opacity: f32) {
    let mut spec = LayerSpec::new(LayerKind::Rect, x, y, w, h);
    spec.id = Some(id.into());
    spec.fill = Some(fill.into());
    spec.corner_radius = radius;
    spec.opacity = opacity;
    doc.add_layer(spec).expect("rect");
}

fn glow(doc: &mut Document, layer_id: &str, color: &str, size: f32) {
    let id = doc.layers().iter().find(|l| l.id == layer_id).expect("layer").id.clone();
    doc.add_effect(&id, EffectEntry::Plain(LayerEffect::OuterGlow {
        color: color.into(), opacity: 0.55, spread: 2.0, size, blend: BlendMode::Normal,
    })).expect("glow");
}

fn stroke(doc: &mut Document, layer_id: &str, color: &str, size: f32) {
    let id = doc.layers().iter().find(|l| l.id == layer_id).expect("layer").id.clone();
    doc.add_effect(&id, EffectEntry::Plain(LayerEffect::Stroke {
        color: color.into(), opacity: 0.8, size, position: StrokePosition::Outside, blend: BlendMode::Normal,
    })).expect("stroke");
}

fn rounded_points(w: f32, h: f32, radius: f32) -> Vec<[f32; 2]> {
    let r = radius.min(w * 0.5).min(h * 0.5);
    let steps = 12;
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
    let mut doc = Document::new(W, H, INK).expect("doc");

    // deep gradient field
    rect(&mut doc, "bg", 0.0, 0.0, W as f32, H as f32, "#0B1024", 0.0, 1.0);
    let bg_id = "bg".to_string();
    doc.add_effect(&bg_id, EffectEntry::Plain(LayerEffect::GradientOverlay {
        gradient: GradientSpec {
            angle: 32.0,
            stops: vec!["#0A1024".into(), "#1A0F35".into(), "#071B2B".into(), "#070A12".into()],
            scale: 1.0, reverse: false,
        },
        opacity: 0.95, blend: BlendMode::Normal,
    })).expect("bg gradient");

    // grid
    for i in 0..9 {
        let x = 190.0 + i as f32 * 265.0;
        rect(&mut doc, &format!("v{i}"), x, 0.0, 1.5, H as f32, "#8FE3FF", 0.0, 0.045);
    }
    for i in 0..13 {
        let y = 180.0 + i as f32 * 270.0;
        rect(&mut doc, &format!("h{i}"), 0.0, y, W as f32, 1.5, "#8FE3FF", 0.0, 0.035);
    }

    // atmospheric blobs
    for (id, x, y, w, h, color) in [
        ("blob-a", -380.0, 120.0, 1200.0, 1200.0, "#2E5BFF"),
        ("blob-b", 1500.0, -260.0, 1100.0, 1100.0, "#B02EFF"),
        ("blob-c", 1600.0, 2100.0, 1200.0, 1200.0, "#00C2FF"),
    ] {
        let mut spec = LayerSpec::new(LayerKind::Ellipse, x, y, w, h);
        spec.id = Some(id.into());
        spec.fill = Some(color.into());
        spec.opacity = 0.16;
        doc.add_layer(spec).expect("blob");
        if std::env::var_os("UDE_POSTER_NO_GLOW").is_none() {
            glow(&mut doc, id, color, 80.0);
        }
    }

    // title block
    text(&mut doc, "kicker", 190.0, 190.0, 1600.0, 60.0, "UNIVERSAL DESIGN ENGINE  /  RUST + WGPU + MCP", 40.0, "#8FE3FF", "Arial", 700);
    text(&mut doc, "title", 180.0, 250.0, 2100.0, 430.0, "UDE", 360.0, "#FFFFFF", "Arial", 800);
    doc.add_effect(&doc.layers().last().expect("title").id.clone(), EffectEntry::Plain(LayerEffect::DropShadow {
        color: "#2E5BFF".into(), opacity: 0.55, angle: 35.0, distance: 14.0, spread: 2.0, size: 18.0, blend: BlendMode::Normal,
    })).expect("title shadow");
    text(&mut doc, "subtitle", 190.0, 700.0, 2050.0, 100.0, "不是绘图工具，是可执行的渲染引擎", 72.0, "#E8ECFF", "Microsoft YaHei", 600);
    text(&mut doc, "cn", 190.0, 810.0, 1900.0, 120.0, "通用设计引擎", 104.0, "#B8C6FF", "Microsoft YaHei", 500);
    text(&mut doc, "tagline", 190.0, 960.0, 1900.0, 120.0, "把设计意图，翻译成可审计、可复现、可交付的帧。", 48.0, "#8C96B8", "Microsoft YaHei", 400);

    // feature cards 2x2
    let cards = [
        ("card-a", 190.0, 1260.0, "#101A36", "#2E5BFF", "MCP NATIVE", "112 tools · 一个会话\n工具不直接渲染 · 事务边界\n可审计 · 可复现"),
        ("card-b", 1280.0, 1260.0, "#1E1030", "#B02EFF", "CPU PLANNER", "RenderPlan → FrameGraph\nbackend 标注 · CPU barrier 显式\n规划先于 GPU 资源"),
        ("card-c", 190.0, 1840.0, "#0C2230", "#00C2FF", "GPU EXECUTOR", "wgpu · 单帧单 encoder\nfilter / effect / blend 一次提交\nCPU effect 仍显式回退"),
        ("card-d", 1280.0, 1840.0, "#12251E", "#45E0A0", "3D / MOTION", "ScenePort · 视频 / 音频\nCPU / wgpu / Vulkan 后端\nJobs · 录制 · 交付"),
    ];
    for (index, (id, x, y, fill, accent, head, body)) in cards.into_iter().enumerate() {
        card(&mut doc, id, x, y, 1010.0, 460.0, 32.0, fill, accent, 3.0);
        let bar = format!("{id}-bar");
        rect(&mut doc, &bar, x + 46.0, y + 48.0, 12.0, 86.0, accent, 6.0, 1.0);
        text(&mut doc, &format!("{id}-h"), x + 86.0, y + 44.0, 760.0, 70.0, head, 42.0, accent, "Arial", 800);
        text(&mut doc, &format!("{id}-n"), x + 870.0, y + 44.0, 90.0, 50.0, &format!("0{}", index + 1), 28.0, accent, "Arial", 700);
        text(&mut doc, &format!("{id}-b"), x + 86.0, y + 130.0, 850.0, 260.0, body, 30.0, "#D6DCF5", "Microsoft YaHei", 400);
    }

    // engine stack
    rect(&mut doc, "stack", 190.0, 2420.0, 2100.0, 560.0, "#0A1020", 30.0, 0.85);
    stroke(&mut doc, "stack", "#8FE3FF", 2.0);
    text(&mut doc, "stack-title", 240.0, 2460.0, 1200.0, 50.0, "ONE FRAME, THREE LAYERS", 38.0, "#8FE3FF", "Arial", 800);
    for (i, (label, color)) in [("MCP TOOLS", "#8FE3FF"), ("ENGINE SERVICE", "#B8C6FF"), ("FRAMEGRAPH → GPU", "#45E0A0")].iter().enumerate() {
        let x = 250.0 + i as f32 * 680.0;
        rect(&mut doc, &format!("node{i}"), x, 2560.0, 600.0, 190.0, "#141C32", 24.0, 1.0);
        stroke(&mut doc, &format!("node{i}"), color, 2.0);
        text(&mut doc, &format!("node{i}-t"), x + 30.0, 2600.0, 540.0, 100.0, label, 30.0, color, "Arial", 700);
        if i < 2 {
            let mut line = LayerSpec::new(LayerKind::Path, x + 604.0, 2638.0, 72.0, 36.0);
            line.id = Some(format!("link{i}"));
            line.path = Some(PathSpec {
                points: vec![[0.0, 0.5], [1.0, 0.5]], subpaths: Vec::new(), fill: None,
                holes: Vec::new(), fill_rule: "evenodd".into(), stroke: "#8FE3FF".into(),
                width: 3.0, closed: false, progress: 1.0, curves: Vec::new(),
                width_profile: Vec::new(), dash: Vec::new(),
            });
            doc.add_layer(line).expect("link");
        }
    }

    // stats + footer
    text(&mut doc, "stat-a", 190.0, 3060.0, 620.0, 90.0, "112", 86.0, "#FFFFFF", "Arial", 800);
    text(&mut doc, "stat-a-l", 190.0, 3150.0, 620.0, 50.0, "MCP TOOLS", 26.0, "#8C96B8", "Arial", 600);
    text(&mut doc, "stat-b", 850.0, 3060.0, 620.0, 90.0, "20+", 86.0, "#FFFFFF", "Arial", 800);
    text(&mut doc, "stat-b-l", 850.0, 3150.0, 620.0, 50.0, "GPU TESTS", 26.0, "#8C96B8", "Arial", 600);
    text(&mut doc, "stat-c", 1510.0, 3060.0, 700.0, 90.0, "A4 / 300", 86.0, "#FFFFFF", "Arial", 800);
    text(&mut doc, "stat-c-l", 1510.0, 3150.0, 700.0, 50.0, "2480 × 3508", 26.0, "#8C96B8", "Arial", 600);
    text(&mut doc, "footer", 190.0, 3340.0, 2100.0, 50.0, "CPU PLAN  →  FRAMEGRAPH  →  GPU EXECUTE  →  ONE SUBMIT", 28.0, "#8FE3FF", "Arial", 700);
    text(&mut doc, "build", 1780.0, 190.0, 520.0, 40.0, "BUILD 2026.11 / 0.8.451", 24.0, "#8C96B8", "Arial", 600);

    // finish: subtle depth
    if std::env::var_os("UDE_POSTER_PLAIN").is_some() {
        doc.layers_mut().iter_mut().for_each(|layer| layer.effects.clear());
    } else {
        doc.add_filter(FilterEntry::Plain(CanvasFilter::Vignette { amount: 0.30, radius: 0.58 })).expect("vignette");
    }

    let renderer = GpuRenderer::new().expect("gpu");
    let scale = std::env::var("UDE_POSTER_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let repeat = std::env::var("UDE_POSTER_REPEAT").ok().and_then(|v| v.parse().ok()).unwrap_or(1usize).max(1);
    let target = std::env::var("UDE_POSTER_OUT").unwrap_or_else(|_| "a4-poster.png".to_string());
    for pass in 0..repeat {
        let out = renderer.render(&doc, scale, Path::new(".")).expect("render");
        println!("pass={pass} {}x{} submit={} ms={} textures={} bytes={} peak={}", out.width, out.height, out.report.submit_count, out.report.elapsed_ms, out.report.texture_count, out.report.texture_bytes, out.report.peak_texture_bytes);
        if pass + 1 == repeat {
            let image = image::RgbaImage::from_raw(out.width, out.height, out.rgba).expect("image");
            image.save(&target).expect("save");
        }
    }
}
