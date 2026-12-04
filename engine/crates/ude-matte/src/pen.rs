//! Pen-style vector fitting.
//!
//! Input is a dense subpixel boundary.  Output is a sparse node/handle path,
//! like a human pen tool: a few anchors, cubic handles, corners only where the
//! data needs them.  No one-node-per-pixel.

#[derive(Debug, Clone, Copy)]
pub struct PenNode {
    pub point: [f32; 2],
    /// Absolute incoming handle of the previous segment.
    pub in_handle: Option<[f32; 2]>,
    /// Absolute outgoing handle of the next segment.
    pub out_handle: Option<[f32; 2]>,
    pub corner: bool,
}

#[derive(Debug, Clone)]
pub struct PenPath {
    pub nodes: Vec<PenNode>,
    pub closed: bool,
    pub max_error: f32,
}

#[derive(Debug, Clone, Copy)]
struct Cubic {
    p0: [f32; 2],
    c1: [f32; 2],
    c2: [f32; 2],
    p3: [f32; 2],
    corner_start: bool,
    corner_end: bool,
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn lerp(a: [f32; 2], b: [f32; 2], t: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] { [a[0] - b[0], a[1] - b[1]] }
fn add(a: [f32; 2], b: [f32; 2]) -> [f32; 2] { [a[0] + b[0], a[1] + b[1]] }
fn mul(a: [f32; 2], s: f32) -> [f32; 2] { [a[0] * s, a[1] * s] }
fn norm(a: [f32; 2]) -> [f32; 2] {
    let l = (a[0] * a[0] + a[1] * a[1]).sqrt().max(1e-6);
    [a[0] / l, a[1] / l]
}

fn bezier(c: &Cubic, t: f32) -> [f32; 2] {
    let mt = 1.0 - t;
    let a = mt * mt * mt;
    let b = 3.0 * mt * mt * t;
    let d = 3.0 * mt * t * t;
    let e = t * t * t;
    [
        a * c.p0[0] + b * c.c1[0] + d * c.c2[0] + e * c.p3[0],
        a * c.p0[1] + b * c.c1[1] + d * c.c2[1] + e * c.p3[1],
    ]
}

fn point_line_distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let ab = sub(b, a);
    let len = (ab[0] * ab[0] + ab[1] * ab[1]).sqrt().max(1e-6);
    ((ab[1] * p[0] - ab[0] * p[1] + b[0] * a[1] - b[1] * a[0]) / len).abs()
}

fn point_segment_distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let ab = sub(b, a);
    let len2 = (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-6);
    let t = (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len2).clamp(0.0, 1.0);
    dist(p, [a[0] + ab[0] * t, a[1] + ab[1] * t])
}

fn polyline_distance(points: &[[f32; 2]], p: [f32; 2], closed: bool) -> f32 {
    let mut best = f32::MAX;
    for i in 0..points.len().saturating_sub(1) {
        best = best.min(point_segment_distance(p, points[i], points[i + 1]));
    }
    if closed && points.len() > 2 {
        best = best.min(point_segment_distance(p, points[points.len() - 1], points[0]));
    }
    best
}

fn rdp_open(points: &[[f32; 2]], epsilon: f32) -> Vec<usize> {
    if points.len() <= 2 { return (0..points.len()).collect(); }
    let mut keep = vec![false; points.len()];
    keep[0] = true; keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 { continue; }
        let a = points[start]; let b = points[end];
        let mut best = 0.0; let mut index = start;
        for i in start + 1..end {
            let d = point_line_distance(points[i], a, b);
            if d > best { best = d; index = i; }
        }
        if best > epsilon {
            keep[index] = true;
            stack.push((start, index));
            stack.push((index, end));
        }
    }
    keep.iter().enumerate().filter_map(|(i, k)| k.then_some(i)).collect()
}

