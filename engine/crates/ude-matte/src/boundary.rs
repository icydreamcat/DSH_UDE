//! Shared boundary graph: the minimal structural loop.
//!
//! A segment is fitted/stored once.  Each loop only stores segment references,
//! so adjacent loops share the exact same geometry instead of re-tracing it.

use crate::contour::iso_segments;
use crate::curve::{CubicBezier, JoinKind, ParametricCurve, PathFunction};
use crate::{AlphaPlane, FitPolicy};

#[derive(Debug, Clone)]
pub struct SharedSegment {
    pub id: usize,
    /// Point cache for preview/debug.  Canonical geometry is `curve`.
    pub points: Vec<[f32; 2]>,
    pub curve: CubicBezier,
    pub confidence: f32,
    pub left: u32,
    pub right: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct SegmentRef {
    pub segment: usize,
    pub forward: bool,
}

#[derive(Debug, Clone, Default)]
pub struct BoundaryLoop {
    pub segments: Vec<SegmentRef>,
    /// False when the chain ends at the image border.
    pub closed: bool,
}

#[derive(Debug, Clone, Default)]
pub struct BoundaryGraph {
    pub segments: Vec<SharedSegment>,
    pub loops: Vec<BoundaryLoop>,
    /// Iso segments not used by any accepted loop (fragments/noise).
    pub dropped_segments: usize,
    pub revision: u64,
}

impl BoundaryGraph {
    pub fn loop_points(&self, loop_index: usize) -> Vec<[f32; 2]> {
        let Some(loop_ref) = self.loops.get(loop_index) else { return Vec::new(); };
        let mut points = Vec::new();
        for reference in &loop_ref.segments {
            let Some(segment) = self.segments.get(reference.segment) else { continue; };
            let ordered: Vec<[f32; 2]> = if reference.forward {
                segment.points.clone()
            } else {
                segment.points.iter().rev().copied().collect()
            };
            for p in ordered {
                if points.last() != Some(&p) { points.push(p); }
            }
        }
        if points.len() > 1 && points.first() == points.last() { points.pop(); }
        points
    }

    pub fn all_points(&self) -> Vec<Vec<[f32; 2]>> {
        (0..self.loops.len()).map(|i| self.loop_points(i)).collect()
    }

