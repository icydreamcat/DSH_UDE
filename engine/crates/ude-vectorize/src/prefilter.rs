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