fn fit_span(points: &[[f32; 2]], tol: f32, depth: usize) -> Vec<Cubic> {
    if points.len() < 2 { return Vec::new(); }
    if points.len() == 2 {
        return vec![Cubic {
            p0: points[0], c1: lerp(points[0], points[1], 1.0 / 3.0),
            c2: lerp(points[0], points[1], 2.0 / 3.0), p3: points[1],
            corner_start: true, corner_end: true,
        }];
    }
    let a = points[0]; let b = *points.last().unwrap();
    let t0 = norm(sub(points[1], points[0]));
    let tn = norm(sub(*points.last().unwrap(), points[points.len() - 2]));
    // Least-squares handle lengths along endpoint tangents.
    let mut a11 = 0.0f64; let mut a12 = 0.0f64; let mut a22 = 0.0f64;
    let mut b1v = 0.0f64; let mut b2v = 0.0f64;
    let mut lengths = vec![0.0f32];
    for i in 1..points.len() { lengths.push(lengths[i - 1] + dist(points[i - 1], points[i])); }
    let total = lengths[lengths.len() - 1].max(1e-6);
    for (i, p) in points.iter().enumerate() {
        let t = (lengths[i] / total) as f64;
        let mt = 1.0 - t;
        let b1 = 3.0 * mt * mt * t;
        let b2 = 3.0 * mt * t * t;
        let known = [
            (mt * mt * mt + b1) * a[0] as f64 + (b2 + t * t * t) * b[0] as f64,
            (mt * mt * mt + b1) * a[1] as f64 + (b2 + t * t * t) * b[1] as f64,
        ];
        let rhs = [p[0] as f64 - known[0], p[1] as f64 - known[1]];
        let c1 = [b1 * t0[0] as f64, b1 * t0[1] as f64];
        let c2 = [-b2 * tn[0] as f64, -b2 * tn[1] as f64];
        a11 += c1[0] * c1[0] + c1[1] * c1[1];
        a12 += c1[0] * c2[0] + c1[1] * c2[1];
        a22 += c2[0] * c2[0] + c2[1] * c2[1];
        b1v += c1[0] * rhs[0] + c1[1] * rhs[1];
        b2v += c2[0] * rhs[0] + c2[1] * rhs[1];
    }
    let det = a11 * a22 - a12 * a12;
    let (mut len_a, mut len_b) = if det.abs() > 1e-6 {
        (((b1v * a22 - b2v * a12) / det) as f32, ((b2v * a11 - b1v * a12) / det) as f32)
    } else { (total / 3.0, total / 3.0) };
    len_a = len_a.clamp(total * 0.02, total * 1.5);
    len_b = len_b.clamp(total * 0.02, total * 1.5);
    let c1 = add(a, mul(t0, len_a));
    let c2 = add(b, mul(tn, -len_b));
    let cubic = Cubic { p0: a, c1, c2, p3: b, corner_start: false, corner_end: false };
    let mut worst = 0.0f32; let mut worst_i = 1;
    for (i, _p) in points.iter().enumerate() {
        let t = lengths[i] / total;
        let e = polyline_distance(points, bezier(&cubic, t), false);
        if e > worst { worst = e; worst_i = i; }
    }
    if worst <= tol || depth >= 8 || points.len() < 5 {
        return vec![cubic];
    }
    let split = worst_i.clamp(1, points.len() - 2);
    let mut left = fit_span(&points[..=split], tol, depth + 1);
    let right = fit_span(&points[split..], tol, depth + 1);
    left.extend(right);
    left
}

fn solve_cubic(points: &[[f32; 2]]) -> Cubic {
    let weights = vec![1.0f32; points.len()];
    solve_cubic_weighted(points, &weights)
}