    /// Assemble a loop from shared curve segments; the point cache is not used.
    pub fn path_function(&self, loop_index: usize) -> Option<PathFunction> {
        let loop_ref = self.loops.get(loop_index)?;
        let mut segments = Vec::with_capacity(loop_ref.segments.len());
        for reference in &loop_ref.segments {
            let segment = self.segments.get(reference.segment)?;
            segments.push(if reference.forward {
                segment.curve
            } else {
                CubicBezier { p0: segment.curve.p3, p1: segment.curve.p2, p2: segment.curve.p1, p3: segment.curve.p0 }
            });
        }
        let joins = (0..segments.len()).map(|i| {
            let prev = if i == 0 { segments.len() - 1 } else { i - 1 };
            let ta = segments[prev].derivative(1.0);
            let tb = segments[i].derivative(0.0);
            let la = (ta[0]*ta[0]+ta[1]*ta[1]).sqrt().max(1e-6);
            let lb = (tb[0]*tb[0]+tb[1]*tb[1]).sqrt().max(1e-6);
            let cos = ((ta[0]*tb[0]+ta[1]*tb[1])/(la*lb)).clamp(-1.0,1.0);
            if cos < 0.85 { JoinKind::Corner } else { JoinKind::Smooth }
        }).collect();
        let mut function = PathFunction { segments, joins, closed: loop_ref.closed };
        function.enforce_g1();
        Some(function)
    }
}

fn close(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01
}

fn orientation(alpha: &AlphaPlane, a: [f32; 2], b: [f32; 2]) -> (u32, u32) {
    let dx = b[0] - a[0]; let dy = b[1] - a[1];
    let len = (dx * dx + dy * dy).sqrt().max(0.001);
    let n = [-dy / len, dx / len];
    let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    let sample = |p: [f32; 2]| {
        let x = p[0].round().clamp(0.0, alpha.width as f32 - 1.0) as usize;
        let y = p[1].round().clamp(0.0, alpha.height as f32 - 1.0) as usize;
        alpha.alpha[y * alpha.width as usize + x]
    };
    let left = sample([mid[0] - n[0] * 0.6, mid[1] - n[1] * 0.6]);
    let right = sample([mid[0] + n[0] * 0.6, mid[1] + n[1] * 0.6]);
    if left >= right { (1, 0) } else { (0, 1) }
}

/// Build a shared segment graph from alpha at 0.5.  Each iso segment is stored
/// once; loops reference it forward or backward.
pub fn build_boundary_graph(alpha: &AlphaPlane, _policy: FitPolicy) -> BoundaryGraph {
    let raw = iso_segments(alpha, 0.5);
    let mut segments = Vec::with_capacity(raw.len());
    for (a, b) in raw {
        let confidence = {
            let at = |p: [f32; 2]| {
                let x = p[0].round().clamp(0.0, alpha.width as f32 - 1.0) as usize;
                let y = p[1].round().clamp(0.0, alpha.height as f32 - 1.0) as usize;
                alpha.confidence[y * alpha.width as usize + x]
            };
            at(a).min(at(b))
        };
        let (left, right) = orientation(alpha, a, b);
        let curve = CubicBezier {
            p0: a,
            p1: [a[0] + (b[0] - a[0]) / 3.0, a[1] + (b[1] - a[1]) / 3.0],
            p2: [a[0] + (b[0] - a[0]) * 2.0 / 3.0, a[1] + (b[1] - a[1]) * 2.0 / 3.0],
            p3: b,
        };
        segments.push(SharedSegment {
            id: segments.len(),
            points: vec![a, b],
            curve,
            confidence,
            left,
            right,
        });
    }
    let mut unused = vec![true; segments.len()];
    let mut loops = Vec::new();
    for seed in 0..segments.len() {
        if !unused[seed] { continue; }
        unused[seed] = false;
        let mut refs = vec![SegmentRef { segment: seed, forward: true }];
        let start = segments[seed].points[0];
        let mut end = segments[seed].points[1];
        let mut prev = start;
        loop {
            if refs.len() > 2 && close(end, start) { break; }
            let incoming = [end[0] - prev[0], end[1] - prev[1]];
            let incoming_len = (incoming[0] * incoming[0] + incoming[1] * incoming[1]).sqrt().max(1e-6);
            let next = (0..segments.len()).filter(|i| unused[*i]
                && (close(segments[*i].points[0], end) || close(segments[*i].points[1], end)))
                .min_by(|a, b| {
                    let cost = |i: usize| {
                        let forward = close(segments[i].points[0], end);
                        let other = if forward { segments[i].points[1] } else { segments[i].points[0] };
                        let out = [other[0] - end[0], other[1] - end[1]];
                        let out_len = (out[0] * out[0] + out[1] * out[1]).sqrt().max(1e-6);
                        let dot = ((incoming[0] * out[0] + incoming[1] * out[1]) / (incoming_len * out_len)).clamp(-1.0, 1.0);
                        let turn = dot.acos() / std::f32::consts::PI;
                        turn + (1.0 - segments[i].confidence) * 0.5
                    };
                    cost(*a).partial_cmp(&cost(*b)).unwrap_or(std::cmp::Ordering::Equal)
                });
            let Some(next) = next else { break; };
            let _prev_point = end;
            unused[next] = false;
            let forward = close(segments[next].points[0], end);
            prev = end;
            end = if forward { segments[next].points[1] } else { segments[next].points[0] };
            refs.push(SegmentRef { segment: next, forward });
        }
        if refs.len() >= 2 {
            loops.push(BoundaryLoop { segments: refs, closed: close(end, start) });
        }
    }
    let used: std::collections::HashSet<usize> = loops.iter()
        .flat_map(|l| l.segments.iter().map(|r| r.segment))
        .collect();
    let dropped_segments = segments.len().saturating_sub(used.len());
    BoundaryGraph { segments, loops, dropped_segments, revision: alpha.width as u64 }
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
    fn circle_is_one_shared_loop() {
        let alpha = circle_alpha(64, 32.0, 32.0, 20.0);
        let graph = build_boundary_graph(&alpha, FitPolicy::default());
        assert_eq!(graph.loops.len(), 1);
        assert!(!graph.segments.is_empty());
        let points = graph.loop_points(0);
        let mean_r = points.iter().map(|p| ((p[0] - 32.0).powi(2) + (p[1] - 32.0).powi(2)).sqrt()).sum::<f32>() / points.len() as f32;
        assert!((mean_r - 20.0).abs() < 1.5, "mean radius {mean_r}");
        let ids: std::collections::HashSet<_> = graph.loops[0].segments.iter().map(|r| r.segment).collect();
        assert_eq!(ids.len(), graph.loops[0].segments.len(), "a shared segment must not repeat in one loop");
        assert_eq!(graph.dropped_segments, 0);
    }

    fn from_alpha(size: u32, f: impl Fn(f32, f32) -> f32) -> AlphaPlane {
        let mut alpha = vec![0.0; (size * size) as usize];
        for y in 0..size { for x in 0..size { alpha[(y * size + x) as usize] = f(x as f32, y as f32); } }
        AlphaPlane { width: size, height: size, alpha, confidence: vec![1.0; (size * size) as usize] }
    }

    #[test]
    fn annulus_has_two_loops_without_dropped_segments() {
        let alpha = from_alpha(96, |x, y| {
            let d = ((x - 48.0).powi(2) + (y - 48.0).powi(2)).sqrt();
            if (22.0..34.0).contains(&d) { 1.0 } else { 0.0 }
        });
        let graph = build_boundary_graph(&alpha, FitPolicy::default());
        assert_eq!(graph.loops.len(), 2, "annulus must have outer + inner loop");
        assert_eq!(graph.dropped_segments, 0, "clean fixture must not drop segments");
    }

    #[test]
    fn thin_shape_keeps_its_loop() {
        let alpha = from_alpha(64, |x, y| {
            if (28.0..36.0).contains(&x) && (8.0..56.0).contains(&y) { 1.0 } else { 0.0 }
        });
        let graph = build_boundary_graph(&alpha, FitPolicy::default());
        assert_eq!(graph.loops.len(), 1);
        assert_eq!(graph.dropped_segments, 0);
        let points = graph.loop_points(0);
        let min_x = points.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
        let max_x = points.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        assert!((max_x - min_x - 8.0).abs() < 1.2, "width {}", max_x - min_x);
    }

    #[test]
    fn concave_c_shape_stays_one_loop() {
        let alpha = from_alpha(96, |x, y| {
            let outer = (20.0..76.0).contains(&x) && (20.0..76.0).contains(&y);
            let notch = (52.0..76.0).contains(&x) && (36.0..60.0).contains(&y);
            if outer && !notch { 1.0 } else { 0.0 }
        });
        let graph = build_boundary_graph(&alpha, FitPolicy::default());
        assert_eq!(graph.loops.len(), 1, "C-shape is one concave loop");
        assert_eq!(graph.dropped_segments, 0);
    }

    #[test]
    fn loop_assembles_curve_path() {
        let alpha = circle_alpha(64, 32.0, 32.0, 20.0);
        let graph = build_boundary_graph(&alpha, FitPolicy::default());
        let path = graph.path_function(0).expect("path");
        assert_eq!(path.segments.len(), graph.loops[0].segments.len());
        assert!(path.closed);
        let start = path.segments[0].p0;
        let end = path.segments[path.segments.len() - 1].p3;
        assert!(close(start, end));
    }

    #[test]
    fn reverse_reference_keeps_loop_closed() {
        let alpha = circle_alpha(64, 32.0, 32.0, 20.0);
        let graph = build_boundary_graph(&alpha, FitPolicy::default());
        let refs = &graph.loops[0].segments;
        let first = &graph.segments[refs[0].segment];
        let last = &graph.segments[refs[refs.len() - 1].segment];
        let start = if refs[0].forward { first.points[0] } else { first.points[1] };
        let end = if refs[refs.len() - 1].forward { last.points[1] } else { last.points[0] };
        assert!(close(start, end));
        assert!(graph.loop_points(0).len() > 3);
    }
}
