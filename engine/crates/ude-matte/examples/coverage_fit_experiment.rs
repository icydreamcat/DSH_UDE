//! Coverage cross-validation experiment.
//!
//! Compare boundary candidates on the two-sided data term:
//! sum over all pixels of |area_covered(pixel) - alpha(pixel)|, not point
//! distance to one contour.  Small fixture first; no parameter sweep.

use ude_matte::boundary::build_boundary_graph;
use ude_matte::boundary_denoise::{denoise_boundary, BoundaryDenoiseOptions};
use ude_matte::curve::PathFunction;
use ude_matte::pen::{fit_pen, fit_pen_cornered, fit_pen_tube};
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

fn main() {
    let alpha = circle_alpha(20.0);
    let graph = build_boundary_graph(&alpha, FitPolicy::default());
    let points = graph.loop_points(0);
    println!("points={} loops={}", points.len(), graph.loops.len());

    let point_fit = PathFunction::from_pen(&fit_pen(&points, 0.6));
    let tube_fit = PathFunction::from_pen(&fit_pen_tube(&points, 0.6, 0.6));
    let regular = denoise_boundary(&points, BoundaryDenoiseOptions { sigma: 2.0, ..Default::default() });
    let smooth_fit = PathFunction::from_pen(&fit_pen_cornered(&regular.points, &regular.corners, 0.6));

    let mut best = (f32::MAX, 1.0f32, 0.0f32, 0.0f32);
    for si in 0..=8 {
        let scale = 0.98 + si as f32 * 0.005;
        for xi in -3..=3 {
            let dx = xi as f32 * 0.2;
            for yi in -3..=3 {
                let dy = yi as f32 * 0.2;
                let mut candidate = point_fit.clone();
                for c in &mut candidate.segments {
                    for p in [&mut c.p0, &mut c.p1, &mut c.p2, &mut c.p3] {
                        p[0] = 32.0 + scale * (p[0] - 32.0) + dx;
                        p[1] = 32.0 + scale * (p[1] - 32.0) + dy;
                    }
                }
                let e = candidate.coverage_error_soft(&alpha, 4);
                if e < best.0 { best = (e, scale, dx, dy); }
            }
        }
    }
    let (best_e, scale, dx, dy) = best;
    let mut optimized = point_fit.clone();
    for c in &mut optimized.segments {
        for p in [&mut c.p0, &mut c.p1, &mut c.p2, &mut c.p3] {
            p[0] = 32.0 + scale * (p[0] - 32.0) + dx;
            p[1] = 32.0 + scale * (p[1] - 32.0) + dy;
        }
    }
    println!("coverage-affine scale={scale:.3} dx={dx:.2} dy={dy:.2} soft4={best_e:.5}");

    for (name, path) in [("point", &point_fit), ("tube", &tube_fit), ("smooth", &smooth_fit), ("coverage", &optimized)] {
        let hard = path.coverage_error(&alpha);
        let soft1 = path.coverage_error_soft(&alpha, 1);
        let soft4 = path.coverage_error_soft(&alpha, 4);
        println!("{name:<7} segs={:<3} hard_center={:.5} soft1={:.5} soft4={:.5}", path.segments.len(), hard, soft1, soft4);
        let mut d = String::new();
        for (i, c) in path.segments.iter().enumerate() {
            if i == 0 { d.push_str(&format!("M{:.3},{:.3} ", c.p0[0], c.p0[1])); }
            d.push_str(&format!("C{:.3},{:.3} {:.3},{:.3} {:.3},{:.3} ", c.p1[0], c.p1[1], c.p2[0], c.p2[1], c.p3[0], c.p3[1]));
        }
        d.push('Z');
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 {W} {W}"><rect width="100%" height="100%" fill="black"/><path d="{d}" fill="none" stroke="red" stroke-width="0.35"/></svg>"#);
        std::fs::write(format!("coverage-{name}.svg"), svg).unwrap();
    }
}
