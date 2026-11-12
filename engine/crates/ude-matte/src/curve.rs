//! Continuous geometry: vector is a parametric function, not a point cloud.
//!
//! `PenPath` and `BoundaryGraph` may keep point caches for previews, but the
//! canonical geometry here is a piecewise cubic function.

use crate::pen::{PenNode, PenPath};

pub trait ParametricCurve {
    fn eval(&self, t: f32) -> [f32; 2];
    fn derivative(&self, t: f32) -> [f32; 2];
    fn second_derivative(&self, t: f32) -> [f32; 2];
    fn split(&self, t: f32) -> (Self, Self) where Self: Sized;
    fn bounds(&self) -> [f32; 4];
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicBezier {
    pub p0: [f32; 2],
    pub p1: [f32; 2],
    pub p2: [f32; 2],
    pub p3: [f32; 2],
}

impl CubicBezier {
    pub fn from_nodes(a: &PenNode, b: &PenNode) -> Self {
        let c1 = a.out_handle.unwrap_or([
            a.point[0] + (b.point[0] - a.point[0]) / 3.0,
            a.point[1] + (b.point[1] - a.point[1]) / 3.0,
        ]);
        let c2 = b.in_handle.unwrap_or([
            a.point[0] + (b.point[0] - a.point[0]) * 2.0 / 3.0,
            a.point[1] + (b.point[1] - a.point[1]) * 2.0 / 3.0,
        ]);
        Self { p0: a.point, p1: c1, p2: c2, p3: b.point }
    }
}

fn lerp(a: [f32; 2], b: [f32; 2], t: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

impl ParametricCurve for CubicBezier {
    fn eval(&self, t: f32) -> [f32; 2] {
        let mt = 1.0 - t;
        let a = mt * mt * mt;
        let b = 3.0 * mt * mt * t;
        let c = 3.0 * mt * t * t;
        let d = t * t * t;
        [
            a * self.p0[0] + b * self.p1[0] + c * self.p2[0] + d * self.p3[0],
            a * self.p0[1] + b * self.p1[1] + c * self.p2[1] + d * self.p3[1],
        ]
    }

    fn derivative(&self, t: f32) -> [f32; 2] {
        let mt = 1.0 - t;
        let a = 3.0 * mt * mt;
        let b = 6.0 * mt * t;
        let c = 3.0 * t * t;
        [
            a * (self.p1[0] - self.p0[0]) + b * (self.p2[0] - self.p1[0]) + c * (self.p3[0] - self.p2[0]),
            a * (self.p1[1] - self.p0[1]) + b * (self.p2[1] - self.p1[1]) + c * (self.p3[1] - self.p2[1]),
        ]
    }

    fn second_derivative(&self, t: f32) -> [f32; 2] {
        let mt = 1.0 - t;
        let a = 6.0 * mt;
        let b = 6.0 * t;
        [
            a * (self.p2[0] - 2.0 * self.p1[0] + self.p0[0])
                + b * (self.p3[0] - 2.0 * self.p2[0] + self.p1[0]),
            a * (self.p2[1] - 2.0 * self.p1[1] + self.p0[1])
                + b * (self.p3[1] - 2.0 * self.p2[1] + self.p1[1]),
        ]
    }

    fn split(&self, t: f32) -> (Self, Self) {
        let a = lerp(self.p0, self.p1, t);
        let b = lerp(self.p1, self.p2, t);
        let c = lerp(self.p2, self.p3, t);
        let d = lerp(a, b, t);
        let e = lerp(b, c, t);
        let f = lerp(d, e, t);
        (
            Self { p0: self.p0, p1: a, p2: d, p3: f },
            Self { p0: f, p1: e, p2: c, p3: self.p3 },
        )
    }

    fn bounds(&self) -> [f32; 4] {
        let mut min = self.p0; let mut max = self.p0;
        for p in [self.p1, self.p2, self.p3] {
            min[0] = min[0].min(p[0]); min[1] = min[1].min(p[1]);
            max[0] = max[0].max(p[0]); max[1] = max[1].max(p[1]);
        }
        [min[0], min[1], max[0], max[1]]
    }
}

use crate::AlphaPlane;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinKind {
    Corner,
    Smooth,
}

#[derive(Debug, Clone, Default)]
pub struct PathFunction {
    pub segments: Vec<CubicBezier>,
    /// Join at the start of each segment.  For an open path, joins[0] is a
    /// synthetic endpoint.
    pub joins: Vec<JoinKind>,
    pub closed: bool,
}

fn fit_cubic_ls(points: &[[f32; 2]]) -> CubicBezier {
    let a = points[0];
    let b = *points.last().unwrap();
    if points.len() < 3 {
        return CubicBezier {
            p0: a,
            p1: [a[0] + (b[0] - a[0]) / 3.0, a[1] + (b[1] - a[1]) / 3.0],
            p2: [a[0] + (b[0] - a[0]) * 2.0 / 3.0, a[1] + (b[1] - a[1]) * 2.0 / 3.0],
            p3: b,
        };
    }
    let norm = |v: [f32; 2]| {
        let l = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1e-6);
        [v[0] / l, v[1] / l]
    };
    let t0 = norm([points[1][0] - a[0], points[1][1] - a[1]]);
    let tn = norm([b[0] - points[points.len() - 2][0], b[1] - points[points.len() - 2][1]]);
    let mut lengths = vec![0.0f32];
    for i in 1..points.len() {
        let d = ((points[i][0]-points[i-1][0]).powi(2) + (points[i][1]-points[i-1][1]).powi(2)).sqrt();
        lengths.push(lengths[i-1] + d);
    }
    let total = lengths[lengths.len()-1].max(1e-6);
    let (mut a11, mut a12, mut a22, mut b1v, mut b2v) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for (i, p) in points.iter().enumerate() {
        let t = (lengths[i] / total) as f64;
        let mt = 1.0 - t;
        let b1 = 3.0 * mt * mt * t;
        let b2 = 3.0 * mt * t * t;
        let known = [
            (mt*mt*mt + b1) * a[0] as f64 + (b2 + t*t*t) * b[0] as f64,
            (mt*mt*mt + b1) * a[1] as f64 + (b2 + t*t*t) * b[1] as f64,
        ];
        let rhs = [p[0] as f64 - known[0], p[1] as f64 - known[1]];
        let c1 = [b1 * t0[0] as f64, b1 * t0[1] as f64];
        let c2 = [-b2 * tn[0] as f64, -b2 * tn[1] as f64];
        a11 += c1[0]*c1[0] + c1[1]*c1[1];
        a12 += c1[0]*c2[0] + c1[1]*c2[1];
        a22 += c2[0]*c2[0] + c2[1]*c2[1];
        b1v += c1[0]*rhs[0] + c1[1]*rhs[1];
        b2v += c2[0]*rhs[0] + c2[1]*rhs[1];
    }
    let det = a11*a22 - a12*a12;
    let (la, lb) = if det.abs() > 1e-6 {
        (((b1v*a22 - b2v*a12)/det) as f32, ((b2v*a11 - b1v*a12)/det) as f32)
    } else { (total/3.0, total/3.0) };
    let la = la.clamp(total*0.02, total*1.2);
    let lb = lb.clamp(total*0.02, total*1.2);
    CubicBezier {
        p0: a,
        p1: [a[0] + t0[0]*la, a[1] + t0[1]*la],
        p2: [b[0] - tn[0]*lb, b[1] - tn[1]*lb],
        p3: b,
    }
}

impl PathFunction {
    pub fn from_pen(path: &PenPath) -> Self {
        let mut segments = Vec::new();
        let n = path.nodes.len();
        if n >= 2 {
            for i in 0..n {
                if !path.closed && i + 1 == n { break; }
                segments.push(CubicBezier::from_nodes(&path.nodes[i], &path.nodes[(i + 1) % n]));
            }
        }
        let joins = (0..segments.len()).map(|i| {
            if path.nodes.get(i).map(|n| n.corner).unwrap_or(false) { JoinKind::Corner } else { JoinKind::Smooth }
        }).collect();
        let mut function = Self { segments, joins, closed: path.closed };
        function.enforce_g1();
        function
    }

