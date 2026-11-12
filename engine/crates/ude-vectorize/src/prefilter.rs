//! P0: edge-preserving prefilter.
//!
//! Bilateral filter: spatial Gaussian × colour Gaussian.  It removes raster
//! noise while keeping strong edges, unlike a plain blur that destroys line
//! structure.

use image::{Rgba, RgbaImage};

#[derive(Debug, Clone)]
pub struct BilateralOptions {
    pub radius: u32,
    pub sigma_space: f32,
    pub sigma_color: f32,
}

impl Default for BilateralOptions {
    fn default() -> Self {
        Self { radius: 2, sigma_space: 2.0, sigma_color: 24.0 }
    }
}

pub fn bilateral(image: &RgbaImage, options: &BilateralOptions) -> RgbaImage {
    let (width, height) = image.dimensions();
    let radius = options.radius.max(1) as i32;
    let mut out = RgbaImage::new(width, height);
    let spatial_denom = 2.0 * options.sigma_space * options.sigma_space;
    let color_denom = 2.0 * options.sigma_color * options.sigma_color;
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let center = image.get_pixel(x as u32, y as u32);
            let mut sum = [0.0f32; 3];
            let mut weight_sum = 0.0f32;
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    let nx = x + dx; let ny = y + dy;
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                    let p = image.get_pixel(nx as u32, ny as u32);
                    let spatial = ((dx * dx + dy * dy) as f32 / spatial_denom).exp();
                    let dr = p[0] as f32 - center[0] as f32;
                    let dg = p[1] as f32 - center[1] as f32;
                    let db = p[2] as f32 - center[2] as f32;
                    let color = ((dr * dr + dg * dg + db * db) / color_denom).exp();
                    let weight = spatial * color;
                    sum[0] += p[0] as f32 * weight;
                    sum[1] += p[1] as f32 * weight;
                    sum[2] += p[2] as f32 * weight;
                    weight_sum += weight;
                }
            }
            let w = weight_sum.max(0.0001);
            out.put_pixel(x as u32, y as u32, Rgba([
                (sum[0] / w).round().clamp(0.0, 255.0) as u8,
                (sum[1] / w).round().clamp(0.0, 255.0) as u8,
                (sum[2] / w).round().clamp(0.0, 255.0) as u8,
                center[3],
            ]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impulse_noise_is_reduced() {
        let mut image = RgbaImage::from_pixel(9, 9, Rgba([200, 40, 40, 255]));
        image.put_pixel(4, 4, Rgba([255, 255, 255, 255]));
        let out = bilateral(&image, &BilateralOptions { radius: 2, sigma_space: 2.0, sigma_color: 30.0 });
        let center = out.get_pixel(4, 4);
        assert!(center[1] < 200, "white impulse should be pulled toward red");
    }

    #[test]
    fn strong_edge_is_preserved() {
        let mut image = RgbaImage::from_pixel(10, 10, Rgba([220, 30, 30, 255]));
        for y in 0..10 { for x in 5..10 { image.put_pixel(x, y, Rgba([30, 30, 220, 255])); } }
        let out = bilateral(&image, &BilateralOptions::default());
        let left = out.get_pixel(2, 5);
        let right = out.get_pixel(8, 5);
        assert!(left[0] > 150 && right[2] > 150, "edge must stay red/blue");
    }
}

#[derive(Debug, Clone)]
pub struct GuidedOptions {
    pub radius: u32,
    pub eps: f32,
}

impl Default for GuidedOptions {
    fn default() -> Self {
        Self { radius: 4, eps: 100.0 }
    }
}

/// Self-guided filter using luminance as the guide for all three channels.
pub fn guided(image: &RgbaImage, options: &GuidedOptions) -> RgbaImage {
    let (width, height) = image.dimensions();
    let n = (width * height) as usize;
    let radius = options.radius.max(1) as i32;
    let eps = options.eps.max(0.0001);
    let mut guide = vec![0.0f32; n];
    for y in 0..height {
        for x in 0..width {
            let p = image.get_pixel(x, y);
            guide[y as usize * width as usize + x as usize] =
                0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        }
    }
    let mean_i = box_mean(&guide, width, height, radius);
    let mut out = RgbaImage::new(width, height);
    for channel in 0..3 {
        let mut p = vec![0.0f32; n];
        for y in 0..height {
            for x in 0..width {
                p[y as usize * width as usize + x as usize] = image.get_pixel(x, y)[channel] as f32;
            }
        }
        let mean_p = box_mean(&p, width, height, radius);
        let mut ip = vec![0.0f32; n];
        let mut ii = vec![0.0f32; n];
        for i in 0..n { ip[i] = guide[i] * p[i]; ii[i] = guide[i] * guide[i]; }
        let mean_ip = box_mean(&ip, width, height, radius);
        let mean_ii = box_mean(&ii, width, height, radius);
        let mut a = vec![0.0f32; n];
        let mut b = vec![0.0f32; n];
        for i in 0..n {
            let var = mean_ii[i] - mean_i[i] * mean_i[i];
            let cov = mean_ip[i] - mean_i[i] * mean_p[i];
            a[i] = cov / (var + eps);
            b[i] = mean_p[i] - a[i] * mean_i[i];
        }
        let mean_a = box_mean(&a, width, height, radius);
        let mean_b = box_mean(&b, width, height, radius);
        for y in 0..height {
            for x in 0..width {
                let i = y as usize * width as usize + x as usize;
                let value = (mean_a[i] * guide[i] + mean_b[i]).round().clamp(0.0, 255.0) as u8;
                let old = out.get_pixel(x, y);
                let mut rgba = [old[0], old[1], old[2], old[3]];
                rgba[channel] = value;
                out.put_pixel(x, y, Rgba(rgba));
            }
        }
    }
    out
}

fn box_mean(values: &[f32], width: u32, height: u32, radius: i32) -> Vec<f32> {
    let w = width as i32;
    let h = height as i32;
    let mut integral = vec![0.0f64; ((w + 1) * (h + 1)) as usize];
    for y in 0..h {
        let mut row = 0.0f64;
        for x in 0..w {
            row += values[(y * w + x) as usize] as f64;
            let index = ((y + 1) * (w + 1) + (x + 1)) as usize;
            integral[index] = integral[((y) * (w + 1) + (x + 1)) as usize] + row;
        }
    }
    let mut out = vec![0.0f32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let x0 = (x - radius).max(0);
            let y0 = (y - radius).max(0);
            let x1 = (x + radius + 1).min(w);
            let y1 = (y + radius + 1).min(h);
            let area = ((x1 - x0) * (y1 - y0)).max(1) as f64;
            let sum = integral[(y1 * (w + 1) + x1) as usize]
                - integral[(y0 * (w + 1) + x1) as usize]
                - integral[(y1 * (w + 1) + x0) as usize]
                + integral[(y0 * (w + 1) + x0) as usize];
            out[(y * w + x) as usize] = (sum / area) as f32;
        }
    }
    out
}

