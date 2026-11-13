//! Magic-wand style contiguous selection.
//!
//! Flood fill from a seed; pixels within `tolerance` join the selection, edge
//! pixels within an outer band become partial (anti-aliased) selection.

use image::RgbaImage;

#[derive(Debug, Clone)]
pub struct MagicWand {
    pub width: u32,
    pub height: u32,
    /// 0..1 selection; partial values live on the edge band.
    pub alpha: Vec<f32>,
}

pub fn magic_wand(image: &RgbaImage, seed: (u32, u32), tolerance: f32) -> MagicWand {
    let (w, h) = image.dimensions();
    let seed_color = image.get_pixel(seed.0.min(w - 1), seed.1.min(h - 1));
    let seed_color = [seed_color[0] as f32, seed_color[1] as f32, seed_color[2] as f32];
    let tol = tolerance.max(1.0);
    let mut alpha = vec![0.0f32; (w * h) as usize];
    let mut visited = vec![false; (w * h) as usize];
    let mut stack = vec![seed];
    while let Some((x, y)) = stack.pop() {
        let i = (y * w + x) as usize;
        if visited[i] { continue; }
        visited[i] = true;
        let p = image.get_pixel(x, y);
        let d = ((p[0] as f32 - seed_color[0]).powi(2) + (p[1] as f32 - seed_color[1]).powi(2) + (p[2] as f32 - seed_color[2]).powi(2)).sqrt();
        if d <= tol {
            alpha[i] = 1.0;
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let nx = x as i32 + dx; let ny = y as i32 + dy;
                if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                    let ni = (ny as u32 * w + nx as u32) as usize;
                    if !visited[ni] { stack.push((nx as u32, ny as u32)); }
                }
            }
        } else if d <= tol * 1.5 {
            // anti-aliased edge: partial selection, do not grow through it.
            alpha[i] = (1.0 - (d - tol) / (tol * 0.5)).clamp(0.0, 1.0);
        }
    }
    MagicWand { width: w, height: h, alpha }
}
