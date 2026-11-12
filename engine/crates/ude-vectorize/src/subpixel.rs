//! Subpixel contour refinement.
//!
//! Label-map boundaries live on integer pixel edges.  Before fitting, slide
//! each contour point along its normal to the local luminance-gradient peak,
//! using parabolic interpolation.  This removes the half-pixel staircase
//! without changing the segmentation.

use image::RgbaImage;

fn luma(image: &RgbaImage, x: f32, y: f32) -> f32 {
    let w = image.width() as i32;
    let h = image.height() as i32;
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let a = image.get_pixel(x0 as u32, y0 as u32);
    let b = image.get_pixel(x1 as u32, y0 as u32);
    let c = image.get_pixel(x0 as u32, y1 as u32);
    let d = image.get_pixel(x1 as u32, y1 as u32);
    let lum = |p: &image::Rgba<u8>| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
    let top = lum(&a) * (1.0 - tx) + lum(&b) * tx;
    let bottom = lum(&c) * (1.0 - tx) + lum(&d) * tx;
    top * (1.0 - ty) + bottom * ty
}

fn gradient(image: &RgbaImage, p: [f32; 2]) -> [f32; 2] {
    let e = 0.7;
    let gx = (luma(image, p[0] + e, p[1]) - luma(image, p[0] - e, p[1])) / (2.0 * e);
    let gy = (luma(image, p[0], p[1] + e) - luma(image, p[0], p[1] - e)) / (2.0 * e);
    [gx, gy]
}

fn refine_point(image: &RgbaImage, point: [f32; 2], normal: [f32; 2], strength: f32) -> [f32; 2] {
    let mut best_t = 0.0f32;
    let mut best_mag = 0.0f32;
    let mut samples = [0.0f32; 9];
    for (i, step) in (-4i32..=4).enumerate() {
        let t = step as f32 * 0.25;
        let g = gradient(image, [point[0] + normal[0] * t, point[1] + normal[1] * t]);
        let mag = (g[0] * g[0] + g[1] * g[1]).sqrt();
        samples[i] = mag;
        if mag > best_mag {
            best_mag = mag;
            best_t = t;
        }
    }
    if best_mag < 4.0 { return point; }
    let index = ((best_t / 0.25).round() as i32 + 4).clamp(1, 7) as usize;
    let left = samples[index - 1];
    let center = samples[index];
    let right = samples[index + 1];
    let denom = left - 2.0 * center + right;
    let delta = if denom.abs() > 0.0001 {
        (0.5 * (left - right) / denom).clamp(-0.75, 0.75) * 0.25
    } else { 0.0 };
    let offset = ((best_t + delta) * strength).clamp(-0.6, 0.6);
    [point[0] + normal[0] * offset, point[1] + normal[1] * offset]
}

/// Refine an open shared boundary segment in place.  Endpoints stay pinned so
/// adjacent segments still meet.
pub fn refine_open(image: &RgbaImage, points: &mut [[f32; 2]], strength: f32) {
    if points.len() < 3 { return; }
    let n = points.len();
    let mut out = points.to_vec();
    for i in 1..n - 1 {
        let prev = points[i - 1];
        let next = points[i + 1];
        let dx = next[0] - prev[0];
        let dy = next[1] - prev[1];
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.001 { continue; }
        let normal = [-dy / len, dx / len];
        out[i] = refine_point(image, points[i], normal, strength);
    }
    points.copy_from_slice(&out);
}

/// Refine a closed contour in place.  Endpoints are not duplicated.
pub fn refine_closed(image: &RgbaImage, points: &mut [[f32; 2]], strength: f32) {
    if points.len() < 4 { return; }
    let n = points.len();
    let mut out = points.to_vec();
    for i in 0..n {
        let prev = points[(i + n - 1) % n];
        let next = points[(i + 1) % n];
        let dx = next[0] - prev[0];
        let dy = next[1] - prev[1];
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.001 { continue; }
        let normal = [-dy / len, dx / len];
        out[i] = refine_point(image, points[i], normal, strength);
    }
    points.copy_from_slice(&out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn vertical_edge_pulls_boundary_to_gradient_peak() {
        let mut image = RgbaImage::from_pixel(32, 8, Rgba([0, 0, 0, 255]));
        for y in 0..8 { for x in 16..32 { image.put_pixel(x, y, Rgba([255, 255, 255, 255])); } }
        let mut points = vec![[16.0, 2.0], [16.0, 6.0], [20.0, 6.0], [20.0, 2.0]];
        refine_closed(&image, &mut points, 1.0);
        assert!((points[0][0] - 15.5).abs() < 0.8, "got {:?}", points[0]);
    }
}
