//! UDE boundary substrate: continuous edge evidence + alpha matte.
//!
//! This crate is deliberately independent of vectorization, masks and AI tools.
//! They all consume the same alpha / edge field instead of inventing their own
//! per-pixel edge rules.

use image::RgbaImage;
use std::collections::VecDeque;

pub mod adaptive_fit;
pub mod boundary;
pub mod boundary_denoise;
pub mod contour;
pub mod curve;
pub mod magic_wand;
pub mod pen;
pub mod region_graph;
pub mod sample;
pub mod selection;
pub mod trimap;
pub mod wand_multi;
pub use selection::*;

#[derive(Debug, Clone)]
pub struct EdgeField {
    pub width: u32,
    pub height: u32,
    /// 0..1 edge probability, never hard-thresholded.
    pub values: Vec<f32>,
}

impl EdgeField {
    pub fn at(&self, x: u32, y: u32) -> f32 {
        self.values[(y * self.width + x) as usize]
    }

    /// Gaussian-smoothed edge evidence.  High-resolution resampling turns
    /// compression speckle into strong single-pixel maxima; fitting should use
    /// a stable low-frequency edge, not the loudest pixel.
    pub fn smoothed(&self, sigma: f32) -> Self {
        if sigma <= 0.01 { return self.clone(); }
        let radius = (sigma * 3.0).ceil() as i32;
        let mut kernel = Vec::new();
        let mut sum = 0.0f32;
        for i in -radius..=radius {
            let w = (-(i * i) as f32 / (2.0 * sigma * sigma)).exp();
            kernel.push(w); sum += w;
        }
        for w in &mut kernel { *w /= sum; }
        let w = self.width as i32; let h = self.height as i32;
        let mut temp = vec![0.0f32; self.values.len()];
        for y in 0..h {
            for x in 0..w {
                let mut acc = 0.0;
                for (k, weight) in kernel.iter().enumerate() {
                    let xx = (x + k as i32 - radius).clamp(0, w - 1);
                    acc += self.values[(y * w + xx) as usize] * weight;
                }
                temp[(y * w + x) as usize] = acc;
            }
        }
        let mut values = vec![0.0f32; self.values.len()];
        for y in 0..h {
            for x in 0..w {
                let mut acc = 0.0;
                for (k, weight) in kernel.iter().enumerate() {
                    let yy = (y + k as i32 - radius).clamp(0, h - 1);
                    acc += temp[(yy * w + x) as usize] * weight;
                }
                values[(y * w + x) as usize] = acc;
            }
        }
        Self { width: self.width, height: self.height, values }
    }

    /// Luminance + chroma gradient magnitude, normalized to the 95th
    /// percentile so a few specular pixels do not flatten the field.
    pub fn from_image(image: &RgbaImage) -> Self {
        let width = image.width();
        let height = image.height();
        let n = (width * height) as usize;
        let mut luma = vec![0.0f32; n];
        for y in 0..height {
            for x in 0..width {
                let p = image.get_pixel(x, y);
                luma[(y * width + x) as usize] =
                    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
            }
        }
        let px = |x: i32, y: i32| {
            let x = x.clamp(0, width as i32 - 1) as u32;
            let y = y.clamp(0, height as i32 - 1) as u32;
            image.get_pixel(x, y)
        };
        let mut values = vec![0.0f32; n];
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let lx = luma[(y * width as i32 + (x + 1).min(width as i32 - 1)) as usize]
                    - luma[(y * width as i32 + (x - 1).max(0)) as usize];
                let ly = luma[((y + 1).min(height as i32 - 1) * width as i32 + x) as usize]
                    - luma[((y - 1).max(0) * width as i32 + x) as usize];
                let left = px(x - 1, y); let right = px(x + 1, y);
                let up = px(x, y - 1); let down = px(x, y + 1);
                let cx = (right[0] as f32 - left[0] as f32).abs()
                    + (right[1] as f32 - left[1] as f32).abs()
                    + (right[2] as f32 - left[2] as f32).abs();
                let cy = (down[0] as f32 - up[0] as f32).abs()
                    + (down[1] as f32 - up[1] as f32).abs()
                    + (down[2] as f32 - up[2] as f32).abs();
                values[(y * width as i32 + x) as usize] = (lx * lx + ly * ly).sqrt() + 0.25 * (cx + cy);
            }
        }
        let mut sorted: Vec<f32> = values.iter().copied().filter(|v| v.is_finite()).collect();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let p95 = sorted.get((sorted.len() as f32 * 0.95) as usize).copied().unwrap_or(1.0).max(0.0001);
        for value in &mut values { *value = (*value / p95).clamp(0.0, 1.0); }
        Self { width, height, values }
    }
}

