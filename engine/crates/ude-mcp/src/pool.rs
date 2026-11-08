//! Paged observation pool for mechanical anchor strokes.
//!
//! The anchor is stored in full on disk.  The model never receives the full
//! stroke list; it receives a page of small reference/overlay contact sheets.

use std::path::Path;

use image::{GenericImageView, RgbaImage};
use ude_core::{Document, Layer, Result, UdeError};

pub struct Tile {
    pub id: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub stroke_ids: Vec<String>,
    pub image: String,
}

pub fn build(
    reference: &Path,
    document: &Document,
    anchor: &serde_json::Value,
    out_dir: &Path,
    tile_size: u32,
) -> Result<Vec<Tile>> {
    std::fs::create_dir_all(out_dir)?;
    let source = image::open(reference)
        .map_err(|error| UdeError::InvalidDocument(format!("cannot open reference: {error}")))?
        .to_rgba8();
    let (width, height) = source.dimensions();
    let tile_size = tile_size.clamp(128, 1024);
    let cols = width.div_ceil(tile_size);
    let rows = height.div_ceil(tile_size);
    let mut buckets: Vec<Vec<String>> = vec![Vec::new(); (cols * rows) as usize];
    let mut layer_of: std::collections::HashMap<String, &Layer> = std::collections::HashMap::new();
    collect_layers(&document.composition.layers, &mut layer_of);
    for stroke in anchor.get("strokes").and_then(serde_json::Value::as_array).into_iter().flatten() {
        let Some(stroke_id) = stroke.get("strokeId").and_then(serde_json::Value::as_str) else { continue; };
        let bbox = stroke.get("bbox").and_then(serde_json::Value::as_array);
        let (cx, cy) = if let Some(bbox) = bbox {
            let x = bbox.first().and_then(serde_json::Value::as_f64).unwrap_or(0.0);
            let y = bbox.get(1).and_then(serde_json::Value::as_f64).unwrap_or(0.0);
            let w = bbox.get(2).and_then(serde_json::Value::as_f64).unwrap_or(0.0);
            let h = bbox.get(3).and_then(serde_json::Value::as_f64).unwrap_or(0.0);
            ((x + w * 0.5) as u32, (y + h * 0.5) as u32)
        } else { (0, 0) };
        let col = (cx / tile_size).min(cols.saturating_sub(1));
        let row = (cy / tile_size).min(rows.saturating_sub(1));
        buckets[(row * cols + col) as usize].push(stroke_id.to_string());
    }
    let mut tiles = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            let index = (row * cols + col) as usize;
            if buckets[index].is_empty() { continue; }
            let x = col * tile_size;
            let y = row * tile_size;
            let w = tile_size.min(width - x);
            let h = tile_size.min(height - y);
            if w == 0 || h == 0 { continue; }
            let reference_crop = image::imageops::crop_imm(&source, x, y, w, h).to_image();
            let mut overlay = RgbaImage::from_pixel(w, h, image::Rgba([255, 255, 255, 255]));
            for stroke_id in &buckets[index] {
                let layer_id = stroke_id;
                if let Some(layer) = layer_of.get(layer_id) {
                    draw_layer(&mut overlay, layer, x as f32, y as f32);
                }
            }
            let mut sheet = RgbaImage::from_pixel(w * 2 + 8, h, image::Rgba([255, 255, 255, 255]));
            for yy in 0..h {
                for xx in 0..w {
                    sheet.put_pixel(xx, yy, reference_crop.get_pixel(xx, yy).to_owned());
                    sheet.put_pixel(w + 8 + xx, yy, overlay.get_pixel(xx, yy).to_owned());
                }
            }
            let id = format!("tile-{row:02}-{col:02}");
            let path = out_dir.join(format!("{id}.png"));
            sheet.save(&path).map_err(|error| UdeError::InvalidDocument(format!("cannot save pool tile: {error}")))?;
            tiles.push(Tile { id, x, y, w, h, stroke_ids: buckets[index].clone(), image: path.to_string_lossy().to_string() });
        }
    }
    Ok(tiles)
}

