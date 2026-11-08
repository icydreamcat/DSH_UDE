//! Fit an ordered polyline with piecewise cubic Beziers.
//!
//! Seed boundaries are pixel staircases. Interpolating every point keeps the
//! noise; least-squares fitting returns a compact function with an error budget.

pub struct FittedCurve {
    pub segments: Vec<[[f32; 2]; 4]>,
    pub max_error: f32,
    pub input_points: usize,
}

pub fn fit(points: &[[f32; 2]], tolerance: f32, max_segments: usize) -> FittedCurve {
    let mut segments = Vec::new();
    let mut errors = Vec::new();
    if points.len() >= 2 {
        fit_recursive(points, tolerance.max(0.05), max_segments.max(1), 0, &mut segments, &mut errors);
    }
    FittedCurve {
        segments,
        max_error: errors.iter().copied().fold(0.0f32, f32::max),
        input_points: points.len(),
    }
}

fn fit_recursive(
    points: &[[f32; 2]],
    tolerance: f32,
    max_segments: usize,
    depth: usize,
    out: &mut Vec<[[f32; 2]; 4]>,
    errors: &mut Vec<f32>,
) {
    if points.len() < 2 { return; }
    if out.len() >= max_segments {
        out.push(line_segment(points[0], *points.last().unwrap()));
        errors.push(0.0);
        return;
    }
    let (segment, error) = fit_one(points);
    if error <= tolerance || depth >= 12 || points.len() <= 3 {
        out.push(segment);
        errors.push(error);
        return;
    }
    let mut split = 1usize;
    let mut worst = -1.0f32;
    for index in 1..points.len() - 1 {
        let distance = point_to_bezier(points[index], &segment);
        if distance > worst { worst = distance; split = index; }
    }
    if split == 0 || split >= points.len() - 1 {
        out.push(segment);
        errors.push(error);
        return;
    }
    fit_recursive(&points[..=split], tolerance, max_segments, depth + 1, out, errors);
    fit_recursive(&points[split..], tolerance, max_segments, depth + 1, out, errors);
}

fn line_segment(a: [f32; 2], b: [f32; 2]) -> [[f32; 2]; 4] {
    [
        a,
        [a[0] + (b[0] - a[0]) / 3.0, a[1] + (b[1] - a[1]) / 3.0],
        [a[0] + (b[0] - a[0]) * 2.0 / 3.0, a[1] + (b[1] - a[1]) * 2.0 / 3.0],
        b,
    ]
}

fn fit_one(points: &[[f32; 2]]) -> ([[f32; 2]; 4], f32) {
    let n = points.len();
    let p0 = points[0];
    let p3 = points[n - 1];
    let mut lengths = vec![0.0f32; n];
    for i in 1..n {
        let dx = points[i][0] - points[i - 1][0];
        let dy = points[i][1] - points[i - 1][1];
        lengths[i] = lengths[i - 1] + (dx * dx + dy * dy).sqrt();
    }
    let total = lengths[n - 1].max(0.0001);
    let mut c00 = 0.0f32; let mut c01 = 0.0f32; let mut c11 = 0.0f32;
    let mut x0 = 0.0f32; let mut x1 = 0.0f32;
    let mut y0 = 0.0f32; let mut y1 = 0.0f32;
    for i in 1..n - 1 {
        let t = lengths[i] / total;
        let mt = 1.0 - t;
        let b0 = mt * mt * mt;
        let b1 = 3.0 * mt * mt * t;
        let b2 = 3.0 * mt * t * t;
        let b3 = t * t * t;
        let tx = points[i][0] - b0 * p0[0] - b3 * p3[0];
        let ty = points[i][1] - b0 * p0[1] - b3 * p3[1];
        c00 += b1 * b1; c01 += b1 * b2; c11 += b2 * b2;
        x0 += b1 * tx; x1 += b2 * tx;
        y0 += b1 * ty; y1 += b2 * ty;
    }
    let det = c00 * c11 - c01 * c01;
    let (p1, p2) = if det.abs() > 0.00001 {
        (
            [(x0 * c11 - x1 * c01) / det, (y0 * c11 - y1 * c01) / det],
            [(x1 * c00 - x0 * c01) / det, (y1 * c00 - y0 * c01) / det],
        )
    } else {
        (
            [p0[0] + (p3[0] - p0[0]) / 3.0, p0[1] + (p3[1] - p0[1]) / 3.0],
            [p0[0] + (p3[0] - p0[0]) * 2.0 / 3.0, p0[1] + (p3[1] - p0[1]) * 2.0 / 3.0],
        )
    };
    let segment = [p0, p1, p2, p3];
    let error = points.iter().map(|point| point_to_bezier(*point, &segment)).fold(0.0f32, f32::max);
    (segment, error)
}

fn point_to_bezier(point: [f32; 2], segment: &[[f32; 2]; 4]) -> f32 {
    let mut best = f32::MAX;
    for step in 0..=32 {
        let t = step as f32 / 32.0;
        let mt = 1.0 - t;
        let b0 = mt * mt * mt; let b1 = 3.0 * mt * mt * t; let b2 = 3.0 * mt * t * t; let b3 = t * t * t;
        let x = b0 * segment[0][0] + b1 * segment[1][0] + b2 * segment[2][0] + b3 * segment[3][0];
        let y = b0 * segment[0][1] + b1 * segment[1][1] + b2 * segment[2][1] + b3 * segment[3][1];
        let dx = x - point[0]; let dy = y - point[1];
        best = best.min(dx * dx + dy * dy);
    }
    best.sqrt()
}