    pub fn eval(&self, t: f32) -> Option<[f32; 2]> {
        if self.segments.is_empty() { return None; }
        let t = t.clamp(0.0, 1.0);
        let segments = self.segments.len() as f32;
        let scaled = (t * segments).min(segments - 1e-6);
        let index = scaled.floor() as usize;
        let local = scaled - index as f32;
        Some(self.segments[index].eval(local))
    }

    /// Sample for preview/SVG.  `steps` is per segment, not a resolution cap.
    pub fn sample(&self, steps: usize) -> Vec<[f32; 2]> {
        let steps = steps.max(2);
        let mut out = Vec::new();
        for segment in &self.segments {
            for i in 0..steps {
                let p = segment.eval(i as f32 / steps as f32);
                if out.last() != Some(&p) { out.push(p); }
            }
        }
        if let Some(last) = self.segments.last() {
            let p = last.eval(1.0);
            if out.last() != Some(&p) { out.push(p); }
        }
        out
    }

    /// Reverse traversal without changing geometry.
    pub fn reversed(&self) -> Self {
        let segments: Vec<CubicBezier> = self.segments.iter().rev().map(|c| CubicBezier {
            p0: c.p3, p1: c.p2, p2: c.p1, p3: c.p0,
        }).collect();
        let n = self.joins.len();
        let joins = if n == 0 { Vec::new() } else {
            (0..n).map(|i| self.joins[(n + n - 1 - i) % n]).collect()
        };
        Self { segments, joins, closed: self.closed }
    }

