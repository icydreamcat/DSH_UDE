//! Continuous vector color field.
//!
//! This is deliberately not a stack of region fills.  The field is a grid of
//! editable color control points; the renderer interpolates bilinearly (and can
//! be upgraded to bicubic without changing the data model).

use image::{Rgba, RgbaImage};

#[derive(Debug, Clone)]
pub struct ColorMesh {
    pub width: u32,
    pub height: u32,
    pub cols: usize,
    pub rows: usize,
    /// Row-major control colors, one per grid vertex.
    pub colors: Vec<[u8; 3]>,
}

impl ColorMesh {
    pub fn from_image(image: &RgbaImage, cols: usize, rows: usize) -> Self {
        let cols = cols.max(2);
        let rows = rows.max(2);
        let (width, height) = image.dimensions();
        let mut colors = Vec::with_capacity(cols * rows);
        for row in 0..rows {
            let y = if rows == 1 { 0 } else { (row as f32 / (rows - 1) as f32 * (height - 1) as f32).round() as u32 };
            for col in 0..cols {
                let x = if cols == 1 { 0 } else { (col as f32 / (cols - 1) as f32 * (width - 1) as f32).round() as u32 };
                let p = image.get_pixel(x.min(width - 1), y.min(height - 1));
                colors.push([p[0], p[1], p[2]]);
            }
        }
        Self { width, height, cols, rows, colors }
    }

    fn at(&self, col: usize, row: usize) -> [f32; 3] {
        let c = self.colors[row * self.cols + col];
        [c[0] as f32, c[1] as f32, c[2] as f32]
    }

    /// Bilinear sample in normalized field coordinates.
    pub fn sample(&self, u: f32, v: f32) -> [f32; 3] {
        let u = u.clamp(0.0, 1.0) * (self.cols - 1) as f32;
        let v = v.clamp(0.0, 1.0) * (self.rows - 1) as f32;
        let x0 = u.floor() as usize;
        let y0 = v.floor() as usize;
        let x1 = (x0 + 1).min(self.cols - 1);
        let y1 = (y0 + 1).min(self.rows - 1);
        let tx = u - x0 as f32;
        let ty = v - y0 as f32;
        let a = self.at(x0, y0);
        let b = self.at(x1, y0);
        let c = self.at(x0, y1);
        let d = self.at(x1, y1);
        let top = [a[0] * (1.0 - tx) + b[0] * tx, a[1] * (1.0 - tx) + b[1] * tx, a[2] * (1.0 - tx) + b[2] * tx];
        let bottom = [c[0] * (1.0 - tx) + d[0] * tx, c[1] * (1.0 - tx) + d[1] * tx, c[2] * (1.0 - tx) + d[2] * tx];
        [top[0] * (1.0 - ty) + bottom[0] * ty, top[1] * (1.0 - ty) + bottom[1] * ty, top[2] * (1.0 - ty) + bottom[2] * ty]
    }

    /// Raster preview of the continuous field (not the vector data model).
    pub fn render_preview(&self) -> RgbaImage {
        let mut image = RgbaImage::new(self.width, self.height);
        for y in 0..self.height {
            for x in 0..self.width {
                let u = x as f32 / (self.width - 1).max(1) as f32;
                let v = y as f32 / (self.height - 1).max(1) as f32;
                let c = self.sample(u, v);
                image.put_pixel(x, y, Rgba([c[0].round() as u8, c[1].round() as u8, c[2].round() as u8, 255]));
            }
        }
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bilinear_center_blends_four_colors() {
        let mesh = ColorMesh {
            width: 2, height: 2, cols: 2, rows: 2,
            colors: vec![[255, 0, 0], [0, 0, 255], [0, 255, 0], [255, 255, 255]],
        };
        let c = mesh.sample(0.5, 0.5);
        assert!((c[0] - 127.5).abs() < 2.0);
        assert!((c[1] - 127.5).abs() < 2.0);
        assert!((c[2] - 127.5).abs() < 2.0);
    }

    #[test]
    fn corner_samples_are_exact() {
        let mesh = ColorMesh {
            width: 2, height: 2, cols: 2, rows: 2,
            colors: vec![[255, 0, 0], [0, 0, 255], [0, 255, 0], [255, 255, 255]],
        };
        assert_eq!(mesh.sample(0.0, 0.0).map(|v| v.round() as u8), [255, 0, 0]);
        assert_eq!(mesh.sample(1.0, 1.0).map(|v| v.round() as u8), [255, 255, 255]);
    }
}
