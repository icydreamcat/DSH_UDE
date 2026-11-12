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

    for (name, path) in [("point", &point_fit), ("tube", &tube_fit), ("smooth", &smooth_fit)] {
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