    /// Make handles collinear at every Smooth join. Corner joins are untouched.
    pub fn enforce_g1(&mut self) {
        if self.segments.len() < 2 { return; }
        let n = self.segments.len();
        for i in 0..n {
            if self.joins.get(i).copied() != Some(JoinKind::Smooth) { continue; }
            let prev = (i + n - 1) % n;
            if !self.closed && i == 0 { continue; }
            let p = self.segments[i].p0;
            let a = self.segments[prev].p2;
            let b = self.segments[i].p1;
            let ta = [p[0] - a[0], p[1] - a[1]];
            let tb = [b[0] - p[0], b[1] - p[1]];
            let la = (ta[0]*ta[0] + ta[1]*ta[1]).sqrt().max(1e-6);
            let lb = (tb[0]*tb[0] + tb[1]*tb[1]).sqrt().max(1e-6);
            let mut tangent = [ta[0]/la + tb[0]/lb, ta[1]/la + tb[1]/lb];
            let lt = (tangent[0]*tangent[0] + tangent[1]*tangent[1]).sqrt().max(1e-6);
            tangent = [tangent[0]/lt, tangent[1]/lt];
            self.segments[prev].p2 = [p[0] - tangent[0]*la, p[1] - tangent[1]*la];
            self.segments[i].p1 = [p[0] + tangent[0]*lb, p[1] + tangent[1]*lb];
        }
    }

    /// Detect a self-crossing flattened path.  A tube fit can produce a loop
    /// even when both endpoints are fixed; such a loop flips evenodd fill.
    pub fn is_self_intersecting(&self) -> bool {
        let poly = self.flattened(12);
        if poly.len() < 4 { return false; }
        let n = poly.len();
        let edges = if self.closed { n } else { n - 1 };
        let cross = |a: [f32;2], b: [f32;2], c: [f32;2]| (b[0]-a[0])*(c[1]-a[1]) - (b[1]-a[1])*(c[0]-a[0]);
        for i in 0..edges {
            let a = poly[i]; let b = poly[(i + 1) % n];
            for j in (i + 1)..edges {
                if j == i + 1 || (self.closed && i == 0 && j == edges - 1) { continue; }
                let c = poly[j]; let d = poly[(j + 1) % n];
                let d1 = cross(a, b, c); let d2 = cross(a, b, d);
                let d3 = cross(c, d, a); let d4 = cross(c, d, b);
                if (d1 * d2 < 0.0) && (d3 * d4 < 0.0) { return true; }
            }
        }
        false
    }