pub fn component_sheet(
    reference: &Path,
    document: &Document,
    anchor: &serde_json::Value,
    bbox: (f32, f32, f32, f32),
    path: &Path,
) -> Result<String> {
    let source = image::open(reference)
        .map_err(|error| UdeError::InvalidDocument(format!("cannot open reference: {error}")))?
        .to_rgba8();
    let (width, height) = source.dimensions();
    let x = bbox.0.max(0.0) as u32;
    let y = bbox.1.max(0.0) as u32;
    let w = bbox.2.max(1.0) as u32;
    let h = bbox.3.max(1.0) as u32;
    let w = w.min(width.saturating_sub(x));
    let h = h.min(height.saturating_sub(y));
    if w == 0 || h == 0 { return Err(UdeError::InvalidDocument("empty component bbox".to_string())); }
    let reference_crop = image::imageops::crop_imm(&source, x, y, w, h).to_image();
    let mut overlay = RgbaImage::from_pixel(w, h, image::Rgba([255, 255, 255, 255]));
    let mut layer_of: std::collections::HashMap<String, &Layer> = std::collections::HashMap::new();
    collect_layers(&document.composition.layers, &mut layer_of);
    for stroke in anchor.get("strokes").and_then(serde_json::Value::as_array).into_iter().flatten() {
        let Some(layer_id) = stroke.get("layerId").and_then(serde_json::Value::as_str) else { continue; };
        let Some(layer) = layer_of.get(layer_id) else { continue; };
        if let Some(path) = &layer.path {
            let mut previous = None;
            for [px, py] in &path.points {
                let point = (layer.x + px * layer.w - x as f32, layer.y + py * layer.h - y as f32);
                if let Some(from) = previous { draw_line(&mut overlay, from, point); }
                previous = Some(point);
            }
            for curve in &path.curves {
                let point = (layer.x + curve[4] * layer.w - x as f32, layer.y + curve[5] * layer.h - y as f32);
                if let Some(from) = previous {
                    draw_curve(&mut overlay, from,
                        (layer.x + curve[0] * layer.w - x as f32, layer.y + curve[1] * layer.h - y as f32),
                        (layer.x + curve[2] * layer.w - x as f32, layer.y + curve[3] * layer.h - y as f32),
                        point);
                }
                previous = Some(point);
            }
        }
    }
    let mut sheet = RgbaImage::from_pixel(w * 2 + 8, h, image::Rgba([255, 255, 255, 255]));
    for yy in 0..h {
        for xx in 0..w {
            sheet.put_pixel(xx, yy, reference_crop.get_pixel(xx, yy).to_owned());
            sheet.put_pixel(w + 8 + xx, yy, overlay.get_pixel(xx, yy).to_owned());
        }
    }
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
    sheet.save(path).map_err(|error| UdeError::InvalidDocument(format!("cannot save component sheet: {error}")))?;
    Ok(path.to_string_lossy().to_string())
}

