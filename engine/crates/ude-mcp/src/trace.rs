//! Raster → native vector paths for the UDE document.
//!
//! This is the deterministic core behind `reference_trace`.  It is deliberately
//! independent from MCP/JSON so the same function can be unit-tested or called by
//! a local workflow.  The output is a set of native path layers; no image layer is
//! created and no separate renderer is used.

use std::path::Path;

use image::{GenericImageView, RgbaImage};
use serde_json::{Value, json};

use ude_core::VectorSubpath;
use ude_core::{EffectEntry, GradientSpec, LayerEffect, LayerKind, LayerSpec, PathSpec, Result, UdeError};

#[derive(Debug, Clone)]
pub struct TraceOptions {
    pub colors: u32,
    pub grid: u32,
    pub epsilon: f32,
    pub min_area: u32,
    pub remove_bg: bool,
    pub x: Option<u32>,
    pub y: Option<u32>,
    pub w: Option<u32>,
    pub h: Option<u32>,
    pub max_paths: u32,
    pub resolution_scale: u32,
}

impl Default for TraceOptions {
    fn default() -> Self {
        Self {
            colors: 12,
            grid: 499,
            epsilon: 2.0,
            min_area: 10,
            remove_bg: true,
            x: None,
            y: None,
            w: None,
            h: None,
            max_paths: 320,
            resolution_scale: 1,
        }
    }
}


#[derive(Debug, Clone, Copy)]
pub struct DetailRoi {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub score: f32,
}

/// Pick high-edge-density tiles as detail candidates.  A later pass can refine
/// this with render-vs-reference error; edge density is a cheap first selector.
pub fn detail_rois(path: &Path, tile: u32, max_regions: u32) -> Result<Vec<DetailRoi>> {
    let source = image::open(path)
        .map_err(|error| UdeError::InvalidDocument(format!("cannot open reference image: {error}")))?
        .to_rgba8();
    let (width, height) = source.dimensions();
    let tile = tile.clamp(16, 128);
    let mut candidates = Vec::new();
    let mut y = 0u32;
    while y < height {
        let mut x = 0u32;
        while x < width {
            let tw = tile.min(width - x);
            let th = tile.min(height - y);
            if tw < 8 || th < 8 { x += tile; continue; }
            let mut score = 0f32;
            let mut foreground = 0u32;
            for yy in y..y + th {
                for xx in x..x + tw {
                    let p = source.get_pixel(xx, yy);
                    let alpha = p[3] as f32 / 255.0;
                    let luma = (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) * alpha + 255.0 * (1.0 - alpha);
                    if alpha > 0.1 { foreground += 1; }
                    if xx + 1 < width {
                        let q = source.get_pixel(xx + 1, yy);
                        let qa = q[3] as f32 / 255.0;
                        let ql = (0.299 * q[0] as f32 + 0.587 * q[1] as f32 + 0.114 * q[2] as f32) * qa + 255.0 * (1.0 - qa);
                        score += (luma - ql).abs();
                    }
                }
            }
            if foreground > (tw * th) / 20 {
                candidates.push(DetailRoi { x, y, w: tw, h: th, score });
            }
            x += tile;
        }
        y += tile;
    }
    candidates.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    let mut selected: Vec<DetailRoi> = Vec::new();
    let pad = 8u32;
    for candidate in candidates {
        if selected.len() >= max_regions as usize { break; }
        let rx = candidate.x.saturating_sub(pad);
        let ry = candidate.y.saturating_sub(pad);
        let rw = (candidate.w + pad * 2).min(width - rx);
        let rh = (candidate.h + pad * 2).min(height - ry);
        let overlaps = selected.iter().any(|existing| {
            rx < existing.x + existing.w && rx + rw > existing.x
                && ry < existing.y + existing.h && ry + rh > existing.y
        });
        if overlaps { continue; }
        selected.push(DetailRoi { x: rx, y: ry, w: rw, h: rh, score: candidate.score });
    }
    Ok(selected)
}