    /// Merge adjacent cubic segments when the join is G1-continuous and one
    /// cubic stays within `tolerance` of the two originals.
    pub fn merge_adjacent(&self, tolerance: f32) -> Self {
        let mut segments = self.segments.clone();
        let mut joins = self.joins.clone();
        let mut changed = true;
        while changed {
            changed = false;
            let mut best: Option<(usize, f32, CubicBezier)> = None;
            for i in 0..segments.len().saturating_sub(1) {
                if joins.get(i).copied() == Some(JoinKind::Corner) { continue; }
                let a = segments[i];
                let b = segments[i + 1];
                let ta = a.derivative(1.0);
                let tb = b.derivative(0.0);
                let la = (ta[0] * ta[0] + ta[1] * ta[1]).sqrt().max(1e-6);
                let lb = (tb[0] * tb[0] + tb[1] * tb[1]).sqrt().max(1e-6);
                let cos = ((ta[0] * tb[0] + ta[1] * tb[1]) / (la * lb)).clamp(-1.0, 1.0);
                if cos < 0.85 { continue; }
                let mut support = Vec::new();
                for k in 0..=12 { support.push(a.eval(k as f32 / 12.0)); }
                for k in 0..=12 { support.push(b.eval(k as f32 / 12.0)); }
                let merged = fit_cubic_ls(&support);
                let mut worst = 0.0f32;
                for curve in [&a, &b] {
                    for k in 0..=12 {
                        let p = curve.eval(k as f32 / 12.0);
                        let mut best_d = f32::MAX;
                        for j in 0..=32 {
                            let q = merged.eval(j as f32 / 32.0);
                            best_d = best_d.min(((p[0]-q[0]).powi(2)+(p[1]-q[1]).powi(2)).sqrt());
                        }
                        worst = worst.max(best_d);
                    }
                }
                if worst <= tolerance && best.map(|(_, e, _)| worst < e).unwrap_or(true) {
                    best = Some((i, worst, merged));
                }
            }
            if let Some((i, _, merged)) = best {
                segments[i] = merged;
                segments.remove(i + 1);
                if i + 1 < joins.len() { joins.remove(i + 1); }
                changed = true;
            }
        }
        let mut result = Self { segments, joins, closed: self.closed };
        result.enforce_g1();
        result
    }

    pub fn bounds(&self) -> [f32; 4] {
        let mut min = [f32::MAX; 2]; let mut max = [f32::MIN; 2];
        for segment in &self.segments {
            let b = segment.bounds();
            min[0] = min[0].min(b[0]); min[1] = min[1].min(b[1]);
            max[0] = max[0].max(b[2]); max[1] = max[1].max(b[3]);
        }
        [min[0], min[1], max[0], max[1]]
    }
}

impl PathFunction {
    /// Flatten for coverage evaluation only; canonical geometry stays cubic.
    pub fn flattened(&self, steps: usize) -> Vec<[f32; 2]> {
        let steps = steps.max(2);
        let mut out = Vec::new();
        for segment in &self.segments {
            for i in 0..steps {
                let p = segment.eval(i as f32 / steps as f32);
                if out.last() != Some(&p) { out.push(p); }
            }
        }
        if let Some(last) = self.segments.last() {
            let p = last.eval(1.0);
            if out.last() != Some(&p) { out.push(p); }
        }
        out
    }

