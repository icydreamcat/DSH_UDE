//! Biomimetic soft edge field.
//!
//! Human/Photoshop edges are continuous evidence, not a hard label boundary.
//! This module produces a soft edge probability from luminance + chroma
//! gradients. It does not threshold or vectorise yet.

use std::path::Path;

use image::{GenericImageView, GrayImage, Luma};
use ude_core::{Result, UdeError};

pub struct EdgeField {
    pub image: GrayImage,
    pub width: u32,
    pub height: u32,
    pub mean: f32,
    pub p95: f32,
}

pub fn analyze(reference: &Path, width: u32, height: u32) -> Result<EdgeField> {
    let source = image::open(reference)
        .map_err(|error| UdeError::InvalidDocument(format!("cannot open reference: {error}")))?
        .to_rgba8();
    let source = image::imageops::resize(&source, width, height, image::imageops::FilterType::Lanczos3);
    let (w, h) = source.dimensions();
    let mut luma = vec![0.0f32; (w * h) as usize];
    let mut a = vec![0.0f32; (w * h) as usize];
    let mut b = vec![0.0f32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let p = source.get_pixel(x, y);
            let r = p[0] as f32 / 255.0;
            let g = p[1] as f32 / 255.0;
            let b_ = p[2] as f32 / 255.0;
            let index = (y * w + x) as usize;
            luma[index] = 0.299 * r + 0.587 * g + 0.114 * b_;
            // Cheap chroma opponent channels; sufficient as continuous edge
            // evidence without a full Lab conversion.
            a[index] = r - g;
            b[index] = g - b_;
        }
    }
    let mut magnitude = vec![0.0f32; (w * h) as usize];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let index = (y * w + x) as usize;
            let mut gx = [0.0f32; 3];
            let mut gy = [0.0f32; 3];
            for (channel, values) in [&luma, &a, &b].into_iter().enumerate() {
                let at = |dx: u32, dy: u32| values[((y + dy - 1) * w + (x + dx - 1)) as usize];
                gx[channel] = -at(0, 0) + at(2, 0) - 2.0 * at(0, 1) + 2.0 * at(2, 1) - at(0, 2) + at(2, 2);
                gy[channel] = -at(0, 0) - 2.0 * at(1, 0) - at(2, 0) + at(0, 2) + 2.0 * at(1, 2) + at(2, 2);
            }
            let l = (gx[0] * gx[0] + gy[0] * gy[0]).sqrt();
            let ca = (gx[1] * gx[1] + gy[1] * gy[1]).sqrt();
            let cb = (gx[2] * gx[2] + gy[2] * gy[2]).sqrt();
            magnitude[index] = l.max(ca).max(cb);
        }
    }
    let mut sorted = magnitude.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p95 = sorted[((sorted.len() as f32 * 0.95) as usize).min(sorted.len().saturating_sub(1))].max(0.0001);
    let mean = magnitude.iter().sum::<f32>() / magnitude.len().max(1) as f32;
    let mut image = GrayImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let value = ((magnitude[(y * w + x) as usize] / p95).clamp(0.0, 1.0) * 255.0).round() as u8;
            image.put_pixel(x, y, Luma([value]));
        }
    }
    Ok(EdgeField { image, width: w, height: h, mean, p95 })
}