#[cfg(test)]
mod guided_tests {
    use super::*;

    #[test]
    fn guided_removes_impulse_and_keeps_edge() {
        let mut image = RgbaImage::from_pixel(10, 10, Rgba([220, 30, 30, 255]));
        for y in 0..10 { for x in 5..10 { image.put_pixel(x, y, Rgba([30, 30, 220, 255])); } }
        image.put_pixel(2, 5, Rgba([255, 255, 255, 255]));
        let out = guided(&image, &GuidedOptions::default());
        assert!(out.get_pixel(2, 5)[1] < 200, "impulse should be suppressed");
        assert!(out.get_pixel(2, 5)[0] > 120, "left side should stay reddish");
        assert!(out.get_pixel(8, 5)[2] > 120, "right side should stay blue");
    }
}

/// Deterministic k-means colour quantization.  Small palettes flatten JPEG
/// noise and reduce the number of tiny vector regions.
pub fn quantize(image: &RgbaImage, colors: usize, iterations: usize) -> RgbaImage {
    quantize_masked(image, colors, iterations, None)
}

/// Learn the palette only from low-gradient interior pixels; anti-aliased
/// boundary pixels no longer consume palette slots.
pub fn quantize_interior(image: &RgbaImage, colors: usize, iterations: usize, gradient_limit: f32) -> RgbaImage {
    let (width, height) = image.dimensions();
    let n = (width * height) as usize;
    let mut eligible = vec![true; n];
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let p = |xx: i32, yy: i32| {
                let xx = xx.clamp(0, width as i32 - 1) as u32;
                let yy = yy.clamp(0, height as i32 - 1) as u32;
                let q = image.get_pixel(xx, yy);
                0.299 * q[0] as f32 + 0.587 * q[1] as f32 + 0.114 * q[2] as f32
            };
            let gx = p(x + 1, y) - p(x - 1, y);
            let gy = p(x, y + 1) - p(x, y - 1);
            if (gx * gx + gy * gy).sqrt() > gradient_limit { eligible[y as usize * width as usize + x as usize] = false; }
        }
    }
    quantize_masked(image, colors, iterations, Some(&eligible))
}