pub fn drawing_sheet(
    reference: &Path,
    document: &Document,
    bbox: (f32, f32, f32, f32),
    group_id: &str,
    path: &Path,
) -> Result<String> {
    let source = image::open(reference)
        .map_err(|error| UdeError::InvalidDocument(format!("cannot open reference: {error}")))?
        .to_rgba8();
    let (width, height) = source.dimensions();
    let x = bbox.0.max(0.0) as u32;
    let y = bbox.1.max(0.0) as u32;
    let w = (bbox.2.max(1.0) as u32).min(width.saturating_sub(x));
    let h = (bbox.3.max(1.0) as u32).min(height.saturating_sub(y));
    if w == 0 || h == 0 { return Err(UdeError::InvalidDocument("empty component bbox".to_string())); }
    let reference_crop = image::imageops::crop_imm(&source, x, y, w, h).to_image();
    let mut overlay = RgbaImage::from_pixel(w, h, image::Rgba([255, 255, 255, 255]));
    if let Some(group) = document.composition.layers.iter().find(|layer| layer.id == group_id) {
        draw_layers(&mut overlay, &group.children, x as f32, y as f32);
    }
    let mut sheet = RgbaImage::from_pixel(w * 2 + 8, h, image::Rgba([255, 255, 255, 255]));
    for yy in 0..h {
        for xx in 0..w {
            sheet.put_pixel(xx, yy, reference_crop.get_pixel(xx, yy).to_owned());
            sheet.put_pixel(w + 8 + xx, yy, overlay.get_pixel(xx, yy).to_owned());
        }
    }
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
    sheet.save(path).map_err(|error| UdeError::InvalidDocument(format!("cannot save drawing sheet: {error}")))?;
    Ok(path.to_string_lossy().to_string())
}

fn draw_layers(image: &mut RgbaImage, layers: &[Layer], origin_x: f32, origin_y: f32) {
    for layer in layers {
        if let Some(path) = &layer.path {
            let mut previous = None;
            for [px, py] in &path.points {
                let point = (layer.x + px * layer.w - origin_x, layer.y + py * layer.h - origin_y);
                if let Some(from) = previous { draw_line(image, from, point); }
                previous = Some(point);
            }
            for curve in &path.curves {
                let point = (layer.x + curve[4] * layer.w - origin_x, layer.y + curve[5] * layer.h - origin_y);
                if let Some(from) = previous {
                    draw_curve(image, from,
                        (layer.x + curve[0] * layer.w - origin_x, layer.y + curve[1] * layer.h - origin_y),
                        (layer.x + curve[2] * layer.w - origin_x, layer.y + curve[3] * layer.h - origin_y),
                        point);
                }
                previous = Some(point);
            }
        }
        draw_layers(image, &layer.children, origin_x, origin_y);
    }
}

fn collect_layers<'a>(layers: &'a [Layer], out: &mut std::collections::HashMap<String, &'a Layer>) {
    for layer in layers {
        out.insert(layer.id.clone(), layer);
        collect_layers(&layer.children, out);
    }
}

fn draw_layer(image: &mut RgbaImage, layer: &Layer, origin_x: f32, origin_y: f32) {
    let Some(path) = &layer.path else { return; };
    let mut previous = None;
    for [px, py] in &path.points {
        let point = (layer.x + px * layer.w - origin_x, layer.y + py * layer.h - origin_y);
        if let Some(from) = previous { draw_line(image, from, point); }
        previous = Some(point);
    }
    for curve in &path.curves {
        let point = (layer.x + curve[4] * layer.w - origin_x, layer.y + curve[5] * layer.h - origin_y);
        if let Some(from) = previous { draw_line(image, from, point); }
        previous = Some(point);
    }
}

fn draw_curve(image: &mut RgbaImage, from: (f32, f32), c1: (f32, f32), c2: (f32, f32), to: (f32, f32)) {
    let mut last = from;
    for step in 1..=8 {
        let t = step as f32 / 8.0;
        let inv = 1.0 - t;
        let point = (
            inv * inv * inv * from.0 + 3.0 * inv * inv * t * c1.0 + 3.0 * inv * t * t * c2.0 + t * t * t * to.0,
            inv * inv * inv * from.1 + 3.0 * inv * inv * t * c1.1 + 3.0 * inv * t * t * c2.1 + t * t * t * to.1,
        );
        draw_line(image, last, point);
        last = point;
    }
}

fn draw_line(image: &mut RgbaImage, from: (f32, f32), to: (f32, f32)) {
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
                    image.put_pixel(nx as u32, ny as u32, image::Rgba([23, 22, 26, 255]));
                }
            }
        }
    }
}
