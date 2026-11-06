//! CPU text shaping/rasterisation. Glyph images are uploaded as a texture and
//! drawn by the normal textured-quad pipeline.

use cosmic_text::{
    Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Style, SwashCache, Weight,
};
use image::RgbaImage;
use ude_core::{Result, TextAlign, TextSpec, UdeError, parse_hex};

pub(crate) struct TextEngine {
    pub(crate) font_system: FontSystem,
    pub(crate) swash_cache: SwashCache,
}

impl TextEngine {
    pub(crate) fn new() -> Self {
        Self {
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
        }
    }
}

/// Per-character shaped advance widths from the OS font database.
/// Spaces and missing glyphs use a size-relative fallback.
pub(crate) fn measure_advances(font: &str, size: f32, weight: u16, text: &str) -> Vec<f32> {
    let mut font_system = FontSystem::new();
    let metrics = Metrics::new(size, size * 1.2);
    let mut buffer = Buffer::new(&mut font_system, metrics);
    buffer.set_size(None, None);
    let attrs = Attrs::new()
        .family(Family::Name(font))
        .weight(Weight(weight));
    buffer.set_text(text, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(&mut font_system, false);
    let mut advances = vec![0.0f32; text.chars().count()];
    let mut byte = 0usize;
    let mut char_index = 0usize;
    let mut glyphs = Vec::new();
    for run in buffer.layout_runs() {
        for glyph in run.glyphs.iter() {
            glyphs.push((glyph.start, glyph.end, glyph.w));
        }
    }
    for ch in text.chars() {
        let next_byte = byte + ch.len_utf8();
        let width = glyphs
            .iter()
            .find(|(start, end, _)| *start <= byte && byte < *end)
            .map(|(_, _, w)| *w)
            .unwrap_or_else(|| {
                if ch.is_whitespace() {
                    size * 0.3
                } else {
                    size * 0.6
                }
            });
        if char_index < advances.len() {
            advances[char_index] = width;
        }
        byte = next_byte;
        char_index += 1;
    }
    advances
}

/// Render text into a transparent RGBA image at output pixel size.
pub(crate) fn render_text(
    engine: &mut TextEngine,
    spec: &TextSpec,
    width: u32,
    height: u32,
    scale: f32,
) -> Result<RgbaImage> {
    if width == 0 || height == 0 {
        return Err(UdeError::InvalidDocument(
            "text layer has zero output size".to_string(),
        ));
    }

    let font_size = spec.size * scale;
    let line_height = font_size * spec.line_height;
    if !font_size.is_finite() || font_size <= 0.0 || !line_height.is_finite() {
        return Err(UdeError::InvalidDocument(
            "text size/line height must be positive".to_string(),
        ));
    }

    let [r, g, b, a] = parse_hex(&spec.color)?;
    let color = Color::rgba(r, g, b, a);
    if spec.vertical {
        return render_vertical(engine, spec, width, height, scale);
    }
    let align = match spec.align {
        TextAlign::Left => Align::Left,
        TextAlign::Center => Align::Center,
        TextAlign::Right => Align::Right,
    };
    let mut attrs = Attrs::new()
        .family(Family::Name(&spec.font))
        .weight(Weight(spec.weight))
        .color(color);
    if spec.italic {
        attrs = attrs.style(Style::Italic);
    }

    let metrics = Metrics::new(font_size, line_height);
    let mut buffer = Buffer::new(&mut engine.font_system, metrics);
    buffer.set_size(Some(width as f32), Some(height as f32));
    if spec.runs.is_empty() {
        buffer.set_text(&spec.text, &attrs, Shaping::Advanced, Some(align));
    } else {
        let font_size_for = |run: &ude_core::TextRun| run.size.unwrap_or(spec.size) * scale;
        let mut spans: Vec<(&str, Attrs)> = Vec::new();
        let mut cursor = 0usize;
        for run in &spec.runs {
            if cursor < run.start {
                spans.push((&spec.text[cursor..run.start], attrs.clone()));
            }
            let mut run_attrs = attrs.clone();
            if let Some(font) = &run.font {
                run_attrs = run_attrs.family(Family::Name(font));
            }
            if let Some(weight) = run.weight {
                run_attrs = run_attrs.weight(Weight(weight));
            }
            if run.italic == Some(true) {
                run_attrs = run_attrs.style(Style::Italic);
            }
            if let Some(color) = &run.color {
                let [r, g, b, a] = parse_hex(color)?;
                run_attrs = run_attrs.color(Color::rgba(r, g, b, a));
            }
            let run_size = font_size_for(run);
            run_attrs = run_attrs.metrics(Metrics::new(run_size, run_size * spec.line_height));
            spans.push((&spec.text[run.start..run.end], run_attrs));
            cursor = run.end;
        }
        if cursor < spec.text.len() {
            spans.push((&spec.text[cursor..], attrs.clone()));
        }
        buffer.set_rich_text(
            spans.iter().map(|(text, attrs)| (*text, attrs.clone())),
            &attrs,
            Shaping::Advanced,
            Some(align),
        );
    }
    buffer.shape_until_scroll(&mut engine.font_system, false);

    let mut image = RgbaImage::new(width, height);
    buffer.draw(
        &mut engine.font_system,
        &mut engine.swash_cache,
        color,
        |x, y, w, h, color| {
            let (r, g, b, a) = color.as_rgba_tuple();
            if a == 0 {
                return;
            }
            for dy in 0..h {
                for dx in 0..w {
                    let px = x + dx as i32;
                    let py = y + dy as i32;
                    if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                        continue;
                    }
                    composite(&mut image, px as u32, py as u32, [r, g, b, a]);
                }
            }
        },
    );
    Ok(image)
}

