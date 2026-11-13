//! Two-sided edge fit: classify A/B pixels against the curve, not fit points.

use ude_matte::curve::{CubicBezier, JoinKind, ParametricCurve, PathFunction};
use ude_matte::pen::fit_pen_open;

const W: u32 = 96;
const H: u32 = 96;

fn boundary_y(x: f32) -> f32 { 48.0 + 4.0 * (x / 9.0).sin() }

fn side_error(path: &PathFunction, labels: &[usize], x0: u32, y0: u32, ww: u32, hh: u32) -> f32 {
    let mut poly = Vec::new();
    for s in &path.segments {
        for k in 0..=24 { poly.push(s.eval(k as f32 / 24.0)); }
    }
    let mut wrong = 0usize; let mut total = 0usize;
    for yy in 0..hh { for xx in 0..ww {
        let gx = (x0 + xx) as usize; let gy = (y0 + yy) as usize;
        let label = labels[gy * W as usize + gx];
        if label != 1 && label != 2 { continue; }
        let p = [xx as f32 + 0.5, yy as f32 + 0.5];
        let mut best = f32::MAX; let mut sign = 0.0f32;
        for w in poly.windows(2) {
            let a = w[0]; let b = w[1];
            let dx = b[0] - a[0]; let dy = b[1] - a[1];
            let len2 = (dx * dx + dy * dy).max(1e-6);
            let t = (((p[0]-a[0])*dx + (p[1]-a[1])*dy) / len2).clamp(0.0, 1.0);
            let q = [a[0] + dx*t, a[1] + dy*t];
            let d = ((p[0]-q[0]).powi(2) + (p[1]-q[1]).powi(2)).sqrt();
            if d < best { best = d; sign = (dx*(p[1]-a[1]) - dy*(p[0]-a[0])).signum(); }
        }
        if best > 8.0 { continue; }
        total += 1;
        let expected = if label == 1 { 1.0 } else { -1.0 };
        if sign != expected { wrong += 1; }
    }}
    if total == 0 { 0.0 } else { let e = wrong as f32 / total as f32; eprintln!("total={total} wrong={wrong} err={e}"); e }
}

fn main() {
    let mut labels = vec![0usize; (W*H) as usize];
    for y in 0..H { for x in 0..W {
        labels[(y*W+x) as usize] = if (y as f32) < boundary_y(x as f32 + 0.5) { 1 } else { 2 };
    }}
    let mut points = Vec::new();
    for x in 0..W {
        let mut best = 0u32; let mut bd = f32::MAX;
        for y in 0..H {
            let d = (y as f32 + 0.5 - boundary_y(x as f32 + 0.5)).abs();
            if d < bd { bd = d; best = y; }
        }
        points.push([x as f32 + 0.5, best as f32 + 0.5]);
    }
    let pen = fit_pen_open(&points, 0.6);
    let mut path = PathFunction::from_pen(&pen);
    // Simulate a point fit biased to one side.
    for s in &mut path.segments { s.p0[1] += 5.0; s.p1[1] += 5.0; s.p2[1] += 5.0; s.p3[1] += 5.0; }
    let x0 = 0; let y0 = 30; let ww = W; let hh = 40;
    let before = side_error(&path, &labels, x0, y0, ww, hh);
    let mut best = before;
    for _ in 0..8 {
        for i in 0..path.segments.len() {
            for which in 0..2 {
                for (dx, dy) in [(-0.5f32,0.0f32),(0.5,0.0),(0.0,-0.5),(0.0,0.5)] {
                    let old = if which == 0 { path.segments[i].p1 } else { path.segments[i].p2 };
                    let p = if which == 0 { &mut path.segments[i].p1 } else { &mut path.segments[i].p2 };
                    p[0] += dx; p[1] += dy;
                    let e = side_error(&path, &labels, x0, y0, ww, hh);
                    if e < best { best = e; } else {
                        let p = if which == 0 { &mut path.segments[i].p1 } else { &mut path.segments[i].p2 };
                        *p = old;
                    }
                }
            }
        }
    }
    println!("side_error {:.4} -> {:.4} segments={}", before, best, path.segments.len());
    let mut d = String::new();
    for (i,s) in path.segments.iter().enumerate() {
        if i==0 { d.push_str(&format!("M{:.2},{:.2} ",s.p0[0],s.p0[1])); }
        d.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ",s.p1[0],s.p1[1],s.p2[0],s.p2[1],s.p3[0],s.p3[1]));
    }
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="480" height="480" viewBox="0 0 {W} {H}"><rect width="100%" height="100%" fill="#f2f2f2"/>"##);
    for y in 0..H { for x in 0..W {
        let l = labels[(y*W+x) as usize];
        let c = if l==1 { "#3355cc" } else if l==2 { "#cc5533" } else { "#000000" };
        svg.push_str(&format!("<rect x=\"{x}\" y=\"{y}\" width=\"1\" height=\"1\" fill=\"{c}\"/>"));
    }}
    svg.push_str(&format!("<path d=\"{d}\" fill=\"none\" stroke=\"green\" stroke-width=\"0.8\"/></svg>"));
    std::fs::write("edge-two-sided.svg", svg).unwrap();
}
