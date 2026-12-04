//! Minimal end-to-end contour extraction for matte validation.
//!
//! alpha -> marching-squares iso-contour -> simplification -> vector boundary.
//! This is intentionally independent from ude-vectorize.

use crate::{AlphaPlane, FitPolicy, VectorBoundary};

#[derive(Debug, Clone, Copy)]
struct Segment {
    a: [f32; 2],
    b: [f32; 2],
}

fn lerp(_a: f32, _b: f32, va: f32, vb: f32, level: f32) -> f32 {
    let d = vb - va;
    if d.abs() < 1e-6 { 0.5 } else { ((level - va) / d).clamp(0.0, 1.0) }
}

/// Marching squares at `level`.  Returns unordered segments in image pixel
/// coordinates (pixel centers at integer coordinates).
pub fn iso_segments(alpha: &AlphaPlane, level: f32) -> Vec<([f32; 2], [f32; 2])> {
    let w = alpha.width as usize;
    let h = alpha.height as usize;
    if w < 2 || h < 2 { return Vec::new(); }
    let at = |x: usize, y: usize| alpha.alpha[y * w + x];
    let mut segments = Vec::new();
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let v0 = at(x, y); let v1 = at(x + 1, y);
            let v2 = at(x + 1, y + 1); let v3 = at(x, y + 1);
            let mut edges = Vec::new();
            // Alpha samples live at pixel centres (x + 0.5, y + 0.5).
            let top = [x as f32 + 0.5 + lerp(0.0, 1.0, v0, v1, level), y as f32 + 0.5];
            let right = [x as f32 + 1.5, y as f32 + 0.5 + lerp(0.0, 1.0, v1, v2, level)];
            let bottom = [x as f32 + 0.5 + lerp(0.0, 1.0, v3, v2, level), y as f32 + 1.5];
            let left = [x as f32 + 0.5, y as f32 + 0.5 + lerp(0.0, 1.0, v0, v3, level)];
            if (v0 >= level) != (v1 >= level) { edges.push(top); }
            if (v1 >= level) != (v2 >= level) { edges.push(right); }
            if (v3 >= level) != (v2 >= level) { edges.push(bottom); }
            if (v0 >= level) != (v3 >= level) { edges.push(left); }
            if edges.len() == 2 {
                segments.push((edges[0], edges[1]));
            } else if edges.len() == 4 {
                // Ambiguous saddle: keep both pairs.  The validation fixtures
                // are smooth, so this only affects rare checkerboard pixels.
                segments.push((edges[0], edges[1]));
                segments.push((edges[2], edges[3]));
            }
        }
    }
    segments
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Chain marching-squares segments into closed loops, tolerating small
/// floating-point endpoint differences.
pub fn chain_segments(segments: &[([f32; 2], [f32; 2])]) -> Vec<Vec<[f32; 2]>> {
    let mut unused = vec![true; segments.len()];
    let mut loops = Vec::new();
    for seed in 0..segments.len() {
        if !unused[seed] { continue; }
        unused[seed] = false;
        let mut loop_points = vec![segments[seed].0, segments[seed].1];
        loop {
            let last = *loop_points.last().unwrap();
            if loop_points.len() > 2 && dist(last, loop_points[0]) < 0.01 {
                loop_points.pop();
                break;
            }
            let next = (0..segments.len()).find(|i| unused[*i]
                && (dist(segments[*i].0, last) < 0.01 || dist(segments[*i].1, last) < 0.01));
            let Some(next) = next else { break; };
            unused[next] = false;
            let (a, b) = segments[next];
            let p = if dist(a, last) < 0.01 { b } else { a };
            loop_points.push(p);
        }
        if loop_points.len() >= 4 { loops.push(loop_points); }
    }
    loops
}

fn rdp(points: &[[f32; 2]], epsilon: f32) -> Vec<[f32; 2]> {
    if points.len() <= 3 { return points.to_vec(); }
    let mut keep = vec![false; points.len()];
    keep[0] = true; keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 { continue; }
        let a = points[start]; let b = points[end];
        let dx = b[0] - a[0]; let dy = b[1] - a[1];
        let denom = (dx * dx + dy * dy).sqrt().max(1e-6);
        let mut best = 0.0; let mut index = start;
        for i in start + 1..end {
            let p = points[i];
            let d = ((dy * p[0] - dx * p[1] + b[0] * a[1] - b[1] * a[0]) / denom).abs();
            if d > best { best = d; index = i; }
        }
        if best > epsilon {
            keep[index] = true;
            stack.push((start, index));
            stack.push((index, end));
        }
    }
    points.iter().enumerate().filter_map(|(i, p)| keep[i].then_some(*p)).collect()
}

/// Full minimal boundary: alpha -> iso segments -> loops -> RDP.
pub fn alpha_to_boundary(alpha: &AlphaPlane, policy: FitPolicy) -> VectorBoundary {
    let segments = iso_segments(alpha, 0.5);
    let loops = chain_segments(&segments);
    let loops = loops.into_iter().map(|points| {
        let simplified = rdp(&points, policy.error_budget_px.max(0.05));
        simplified
    }).filter(|loop_points| loop_points.len() >= 3).collect();
    VectorBoundary { loops, segments: Vec::new(), revision: alpha.width as u64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circle_alpha(size: u32, cx: f32, cy: f32, r: f32) -> AlphaPlane {
        let mut alpha = vec![0.0; (size * size) as usize];
        for y in 0..size {
            for x in 0..size {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                alpha[(y * size + x) as usize] = (1.0 - (d - r)).clamp(0.0, 1.0);
            }
        }
        AlphaPlane { width: size, height: size, alpha, confidence: vec![1.0; (size * size) as usize] }
    }

    #[test]
    fn circle_contour_is_closed_and_near_radius() {
        let alpha = circle_alpha(64, 32.0, 32.0, 20.0);
        let boundary = alpha_to_boundary(&alpha, FitPolicy::default());
        assert!(!boundary.loops.is_empty());
        let points = &boundary.loops[0];
        let mean_r = points.iter().map(|p| ((p[0] - 32.0).powi(2) + (p[1] - 32.0).powi(2)).sqrt()).sum::<f32>() / points.len() as f32;
        assert!((mean_r - 20.0).abs() < 1.5, "mean radius {mean_r}");
    }

    #[test]
    fn flat_alpha_has_no_boundary() {
        let alpha = AlphaPlane { width: 8, height: 8, alpha: vec![1.0; 64], confidence: vec![1.0; 64] };
        assert!(alpha_to_boundary(&alpha, FitPolicy::default()).loops.is_empty());
    }
}