fn render_vertical(
    engine: &mut TextEngine,
    spec: &TextSpec,
    width: u32,
    height: u32,
    scale: f32,
) -> Result<RgbaImage> {
    let mut image = RgbaImage::new(width, height);
    let glyph_step = (spec.size * scale * 1.04).max(1.0);
    let column_step = (spec.size * spec.line_height * scale).max(1.0);
    let mut x = width as f32 - spec.size * scale;
    let mut y = 0.0f32;
    let mut byte = 0usize;
    for ch in spec.text.chars() {
        let char_start = byte;
        byte += ch.len_utf8();
        if ch == '\n' {
            x -= column_step;
            y = 0.0;
            continue;
        }
        if ch.is_whitespace() {
            y += glyph_step;
            continue;
        }
        let run = spec
            .runs
            .iter()
            .find(|run| run.start <= char_start && char_start < run.end);
        let child = TextSpec {
            text: ch.to_string(),
            size: run.and_then(|r| r.size).unwrap_or(spec.size),
            font: run
                .and_then(|r| r.font.clone())
                .unwrap_or_else(|| spec.font.clone()),
            weight: run.and_then(|r| r.weight).unwrap_or(spec.weight),
            color: run
                .and_then(|r| r.color.clone())
                .unwrap_or_else(|| spec.color.clone()),
            italic: run.and_then(|r| r.italic).unwrap_or(spec.italic),
            vertical: false,
            align: TextAlign::Left,
            line_height: spec.line_height,
            runs: Vec::new(),
        };
        let child_size = child.size * scale;
        let cw = (child_size * 2.0).ceil().max(1.0) as u32;
        let chh = (child_size * 1.5).ceil().max(1.0) as u32;
        let glyph = render_text(engine, &child, cw, chh, scale)?;
        let ox = x.round() as i32;
        let oy = y.round() as i32;
        if ox < width as i32 && oy < height as i32 {
            for gy in 0..glyph.height() {
                for gx in 0..glyph.width() {
                    let px = ox + gx as i32;
                    let py = oy + gy as i32;
                    if px >= 0 && py >= 0 && px < width as i32 && py < height as i32 {
                        let src = glyph.get_pixel(gx, gy).0;
                        if src[3] > 0 {
                            composite(&mut image, px as u32, py as u32, src);
                        }
                    }
                }
            }
        }
        y += glyph_step;
    }
    Ok(image)
}

fn composite(image: &mut RgbaImage, x: u32, y: u32, src: [u8; 4]) {
    let pixel = image.get_pixel_mut(x, y);
    let sa = src[3] as f32 / 255.0;
    let da = pixel[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        *pixel = image::Rgba([0, 0, 0, 0]);
        return;
    }
    let channel = |s: u8, d: u8| -> u8 {
        let value = (s as f32 * sa + d as f32 * da * (1.0 - sa)) / out_a;
        value.round().clamp(0.0, 255.0) as u8
    };
    *pixel = image::Rgba([
        channel(src[0], pixel[0]),
        channel(src[1], pixel[1]),
        channel(src[2], pixel[2]),
        (out_a * 255.0).round() as u8,
    ]);
}