pub struct TraceOutput {
    pub layers: Vec<LayerSpec>,
    pub metrics: Value,
    pub trace_id: String,
}

#[derive(Clone, Copy)]
struct Rgb {
    r: u8,
    g: u8,
    b: u8,
}

impl Rgb {
    fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

fn distance2(a: Rgb, b: Rgb) -> u32 {
    let dr = a.r as i32 - b.r as i32;
    let dg = a.g as i32 - b.g as i32;
    let db = a.b as i32 - b.b as i32;
    (dr * dr + dg * dg + db * db) as u32
}

fn hash_bytes(bytes: &[u8]) -> String {
    let mut hash = 1469598103934665603u64;
    for byte in bytes {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(1099511628211);
    }
    format!("{hash:016x}")
}

pub fn trace_raster(path: &Path, options: &TraceOptions) -> Result<TraceOutput> {
    let started = std::time::Instant::now();
    let source = image::open(path)
        .map_err(|error| UdeError::InvalidDocument(format!("cannot open reference image: {error}")))?
        .to_rgba8();
    let (source_w, source_h) = source.dimensions();
    let crop_x = options.x.unwrap_or(0).min(source_w.saturating_sub(1));
    let crop_y = options.y.unwrap_or(0).min(source_h.saturating_sub(1));
    let crop_w = options.w.unwrap_or(source_w - crop_x).min(source_w - crop_x).max(1);
    let crop_h = options.h.unwrap_or(source_h - crop_y).min(source_h - crop_y).max(1);
    let crop = image::imageops::crop_imm(&source, crop_x, crop_y, crop_w, crop_h).to_image();
    let scale = options.resolution_scale.clamp(1, 4);
    let crop = if scale > 1 {
        image::imageops::resize(
            &crop,
            crop_w.saturating_mul(scale),
            crop_h.saturating_mul(scale),
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        crop
    };
    let (crop_w, crop_h) = crop.dimensions();

    // Composite on white first.  Transparent RGB is often zero and would otherwise
    // poison all palette/background decisions.
    let mut flat = RgbaImage::new(crop_w, crop_h);
    for (x, y, pixel) in crop.enumerate_pixels() {
        let alpha = pixel[3] as f32 / 255.0;
        let inv = 1.0 - alpha;
        flat.put_pixel(
            x,
            y,
            image::Rgba([
                (pixel[0] as f32 * alpha + 255.0 * inv).round() as u8,
                (pixel[1] as f32 * alpha + 255.0 * inv).round() as u8,
                (pixel[2] as f32 * alpha + 255.0 * inv).round() as u8,
                255,
            ]),
        );
    }

    let grid = options.grid.clamp(64, 4096);
    let scale = (grid as f32 / crop_w.max(crop_h) as f32).min(1.0);
    let work_w = ((crop_w as f32 * scale).round() as u32).max(1);
    let work_h = ((crop_h as f32 * scale).round() as u32).max(1);
    let work = image::imageops::resize(&flat, work_w, work_h, image::imageops::FilterType::Triangle);
    let (width, height) = work.dimensions();

    // Background = near-white region connected to the border.  This keeps white
    // aprons and highlights that are enclosed by the character.
    let mut background = vec![false; (width * height) as usize];
    if options.remove_bg {
        let mut stack = Vec::new();
        let mut push = |x: u32, y: u32, bg: &mut Vec<bool>, stack: &mut Vec<(u32, u32)>| {
            if x >= width || y >= height { return; }
            let index = (y * width + x) as usize;
            if bg[index] { return; }
            let p = work.get_pixel(x, y);
            if p[0] >= 238 && p[1] >= 238 && p[2] >= 238 {
                bg[index] = true;
                stack.push((x, y));
            }
        };
        for x in 0..width { push(x, 0, &mut background, &mut stack); push(x, height - 1, &mut background, &mut stack); }
        for y in 0..height { push(0, y, &mut background, &mut stack); push(width - 1, y, &mut background, &mut stack); }
        while let Some((x, y)) = stack.pop() {
            if x > 0 { push(x - 1, y, &mut background, &mut stack); }
            if x + 1 < width { push(x + 1, y, &mut background, &mut stack); }
            if y > 0 { push(x, y - 1, &mut background, &mut stack); }
            if y + 1 < height { push(x, y + 1, &mut background, &mut stack); }
        }
    }

    let mut samples = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            if background[index] { continue; }
            if (x + y) % 3 != 0 && samples.len() > 12_000 { continue; }
            let p = work.get_pixel(x, y);
            samples.push(Rgb { r: p[0], g: p[1], b: p[2] });
        }
    }
    if samples.is_empty() {
        return Err(UdeError::InvalidDocument("reference has no foreground pixels".to_string()));
    }
    let colors = options.colors.clamp(2, 48) as usize;
    let mut palette = Vec::new();
    for i in 0..colors {
        let at = i * samples.len() / colors;
        palette.push(samples[at.min(samples.len() - 1)]);
    }
    for _ in 0..8 {
        let mut sums = vec![(0u64, 0u64, 0u64, 0u64); colors];
        for sample in &samples {
            let mut best = 0;
            let mut best_distance = u32::MAX;
            for (index, color) in palette.iter().enumerate() {
                let d = distance2(*sample, *color);
                if d < best_distance { best_distance = d; best = index; }
            }
            let sum = &mut sums[best];
            sum.0 += sample.r as u64; sum.1 += sample.g as u64; sum.2 += sample.b as u64; sum.3 += 1;
        }
        for (index, sum) in sums.iter().enumerate() {
            if sum.3 > 0 {
                palette[index] = Rgb { r: (sum.0 / sum.3) as u8, g: (sum.1 / sum.3) as u8, b: (sum.2 / sum.3) as u8 };
            }
        }
    }
    palette.sort_by_key(|color| u32::MAX - (color.r as u32 + color.g as u32 + color.b as u32));

