//! Non-destructive review overlays and contact sheets.

use image::{Rgba, RgbaImage};
use serde::Serialize;
use ude_core::Document;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayLayerEntry {
    pub label: String,
    pub id: String,
    pub name: String,
    pub kind: String,
    pub bounds: [f32; 4],
}

fn glyph(ch: char) -> [u8; 7] {
    match ch {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        '#' => [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        _ => [0; 7],
    }
}

fn draw_text(image: &mut RgbaImage, x: i32, y: i32, text: &str, color: [u8; 4], scale: i32) {
    let mut cursor = x;
    for ch in text.chars() {
        for (row, bits) in glyph(ch).iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = cursor + col * scale + sx;
                            let py = y + row as i32 * scale + sy;
                            if px >= 0 && py >= 0 && (px as u32) < image.width() && (py as u32) < image.height() {
                                image.put_pixel(px as u32, py as u32, Rgba(color));
                            }
                        }
                    }
                }
            }
        }
        cursor += 6 * scale;
    }
}

fn rect(image: &mut RgbaImage, x: f32, y: f32, w: f32, h: f32, color: [u8; 4], thickness: i32) {
    let x0 = x.round() as i32;
    let y0 = y.round() as i32;
    let x1 = (x + w).round() as i32;
    let y1 = (y + h).round() as i32;
    for t in 0..thickness {
        for px in x0..=x1 {
            for py in [y0 + t, y1 - t] {
                if px >= 0 && py >= 0 && (px as u32) < image.width() && (py as u32) < image.height() {
                    image.put_pixel(px as u32, py as u32, Rgba(color));
                }
            }
        }
        for py in y0..=y1 {
            for px in [x0 + t, x1 - t] {
                if px >= 0 && py >= 0 && (px as u32) < image.width() && (py as u32) < image.height() {
                    image.put_pixel(px as u32, py as u32, Rgba(color));
                }
            }
        }
    }
}

pub fn draw_review_overlay(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    doc: &Document,
    scale: f32,
) -> Vec<OverlayLayerEntry> {
    let Some(mut image) = RgbaImage::from_raw(width, height, rgba.to_vec()) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for (index, layer) in doc.renderable_layers().iter().filter(|layer| layer.visible).enumerate() {
        let label = format!("#L{}", index + 1);
        let x = layer.x * scale;
        let y = layer.y * scale;
        let w = layer.w * scale;
        let h = layer.h * scale;
        rect(&mut image, x, y, w, h, [0, 0, 0, 255], 3);
        rect(&mut image, x, y, w, h, [255, 255, 255, 255], 1);
        let label_w = 6 * label.chars().count() as i32;
        let lx = (x.round() as i32).max(0);
        let ly = (y.round() as i32 - 9).max(0);
        for py in ly..ly + 9 {
            for px in lx..lx + label_w + 2 {
                if px >= 0 && py >= 0 && (px as u32) < image.width() && (py as u32) < image.height() {
                    image.put_pixel(px as u32, py as u32, Rgba([0, 0, 0, 230]));
                }
            }
        }
        draw_text(&mut image, lx + 1, ly + 1, &label, [255, 255, 255, 255], 1);
        entries.push(OverlayLayerEntry {
            label,
            id: layer.id.clone(),
            name: layer.name.clone(),
            kind: format!("{:?}", layer.kind).to_lowercase(),
            bounds: [layer.x, layer.y, layer.w, layer.h],
        });
    }
    rgba.copy_from_slice(image.as_raw());
    entries
}

pub fn build_contact_sheet(cells: &[(String, RgbaImage)], columns: u32, padding: u32) -> RgbaImage {
    if cells.is_empty() { return RgbaImage::new(1, 1); }
    let columns = columns.clamp(1, cells.len() as u32);
    let rows = (cells.len() as u32).div_ceil(columns);
    let cell_w = cells.iter().map(|(_, image)| image.width()).max().unwrap_or(1).max(1);
    let cell_h = cells.iter().map(|(_, image)| image.height()).max().unwrap_or(1).max(1);
    let label_h = 18u32;
    let width = columns * cell_w + padding * (columns + 1);
    let height = rows * (cell_h + label_h) + padding * (rows + 1);
    let mut sheet = RgbaImage::from_pixel(width, height, Rgba([24, 26, 28, 255]));
    for (index, (_, source)) in cells.iter().enumerate() {
        let col = index as u32 % columns;
        let row = index as u32 / columns;
        let x = padding + col * (cell_w + padding);
        let y = padding + row * (cell_h + label_h + padding);
        for py in 0..label_h {
            for px in 0..cell_w {
                sheet.put_pixel(x + px, y + py, Rgba([0, 0, 0, 255]));
            }
        }
        draw_text(&mut sheet, (x + 4) as i32, (y + 5) as i32, &format!("#{}", index + 1), [255, 255, 255, 255], 1);
        let fitted = image::imageops::resize(source, cell_w, cell_h, image::imageops::FilterType::Triangle);
        image::imageops::overlay(&mut sheet, &fitted, x as i64, (y + label_h) as i64);
    }
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;
    use ude_core::{LayerKind, LayerSpec};

    #[test]
    fn overlay_returns_labels_and_changes_pixels() {
        let mut doc = Document::new(40, 30, "#000000").unwrap();
        let mut rect = LayerSpec::new(LayerKind::Rect, 5.0, 5.0, 20.0, 10.0); rect.fill = Some("#FFFFFF".into());
        doc.add_layer(rect).unwrap();
        let mut ellipse = LayerSpec::new(LayerKind::Ellipse, 20.0, 12.0, 10.0, 10.0); ellipse.fill = Some("#FF0000".into());
        doc.add_layer(ellipse).unwrap();
        let mut rgba = vec![0u8; 40 * 30 * 4];
        for pixel in rgba.chunks_mut(4) { pixel[3] = 255; }
        let before = rgba.clone();
        let entries = draw_review_overlay(&mut rgba, 40, 30, &doc, 1.0);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].label, "#L1");
        assert_eq!(entries[1].label, "#L2");
        assert_ne!(rgba, before);
    }

    #[test]
    fn contact_sheet_has_grid_dimensions() {
        let a = RgbaImage::from_pixel(20, 10, Rgba([255, 0, 0, 255]));
        let b = RgbaImage::from_pixel(10, 20, Rgba([0, 0, 255, 255]));
        let sheet = build_contact_sheet(&[("a".into(), a), ("b".into(), b)], 2, 4);
        assert_eq!(sheet.width(), 2 * 20 + 4 * 3);
        assert_eq!(sheet.height(), 1 * (20 + 18) + 4 * 2);
    }
}
