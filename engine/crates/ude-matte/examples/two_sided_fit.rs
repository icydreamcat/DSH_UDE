//! Two-sided coverage fit: both inside and outside pixels constrain the curve.
//!
//! Point fitting uses only boundary samples.  This experiment optimizes cubic
//! control points against coverage(A)+coverage(B), so a one-sided bulge is
//! penalized by the other side.

use ude_matte::boundary::build_boundary_graph;
use ude_matte::curve::PathFunction;
use ude_matte::pen::fit_pen;
use ude_matte::{AlphaPlane, FitPolicy};

const W: u32 = 64;

fn circle_alpha(radius: f32) -> AlphaPlane {
    let mut alpha = vec![0.0; (W * W) as usize];
    for y in 0..W { for x in 0..W {
        let d = ((x as f32 + 0.5 - 32.0).powi(2) + (y as f32 + 0.5 - 32.0).powi(2)).sqrt();
        alpha[(y * W + x) as usize] = if d <= radius { 1.0 } else { 0.0 };
    }}
    AlphaPlane { width: W, height: W, alpha, confidence: vec![1.0; (W * W) as usize] }
}

fn optimize(path: &mut PathFunction, alpha: &AlphaPlane) {
    let mut best = path.coverage_error_soft(alpha, 2);
    for _ in 0..4 {
        for seg in 0..path.segments.len() {
            for which in 0..2 {
                for (dx, dy) in [(-0.6f32,0.0f32),(0.6,0.0),(0.0,-0.6),(0.0,0.6)] {
                    let old = if which == 0 { path.segments[seg].p1 } else { path.segments[seg].p2 };
                    let p = if which == 0 { &mut path.segments[seg].p1 } else { &mut path.segments[seg].p2 };
                    p[0] += dx; p[1] += dy;
                    let e = path.coverage_error_soft(alpha, 2);
                    if e < best { best = e; } else {
                        let p = if which == 0 { &mut path.segments[seg].p1 } else { &mut path.segments[seg].p2 };
                        *p = old;
                    }
                }
            }
        }
        path.enforce_g1();
    }
    println!("optimized soft2={best:.6}");
}

fn svg(path: &PathFunction, out: &str, color: &str) {
    let mut d = String::new();
    for (i, c) in path.segments.iter().enumerate() {
        if i == 0 { d.push_str(&format!("M{:.3},{:.3} ", c.p0[0], c.p0[1])); }
        d.push_str(&format!("C{:.3},{:.3} {:.3},{:.3} {:.3},{:.3} ", c.p1[0], c.p1[1], c.p2[0], c.p2[1], c.p3[0], c.p3[1]));
    }
    d.push('Z');
    let s = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 {W} {W}"><rect width="100%" height="100%" fill="black"/><path d="{d}" fill="none" stroke="{color}" stroke-width="0.4"/></svg>"#);
    std::fs::write(out, s).unwrap();
}

fn main() {
    let alpha = circle_alpha(20.0);
    let graph = build_boundary_graph(&alpha, FitPolicy::default());
    let points = graph.loop_points(0);
    let pen = fit_pen(&points, 0.5);
    let mut path = PathFunction::from_pen(&pen);
    println!("segments={} point_soft2={:.6}", path.segments.len(), path.coverage_error_soft(&alpha, 2));
    svg(&path, "two-sided-before.svg", "red");
    optimize(&mut path, &alpha);
    println!("segments={} final_soft2={:.6}", path.segments.len(), path.coverage_error_soft(&alpha, 2));
    svg(&path, "two-sided-after.svg", "#00ff66");
}
