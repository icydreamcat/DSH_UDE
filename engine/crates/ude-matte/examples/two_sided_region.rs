//! Two-sided spline fit on a real colour-region object from vectorizer JSON.

use ude_matte::curve::{CubicBezier, JoinKind, PathFunction};
use ude_matte::AlphaPlane;

const W: u32 = 256;

fn inside(poly: &[[f32; 2]], p: [f32; 2]) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i]; let b = poly[(i + 1) % n];
        if ((a[1] > p[1]) != (b[1] > p[1]))
            && (p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1] + 1e-9) + a[0]) { c = !c; }
    }
    c
}

fn resample(points: &[[f32; 2]], n: usize) -> Vec<[f32; 2]> {
    let mut cum = vec![0.0f32];
    for i in 1..points.len() {
        cum.push(cum[i - 1] + ((points[i][0] - points[i - 1][0]).powi(2) + (points[i][1] - points[i - 1][1]).powi(2)).sqrt());
    }
    let total = *cum.last().unwrap_or(&1.0);
    (0..n).map(|i| {
        let target = total * i as f32 / n as f32;
        let mut k = 1;
        while k < cum.len() && cum[k] < target { k += 1; }
        let a = points[(k - 1).min(points.len() - 1)];
        let b = points[k.min(points.len() - 1)];
        let seg = (cum[k.min(cum.len() - 1)] - cum[k - 1]).max(1e-6);
        let t = ((target - cum[k - 1]) / seg).clamp(0.0, 1.0);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }).collect()
}

fn catmull_closed(points: &[[f32; 2]]) -> PathFunction {
    let n = points.len();
    let mut segments = Vec::with_capacity(n);
    for i in 0..n {
        let p0 = points[i]; let p3 = points[(i + 1) % n];
        let prev = points[(i + n - 1) % n]; let next = points[(i + 2) % n];
        segments.push(CubicBezier {
            p0,
            p1: [p0[0] + (p3[0] - prev[0]) / 6.0, p0[1] + (p3[1] - prev[1]) / 6.0],
            p2: [p3[0] - (next[0] - p0[0]) / 6.0, p3[1] - (next[1] - p0[1]) / 6.0],
            p3,
        });
    }
    PathFunction { segments, joins: vec![JoinKind::Smooth; n], closed: true }
}

fn curvature(points: &[[f32; 2]]) -> f32 {
    let n = points.len();
    let mut s = 0.0f32;
    for i in 0..n {
        let a = points[(i + n - 1) % n]; let b = points[i]; let c = points[(i + 1) % n];
        s += ((c[0] - 2.0 * b[0] + a[0]).powi(2) + (c[1] - 2.0 * b[1] + a[1]).powi(2)).sqrt();
    }
    s / n as f32
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 { eprintln!("usage: two_sided_region <image> <scene.json> <out.svg>"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    let obj = v["objects"].as_array().unwrap().iter()
        .filter(|o| o["object_id"] != "region-0000")
        .max_by(|a, b| a["area"].as_f64().unwrap_or(0.0).partial_cmp(&b["area"].as_f64().unwrap_or(0.0)).unwrap()).unwrap();
    let raw: Vec<[f32; 2]> = obj["outer"].as_array().unwrap().iter().map(|p| {
        let a = p.as_array().unwrap();
        [a[0].as_f64().unwrap() as f32 * W as f32 / 1024.0, a[1].as_f64().unwrap() as f32 * W as f32 / 1024.0]
    }).collect();
    let mut alpha = vec![0.0f32; (W * W) as usize];
    for y in 0..W { for x in 0..W {
        if inside(&raw, [x as f32 + 0.5, y as f32 + 0.5]) { alpha[(y * W + x) as usize] = 1.0; }
    }}
    let plane = AlphaPlane { width: W, height: W, alpha, confidence: vec![1.0; (W * W) as usize] };
    let adaptive = ude_matte::adaptive_fit::fit(&raw, 0.5);
    let mut ctrl: Vec<[f32; 2]> = adaptive.segments.iter().map(|s| s[0]).collect();
    if ctrl.len() < 4 { ctrl = resample(&raw, 4); }
    println!("adaptive_segments={} ctrl={}", adaptive.segments.len(), ctrl.len());
    let lambda = 0.0015f32;
    let score = |p: &[[f32; 2]]| catmull_closed(p).coverage_error_soft(&plane, 2) + lambda * curvature(p);
    let mut best = score(&ctrl);
    println!("object={} init_soft={:.6} curvature={:.3}", obj["object_id"].as_str().unwrap_or("?"), best, curvature(&ctrl));
    for _ in 0..6 {
        for i in 0..ctrl.len() {
            for (dx, dy) in [(-0.8f32,0.0f32),(0.8,0.0),(0.0,-0.8),(0.0,0.8)] {
                let old = ctrl[i];
                ctrl[i][0] += dx; ctrl[i][1] += dy;
                let s = score(&ctrl);
                if s < best { best = s; } else { ctrl[i] = old; }
            }
        }
    }
    let path = catmull_closed(&ctrl);
    println!("final_soft={:.6} curvature={:.3} segs={}", path.coverage_error_soft(&plane, 2), curvature(&ctrl), path.segments.len());
    let mut d = String::new();
    for (i, c) in path.segments.iter().enumerate() {
        if i == 0 { d.push_str(&format!("M{:.3},{:.3} ", c.p0[0], c.p0[1])); }
        d.push_str(&format!("C{:.3},{:.3} {:.3},{:.3} {:.3},{:.3} ", c.p1[0], c.p1[1], c.p2[0], c.p2[1], c.p3[0], c.p3[1]));
    }
    d.push('Z');
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 {W} {W}"><image href="{}" x="0" y="0" width="{W}" height="{W}"/><path d="{d}" fill="none" stroke="lime" stroke-width="0.8"/></svg>"#,
        std::path::Path::new(&args[1]).file_name().unwrap().to_string_lossy());
    std::fs::write(&args[3], svg).unwrap();
}