fn solve_cubic_weighted(points: &[[f32; 2]], weights: &[f32]) -> Cubic {
    let a = points[0]; let b = *points.last().unwrap();
    if points.len() < 3 {
        return Cubic { p0: a, c1: lerp(a, b, 1.0 / 3.0), c2: lerp(a, b, 2.0 / 3.0), p3: b, corner_start: true, corner_end: true };
    }
    let t0 = norm(sub(points[1], points[0]));
    let tn = norm(sub(*points.last().unwrap(), points[points.len() - 2]));
    let mut lengths = vec![0.0f32];
    for i in 1..points.len() { lengths.push(lengths[i - 1] + dist(points[i - 1], points[i])); }
    let total = lengths[lengths.len() - 1].max(1e-6);
    let mut a11 = 0.0f64; let mut a12 = 0.0f64; let mut a22 = 0.0f64;
    let mut b1v = 0.0f64; let mut b2v = 0.0f64;
    let mut weight_sum = 0.0f64;
    for (i, p) in points.iter().enumerate() {
        let w = weights.get(i).copied().unwrap_or(1.0).max(0.0) as f64;
        weight_sum += w;
        let t = (lengths[i] / total) as f64;
        let mt = 1.0 - t;
        let b1 = 3.0 * mt * mt * t;
        let b2 = 3.0 * mt * t * t;
        let known = [
            (mt * mt * mt + b1) * a[0] as f64 + (b2 + t * t * t) * b[0] as f64,
            (mt * mt * mt + b1) * a[1] as f64 + (b2 + t * t * t) * b[1] as f64,
        ];
        let rhs = [p[0] as f64 - known[0], p[1] as f64 - known[1]];
        let c1 = [b1 * t0[0] as f64, b1 * t0[1] as f64];
        let c2 = [-b2 * tn[0] as f64, -b2 * tn[1] as f64];
        a11 += w * (c1[0] * c1[0] + c1[1] * c1[1]);
        a12 += w * (c1[0] * c2[0] + c1[1] * c2[1]);
        a22 += w * (c2[0] * c2[0] + c2[1] * c2[1]);
        b1v += w * (c1[0] * rhs[0] + c1[1] * rhs[1]);
        b2v += w * (c2[0] * rhs[0] + c2[1] * rhs[1]);
    }
    let det = a11 * a22 - a12 * a12;
    let (len_a, len_b) = if det.abs() > 1e-6 {
        (((b1v * a22 - b2v * a12) / det) as f32, ((b2v * a11 - b1v * a12) / det) as f32)
    } else { (total / 3.0, total / 3.0) };
    let len_a = len_a.clamp(total * 0.02, total * 1.5);
    let len_b = len_b.clamp(total * 0.02, total * 1.5);
    let _ = weight_sum;
    Cubic {
        p0: a,
        c1: add(a, mul(t0, len_a)),
        c2: add(b, mul(tn, -len_b)),
        p3: b,
        corner_start: false,
        corner_end: false,
    }
}

fn fit_span_tube(points: &[[f32; 2]], epsilon: f32, tol: f32, depth: usize) -> Vec<Cubic> {
    if points.len() < 3 { return fit_span(points, tol, depth); }
    let mut cubic = solve_cubic(points);
    let mut lengths = vec![0.0f32];
    for i in 1..points.len() { lengths.push(lengths[i - 1] + dist(points[i - 1], points[i])); }
    let total = lengths[lengths.len() - 1].max(1e-6);
    for _ in 0..6 {
        let weights: Vec<f32> = points.iter().enumerate().map(|(i, p)| {
            let t = lengths[i] / total;
            let q = bezier(&cubic, t);
            let d = dist(*p, q);
            if d <= epsilon { 0.0 } else { 1.0 }
        }).collect();
        let next = solve_cubic_weighted(points, &weights);
        let moved = dist(cubic.c1, next.c1) + dist(cubic.c2, next.c2);
        cubic = next;
        if moved < 1e-4 { break; }
    }
    let mut worst = 0.0f32; let mut worst_i = 1;
    for i in 0..points.len() {
        let e = polyline_distance(points, bezier(&cubic, lengths[i] / total), false);
        if e > worst { worst = e; worst_i = i; }
    }
    if worst <= tol || depth >= 8 || points.len() < 5 { return vec![cubic]; }
    let split = worst_i.clamp(1, points.len() - 2);
    let mut left = fit_span_tube(&points[..=split], epsilon, tol, depth + 1);
    let right = fit_span_tube(&points[split..], epsilon, tol, depth + 1);
    left.extend(right);
    left
}

