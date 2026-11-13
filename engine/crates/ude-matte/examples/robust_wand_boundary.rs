//! Robust refit of a wand contour: fit, reject outlier points, refit.

use ude_matte::contour::{chain_segments, iso_segments};
use ude_matte::curve::{ParametricCurve, PathFunction};
use ude_matte::pen::fit_pen;
use ude_matte::AlphaPlane;

fn dist_to_path(p: [f32; 2], path: &PathFunction) -> f32 {
    let mut best = f32::MAX;
    for s in &path.segments {
        for k in 0..=48 {
            let q = s.eval(k as f32 / 48.0);
            let d = (p[0]-q[0]).powi(2) + (p[1]-q[1]).powi(2);
            if d < best { best = d; }
        }
    }
    best.sqrt()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: robust_wand_boundary <image> <out.svg> [tol]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let tol: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let wand = ude_matte::magic_wand::magic_wand(&image, (0, 0), tol);
    let plane = AlphaPlane { width: image.width(), height: image.height(), alpha: wand.alpha.clone(), confidence: vec![1.0; wand.alpha.len()] };
    let raw = chain_segments(&iso_segments(&plane, 0.5)).into_iter().max_by_key(|p| p.len()).unwrap_or_default();
    if raw.len() < 8 { eprintln!("no boundary"); std::process::exit(1); }
    let mut points = raw.clone();
    let mut kept = points.len();
    let mut path = PathFunction::from_pen(&fit_pen(&points, 0.5)).merge_adjacent(0.4);
    for _ in 0..3 {
        let mut residuals: Vec<f32> = points.iter().map(|p| dist_to_path(*p, &path)).collect();
        residuals.sort_by(|a,b| a.partial_cmp(b).unwrap());
        let median = residuals[residuals.len()/2];
        let threshold = (median * 2.5).max(1.2);
        let filtered: Vec<[f32;2]> = points.iter().zip(residuals.iter()).filter_map(|(p,r)| (*r <= threshold).then_some(*p)).collect();
        if filtered.len() < 8 || filtered.len() == points.len() { break; }
        points = filtered; kept = points.len();
        path = PathFunction::from_pen(&fit_pen(&points, 0.5)).merge_adjacent(0.4);
    }
    let (w,h) = image.dimensions();
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><image href="{}" width="{w}" height="{h}"/>"##,
        std::path::Path::new(&args[1]).file_name().unwrap().to_string_lossy());
    svg.push_str(&format!("<polyline points=\"{}\" fill=\"none\" stroke=\"red\" stroke-width=\"0.9\" opacity=\"0.7\"/>",
        raw.iter().map(|p| format!("{:.2},{:.2}", p[0],p[1])).collect::<Vec<_>>().join(" ")));
    if !path.segments.is_empty() {
        svg.push_str(&format!("<path d=\"M{:.2},{:.2} ", path.segments[0].p0[0], path.segments[0].p0[1]));
        for s in &path.segments {
            svg.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ", s.p1[0],s.p1[1],s.p2[0],s.p2[1],s.p3[0],s.p3[1]));
        }
        svg.push_str("Z\" fill=\"none\" stroke=\"lime\" stroke-width=\"1.5\"/>");
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2], svg).unwrap();
    println!("raw={} kept={} segments={}", raw.len(), kept, path.segments.len());
}
