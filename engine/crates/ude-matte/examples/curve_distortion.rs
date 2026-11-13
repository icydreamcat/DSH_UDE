//! Curved boundary + distortion -> magic wand -> cubic fit.
//!
//! Ground truth: y = 256 + 30 sin(x/50).  The mask adds high-frequency
//! wiggle, pixel jitter and speckles.  Raw transition points vs fitted curve
//! are both measured against the ground truth.

use image::{Rgba, RgbaImage};
use ude_matte::curve::{ParametricCurve, PathFunction};
use ude_matte::pen::fit_pen_open;

const W: u32 = 512;
const H: u32 = 512;

fn base_y(x: f32) -> f32 { 256.0 + 30.0 * (x / 50.0).sin() }
fn mask_y(x: f32) -> f32 { base_y(x) + 4.0 * (x / 3.0).sin() + 1.5 * (x / 1.7).cos() }

fn main() {
    let mut img = RgbaImage::new(W, H);
    let a = Rgba([60, 120, 200, 255]);
    let b = Rgba([230, 180, 80, 255]);
    let mut seed = 12345u32;
    let mut rnd = || { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); (seed >> 8) as f32 / 16777216.0 };
    for y in 0..H { for x in 0..W {
        let fy = mask_y(x as f32 + 0.5) + (rnd() - 0.5) * 2.4;
        *img.get_pixel_mut(x, y) = if (y as f32) < fy { a } else { b };
    }}
    // speckles near the boundary
    for _ in 0..1200 {
        let x = (rnd() * W as f32) as u32;
        let y = (mask_y(x as f32) + (rnd() - 0.5) * 10.0).clamp(1.0, H as f32 - 2.0) as u32;
        *img.get_pixel_mut(x.min(W-1), y) = if rnd() > 0.5 { a } else { b };
    }
    let wand = ude_matte::magic_wand::magic_wand(&img, (5, 5), 18.0);
    let mut raw = Vec::new();
    for x in 0..W {
        let mut last = None;
        for y in 0..H { if wand.alpha[(y*W+x) as usize] > 0.5 { last = Some(y); } }
        if let Some(y) = last { raw.push([x as f32 + 0.5, y as f32 + 0.5]); }
    }
    let pen = fit_pen_open(&raw, 0.6);
    let path = PathFunction::from_pen(&pen).merge_adjacent(0.35);
    let mut fit = vec![[0.0f32; 2]; W as usize];
    for x in 0..W {
        let mut best = f32::MAX; let mut y = 0.0;
        for s in &path.segments {
            for k in 0..=64 {
                let p = s.eval(k as f32 / 64.0);
                let d = (p[0] - (x as f32 + 0.5)).abs();
                if d < best { best = d; y = p[1]; }
            }
        }
        fit[x as usize] = [x as f32 + 0.5, y];
    }
    let mut raw_err = 0.0f32; let mut fit_err = 0.0f32; let mut n = 0.0f32;
    for p in &raw { raw_err += (p[1] - base_y(p[0])).abs(); n += 1.0; }
    for p in &fit { fit_err += (p[1] - base_y(p[0])).abs(); }
    raw_err /= n.max(1.0); fit_err /= n.max(1.0);
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 {W} {H}"><image href="curve-distortion.png" width="{W}" height="{H}"/>"##);
    svg.push_str("<polyline points=\"");
    for x in 0..W { svg.push_str(&format!("{:.1},{:.1} ", x as f32 + 0.5, base_y(x as f32 + 0.5))); }
    svg.push_str("\" fill=\"none\" stroke=\"cyan\" stroke-width=\"1.2\"/>");
    svg.push_str("<polyline points=\"");
    for p in &raw { svg.push_str(&format!("{:.1},{:.1} ", p[0], p[1])); }
    svg.push_str("\" fill=\"none\" stroke=\"red\" stroke-width=\"0.7\" opacity=\"0.7\"/>");
    svg.push_str("<polyline points=\"");
    for p in &fit { svg.push_str(&format!("{:.1},{:.1} ", p[0], p[1])); }
    svg.push_str("\" fill=\"none\" stroke=\"lime\" stroke-width=\"1.4\"/>");
    svg.push_str("</svg>");
    img.save("curve-distortion.png").unwrap();
    std::fs::write("curve-distortion.svg", svg).unwrap();
    println!("raw_err={:.3} fit_err={:.3} raw_points={} segments={}", raw_err, fit_err, raw.len(), path.segments.len());
}
