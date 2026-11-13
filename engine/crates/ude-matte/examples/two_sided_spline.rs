//! Two-sided fit with a smooth closed spline: N control points + curvature
//! regularizer, optimized against coverage(A)+coverage(B).

use ude_matte::boundary::build_boundary_graph;
use ude_matte::curve::{CubicBezier, JoinKind, PathFunction};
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

fn resample(points: &[[f32; 2]], n: usize) -> Vec<[f32; 2]> {
    let mut cum = vec![0.0f32];
    for i in 1..points.len() { cum.push(cum[i-1] + ((points[i][0]-points[i-1][0]).powi(2) + (points[i][1]-points[i-1][1]).powi(2)).sqrt()); }
    let total = *cum.last().unwrap_or(&1.0);
    (0..n).map(|i| {
        let target = total * i as f32 / n as f32;
        let mut k = 1;
        while k < cum.len() && cum[k] < target { k += 1; }
        let a = points[(k-1).min(points.len()-1)]; let b = points[k.min(points.len()-1)];
        let seg = (cum[k.min(cum.len()-1)] - cum[k-1]).max(1e-6);
        let t = ((target - cum[k-1]) / seg).clamp(0.0,1.0);
        [a[0] + (b[0]-a[0])*t, a[1] + (b[1]-a[1])*t]
    }).collect()
}

fn catmull_closed(points: &[[f32; 2]]) -> PathFunction {
    let n = points.len();
    let mut segments = Vec::with_capacity(n);
    for i in 0..n {
        let p0 = points[i]; let p3 = points[(i+1)%n];
        let prev = points[(i+n-1)%n]; let next = points[(i+2)%n];
        let c1 = [p0[0] + (p3[0]-prev[0])/6.0, p0[1] + (p3[1]-prev[1])/6.0];
        let c2 = [p3[0] - (next[0]-p0[0])/6.0, p3[1] - (next[1]-p0[1])/6.0];
        segments.push(CubicBezier { p0, p1: c1, p2: c2, p3 });
    }
    PathFunction { segments, joins: vec![JoinKind::Smooth; n], closed: true }
}

fn curvature(points: &[[f32; 2]]) -> f32 {
    let n = points.len();
    let mut sum = 0.0f32;
    for i in 0..n {
        let a = points[(i+n-1)%n]; let b = points[i]; let c = points[(i+1)%n];
        sum += ((c[0]-2.0*b[0]+a[0]).powi(2) + (c[1]-2.0*b[1]+a[1]).powi(2)).sqrt();
    }
    sum / n as f32
}

fn score(points: &[[f32; 2]], alpha: &AlphaPlane, lambda: f32) -> f32 {
    let path = catmull_closed(points);
    path.coverage_error_soft(alpha, 2) + lambda * curvature(points)
}

fn main() {
    let alpha = circle_alpha(20.0);
    let graph = build_boundary_graph(&alpha, FitPolicy::default());
    let raw = graph.loop_points(0);
    let mut ctrl = resample(&raw, 10);
    let lambda = 0.002f32;
    let mut best = score(&ctrl, &alpha, lambda);
    println!("init soft={:.6} curvature={:.3}", best, curvature(&ctrl));
    for _ in 0..6 {
        for i in 0..ctrl.len() {
            for (dx, dy) in [(-0.8f32,0.0f32),(0.8,0.0),(0.0,-0.8),(0.0,0.8),(-0.4,-0.4),(0.4,0.4)] {
                let old = ctrl[i];
                ctrl[i][0] += dx; ctrl[i][1] += dy;
                let s = score(&ctrl, &alpha, lambda);
                if s < best { best = s; } else { ctrl[i] = old; }
            }
        }
    }
    let path = catmull_closed(&ctrl);
    println!("final soft={:.6} curvature={:.3} segs={}", path.coverage_error_soft(&alpha, 2), curvature(&ctrl), path.segments.len());
    let mut d = String::new();
    for (i,c) in path.segments.iter().enumerate() {
        if i==0 { d.push_str(&format!("M{:.2},{:.2} ",c.p0[0],c.p0[1])); }
        d.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ",c.p1[0],c.p1[1],c.p2[0],c.p2[1],c.p3[0],c.p3[1]));
    }
    d.push('Z');
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 {W} {W}"><rect width="100%" height="100%" fill="black"/><path d="{d}" fill="none" stroke="lime" stroke-width="0.4"/></svg>"#);
    std::fs::write("two-sided-spline.svg", svg).unwrap();
}