    let mut labels = vec![usize::MAX; (width * height) as usize];
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            if background[index] { continue; }
            let p = work.get_pixel(x, y);
            let sample = Rgb { r: p[0], g: p[1], b: p[2] };
            let mut best = 0;
            let mut best_distance = u32::MAX;
            for (i, color) in palette.iter().enumerate() {
                let d = distance2(sample, *color);
                if d < best_distance { best_distance = d; best = i; }
            }
            labels[index] = best;
        }
    }

    let min_area = options.min_area.max(1) as usize;
    // Merge small bright specks into their dominant neighbour before contouring.
    // Dark line-art components are protected: they carry the drawing.
    for _ in 0..2 {
        let mut seen = vec![false; (width * height) as usize];
        let mut updates: Vec<(Vec<(u32, u32)>, usize)> = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let index = (y * width + x) as usize;
                if seen[index] || labels[index] == usize::MAX { continue; }
                let label = labels[index];
                let mut component = Vec::new();
                let mut stack = vec![(x, y)];
                seen[index] = true;
                while let Some((cx, cy)) = stack.pop() {
                    component.push((cx, cy));
                    for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                        let nx = cx as i32 + dx;
                        let ny = cy as i32 + dy;
                        if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                        let ni = (ny as u32 * width + nx as u32) as usize;
                        if !seen[ni] && labels[ni] == label {
                            seen[ni] = true;
                            stack.push((nx as u32, ny as u32));
                        }
                    }
                }
                let color = palette[label];
                let luma = 0.299 * color.r as f32 + 0.587 * color.g as f32 + 0.114 * color.b as f32;
                let threshold = if luma > 200.0 { min_area.max(60) } else { min_area };
                if component.len() >= threshold { continue; }
                if luma <= 110.0 { continue; }
                let mut counts: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
                for (cx, cy) in &component {
                    for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                        let nx = *cx as i32 + dx;
                        let ny = *cy as i32 + dy;
                        if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                        let neighbour = labels[(ny as u32 * width + nx as u32) as usize];
                        if neighbour != label { *counts.entry(neighbour).or_insert(0) += 1; }
                    }
                }
                if let Some((replacement, _)) = counts.into_iter().max_by_key(|(_, count)| *count) {
                    updates.push((component, replacement));
                }
            }
        }
        if updates.is_empty() { break; }
        for (component, replacement) in updates {
            for (x, y) in component {
                labels[(y * width + x) as usize] = replacement;
            }
        }
    }

    let component_count = 0u32;
    let mut by_color: Vec<Vec<Vec<[f32; 2]>>> = vec![Vec::new(); palette.len()];
    for y in 0..height {
        let mut x = 0u32;
        while x < width {
            let label = labels[(y * width + x) as usize];
            let start = x;
            while x < width && labels[(y * width + x) as usize] == label { x += 1; }
            if label == usize::MAX { continue; }
            let x0 = start as f32 / width as f32;
            let x1 = x as f32 / width as f32;
            let y0 = y as f32 / height as f32;
            let y1 = (y + 1) as f32 / height as f32;
            by_color[label].push(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
        }
    }
    // Semantic families: merge palette entries whose colours are close.  The base
    // family gets one compound path and a gradient; only materially different
    // members survive as detail overlays.
    let mut families: Vec<Vec<usize>> = Vec::new();
    for index in 0..palette.len() {
        if by_color[index].is_empty() { continue; }
        let color = palette[index];
        let luma = 0.299 * color.r as f32 + 0.587 * color.g as f32 + 0.114 * color.b as f32;
        let mut placed = false;
        for family in &mut families {
            let base = palette[family[0]];
            let dr = color.r as f32 - base.r as f32;
            let dg = color.g as f32 - base.g as f32;
            let db = color.b as f32 - base.b as f32;
            let distance = (dr * dr + dg * dg + db * db).sqrt();
            let base_luma = 0.299 * base.r as f32 + 0.587 * base.g as f32 + 0.114 * base.b as f32;
            // Global RGB merge at 78 collapsed a full-colour scene into 4
            // olive families.  Only merge near-identical shades; let hue
            // families survive as separate layers.
            if distance < 22.0 || (luma < 75.0 && base_luma < 75.0) {
                family.push(index);
                placed = true;
                break;
            }
        }
        if !placed { families.push(vec![index]); }
    }
    families.sort_by(|a, b| {
        let area = |family: &Vec<usize>| family.iter().map(|index| by_color[*index].len()).sum::<usize>();
        area(b).cmp(&area(a))
    });
    let mut layers = Vec::new();
    let mut detail_count = 0usize;
    for family in families {
        let mut runs: Vec<Vec<[f32; 2]>> = Vec::new();
        let mut weight = 0usize;
        let mut sum = [0u64; 3];
        let mut lightest = palette[family[0]];
        let mut darkest = palette[family[0]];
        for index in &family {
            runs.extend(by_color[*index].clone());
            weight += by_color[*index].len();
            sum[0] += palette[*index].r as u64 * by_color[*index].len() as u64;
            sum[1] += palette[*index].g as u64 * by_color[*index].len() as u64;
            sum[2] += palette[*index].b as u64 * by_color[*index].len() as u64;
            let luma = |c: Rgb| 0.299 * c.r as f32 + 0.587 * c.g as f32 + 0.114 * c.b as f32;
            if luma(palette[*index]) > luma(lightest) { lightest = palette[*index]; }
            if luma(palette[*index]) < luma(darkest) { darkest = palette[*index]; }
        }
        if runs.is_empty() { continue; }
        let base = Rgb {
            r: (sum[0] / weight.max(1) as u64) as u8,
            g: (sum[1] / weight.max(1) as u64) as u8,
            b: (sum[2] / weight.max(1) as u64) as u8,
        };
        let is_line = family.iter().all(|index| {
            let c = palette[*index];
            (0.299 * c.r as f32 + 0.587 * c.g as f32 + 0.114 * c.b as f32) < 75.0
        });
        let mut spec = LayerSpec::new(LayerKind::Path, 0.0, 0.0, width as f32, height as f32);
        spec.id = Some(format!("family-{:02}", layers.len()));
        spec.name = Some(if is_line { "lineart".to_string() } else { format!("family/{}", base.hex()) });
        spec.path = Some(PathSpec {
            points: runs[0].clone(),
            subpaths: runs.into_iter().skip(1).map(|points| VectorSubpath { points, ..Default::default() }).collect(),
            fill: Some(base.hex()),
            holes: Vec::new(),
            fill_rule: "nonzero".to_string(),
            stroke: "#00000000".to_string(),
            width: 0.01,
            closed: true,
            progress: 1.0,
            curves: Vec::new(),
            width_profile: Vec::new(),
            dash: Vec::new(),
        });
        if !is_line && lightest.hex() != darkest.hex() {
            spec.effects.push(EffectEntry::Plain(LayerEffect::GradientOverlay {
                gradient: GradientSpec {
                    angle: 90.0,
                    stops: vec![lightest.hex(), darkest.hex()],
                    scale: 1.0,
                    reverse: false,
                },
                opacity: 0.28,
                blend: ude_core::BlendMode::Overlay,
            }));
        }
        layers.push(spec);
        // Keep only materially different members as detail overlays; merge the rest
        // into the family gradient/base colour.
        if !is_line {
            for index in family {
                if by_color[index].is_empty() { continue; }
                let color = palette[index];
                let delta = ((color.r as f32 - base.r as f32).abs()
                    + (color.g as f32 - base.g as f32).abs()
                    + (color.b as f32 - base.b as f32).abs()) / 3.0;
                if delta < 28.0 || detail_count >= 32 { continue; }
                let runs = std::mem::take(&mut by_color[index]);
                let Some(first) = runs.first() else { continue; };
                let mut detail = LayerSpec::new(LayerKind::Path, 0.0, 0.0, width as f32, height as f32);
                detail.id = Some(format!("detail-{:03}", detail_count));
                detail.name = Some(format!("detail/{}", color.hex()));
                detail.opacity = 0.55;
                detail.path = Some(PathSpec {
                    points: first.clone(),
                    subpaths: runs.into_iter().skip(1).map(|points| VectorSubpath { points, ..Default::default() }).collect(),
                    fill: Some(color.hex()),
                    holes: Vec::new(),
                    fill_rule: "nonzero".to_string(),
                    stroke: "#00000000".to_string(),
                    width: 0.01,
                    closed: true,
                    progress: 1.0,
                    curves: Vec::new(),
                    width_profile: Vec::new(),
                    dash: Vec::new(),
                });
                layers.push(detail);
                detail_count += 1;
            }
        }
    }
    if layers.is_empty() {
        return Err(UdeError::InvalidDocument("trace produced no paths".to_string()));
    }
    let out_w = crop_w as f32;
    let out_h = crop_h as f32;
    let sx = out_w / width.max(1) as f32;
    let sy = out_h / height.max(1) as f32;
    for layer in &mut layers {
        layer.x *= sx;
        layer.y *= sy;
        layer.w *= sx;
        layer.h *= sy;
    }
    let path_count = layers.len() as u32;
    let family_count = layers.iter().filter(|layer| layer.name.as_deref().is_some_and(|name| name.starts_with("family/"))).count();
    let mut hash = hash_bytes(format!("{:?}", options).as_bytes());
    let path_text = std::fs::read(path).unwrap_or_default();
    hash.push_str(&hash_bytes(&path_text));
    let elapsed = started.elapsed().as_millis();
    Ok(TraceOutput {
        layers,
        trace_id: hash,
        metrics: json!({
            "sourceWidth": source_w,
            "sourceHeight": source_h,
            "crop": [crop_x, crop_y, crop_w, crop_h],
            "workWidth": width,
            "workHeight": height,
            "colors": palette.len(),
            "components": component_count,
            "paths": path_count,
            "families": family_count,
            "details": detail_count,
            "elapsedMs": elapsed,
        }),
    })
}

