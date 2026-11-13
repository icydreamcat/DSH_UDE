//! Wand boundary coordinates -> robust smooth cubic.
//!
//! Red: raw wand contour points.  Green: smoothed function through them.

use ude_matte::contour::{chain_segments, iso_segments};
use ude_matte::curve::PathFunction;
use ude_matte::pen::fit_pen;
use ude_matte::AlphaPlane;

fn smooth_closed(points: &[[f32; 2]], sigma: f32) -> Vec<[f32; 2]> {
    let n = points.len();
    if n < 8 { return points.to_vec(); }
    let r = (sigma * 3.0).ceil() as isize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let mut sx = 0.0f32; let mut sy = 0.0f32; let mut sw = 0.0f32;
        for d in -r..=r {
            let w = (-(d * d) as f32 / (2.0 * sigma * sigma)).exp();
            let j = ((i as isize + d).rem_euclid(n as isize)) as usize;
            sx += points[j][0] * w; sy += points[j][1] * w; sw += w;
        }
        out.push([sx / sw, sy / sw]);
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: smooth_wand_boundary <image> <out.svg> [tol] [sigma]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let tol: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let sigma: f32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(3.0);
    let wand = ude_matte::magic_wand::magic_wand(&image, (0, 0), tol);
    let plane = AlphaPlane { width: image.width(), height: image.height(), alpha: wand.alpha.clone(), confidence: vec![1.0; wand.alpha.len()] };
    let loops = chain_segments(&iso_segments(&plane, 0.5));
    let raw = loops.into_iter().max_by_key(|p| p.len()).unwrap_or_default();
    if raw.len() < 8 { eprintln!("no boundary"); std::process::exit(1); }
    let smoothed = smooth_closed(&raw, sigma);
    let pen = fit_pen(&smoothed, 0.5);
    let path = PathFunction::from_pen(&pen).merge_adjacent(0.4);
    let (w, h) = image.dimensions();
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><image href="{}" width="{w}" height="{h}"/>"##,
        std::path::Path::new(&args[1]).file_name().unwrap().to_string_lossy());
    svg.push_str(&format!("<polyline points=\"{}\" fill=\"none\" stroke=\"red\" stroke-width=\"1.2\"/>",
        raw.iter().map(|p| format!("{:.2},{:.2}", p[0], p[1])).collect::<Vec<_>>().join(" ")));
    if !path.segments.is_empty() {
        svg.push_str(&format!("<path d=\"M{:.2},{:.2} ", path.segments[0].p0[0], path.segments[0].p0[1]));
        for s in &path.segments {
            svg.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ", s.p1[0],s.p1[1],s.p2[0],s.p2[1],s.p3[0],s.p3[1]));
        }
        svg.push_str("Z\" fill=\"none\" stroke=\"lime\" stroke-width=\"1.6\"/>");
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2], svg).unwrap();
    println!("raw_points={} smoothed_points={} segments={}", raw.len(), smoothed.len(), path.segments.len());
}