fn quantize_masked(image: &RgbaImage, colors: usize, iterations: usize, eligible: Option<&[bool]>) -> RgbaImage {
    let colors = colors.clamp(2, 32);
    let (width, height) = image.dimensions();
    let n = (width * height) as usize;
    let step = (n / 20000).max(1);
    let allowed = |index: usize| eligible.map(|mask| mask.get(index).copied().unwrap_or(false)).unwrap_or(true);
    let mut centers: Vec<[f32; 3]> = Vec::new();
    let mut index = 0;
    while centers.len() < colors && index < n {
        if !allowed(index) { index += step; continue; }
        let p = image.get_pixel(index as u32 % width, index as u32 / width);
        let c = [p[0] as f32, p[1] as f32, p[2] as f32];
        if centers.iter().all(|existing| (existing[0] - c[0]).abs() + (existing[1] - c[1]).abs() + (existing[2] - c[2]).abs() > 12.0) {
            centers.push(c);
        }
        index += step;
    }
    while centers.len() < colors { centers.push([255.0, 255.0, 255.0]); }
    for _ in 0..iterations.max(1) {
        let mut sums = vec![[0.0f64; 3]; colors];
        let mut counts = vec![0u64; colors];
        for y in 0..height {
            for x in 0..width {
                let index = y as usize * width as usize + x as usize;
                if !allowed(index) { continue; }
                let p = image.get_pixel(x, y);
                let c = [p[0] as f32, p[1] as f32, p[2] as f32];
                let mut best = 0usize; let mut best_d = f32::MAX;
                for (i, center) in centers.iter().enumerate() {
                    let d = (center[0] - c[0]).powi(2) + (center[1] - c[1]).powi(2) + (center[2] - c[2]).powi(2);
                    if d < best_d { best_d = d; best = i; }
                }
                sums[best][0] += c[0] as f64; sums[best][1] += c[1] as f64; sums[best][2] += c[2] as f64;
                counts[best] += 1;
            }
        }
        for i in 0..colors {
            if counts[i] > 0 {
                centers[i] = [(sums[i][0] / counts[i] as f64) as f32, (sums[i][1] / counts[i] as f64) as f32, (sums[i][2] / counts[i] as f64) as f32];
            }
        }
    }
    let mut out = RgbaImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let p = image.get_pixel(x, y);
            let c = [p[0] as f32, p[1] as f32, p[2] as f32];
            let mut best = 0usize; let mut best_d = f32::MAX;
            for (i, center) in centers.iter().enumerate() {
                let d = (center[0] - c[0]).powi(2) + (center[1] - c[1]).powi(2) + (center[2] - c[2]).powi(2);
                if d < best_d { best_d = d; best = i; }
            }
            let center = centers[best];
            out.put_pixel(x, y, Rgba([center[0] as u8, center[1] as u8, center[2] as u8, p[3]]));
        }
    }
    out
}

#[cfg(test)]
mod quantize_tests {
    use super::*;

    #[test]
    fn quantize_reduces_colour_count() {
        let mut image = RgbaImage::new(8, 8);
        for y in 0..8 { for x in 0..8 { image.put_pixel(x, y, Rgba([(x * 20) as u8, (y * 20) as u8, 100, 255])); } }
        let out = quantize(&image, 2, 4);
        let mut unique = std::collections::HashSet::new();
        for p in out.pixels() { unique.insert((p[0], p[1], p[2])); }
        assert!(unique.len() <= 2);
    }
}
