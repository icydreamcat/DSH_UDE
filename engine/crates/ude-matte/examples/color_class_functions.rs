//! Colour-class vectorization with function boundaries.
//!
//! One global class per sampled colour; each class mask is contoured and fitted
//! as cubic loops.  Same colour is one class even when disconnected.

use std::collections::HashMap;
use ude_matte::contour::{chain_segments, iso_segments};
use ude_matte::curve::PathFunction;
use ude_matte::pen::fit_pen;
use ude_matte::AlphaPlane;

fn blur(src: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let r = (sigma * 3.0).ceil() as i32;
    let mut kernel = Vec::new(); let mut sum = 0.0f32;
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
    if args.len() < 3 { eprintln!("usage: color_class_functions <image> <out.svg> [colors]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let max_colors: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(256);
    let (w, h) = image.dimensions();
    let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
    for p in image.pixels() { *counts.entry([p[0],p[1],p[2]]).or_default() += 1; }
    let mut palette: Vec<[u8; 3]> = counts.keys().copied().collect();
    palette.sort_by_key(|c| std::cmp::Reverse(counts[c]));
    palette.truncate(max_colors.max(2));
    let mut labels = vec![0usize; (w*h) as usize];
    for (i,p) in image.pixels().enumerate() {
        let c = [p[0],p[1],p[2]];
        let mut best=0usize; let mut bd=u32::MAX;
        for (j,q) in palette.iter().enumerate() {
            let d = (c[0] as i32-q[0] as i32).pow(2) as u32 + (c[1] as i32-q[1] as i32).pow(2) as u32 + (c[2] as i32-q[2] as i32).pow(2) as u32;
            if d<bd { bd=d; best=j; }
        }
        labels[i]=best;
    }
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="black"/>"##);
    let mut total_loops = 0usize; let mut total_segs = 0usize;
    for (ci, color) in palette.iter().enumerate() {
        let mut mask = vec![0.0f32; (w*h) as usize];
        let mut any = false;
        for (i,l) in labels.iter().enumerate() { if *l==ci { mask[i]=1.0; any=true; } }
        if !any { continue; }
        let field = blur(&mask, w as usize, h as usize, 1.4);
        let alpha = AlphaPlane { width: w, height: h, alpha: field, confidence: vec![1.0; (w*h) as usize] };
        let loops = chain_segments(&iso_segments(&alpha, 0.5));
        let mut d = String::new();
        for points in &loops {
            if points.len()<4 { continue; }
            let pen = fit_pen(points, 0.5);
            if pen.nodes.len()<2 { continue; }
            let path = PathFunction::from_pen(&pen).merge_adjacent(0.4);
            if path.segments.is_empty() { continue; }
            total_loops += 1; total_segs += path.segments.len();
            d.push_str(&format!("M{:.2},{:.2} ", path.segments[0].p0[0], path.segments[0].p0[1]));
            for s in &path.segments {
                d.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ", s.p1[0],s.p1[1],s.p2[0],s.p2[1],s.p3[0],s.p3[1]));
            }
            d.push('Z');
        }
        if !d.is_empty() {
            svg.push_str(&format!("<path d=\"{d}\" fill=\"#{:02x}{:02x}{:02x}\" fill-rule=\"evenodd\" stroke=\"none\"/>", color[0],color[1],color[2]));
        }
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2], svg).unwrap();
    println!("classes={} loops={} segments={}", palette.len(), total_loops, total_segs);
}
