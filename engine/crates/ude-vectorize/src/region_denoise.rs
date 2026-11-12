//! Region-adaptive denoise.
//!
//! Flat, large regions tolerate stronger smoothing; small or high-variance
//! regions keep their detail.  Filtering never crosses a label boundary, so
//! holes and silhouette topology are preserved.

use image::{Rgba, RgbaImage};

#[derive(Debug, Clone, Copy)]
pub struct RegionDenoiseOptions {
    /// Regions below this area are left untouched.
    pub min_area: usize,
    /// Regions above this colour variance get a smaller radius.
    pub max_variance: f32,
    pub detail_amount: f32,
}

impl Default for RegionDenoiseOptions {
    fn default() -> Self {
        Self { min_area: 64, max_variance: 18.0, detail_amount: 0.25 }
    }
}

pub fn denoise(image: &RgbaImage, labels: &[usize], options: RegionDenoiseOptions) -> RgbaImage {
    let width = image.width() as usize;
    let height = image.height() as usize;
    let n = width * height;
    if labels.len() != n { return image.clone(); }
    let mut area = vec![0usize; labels.iter().copied().max().unwrap_or(0) + 1];
    let mut sum = vec![[0.0f64; 3]; area.len()];
    let mut sum2 = vec![0.0f64; area.len()];
    for i in 0..n {
        let label = labels[i];
        if label == usize::MAX { continue; }
        if label >= area.len() { continue; }
        let p = image.get_pixel((i % width) as u32, (i / width) as u32);
        area[label] += 1;
        for c in 0..3 { sum[label][c] += p[c] as f64; }
        let luma = (0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64);
        sum2[label] += luma * luma;
    }
    let mut radius = vec![0usize; area.len()];
    for label in 0..area.len() {
        if area[label] < options.min_area { continue; }
        let mean = (sum[label][0] + sum[label][1] + sum[label][2]) / (3.0 * area[label].max(1) as f64);
        let variance = (sum2[label] / area[label].max(1) as f64 - mean * mean).max(0.0).sqrt() as f32;
        radius[label] = if variance > options.max_variance { 1 } else if area[label] > 512 { 2 } else { 1 };
    }
    let mut out = RgbaImage::new(width as u32, height as u32);
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let label = labels[i];
            let r = radius.get(label).copied().unwrap_or(0);
            if r == 0 {
                out.put_pixel(x as u32, y as u32, *image.get_pixel(x as u32, y as u32));
                continue;
            }
            let mut accum = [0.0f32; 3];
            let mut count = 0.0f32;
            for dy in -(r as i32)..=(r as i32) {
                for dx in -(r as i32)..=(r as i32) {
                    let nx = x as i32 + dx; let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                    let ni = ny as usize * width + nx as usize;
                    if labels[ni] != label { continue; }
                    let p = image.get_pixel(nx as u32, ny as u32);
                    accum[0] += p[0] as f32; accum[1] += p[1] as f32; accum[2] += p[2] as f32;
                    count += 1.0;
                }
            }
            let c = count.max(1.0);
            let p = image.get_pixel(x as u32, y as u32);
            out.put_pixel(x as u32, y as u32, Rgba([
                (accum[0] / c).round().clamp(0.0, 255.0) as u8,
                (accum[1] / c).round().clamp(0.0, 255.0) as u8,
                (accum[2] / c).round().clamp(0.0, 255.0) as u8,
                p[3],
            ]));
        }
    }
    out
}

/// Denoise low frequencies, then sample the original back in as a detail
/// residual.  This is the "denoise, resample, restore detail" step.
pub fn restore_detail(denoised: &RgbaImage, original: &RgbaImage, amount: f32) -> RgbaImage {
    let width = original.width();
    let height = original.height();
    let low = image::imageops::resize(
        denoised,
        (width / 2).max(1),
        (height / 2).max(1),
        image::imageops::FilterType::Triangle,
    );
    let up = image::imageops::resize(&low, width, height, image::imageops::FilterType::Triangle);
    let amount = amount.clamp(0.0, 1.0);
    let mut out = RgbaImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let a = up.get_pixel(x, y);
            let b = original.get_pixel(x, y);
            out.put_pixel(x, y, Rgba([
                (a[0] as f32 + amount * (b[0] as f32 - a[0] as f32)).round().clamp(0.0, 255.0) as u8,
                (a[1] as f32 + amount * (b[1] as f32 - a[1] as f32)).round().clamp(0.0, 255.0) as u8,
                (a[2] as f32 + amount * (b[2] as f32 - a[2] as f32)).round().clamp(0.0, 255.0) as u8,
                b[3],
            ]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_inside_label_boundary() {
        let mut image = RgbaImage::from_pixel(8, 8, Rgba([10, 10, 10, 255]));
        for y in 0..8 { for x in 4..8 { image.put_pixel(x, y, Rgba([240, 240, 240, 255])); } }
        let mut labels = vec![0usize; 64];
        for y in 0..8 { for x in 4..8 { labels[y * 8 + x] = 1; } }
        let out = denoise(&image, &labels, RegionDenoiseOptions { min_area: 1, max_variance: 100.0, detail_amount: 0.0 });
        assert_eq!(out.get_pixel(3, 3)[0], 10);
        assert_eq!(out.get_pixel(6, 3)[0], 240);
    }
}