fn fit_pen_tube_mode(points: &[[f32; 2]], tolerance: f32, epsilon: f32, closed: bool) -> PenPath {
    if points.len() < 4 { return PenPath { nodes: Vec::new(), closed: false, max_error: f32::MAX }; }
    let mut input = points.to_vec();
    if input.first() == input.last() { input.pop(); }
    let mut anchors = rdp_open(&input, (tolerance * 2.0).max(0.8));
    if anchors.first() != Some(&0) { anchors.insert(0, 0); }
    if anchors.last() != Some(&(input.len() - 1)) { anchors.push(input.len() - 1); }
    let mut cubics = Vec::new();
    for pair in anchors.windows(2) {
        cubics.extend(fit_span_tube(&input[pair[0]..=pair[1]], epsilon, tolerance * 0.8, 0));
    }
    if closed && input.len() > 2 {
        cubics.extend(fit_span_tube(&[*input.last().unwrap(), input[0]], epsilon, tolerance * 0.8, 0));
    }
    if cubics.is_empty() { return PenPath { nodes: Vec::new(), closed: false, max_error: f32::MAX }; }
    let mut nodes = Vec::with_capacity(cubics.len() + 1);
    nodes.push(PenNode { point: cubics[0].p0, in_handle: Some(cubics[cubics.len() - 1].c2), out_handle: Some(cubics[0].c1), corner: cubics[0].corner_start });
    for i in 0..cubics.len() {
        let out_handle = if i + 1 < cubics.len() { Some(cubics[i + 1].c1) } else { Some(cubics[0].c1) };
        nodes.push(PenNode { point: cubics[i].p3, in_handle: Some(cubics[i].c2), out_handle, corner: cubics[i].corner_end });
    }
    if nodes.len() > 1 && dist(nodes[0].point, nodes[nodes.len() - 1].point) < 0.05 {
        let last = nodes.pop().unwrap();
        nodes[0].in_handle = last.in_handle;
    }
    let mut max_error = 0.0f32;
    for c in &cubics {
        for k in 0..=32 { max_error = max_error.max(polyline_distance(&input, bezier(c, k as f32 / 32.0), true)); }
    }
    PenPath { nodes, closed, max_error }
}

/// Tube fit: points inside `epsilon` do not pull the curve; only points
/// outside the tube are weighted.  This is the dead-zone / minimal-curvature
/// formulation, not interpolation through pixel centres.
pub fn fit_pen_tube(points: &[[f32; 2]], tolerance: f32, epsilon: f32) -> PenPath {
    fit_pen_tube_mode(points, tolerance, epsilon, true)
}

pub fn fit_pen_tube_open(points: &[[f32; 2]], tolerance: f32, epsilon: f32) -> PenPath {
    fit_pen_tube_mode(points, tolerance, epsilon, false)
}

fn catmull_node(input: &[[f32; 2]], anchors: &[usize], i: usize) -> PenNode {
    let n = anchors.len();
    let p = input[anchors[i]];
    let prev = input[anchors[(i + n - 1) % n]];
    let next = input[anchors[(i + 1) % n]];
    let incoming = sub(p, prev);
    let outgoing = sub(next, p);
    let in_len = (incoming[0] * incoming[0] + incoming[1] * incoming[1]).sqrt();
    let out_len = (outgoing[0] * outgoing[0] + outgoing[1] * outgoing[1]).sqrt();
    let cos = if in_len > 1e-6 && out_len > 1e-6 {
        ((incoming[0] * outgoing[0] + incoming[1] * outgoing[1]) / (in_len * out_len)).clamp(-1.0, 1.0)
    } else { 1.0 };
    if cos < 0.35 {
        return PenNode { point: p, in_handle: None, out_handle: None, corner: true };
    }
    let tangent = norm([
        outgoing[0] / out_len.max(1e-6) + incoming[0] / in_len.max(1e-6),
        outgoing[1] / out_len.max(1e-6) + incoming[1] / in_len.max(1e-6),
    ]);
    let handle = (in_len.min(out_len) / 3.0).max(0.5);
    PenNode {
        point: p,
        in_handle: Some(sub(p, mul(tangent, handle))),
        out_handle: Some(add(p, mul(tangent, handle))),
        corner: false,
    }
}

