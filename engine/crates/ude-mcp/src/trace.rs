//! Raster → native vector paths for the UDE document.
//!
//! This is the deterministic core behind `reference_trace`.  It is deliberately
//! independent from MCP/JSON so the same function can be unit-tested or called by
//! a local workflow.  The output is a set of native path layers; no image layer is
//! created and no separate renderer is used.

use std::path::Path;

use image::{GenericImageView, RgbaImage};
use serde_json::{Value, json};

use ude_core::{LayerKind, LayerSpec, PathSpec, Result, UdeError};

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
        }
    }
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

    let grid = options.grid.clamp(64, 1024);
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
    let colors = options.colors.clamp(2, 24) as usize;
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

    let mut components: Vec<(usize, usize, Vec<(u32, u32)>)> = Vec::new();
    let mut component_count = 0u32;
    let mut visited = vec![false; (width * height) as usize];
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            if visited[index] || labels[index] == usize::MAX { continue; }
            let label = labels[index];
            let mut component = Vec::new();
            let mut stack = vec![(x, y)];
            visited[index] = true;
            while let Some((cx, cy)) = stack.pop() {
                component.push((cx, cy));
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as i32 + dx;
                    let ny = cy as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                    let ni = (ny as u32 * width + nx as u32) as usize;
                    if !visited[ni] && labels[ni] == label {
                        visited[ni] = true;
                        stack.push((nx as u32, ny as u32));
                    }
                }
            }
            component_count += 1;
            if component.len() >= min_area {
                components.push((component.len(), label, component));
            }
        }
    }
    // Largest regions first; small details are painted later on top.
    components.sort_by(|a, b| b.0.cmp(&a.0));

    let mut layers = Vec::new();
    let mut path_count = 0u32;
    for (_, label, component) in components.into_iter().take(options.max_paths as usize) {
        let Some((outer, holes)) = boundary_loops(&component) else { continue; };
        let simplified = simplify(&outer, options.epsilon.max(0.25));
        if simplified.len() < 3 { continue; }
        let min_x = simplified.iter().map(|p| p.0).fold(f32::MAX, f32::min);
        let min_y = simplified.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        let max_x = simplified.iter().map(|p| p.0).fold(f32::MIN, f32::max);
        let max_y = simplified.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        let normalized_holes: Vec<Vec<[f32; 2]>> = holes.into_iter().filter_map(|hole| {
            let simplified = simplify(&hole, options.epsilon.max(0.25));
            if simplified.len() < 3 { return None; }
            Some(simplified.iter().map(|(px, py)| {
                [((px - min_x) / (max_x - min_x).max(1.0)).clamp(0.0, 1.0),
                 ((py - min_y) / (max_y - min_y).max(1.0)).clamp(0.0, 1.0)]
            }).collect())
        }).collect();
        let box_w = (max_x - min_x).max(1.0);
        let box_h = (max_y - min_y).max(1.0);
        let normalized: Vec<[f32; 2]> = simplified.iter().map(|(px, py)| {
            [((px - min_x) / box_w).clamp(0.0, 1.0), ((py - min_y) / box_h).clamp(0.0, 1.0)]
        }).collect();
        let color = palette[label].hex();
        let mut spec = LayerSpec::new(LayerKind::Path, min_x, min_y, box_w, box_h);
        spec.id = Some(format!("trace-{:03}-{:03}", label, path_count));
        spec.name = Some(format!("trace/{color}/{:03}", path_count));
        spec.path = Some(PathSpec {
            points: normalized,
            subpaths: Vec::new(),
            fill: Some(color.clone()),
            holes: Vec::new(),
            fill_rule: "nonzero".to_string(),
            stroke: color.clone(),
            width: 2.0,
            closed: true,
            progress: 1.0,
            curves: Vec::new(),
            width_profile: Vec::new(),
            dash: Vec::new(),
        });
        layers.push(spec);
        path_count += 1;
    }
    if layers.is_empty() {
        return Err(UdeError::InvalidDocument("trace produced no paths".to_string()));
    }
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
