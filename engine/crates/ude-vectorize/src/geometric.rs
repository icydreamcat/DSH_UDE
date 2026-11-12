//! Geometric contour fitting: approximate an integer-lattice contour with
//! parametric line / circular-arc / cubic primitives instead of one cubic per
//! pixel step.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Primitive {
    Line,
    Arc,
    Cubic,
}

#[derive(Debug, Clone)]
pub struct FittedContour {
    /// Anchor points (line endpoints, arc endpoints, cubic endpoints).
    pub points: Vec<[f32; 2]>,
    /// Cubic control triples; one per span, closed loop implied.
    pub curves: Vec<[f32; 6]>,
    pub primitives: Vec<Primitive>,
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn rdp(points: &[[f32; 2]], epsilon: f32) -> Vec<usize> {
    if points.len() <= 2 { return (0..points.len()).collect(); }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 { continue; }
        let a = points[start]; let b = points[end];
        let dx = b[0] - a[0]; let dy = b[1] - a[1];
        let denom = (dx * dx + dy * dy).sqrt().max(0.0001);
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
    keep.iter().enumerate().filter_map(|(i, keep)| keep.then_some(i)).collect()
}

fn fit_circle(points: &[[f32; 2]]) -> Option<([f32; 2], f32, f32)> {
    if points.len() < 4 { return None; }
    let n = points.len() as f64;
    let mut sx = 0.0; let mut sy = 0.0;
    let mut sxx = 0.0; let mut syy = 0.0; let mut sxy = 0.0;
    let mut sxz = 0.0; let mut syz = 0.0; let mut sz = 0.0;
    for p in points {
        let x = p[0] as f64; let y = p[1] as f64;
        let z = x * x + y * y;
        sx += x; sy += y; sxx += x * x; syy += y * y; sxy += x * y;
        sxz += x * z; syz += y * z; sz += z;
    }
    let a = [[2.0 * sxx, 2.0 * sxy, sx], [2.0 * sxy, 2.0 * syy, sy], [2.0 * sx, 2.0 * sy, n]];
    let b = [sxz, syz, sz];
    let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
        - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
        + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
    if det.abs() < 1e-9 { return None; }
    let mut sol = [0.0f64; 3];
    for col in 0..3 {
        let mut m = a;
        for row in 0..3 { m[row][col] = b[row]; }
        let d = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        sol[col] = d / det;
    }
    let cx = sol[0]; let cy = sol[1];
    let mut radius_sum = 0.0f64;
    for p in points {
        radius_sum += ((p[0] as f64 - cx).powi(2) + (p[1] as f64 - cy).powi(2)).sqrt();
    }
    let r = radius_sum / points.len() as f64;
    if !r.is_finite() || r < 3.0 { return None; }
    let mut residual = 0.0f64;
    for p in points {
        let d = ((p[0] as f64 - cx).powi(2) + (p[1] as f64 - cy).powi(2)).sqrt();
        residual += (d - r).abs();
    }
    let residual = (residual / points.len() as f64) as f32;
    Some(([cx as f32, cy as f32], r as f32, residual))
}

fn arc_curves(center: [f32; 2], radius: f32, start: [f32; 2], end: [f32; 2], sweep: f32) -> Vec<[f32; 6]> {
    if sweep.abs() < 0.05 || sweep.abs() > std::f32::consts::TAU * 1.01 { return Vec::new(); }
    let a0 = (start[1] - center[1]).atan2(start[0] - center[0]);
    let mut curves: Vec<[f32; 6]> = Vec::new();
    let segments = (sweep.abs() / std::f32::consts::FRAC_PI_2).ceil().max(1.0) as usize;
    let step = sweep / segments as f32;
    let k = (4.0 / 3.0) * (step / 4.0).tan();
    let mut curves = Vec::new();
    let mut angle = a0;
    let mut from = start;
    for i in 0..segments {
        let next_angle = if i + 1 == segments { a0 + sweep } else { angle + step };
        let to = [center[0] + radius * next_angle.cos(), center[1] + radius * next_angle.sin()];
        let c1 = [from[0] - k * radius * angle.sin(), from[1] + k * radius * angle.cos()];
        let c2 = [to[0] + k * radius * next_angle.sin(), to[1] - k * radius * next_angle.cos()];
        curves.push([c1[0], c1[1], c2[0], c2[1], to[0], to[1]]);
        angle = next_angle;
        from = to;
    }
    if let Some(last) = curves.last_mut() {
        last[4] = end[0];
        last[5] = end[1];
    }
    curves
}

fn signed_sweep(center: [f32; 2], span: &[[f32; 2]]) -> f32 {
    let mut total = 0.0f32;
    let mut previous = (span[0][1] - center[1]).atan2(span[0][0] - center[0]);
    for p in span.iter().skip(1) {
        let current = (p[1] - center[1]).atan2(p[0] - center[0]);
        let mut delta = current - previous;
        while delta > std::f32::consts::PI { delta -= std::f32::consts::TAU; }
        while delta < -std::f32::consts::PI { delta += std::f32::consts::TAU; }
        total += delta;
        previous = current;
    }
    total
}

fn span_cubics(points: &[[f32; 2]]) -> Vec<[f32; 6]> {
    if points.len() < 2 { return Vec::new(); }
    let mut curves = Vec::new();
    for i in 0..points.len() - 1 {
        let p0 = points[i.saturating_sub(1)];
        let p1 = points[i];
        let p2 = points[i + 1];
        let p3 = points[(i + 2).min(points.len() - 1)];
        curves.push([
            p1[0] + (p2[0] - p0[0]) / 6.0, p1[1] + (p2[1] - p0[1]) / 6.0,
            p2[0] - (p3[0] - p1[0]) / 6.0, p2[1] - (p3[1] - p1[1]) / 6.0,
            p2[0], p2[1],
        ]);
    }
    curves
}

/// Fit a closed contour.  Straight spans become exact lines, near-circular
/// spans become arc cubics, everything else becomes a single cubic span.
pub fn fit_closed(points: &[[f32; 2]], tolerance: f32) -> FittedContour {
    let mut input = points.to_vec();
    if input.len() > 1 && input.first() == input.last() { input.pop(); }
    if input.len() < 3 {
        return FittedContour { points: input, curves: Vec::new(), primitives: Vec::new() };
    }
    let indices = rdp(&input, tolerance.max(0.4));
    if indices.len() < 2 {
        return FittedContour { points: input, curves: Vec::new(), primitives: Vec::new() };
    }
    let mut anchors: Vec<[f32; 2]> = indices.iter().map(|i| input[*i]).collect();
    let mut curves = Vec::new();
    let mut primitives = Vec::new();
    for pair in 0..anchors.len() {
        let next = (pair + 1) % anchors.len();
        let start_index = indices[pair];
        let end_index = indices[next];
        let span: Vec<[f32; 2]> = if end_index > start_index {
            input[start_index..=end_index].to_vec()
        } else {
            let mut v = input[start_index..].to_vec();
            v.extend_from_slice(&input[..=end_index]);
            v
        };
        let a = anchors[pair];
        let b = anchors[next];
        let chord = dist(a, b).max(0.001);
        let line_error = span.iter().map(|p| {
            let t = (((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (chord * chord)).clamp(0.0, 1.0);
            dist(*p, [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
        }).fold(0.0f32, f32::max);
        if let Some((center, radius, residual)) = fit_circle(&span) {
            let sweep = signed_sweep(center, &span);
            if residual <= 1.2 && chord > 4.0 && sweep.abs() > 0.25 {
                let arc = arc_curves(center, radius, a, b, sweep);
                if !arc.is_empty() {
                    curves.extend(arc);
                    primitives.push(Primitive::Arc);
                    continue;
                }
            }
        }
        if line_error <= tolerance.max(0.5) {
            curves.push([a[0] + (b[0] - a[0]) / 3.0, a[1] + (b[1] - a[1]) / 3.0,
                         a[0] + (b[0] - a[0]) * 2.0 / 3.0, a[1] + (b[1] - a[1]) * 2.0 / 3.0, b[0], b[1]]);
            primitives.push(Primitive::Line);
            continue;
        }
        // Curved spans must follow their original points; a chord-only cubic
        // would cut across hair strands and thin structures.
        curves.extend(span_cubics(&span));
        primitives.push(Primitive::Cubic);
    }
    if anchors.len() > 1 && anchors.first() == anchors.last() { anchors.pop(); }
    FittedContour { points: anchors, curves, primitives }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangle_becomes_four_lines() {
        let points = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let fitted = fit_closed(&points, 0.8);
        assert_eq!(fitted.points.len(), 4);
        assert_eq!(fitted.primitives, vec![Primitive::Line; 4]);
    }

    #[test]
    fn circle_becomes_arcs() {
        let points: Vec<[f32; 2]> = (0..64).map(|i| {
            let a = i as f32 / 64.0 * std::f32::consts::TAU;
            [50.0 + 20.0 * a.cos(), 50.0 + 20.0 * a.sin()]
        }).collect();
        let fitted = fit_closed(&points, 1.0);
        assert!(fitted.primitives.contains(&Primitive::Arc), "{:?}", fitted.primitives);
        assert!(fitted.curves.len() < 24);
    }
}
