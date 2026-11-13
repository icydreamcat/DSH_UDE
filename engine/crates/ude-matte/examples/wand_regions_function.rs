//! Two-stage pipeline:
//!   1. collect magic-wand regions once (mask + alpha edge values)
//!   2. fit/merge functions by reading only the collected alpha values
//!
//! The fitting stage never calls magic_wand again.

use image::RgbaImage;
use ude_matte::contour::{chain_segments, iso_segments};
use ude_matte::curve::PathFunction;
use ude_matte::pen::fit_pen;
use ude_matte::AlphaPlane;

struct WandRegion {
    x0: u32,
    y0: u32,
    alpha: Vec<f32>,
    width: u32,
    height: u32,
    color: [u8; 3],
}

fn collect_regions(image: &RgbaImage, tol: f32) -> Vec<WandRegion> {
    let (w, h) = image.dimensions();
    let mut assigned = vec![false; (w * h) as usize];
    let mut regions = Vec::new();
    for idx in 0..(w * h) as usize {
        if assigned[idx] { continue; }
        let x = idx as u32 % w; let y = idx as u32 / w;
        let wand = ude_matte::magic_wand::magic_wand(image, (x, y), tol);
        let mut members = Vec::new();
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
        for (i, a) in wand.alpha.iter().enumerate() {
            if *a > 0.5 {
                members.push(i);
                let px = i as u32 % w; let py = i as u32 / w;
                x0 = x0.min(px); y0 = y0.min(py); x1 = x1.max(px); y1 = y1.max(py);
            }
        }
        if members.is_empty() { assigned[idx] = true; continue; }
        for &i in &members { assigned[i] = true; }
        let mut rs = Vec::new(); let mut gs = Vec::new(); let mut bs = Vec::new();
        for &i in &members {
            let p = image.get_pixel((i as u32) % w, (i as u32) / w);
            rs.push(p[0]); gs.push(p[1]); bs.push(p[2]);
        }
        rs.sort_unstable(); gs.sort_unstable(); bs.sort_unstable();
        let margin = 2u32;
        let lx0 = x0.saturating_sub(margin); let ly0 = y0.saturating_sub(margin);
        let lx1 = (x1 + margin).min(w - 1); let ly1 = (y1 + margin).min(h - 1);
        let lw = lx1 - lx0 + 1; let lh = ly1 - ly0 + 1;
        let mut alpha = vec![0.0f32; (lw * lh) as usize];
        for yy in 0..lh { for xx in 0..lw {
            alpha[(yy * lw + xx) as usize] = wand.alpha[((ly0 + yy) * w + lx0 + xx) as usize];
        }}
        regions.push(WandRegion {
            x0: lx0, y0: ly0, alpha, width: lw, height: lh,
            color: [rs[rs.len()/2], gs[gs.len()/2], bs[bs.len()/2]],
        });
    }
    regions
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: wand_regions_function <image> <out.svg> [tol]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let tol: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(24.0);
    let regions = collect_regions(&image, tol);
    println!("collected_regions={}", regions.len());
    let (w, h) = image.dimensions();
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="black"/>"##);
    let mut loops_total = 0usize; let mut segs_total = 0usize;
    for region in &regions {
        let plane = AlphaPlane { width: region.width, height: region.height, alpha: region.alpha.clone(), confidence: vec![1.0; region.alpha.len()] };
        let loops = chain_segments(&iso_segments(&plane, 0.5));
        let mut d = String::new();
        for points in &loops {
            if points.len() < 4 { continue; }
            let global: Vec<[f32;2]> = points.iter().map(|p| [p[0] + region.x0 as f32, p[1] + region.y0 as f32]).collect();
            let pen = fit_pen(&global, 0.4);
            if pen.nodes.len() < 2 { continue; }
            let path = PathFunction::from_pen(&pen).merge_adjacent(0.3);
            if path.segments.is_empty() { continue; }
            loops_total += 1; segs_total += path.segments.len();
            d.push_str(&format!("M{:.2},{:.2} ", path.segments[0].p0[0], path.segments[0].p0[1]));
            for s in &path.segments {
                d.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ", s.p1[0],s.p1[1],s.p2[0],s.p2[1],s.p3[0],s.p3[1]));
            }
            d.push('Z');
        }
        if !d.is_empty() {
            svg.push_str(&format!("<path d=\"{d}\" fill=\"#{:02x}{:02x}{:02x}\" fill-rule=\"evenodd\" stroke=\"none\"/>", region.color[0],region.color[1],region.color[2]));
        }
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2], svg).unwrap();
    println!("loops={loops_total} segments={segs_total}");
}