    /// Nonzero-winding coverage at pixel centres, in [0,1].
    pub fn coverage(&self, width: u32, height: u32) -> Vec<f32> {
        let mut coverage = vec![0.0f32; (width * height) as usize];
        if !self.closed || self.segments.is_empty() { return coverage; }
        let poly = self.flattened(16);
        if poly.len() < 3 { return coverage; }
        let mut min_y = f32::MAX; let mut max_y = f32::MIN;
        for p in &poly { min_y = min_y.min(p[1]); max_y = max_y.max(p[1]); }
        let y0 = min_y.floor().max(0.0) as u32;
        let y1 = max_y.ceil().min(height as f32) as u32;
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            let mut xs = Vec::new();
            for i in 0..poly.len() {
                let a = poly[i]; let b = poly[(i + 1) % poly.len()];
                if (a[1] <= py) != (b[1] <= py) {
                    let t = (py - a[1]) / (b[1] - a[1]);
                    xs.push(a[0] + (b[0] - a[0]) * t);
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pair in xs.chunks_exact(2) {
                let x0 = pair[0].max(0.0).floor() as u32;
                let x1 = pair[1].min(width as f32).ceil() as u32;
                for x in x0..x1 {
                    if x < width { coverage[(y * width + x) as usize] = 1.0; }
                }
            }
        }
        coverage
    }

    /// Area coverage of each pixel, estimated by supersampling.  This is the
    /// two-sided data term: both foreground and background pixels contribute.
    pub fn coverage_soft(&self, width: u32, height: u32, samples: u32) -> Vec<f32> {
        let mut coverage = vec![0.0f32; (width * height) as usize];
        if !self.closed || self.segments.is_empty() { return coverage; }
        let poly = self.flattened(16);
        if poly.len() < 3 { return coverage; }
        let s = samples.max(1);
        let inv = 1.0 / (s * s) as f32;
        for y in 0..height {
            for x in 0..width {
                let mut inside = 0u32;
                for sy in 0..s {
                    let py = y as f32 + (sy as f32 + 0.5) / s as f32;
                    let mut xs = Vec::new();
                    for i in 0..poly.len() {
                        let a = poly[i]; let b = poly[(i + 1) % poly.len()];
                        if (a[1] <= py) != (b[1] <= py) {
                            let t = (py - a[1]) / (b[1] - a[1]);
                            xs.push(a[0] + (b[0] - a[0]) * t);
                        }
                    }
                    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    for sx in 0..s {
                        let px = x as f32 + (sx as f32 + 0.5) / s as f32;
                        let mut wind = 0i32;
                        for pair in xs.chunks_exact(2) {
                            if px >= pair[0] && px < pair[1] { wind += 1; }
                        }
                        if wind % 2 == 1 { inside += 1; }
                    }
                }
                coverage[(y * width + x) as usize] = inside as f32 * inv;
            }
        }
        coverage
    }

    pub fn coverage_error_soft(&self, alpha: &AlphaPlane, samples: u32) -> f32 {
        let coverage = self.coverage_soft(alpha.width, alpha.height, samples);
        let n = coverage.len().max(1) as f32;
        coverage.iter().zip(alpha.alpha.iter()).map(|(c, a)| (c - a).abs()).sum::<f32>() / n
    }

    pub fn coverage_error(&self, alpha: &AlphaPlane) -> f32 {
        let coverage = self.coverage(alpha.width, alpha.height);
        let n = coverage.len().max(1) as f32;
        coverage.iter().zip(alpha.alpha.iter()).map(|(c, a)| (c - a).abs()).sum::<f32>() / n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pen::PenNode;

    fn cubic() -> CubicBezier {
        CubicBezier { p0: [0.0, 0.0], p1: [1.0, 2.0], p2: [3.0, 2.0], p3: [4.0, 0.0] }
    }

    #[test]
    fn endpoints_and_split_are_exact() {
        let c = cubic();
        assert_eq!(c.eval(0.0), c.p0);
        assert_eq!(c.eval(1.0), c.p3);
        let (a, b) = c.split(0.5);
        assert_eq!(a.p3, b.p0);
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let p = a.eval(t); let q = c.eval(t * 0.5);
            assert!(((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt() < 1e-4);
        }
    }

    #[test]
    fn reversed_path_has_same_endpoints() {
        let a = CubicBezier { p0: [0.0,0.0], p1: [1.0,0.0], p2: [2.0,0.0], p3: [3.0,0.0] };
        let b = CubicBezier { p0: [3.0,0.0], p1: [4.0,0.0], p2: [5.0,0.0], p3: [6.0,0.0] };
        let path = PathFunction { segments: vec![a,b], joins: vec![JoinKind::Smooth; 2], closed: false };
        let rev = path.reversed();
        assert_eq!(rev.segments[0].p0, [6.0,0.0]);
        assert_eq!(rev.segments[1].p3, [0.0,0.0]);
    }

    #[test]
    fn self_intersection_is_detected() {
        let line = |a: [f32;2], b: [f32;2]| CubicBezier {
            p0: a,
            p1: [a[0] + (b[0]-a[0])/3.0, a[1] + (b[1]-a[1])/3.0],
            p2: [a[0] + (b[0]-a[0])*2.0/3.0, a[1] + (b[1]-a[1])*2.0/3.0],
            p3: b,
        };
        let bow = PathFunction {
            segments: vec![line([0.0,0.0],[10.0,10.0]), line([10.0,10.0],[0.0,10.0]), line([0.0,11.0],[11.0,0.0]), line([11.0,0.0],[0.0,0.0])],
            joins: vec![JoinKind::Corner; 4], closed: true,
        };
        assert!(bow.is_self_intersecting());
        let square = PathFunction {
            segments: vec![line([0.0,0.0],[10.0,0.0]), line([10.0,0.0],[10.0,10.0]), line([10.0,10.0],[0.0,10.0]), line([0.0,10.0],[0.0,0.0])],
            joins: vec![JoinKind::Corner; 4], closed: true,
        };
        assert!(!square.is_self_intersecting());
    }

    #[test]
    fn collinear_segments_merge() {
        let a = CubicBezier { p0: [0.0,0.0], p1: [1.0,0.0], p2: [2.0,0.0], p3: [3.0,0.0] };
        let b = CubicBezier { p0: [3.0,0.0], p1: [4.0,0.0], p2: [5.0,0.0], p3: [6.0,0.0] };
        let path = PathFunction { segments: vec![a,b], joins: vec![JoinKind::Smooth; 2], closed: false }.merge_adjacent(0.1);
        assert_eq!(path.segments.len(), 1);
    }

    #[test]
    fn corner_is_not_merged() {
        let a = CubicBezier { p0: [0.0,0.0], p1: [1.0,0.0], p2: [2.0,0.0], p3: [3.0,0.0] };
        let b = CubicBezier { p0: [3.0,0.0], p1: [3.0,1.0], p2: [3.0,2.0], p3: [3.0,3.0] };
        let path = PathFunction { segments: vec![a,b], joins: vec![JoinKind::Smooth; 2], closed: false }.merge_adjacent(0.5);
        assert_eq!(path.segments.len(), 2);
    }

    #[test]
    fn smooth_join_becomes_collinear() {
        let a = CubicBezier { p0: [0.0,0.0], p1: [1.0,0.0], p2: [2.0,1.0], p3: [3.0,1.0] };
        let b = CubicBezier { p0: [3.0,1.0], p1: [3.5,2.0], p2: [4.0,2.0], p3: [5.0,2.0] };
        let mut path = PathFunction { segments: vec![a,b], joins: vec![JoinKind::Smooth; 2], closed: false };
        path.enforce_g1();
        let ta = [path.segments[0].p3[0]-path.segments[0].p2[0], path.segments[0].p3[1]-path.segments[0].p2[1]];
        let tb = [path.segments[1].p1[0]-path.segments[1].p0[0], path.segments[1].p1[1]-path.segments[1].p0[1]];
        let cross = ta[0]*tb[1] - ta[1]*tb[0];
        assert!(cross.abs() < 1e-3, "cross {cross}");
    }

    #[test]
    fn coverage_matches_square_alpha() {
        let c = CubicBezier { p0: [10.0,10.0], p1: [20.0,10.0], p2: [30.0,10.0], p3: [30.0,30.0] };
        let d = CubicBezier { p0: [30.0,30.0], p1: [30.0,40.0], p2: [10.0,40.0], p3: [10.0,30.0] };
        let path = PathFunction { segments: vec![c, d], joins: vec![JoinKind::Smooth; 2], closed: true };
        let mut alpha = crate::AlphaPlane { width: 40, height: 40, alpha: vec![0.0; 1600], confidence: vec![1.0; 1600] };
        for y in 10..30 { for x in 10..30 { alpha.alpha[y*40+x] = 1.0; } }
        assert!(path.coverage_error(&alpha) < 0.15, "error {}", path.coverage_error(&alpha));
    }

    #[test]
    fn pen_to_function_keeps_endpoints() {
        let nodes = vec![
            PenNode { point: [0.0, 0.0], in_handle: None, out_handle: Some([1.0, 0.0]), corner: true },
            PenNode { point: [2.0, 0.0], in_handle: Some([1.0, 1.0]), out_handle: None, corner: true },
        ];
        let pen = PenPath { nodes, closed: false, max_error: 0.0 };
        let func = PathFunction::from_pen(&pen);
        assert_eq!(func.segments.len(), 1);
        assert_eq!(func.segments[0].p0, [0.0, 0.0]);
        assert_eq!(func.segments[0].p3, [2.0, 0.0]);
    }
}
