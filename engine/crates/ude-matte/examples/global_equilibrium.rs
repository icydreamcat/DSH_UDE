//! Global interface: clean labels -> boundary field -> smoothed iso-contour.
//!
//! One field produces every boundary, so adjacent faces share the same curve
//! instead of fitting each edge independently.

use std::collections::HashMap;
use ude_matte::contour::{chain_segments, iso_segments};
use ude_matte::curve::PathFunction;
use ude_matte::pen::fit_pen;
use ude_matte::AlphaPlane;

fn blur(src: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let r = (sigma * 3.0).ceil() as i32;
    let mut kernel = Vec::new();
    let mut sum = 0.0f32;
    for i in -r..=r {
        let v = (-(i * i) as f32 / (2.0 * sigma * sigma)).exp();
        kernel.push(v); sum += v;
    }
    for v in &mut kernel { *v /= sum; }
    let mut tmp = vec![0.0f32; w * h];
    for y in 0..h { for x in 0..w {
        let mut a = 0.0;
        for (k, v) in kernel.iter().enumerate() {
            let xx = (x as i32 + k as i32 - r).clamp(0, w as i32 - 1) as usize;
            a += src[y * w + xx] * v;
        }
        tmp[y * w + x] = a;
    }}
    let mut out = vec![0.0f32; w * h];
    for y in 0..h { for x in 0..w {
        let mut a = 0.0;
        for (k, v) in kernel.iter().enumerate() {
            let yy = (y as i32 + k as i32 - r).clamp(0, h as i32 - 1) as usize;
            a += tmp[yy * w + x] * v;
        }
        out[y * w + x] = a;
    }}
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: global_equilibrium <clean.png> <out.svg> [sigma]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let sigma: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1.6);
    let (w, h) = image.dimensions();
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut index: HashMap<[u8; 3], usize> = HashMap::new();
    let mut labels = vec![0usize; (w * h) as usize];
    for (i, p) in image.pixels().enumerate() {
        let c = [p[0], p[1], p[2]];
        let id = *index.entry(c).or_insert_with(|| { palette.push(c); palette.len() - 1 });
        labels[i] = id;
    }
    let mut boundary = vec![0.0f32; (w * h) as usize];
    for y in 0..h as usize { for x in 0..w as usize {
        let l = labels[y * w as usize + x];
        let mut edge = false;
        if x > 0 && labels[y * w as usize + x - 1] != l { edge = true; }
        if x + 1 < w as usize && labels[y * w as usize + x + 1] != l { edge = true; }
        if y > 0 && labels[(y - 1) * w as usize + x] != l { edge = true; }
        if y + 1 < h as usize && labels[(y + 1) * w as usize + x] != l { edge = true; }
        if edge { boundary[y * w as usize + x] = 1.0; }
    }}
    let field = blur(&boundary, w as usize, h as usize, sigma);
    let alpha = AlphaPlane { width: w, height: h, alpha: field, confidence: vec![1.0; (w * h) as usize] };
    let segs = iso_segments(&alpha, 0.5);
    let loops = chain_segments(&segs);
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><image href="{}" width="{w}" height="{h}"/>"##,
        std::path::Path::new(&args[1]).file_name().unwrap().to_string_lossy());
    let mut total = 0usize;
    for points in &loops {
        if points.len() < 4 { continue; }
        let pen = fit_pen(points, 0.4);
        if pen.nodes.len() < 2 { continue; }
        let path = PathFunction::from_pen(&pen).merge_adjacent(0.3);
        total += path.segments.len();
        svg.push_str(&format!("<path d=\"M{:.2},{:.2} ", path.segments[0].p0[0], path.segments[0].p0[1]));
        for s in &path.segments {
            svg.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ", s.p1[0], s.p1[1], s.p2[0], s.p2[1], s.p3[0], s.p3[1]));
        }
        svg.push_str("Z\" fill=\"none\" stroke=\"lime\" stroke-width=\"0.8\"/>");
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2], svg).unwrap();
    println!("loops={} segments={} sigma={sigma}", loops.len(), total);
}
