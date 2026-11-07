//! Visual review for line-art candidates.
//!
//! Mechanical stroke selection failed because it never looked at the picture.
//! This module clusters candidate strokes by spatial tile and writes a
//! three-panel contact sheet per group: reference / base / line overlay.

use std::collections::BTreeMap;
use std::path::Path;

use image::{GenericImageView, RgbaImage};
use ude_core::{LayerSpec, Result, UdeError};

use crate::lineart::BaseImage;

pub struct Group {
    pub id: String,
    pub bounds: (u32, u32, u32, u32),
    pub image: String,
    pub strokes: usize,
    pub layer_ids: Vec<String>,
}

pub fn build(
    reference: &Path,
    base: &BaseImage,
    layers: &[LayerSpec],
    out_dir: &Path,
) -> Result<Vec<Group>> {
    std::fs::create_dir_all(out_dir)?;
    let source = image::open(reference)
        .map_err(|error| UdeError::InvalidDocument(format!("cannot open reference: {error}")))?
        .to_rgba8();
    let (width, height) = source.dimensions();
    let mut tiles: BTreeMap<(u32, u32), Vec<&LayerSpec>> = BTreeMap::new();
    for layer in layers {
        let cx = (layer.x + layer.w * 0.5).max(0.0) as u32;
        let cy = (layer.y + layer.h * 0.5).max(0.0) as u32;
        tiles.entry((cx / 64, cy / 64)).or_default().push(layer);
    }
    let mut groups = Vec::new();
    for (index, ((_, _), members)) in tiles.into_iter().enumerate() {
        let min_x = members.iter().map(|layer| layer.x).fold(f32::MAX, f32::min).max(0.0) as u32;
        let min_y = members.iter().map(|layer| layer.y).fold(f32::MAX, f32::min).max(0.0) as u32;
        let max_x = members.iter().map(|layer| layer.x + layer.w).fold(f32::MIN, f32::max).min(width as f32) as u32;
        let max_y = members.iter().map(|layer| layer.y + layer.h).fold(f32::MIN, f32::max).min(height as f32) as u32;
        let pad = 8u32;
        let x = min_x.saturating_sub(pad);
        let y = min_y.saturating_sub(pad);
        let w = (max_x + pad).min(width) - x;
        let h = (max_y + pad).min(height) - y;
        if w == 0 || h == 0 { continue; }
        let reference_crop = image::imageops::crop_imm(&source, x, y, w, h).to_image();
        let mut base_crop = RgbaImage::new(w, h);
        for yy in 0..h {
            for xx in 0..w {
                let index = (((yy + y) * base.width + xx + x) * 4) as usize;
                if index + 3 < base.rgba.len() {
                    let a = base.rgba[index + 3] as f32 / 255.0;
                    let inv = 1.0 - a;
                    base_crop.put_pixel(xx, yy, image::Rgba([
                        (base.rgba[index] as f32 * a + 255.0 * inv).round() as u8,
                        (base.rgba[index + 1] as f32 * a + 255.0 * inv).round() as u8,
                        (base.rgba[index + 2] as f32 * a + 255.0 * inv).round() as u8,
                        255,
                    ]));
                }
            }
        }
        let mut overlay = base_crop.clone();
        for layer in &members {
            if let Some(path) = &layer.path {
                let mut previous: Option<(f32, f32)> = None;
                for [px, py] in &path.points {
                    let point = (layer.x + px * layer.w - x as f32, layer.y + py * layer.h - y as f32);
                    if let Some(from) = previous { draw_line(&mut overlay, from, point, [23, 22, 26, 255]); }
                    previous = Some(point);
                }
                for curve in &path.curves {
                    let point = (layer.x + curve[4] * layer.w - x as f32, layer.y + curve[5] * layer.h - y as f32);
                    if let Some(from) = previous { draw_line(&mut overlay, from, point, [23, 22, 26, 255]); }
                    previous = Some(point);
                }
            }
        }
        let sheet_w = w * 3 + 16;
        let mut sheet = RgbaImage::from_pixel(sheet_w, h, image::Rgba([250, 250, 250, 255]));
        for yy in 0..h {
            for xx in 0..w {
                sheet.put_pixel(xx, yy, reference_crop.get_pixel(xx, yy).to_owned());
                sheet.put_pixel(w + 8 + xx, yy, base_crop.get_pixel(xx, yy).to_owned());
                sheet.put_pixel(w * 2 + 16 + xx, yy, overlay.get_pixel(xx, yy).to_owned());
            }
        }
        let name = format!("line-group-{index:02}.png");
        let path = out_dir.join(&name);
        sheet.save(&path).map_err(|error| UdeError::InvalidDocument(format!("cannot save contact sheet: {error}")))?;
        groups.push(Group {
            id: format!("g{index:02}"),
            bounds: (x, y, w, h),
            image: path.to_string_lossy().to_string(),
            strokes: members.len(),
            layer_ids: members.iter().filter_map(|layer| layer.id.clone()).collect(),
        });
    }
    Ok(groups)
}

fn draw_line(image: &mut RgbaImage, from: (f32, f32), to: (f32, f32), color: [u8; 4]) {
    let steps = ((to.0 - from.0).abs().max((to.1 - from.1).abs())).max(1.0) as usize;
    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let x = (from.0 + (to.0 - from.0) * t).round() as i32;
        let y = (from.1 + (to.1 - from.1) * t).round() as i32;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let nx = x + dx;
                let ny = y + dy;
                if nx >= 0 && ny >= 0 && nx < image.width() as i32 && ny < image.height() as i32 {
                    image.put_pixel(nx as u32, ny as u32, image::Rgba(color));
                }
            }
        }
    }
}
