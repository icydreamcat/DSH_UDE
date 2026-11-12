//! Feature-preserving boundary denoise.
//!
//! This is geometric denoising, not image/colour denoising.  A pixel contour
//! has high-frequency staircase noise; smoothing in arc-length scale space
//! removes it while stable tangent discontinuities are kept as corners.

#[derive(Debug, Clone, Copy)]
pub struct BoundaryDenoiseOptions {
    pub resample_step: f32,
    /// Gaussian scale in arc-length pixels.
    pub sigma: f32,
    pub corner_threshold_deg: f32,
    /// Minimum arc-length distance between accepted corners.
    pub min_corner_gap: f32,
}

impl Default for BoundaryDenoiseOptions {
    fn default() -> Self {
        Self { resample_step: 1.0, sigma: 4.0, corner_threshold_deg: 45.0, min_corner_gap: 8.0 }
    }
}

#[derive(Debug, Clone)]
pub struct RegularizedBoundary {
    pub points: Vec<[f32; 2]>,
    pub corners: Vec<usize>,
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn resample_closed(points: &[[f32; 2]], step: f32) -> Vec<[f32; 2]> {
    if points.len() < 4 { return points.to_vec(); }
    let mut input = points.to_vec();
    if dist(input[0], *input.last().unwrap()) < 1e-3 { input.pop(); }
    let n = input.len();
    let mut cum = vec![0.0f32; n + 1];
    for i in 0..n { cum[i + 1] = cum[i] + dist(input[i], input[(i + 1) % n]); }
    let total = cum[n].max(1e-3);
    let count = ((total / step.max(0.1)).ceil() as usize).max(16);
    let mut out = Vec::with_capacity(count);
    let mut segment = 0usize;
    for k in 0..count {
        let target = total * k as f32 / count as f32;
        while segment + 1 < n && cum[segment + 1] < target { segment += 1; }
        let seg_len = (cum[segment + 1] - cum[segment]).max(1e-6);
        let t = ((target - cum[segment]) / seg_len).clamp(0.0, 1.0);
        out.push([
            input[segment][0] + (input[(segment + 1) % n][0] - input[segment][0]) * t,
            input[segment][1] + (input[(segment + 1) % n][1] - input[segment][1]) * t,
        ]);
    }
    out
}

fn gaussian_smooth(points: &[[f32; 2]], sigma: f32) -> Vec<[f32; 2]> {
    if sigma <= 0.0 || points.len() < 4 { return points.to_vec(); }
    let radius = (sigma * 3.0).ceil() as isize;
    let mut kernel = Vec::new();
    let mut sum = 0.0f32;
    for i in -radius..=radius {
        let w = (-0.5 * (i as f32 / sigma).powi(2)).exp();
        kernel.push(w); sum += w;
    }
    for w in &mut kernel { *w /= sum; }
    let n = points.len();
    let mut out = vec![[0.0f32; 2]; n];
    for i in 0..n {
        for (k, w) in kernel.iter().enumerate() {
            let offset = k as isize - radius;
            let j = ((i as isize + offset).rem_euclid(n as isize)) as usize;
            out[i][0] += points[j][0] * w;
            out[i][1] += points[j][1] * w;
        }
    }
    out
}

fn corner_indices(points: &[[f32; 2]], threshold_deg: f32, min_gap: f32) -> Vec<usize> {
    let n = points.len();
    if n < 8 { return Vec::new(); }
    let mut angles = Vec::with_capacity(n);
    for i in 0..n {
        let a = points[i]; let b = points[(i + 1) % n];
        angles.push((b[1] - a[1]).atan2(b[0] - a[0]));
    }
    for i in 1..n {
        while angles[i] - angles[i - 1] > std::f32::consts::PI { angles[i] -= std::f32::consts::TAU; }
        while angles[i] - angles[i - 1] < -std::f32::consts::PI { angles[i] += std::f32::consts::TAU; }
    }
    let window = 3usize;
    let mut score = vec![0.0f32; n];
    for i in 0..n {
        let before = angles[(i + n - window) % n];
        let after = angles[(i + window) % n];
        score[i] = (after - before).abs().to_degrees();
    }
    let mut candidates: Vec<usize> = (0..n).filter(|i| {
        score[*i] >= threshold_deg
            && score[*i] >= score[(*i + n - 1) % n]
            && score[*i] >= score[(*i + 1) % n]
    }).collect();
    candidates.sort_by(|a, b| score[*b].partial_cmp(&score[*a]).unwrap_or(std::cmp::Ordering::Equal));
    let mut accepted: Vec<usize> = Vec::new();
    for candidate in candidates {
        let gap_ok = accepted.iter().all(|other| {
            let d = (candidate as isize - *other as isize).unsigned_abs();
            let d = d.min(n - d) as f32;
            d >= min_gap
        });
        if gap_ok { accepted.push(candidate); }
    }
    accepted.sort_unstable();
    accepted
}

pub fn denoise_boundary(points: &[[f32; 2]], options: BoundaryDenoiseOptions) -> RegularizedBoundary {
    let resampled = resample_closed(points, options.resample_step);
    let smoothed = gaussian_smooth(&resampled, options.sigma);
    let corners = corner_indices(&smoothed, options.corner_threshold_deg, options.min_corner_gap);
    RegularizedBoundary { points: smoothed, corners }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circle(n: usize, r: f32) -> Vec<[f32; 2]> {
        (0..n).map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            [64.0 + r * a.cos(), 64.0 + r * a.sin()]
        }).collect()
    }

    #[test]
    fn smooth_circle_has_no_many_corners() {
        let out = denoise_boundary(&circle(512, 30.0), Default::default());
        assert!(out.corners.len() <= 2, "corners {:?}", out.corners);
    }

    #[test]
    fn concave_polygon_keeps_corners() {
        let points = vec![[20.0,20.0],[108.0,20.0],[108.0,42.0],[70.0,42.0],[70.0,86.0],[108.0,86.0],[108.0,108.0],[20.0,108.0]];
        let out = denoise_boundary(&points, BoundaryDenoiseOptions { sigma: 1.0, ..Default::default() });
        assert!(out.corners.len() >= 4, "corners {:?}", out.corners);
    }
}