/// Trace the union of pixel squares along exact grid edges.  Adjacent regions
/// share an edge, so there are no half-pixel white seams between layers.
fn boundary_loops(component: &[(u32, u32)]) -> Option<(Vec<(f32, f32)>, Vec<Vec<(f32, f32)>>)> {
    let set: std::collections::HashSet<(i32, i32)> =
        component.iter().map(|(x, y)| (*x as i32, *y as i32)).collect();
    let mut edges: std::collections::HashMap<(i32, i32), Vec<(i32, i32)>> =
        std::collections::HashMap::new();
    for (x, y) in &set {
        let x = *x;
        let y = *y;
        if !set.contains(&(x, y - 1)) {
            edges.entry((x, y)).or_default().push((x + 1, y));
        }
        if !set.contains(&(x + 1, y)) {
            edges.entry((x + 1, y)).or_default().push((x + 1, y + 1));
        }
        if !set.contains(&(x, y + 1)) {
            edges.entry((x + 1, y + 1)).or_default().push((x, y + 1));
        }
        if !set.contains(&(x - 1, y)) {
            edges.entry((x, y + 1)).or_default().push((x, y));
        }
    }
    let mut loops: Vec<(f32, Vec<(f32, f32)>)> = Vec::new();
    while let Some(start) = edges.keys().next().copied() {
        let mut loop_points = Vec::new();
        let mut current = start;
        for _ in 0..(set.len() * 8 + 16) {
            loop_points.push((current.0 as f32, current.1 as f32));
            let Some(nexts) = edges.get_mut(&current) else { break; };
            if nexts.is_empty() {
                edges.remove(&current);
                break;
            }
            let next = nexts.remove(0);
            if nexts.is_empty() {
                edges.remove(&current);
            }
            current = next;
            if current == start {
                break;
            }
        }
        if loop_points.len() < 4 { continue; }
        let area: f32 = loop_points
            .windows(2)
            .map(|pair| pair[0].0 * pair[1].1 - pair[1].0 * pair[0].1)
            .sum::<f32>()
            / 2.0;
        if area.abs() < 1.0 { continue; }
        loops.push((area, loop_points));
    }
    if loops.is_empty() { return None; }
    loops.sort_by(|a, b| b.0.abs().partial_cmp(&a.0.abs()).unwrap_or(std::cmp::Ordering::Equal));
    let (_, outer) = loops.remove(0);
    let holes = loops.into_iter().map(|(_, points)| points).collect();
    Some((outer, holes))
}

fn simplify(points: &[(f32, f32)], epsilon: f32) -> Vec<(f32, f32)> {
    if points.len() <= 3 { return points.to_vec(); }
    let first = points[0];
    let last = points[points.len() - 1];
    let mut max_distance = 0.0;
    let mut index = 0;
    for i in 1..points.len() - 1 {
        let d = point_line_distance(points[i], first, last);
        if d > max_distance { max_distance = d; index = i; }
    }
    if max_distance <= epsilon {
        vec![first, last]
    } else {
        let mut left = simplify(&points[..=index], epsilon);
        let right = simplify(&points[index..], epsilon);
        left.pop();
        left.extend(right);
        left
    }
}

fn point_line_distance(point: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    if dx == 0.0 && dy == 0.0 {
        return ((point.0 - a.0).powi(2) + (point.1 - a.1).powi(2)).sqrt();
    }
    ((dy * point.0 - dx * point.1 + b.0 * a.1 - b.1 * a.0) / (dx * dx + dy * dy).sqrt()).abs()
}
