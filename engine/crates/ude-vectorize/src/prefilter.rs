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
pub fn quantize(image: &RgbaImage, max_colors: usize, _iterations: usize) -> RgbaImage {
    let max_colors = max_colors.clamp(2, 256);
    let (width, height) = image.dimensions();
    // 5-bit histogram: actual image colours, not 256 fixed candidates.
    let bins = 32usize;
    let mut sums = vec![[0u64; 3]; bins * bins * bins];
    let mut counts = vec![0u64; bins * bins * bins];
    for p in image.pixels() {
        let r = (p[0] >> 3) as usize; let g = (p[1] >> 3) as usize; let b = (p[2] >> 3) as usize;
        let i = (r * bins + g) * bins + b;
        sums[i][0] += p[0] as u64; sums[i][1] += p[1] as u64; sums[i][2] += p[2] as u64;
        counts[i] += 1;
    }
    let mut entries: Vec<(usize, [f32; 3], u64)> = (0..counts.len())
        .filter(|i| counts[*i] > 0)
        .map(|i| (i, [sums[i][0] as f32 / counts[i] as f32, sums[i][1] as f32 / counts[i] as f32, sums[i][2] as f32 / counts[i] as f32], counts[i]))
        .collect();
    if entries.len() <= max_colors {
        // Nothing to merge: keep the original image exactly.
        return image.clone();
    }
    // Median cut over actual histogram entries.
    let mut boxes: Vec<Vec<usize>> = vec![(0..entries.len()).collect()];
    while boxes.len() < max_colors {
        let mut best = None; let mut best_score = -1.0f32;
        for (bi, b) in boxes.iter().enumerate() {
            if b.len() < 2 { continue; }
            let mut lo = [f32::MAX; 3]; let mut hi = [f32::MIN; 3]; let mut weight = 0u64;
            for &i in b {
                let c = entries[i].1;
                for k in 0..3 { lo[k] = lo[k].min(c[k]); hi[k] = hi[k].max(c[k]); }
                weight += entries[i].2;
            }
            let range = (hi[0]-lo[0]).max(hi[1]-lo[1]).max(hi[2]-lo[2]);
            let score = range * (weight as f32).sqrt();
            if score > best_score { best_score = score; best = Some(bi); }
        }
        let Some(bi) = best else { break; };
        let b = boxes.remove(bi);
        let mut lo = [f32::MAX; 3]; let mut hi = [f32::MIN; 3];
        for &i in &b { let c = entries[i].1; for k in 0..3 { lo[k] = lo[k].min(c[k]); hi[k] = hi[k].max(c[k]); } }
        let axis = (0..3).max_by(|a, b| (hi[*a]-lo[*a]).partial_cmp(&(hi[*b]-lo[*b])).unwrap()).unwrap();
        let mut sorted = b.clone();
        sorted.sort_by(|a, b| entries[*a].1[axis].partial_cmp(&entries[*b].1[axis]).unwrap());
        let total: u64 = sorted.iter().map(|i| entries[*i].2).sum();
        let mut acc = 0u64; let mut split = 1usize;
        for (k, &i) in sorted.iter().enumerate() {
            acc += entries[i].2;
            if acc * 2 >= total { split = (k + 1).clamp(1, sorted.len() - 1); break; }
        }
        boxes.push(sorted[..split].to_vec());
        boxes.push(sorted[split..].to_vec());
    }
    let palette: Vec<[u8; 3]> = boxes.iter().map(|b| {
        let mut sum = [0u64; 3]; let mut n = 0u64;
        for &i in b { sum[0] += (entries[i].1[0] as u64) * entries[i].2; sum[1] += (entries[i].1[1] as u64) * entries[i].2; sum[2] += (entries[i].1[2] as u64) * entries[i].2; n += entries[i].2; }
        [ (sum[0] / n.max(1)) as u8, (sum[1] / n.max(1)) as u8, (sum[2] / n.max(1)) as u8 ]
    }).collect();
    // LUT over 32^3 bins.
    let mut lut = vec![0u8; bins * bins * bins * 3];
    for r in 0..bins { for g in 0..bins { for b in 0..bins {
        let c = [(r as f32 + 0.5) * 8.0, (g as f32 + 0.5) * 8.0, (b as f32 + 0.5) * 8.0];
        let mut best = 0usize; let mut bd = f32::MAX;
        for (pi, p) in palette.iter().enumerate() {
            let d = (p[0] as f32 - c[0]).powi(2) + (p[1] as f32 - c[1]).powi(2) + (p[2] as f32 - c[2]).powi(2);
            if d < bd { bd = d; best = pi; }
        }
        let i = ((r * bins + g) * bins + b) * 3;
        lut[i] = palette[best][0]; lut[i+1] = palette[best][1]; lut[i+2] = palette[best][2];
    }}}
    let mut out = image.clone();
    for p in out.pixels_mut() {
        let r = (p[0] >> 3) as usize; let g = (p[1] >> 3) as usize; let b = (p[2] >> 3) as usize;
        let i = ((r * bins + g) * bins + b) * 3;
        p[0] = lut[i]; p[1] = lut[i+1]; p[2] = lut[i+2];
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