pub type AlphaMatte = AlphaPlane;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrimapValue {
    Background,
    Foreground,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct AlphaPlane {
    pub width: u32,
    pub height: u32,
    /// 0 = background, 1 = foreground, soft in between.
    pub alpha: Vec<f32>,
    /// Per-pixel matte confidence; low confidence must not be used as a hard
    /// geometric boundary.
    pub confidence: Vec<f32>,
}

#[derive(Debug, Clone, Copy)]
pub struct MatteOptions {
    pub smooth_radius: u32,
    pub min_color_distance: f32,
}

impl Default for MatteOptions {
    fn default() -> Self {
        Self { smooth_radius: 2, min_color_distance: 8.0 }
    }
}

/// Color-line matte for a trimap.  Foreground/background colors are estimated
/// from known pixels, then each unknown pixel is projected onto the F-B line.
pub fn alpha_from_trimap(
    image: &RgbaImage,
    trimap: &[TrimapValue],
    options: MatteOptions,
) -> AlphaMatte {
    let width = image.width();
    let height = image.height();
    let n = (width * height) as usize;
    let mut fg = [0.0f64; 3];
    let mut bg = [0.0f64; 3];
    let mut fg_count = 0u64;
    let mut bg_count = 0u64;
    for i in 0..n.min(trimap.len()) {
        let p = image.get_pixel((i as u32) % width, (i as u32) / width);
        match trimap[i] {
            TrimapValue::Foreground => { for c in 0..3 { fg[c] += p[c] as f64; } fg_count += 1; }
            TrimapValue::Background => { for c in 0..3 { bg[c] += p[c] as f64; } bg_count += 1; }
            TrimapValue::Unknown => {}
        }
    }
    let global_fg = if fg_count > 0 { [fg[0] / fg_count as f64, fg[1] / fg_count as f64, fg[2] / fg_count as f64] } else { [255.0, 255.0, 255.0] };
    let global_bg = if bg_count > 0 { [bg[0] / bg_count as f64, bg[1] / bg_count as f64, bg[2] / bg_count as f64] } else { [0.0, 0.0, 0.0] };

    // Nearest known foreground/background source per pixel.  This is the
    // structural difference from a global F/B projection: each unknown pixel
    // gets its own local colour line.
    let nearest = |target: TrimapValue| -> Vec<Option<usize>> {
        let mut nearest = vec![None; n];
        let mut queue = VecDeque::new();
        for i in 0..n.min(trimap.len()) {
            if trimap[i] == target { nearest[i] = Some(i); queue.push_back(i); }
        }
        while let Some(i) = queue.pop_front() {
            let x = i as i32 % width as i32;
            let y = i as i32 / width as i32;
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let nx = x + dx; let ny = y + dy;
                if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                let ni = (ny * width as i32 + nx) as usize;
                if nearest[ni].is_none() { nearest[ni] = nearest[i]; queue.push_back(ni); }
            }
        }
        nearest
    };
    let nearest_fg = nearest(TrimapValue::Foreground);
    let nearest_bg = nearest(TrimapValue::Background);
    let color_at = |index: usize| {
        let p = image.get_pixel((index as u32) % width, (index as u32) / width);
        [p[0] as f64, p[1] as f64, p[2] as f64]
    };
    let mut alpha = vec![0.0f32; n];
    let mut confidence = vec![0.0f32; n];
    for i in 0..n.min(trimap.len()) {
        match trimap[i] {
            TrimapValue::Foreground => { alpha[i] = 1.0; confidence[i] = 1.0; }
            TrimapValue::Background => { alpha[i] = 0.0; confidence[i] = 1.0; }
            TrimapValue::Unknown => {
                let f = nearest_fg[i].map(color_at).unwrap_or(global_fg);
                let b = nearest_bg[i].map(color_at).unwrap_or(global_bg);
                let direction = [f[0] - b[0], f[1] - b[1], f[2] - b[2]];
                let separation = (direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2]).sqrt();
                if separation < options.min_color_distance.max(0.001) as f64 {
                    alpha[i] = 0.5;
                    confidence[i] = 0.0;
                    continue;
                }
                let v = color_at(i);
                let t = ((v[0] - b[0]) * direction[0]
                    + (v[1] - b[1]) * direction[1]
                    + (v[2] - b[2]) * direction[2]) / (separation * separation);
                let t = t.clamp(0.0, 1.0);
                alpha[i] = t as f32;
                let projected = [b[0] + direction[0] * t, b[1] + direction[1] * t, b[2] + direction[2] * t];
                let residual = ((v[0] - projected[0]).powi(2) + (v[1] - projected[1]).powi(2) + (v[2] - projected[2]).powi(2)).sqrt() as f32;
                let color_confidence = (separation as f32 / (options.min_color_distance.max(0.001) * 2.0)).clamp(0.0, 1.0);
                let residual_confidence = (1.0 - residual / (separation as f32 * 0.5).max(8.0)).clamp(0.0, 1.0);
                confidence[i] = color_confidence * residual_confidence;
            }
        }
    }
    let radius = options.smooth_radius as i32;
    if radius > 0 {
        let src = alpha.clone();
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let i = (y * width as i32 + x) as usize;
                if trimap.get(i).copied().unwrap_or(TrimapValue::Unknown) != TrimapValue::Unknown { continue; }
                let center = image.get_pixel(x as u32, y as u32);
                let mut sum = 0.0f32; let mut weight_sum = 0.0f32;
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        let nx = x + dx; let ny = y + dy;
                        if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                        let p = image.get_pixel(nx as u32, ny as u32);
                        let dr = p[0] as f32 - center[0] as f32;
                        let dg = p[1] as f32 - center[1] as f32;
                        let db = p[2] as f32 - center[2] as f32;
                        let weight = (-(dr * dr + dg * dg + db * db) / (2.0 * 12.0 * 12.0)).exp();
                        sum += src[(ny * width as i32 + nx) as usize] * weight;
                        weight_sum += weight;
                    }
                }
                alpha[i] = sum / weight_sum.max(1e-6);
            }
        }
    }
    AlphaPlane { width, height, alpha, confidence }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn edge_field_finds_color_boundary() {
        let mut image = RgbaImage::from_pixel(16, 8, Rgba([0, 0, 0, 255]));
        for y in 0..8 { for x in 8..16 { image.put_pixel(x, y, Rgba([255, 255, 255, 255])); } }
        let field = EdgeField::from_image(&image);
        assert!(field.at(8, 4) > field.at(2, 4));
        assert!(field.at(8, 4) > 0.5);
    }

    #[test]
    fn trimap_produces_soft_alpha() {
        let mut image = RgbaImage::new(12, 4);
        for y in 0..4 {
            for x in 0..12 {
                image.put_pixel(x, y, Rgba([(x * 20) as u8, (x * 20) as u8, (x * 20) as u8, 255]));
            }
        }
        let mut trimap = vec![TrimapValue::Background; 48];
        for y in 0..4 { for x in 8..12 { trimap[y * 12 + x] = TrimapValue::Foreground; } }
        for y in 0..4 { for x in 5..8 { trimap[y * 12 + x] = TrimapValue::Unknown; } }
        let matte = alpha_from_trimap(&image, &trimap, MatteOptions::default());
        assert!(matte.alpha[6] > 0.0 && matte.alpha[6] < 1.0);
    }
}