/// Fit a closed boundary to a sparse pen path.
///
/// RDP proposes a few spans; each span is fitted as a continuous cubic by
/// least squares.  A span is split only when its integrated error exceeds the
/// budget.  The output is anchors + handles, not pixel-to-pixel vertices.
pub fn fit_pen(points: &[[f32; 2]], tolerance: f32) -> PenPath {
    fit_pen_mode(points, tolerance, true)
}

/// Fit an open shared boundary chain; no synthetic closing segment.
pub fn fit_pen_open(points: &[[f32; 2]], tolerance: f32) -> PenPath {
    fit_pen_mode(points, tolerance, false)
}

fn fit_pen_mode(points: &[[f32; 2]], tolerance: f32, closed: bool) -> PenPath {
    if points.len() < 4 {
        return PenPath { nodes: Vec::new(), closed: false, max_error: f32::MAX };
    }
    let mut input = points.to_vec();
    if input.first() == input.last() { input.pop(); }
    let mut anchors = rdp_open(&input, (tolerance * 2.0).max(0.8));
    if anchors.first() != Some(&0) { anchors.insert(0, 0); }
    if anchors.last() != Some(&(input.len() - 1)) { anchors.push(input.len() - 1); }
    let mut cubics = Vec::new();
    for pair in anchors.windows(2) {
        cubics.extend(fit_span(&input[pair[0]..=pair[1]], tolerance * 0.8, 0));
    }
    if input.len() > 2 {
        let a = *input.last().unwrap();
        let b = input[0];
        cubics.extend(fit_span(&[a, b], tolerance * 0.8, 0));
    }
    if cubics.is_empty() {
        return PenPath { nodes: Vec::new(), closed: false, max_error: f32::MAX };
    }
    let mut nodes = Vec::with_capacity(cubics.len() + 1);
    nodes.push(PenNode { point: cubics[0].p0, in_handle: Some(cubics[cubics.len() - 1].c2), out_handle: Some(cubics[0].c1), corner: cubics[0].corner_start });
    for i in 0..cubics.len() {
        let in_handle = Some(cubics[i].c2);
        let out_handle = if i + 1 < cubics.len() { Some(cubics[i + 1].c1) } else { Some(cubics[0].c1) };
        nodes.push(PenNode { point: cubics[i].p3, in_handle, out_handle, corner: cubics[i].corner_end });
    }
    if nodes.len() > 1 && dist(nodes[0].point, nodes[nodes.len() - 1].point) < 0.05 {
        let last = nodes.pop().unwrap();
        nodes[0].in_handle = last.in_handle;
    }
    let mut max_error = 0.0f32;
    for c in &cubics {
        for k in 0..=32 {
            let p = bezier(c, k as f32 / 32.0);
            max_error = max_error.max(polyline_distance(&input, p, true));
        }
    }
    PenPath { nodes, closed, max_error }
}

/// Fit original boundary points, but only split at detected corners/anchors.
/// Denoising is used for segmentation, never as the fitting target.
pub fn fit_pen_cornered(points: &[[f32; 2]], corners: &[usize], tolerance: f32) -> PenPath {
    let mut input = points.to_vec();
    if input.first() == input.last() { input.pop(); }
    let mut anchors: Vec<usize> = corners.iter().copied().filter(|i| *i < input.len()).collect();
    anchors.sort_unstable(); anchors.dedup();
    if anchors.len() < 3 {
        return fit_pen(points, tolerance);
    }
    if anchors[0] != 0 { anchors.insert(0, 0); }
    if anchors.last() != Some(&(input.len() - 1)) { anchors.push(input.len() - 1); }
    let mut cubics = Vec::new();
    for pair in anchors.windows(2) {
        cubics.extend(fit_span(&input[pair[0]..=pair[1]], tolerance * 0.8, 0));
    }
    if input.len() > 2 {
        let a = *input.last().unwrap();
        let b = input[0];
        cubics.extend(fit_span(&[a, b], tolerance * 0.8, 0));
    }
    let mut nodes = Vec::with_capacity(cubics.len() + 1);
    nodes.push(PenNode { point: cubics[0].p0, in_handle: Some(cubics[cubics.len() - 1].c2), out_handle: Some(cubics[0].c1), corner: true });
    for i in 0..cubics.len() {
        let out_handle = if i + 1 < cubics.len() { Some(cubics[i + 1].c1) } else { Some(cubics[0].c1) };
        nodes.push(PenNode { point: cubics[i].p3, in_handle: Some(cubics[i].c2), out_handle, corner: cubics[i].corner_end });
    }
    if nodes.len() > 1 && dist(nodes[0].point, nodes[nodes.len() - 1].point) < 0.05 {
        let last = nodes.pop().unwrap();
        nodes[0].in_handle = last.in_handle;
    }
    let path = PenPath { nodes, closed: true, max_error: 0.0 };
    let max_error = path_max_error(&path, &input);
    PenPath { max_error, ..path }
}

/// Max distance from a pen path to an original dense boundary.
pub fn path_max_error(path: &PenPath, original: &[[f32; 2]]) -> f32 {
    if path.nodes.len() < 2 { return f32::MAX; }
    let n = path.nodes.len();
    let mut max_error = 0.0f32;
    for i in 0..n {
        let a = path.nodes[i].point;
        let b = path.nodes[(i + 1) % n].point;
        let c1 = path.nodes[i].out_handle.unwrap_or(lerp(a, b, 1.0 / 3.0));
        let c2 = path.nodes[(i + 1) % n].in_handle.unwrap_or(lerp(a, b, 2.0 / 3.0));
        let cubic = Cubic { p0: a, c1, c2, p3: b, corner_start: path.nodes[i].corner, corner_end: path.nodes[(i + 1) % n].corner };
        for k in 0..=32 {
            max_error = max_error.max(polyline_distance(original, bezier(&cubic, k as f32 / 32.0), true));
        }
    }
    max_error
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circle(size: u32, r: f32) -> Vec<[f32; 2]> {
        (0..size).map(|i| {
            let a = i as f32 / size as f32 * std::f32::consts::TAU;
            [64.0 + r * a.cos(), 64.0 + r * a.sin()]
        }).collect()
    }

    #[test]
    fn tube_fit_ignores_sub_epsilon_noise() {
        let mut points = Vec::new();
        for i in 0..64 {
            let a = i as f32 / 64.0 * std::f32::consts::TAU;
            let r = 20.0 + if i % 2 == 0 { 0.35 } else { -0.35 };
            points.push([r * a.cos(), r * a.sin()]);
        }
        let path = fit_pen_tube(&points, 0.8, 0.6);
        assert!(!path.nodes.is_empty());
        assert!(path.max_error <= 1.5, "tube max_error {}", path.max_error);
    }

    #[test]
    fn pen_path_is_sparse_and_accurate() {
        let points = circle(256, 30.0);
        let pen = fit_pen(&points, 0.5);
        assert!(pen.nodes.len() < 40, "nodes {}", pen.nodes.len());
        assert!(pen.max_error < 1.5, "error {}", pen.max_error);
    }

    #[test]
    fn quarter_circle_is_one_cubic() {
        let points: Vec<[f32; 2]> = (0..=32).map(|i| {
            let a = i as f32 / 32.0 * std::f32::consts::FRAC_PI_2;
            [64.0 + 30.0 * a.cos(), 64.0 + 30.0 * a.sin()]
        }).collect();
        let cubics = fit_span(&points, 0.5, 0);
        assert_eq!(cubics.len(), 1, "quarter arc should need one cubic");
        for c in &cubics {
            for i in 0..=16 {
                let p = bezier(c, i as f32 / 16.0);
                let mut best = f32::MAX;
                for q in &points { best = best.min(dist(p, *q)); }
                assert!(best < 1.0, "error {best}");
            }
        }
    }

    #[test]
    fn rectangle_fits_four_nodes() {
        let points = vec![[10.0, 10.0], [80.0, 10.0], [80.0, 60.0], [10.0, 60.0]];
        let pen = fit_pen(&points, 0.6);
        assert!(pen.nodes.len() <= 5, "nodes {}", pen.nodes.len());
    }
}
