//! High-resolution line-art extraction and Bezier fitting.
//!
//! The fill pass is semantic; this pass is for the structure a fill can not
//! express: seams, stitches, hair strands, lace edges, gold filigree.  Work at
//! an integer super-resolution, skeletonise, then fit cubic Beziers in canvas
//! coordinates.  The document stores native stroke paths, never SVG.

use std::path::Path;

use image::GenericImageView;
use ude_core::{LayerKind, LayerSpec, PathSpec, Result, UdeError};

pub struct BaseImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct LineArtOptions {
    pub scale: u32,
    pub threshold: u8,
    pub min_length: usize,
    pub max_strokes: usize,
    pub width: f32,
    pub color: String,
    pub min_missing_ratio: f32,
}

impl Default for LineArtOptions {
    fn default() -> Self {
        Self {
            scale: 2,
            threshold: 18,
            min_length: 8,
            max_strokes: 120,
            width: 1.15,
            color: "#17161A".to_string(),
            min_missing_ratio: 0.18,
        }
    }
}

pub struct LineArtOutput {
    pub layers: Vec<LayerSpec>,
    pub metrics: serde_json::Value,
}

struct Stroke {
    points: Vec<(f32, f32)>,
    radii: Vec<f32>,
}

pub fn trace(path: &Path, base: Option<&BaseImage>, options: &LineArtOptions) -> Result<LineArtOutput> {
    let started = std::time::Instant::now();
    let source = image::open(path)
        .map_err(|error| UdeError::InvalidDocument(format!("cannot open reference image: {error}")))?
        .to_rgba8();
    let (source_w, source_h) = source.dimensions();
    let scale = options.scale.clamp(1, 4);
    let width = source_w * scale;
    let height = source_h * scale;
    let resized = image::imageops::resize(&source, width, height, image::imageops::FilterType::Triangle);
    let mut gray = vec![0u8; (width * height) as usize];
    for (x, y, pixel) in resized.enumerate_pixels() {
        let alpha = pixel[3] as f32 / 255.0;
        let inverse = 1.0 - alpha;
        let r = pixel[0] as f32 * alpha + 255.0 * inverse;
        let g = pixel[1] as f32 * alpha + 255.0 * inverse;
        let b = pixel[2] as f32 * alpha + 255.0 * inverse;
        gray[(y * width + x) as usize] = (0.299 * r + 0.587 * g + 0.114 * b).round() as u8;
    }

    // Black-hat: closing minus source.  It keeps thin dark lines and rejects
    // large dark masses (hair/dress), which is exactly what fills already own.
    let base_gray = base.map(|image| {
        let mut out = vec![0u8; (image.width * image.height) as usize];
        for y in 0..image.height {
            for x in 0..image.width {
                let i = ((y * image.width + x) * 4) as usize;
                out[(y * image.width + x) as usize] =
                    (0.299 * image.rgba[i] as f32 + 0.587 * image.rgba[i + 1] as f32 + 0.114 * image.rgba[i + 2] as f32) as u8;
            }
        }
        out
    });

    // Local contrast is more reliable than a hand-rolled black-hat on thin,
    // anti-aliased anime lines: dark line + bright neighbours gives a ridge.
    let radius = (1 * scale as usize).max(2);
    let darkest = min_filter(&gray, width, height, radius);
    let brightest = max_filter(&gray, width, height, radius);
    let mut mask = vec![0u8; (width * height) as usize];
    for i in 0..mask.len() {
        let contrast = brightest[i].saturating_sub(darkest[i]);
        if contrast >= options.threshold && gray[i] < 150 { mask[i] = 1; }
    }

    let mask_pixels = mask.iter().filter(|value| **value == 1).count();
    skeletonize(&mut mask, width, height);
    let skeleton_pixels = mask.iter().filter(|value| **value == 1).count();
    let distances = distance_transform(&mask, width, height);
    let candidates = trace_skeleton(&mask, width, height, &distances, options.min_length * scale as usize);
    let mut strokes = Vec::new();
    let mut kept = 0usize;
    for stroke in candidates {
        if let Some(base_gray) = &base_gray {
            let mut missing = 0usize;
            let mut total = 0usize;
            for (x, y) in &stroke.points {
                let sx = ((*x / scale as f32) / source_w as f32 * base.unwrap().width as f32) as u32;
                let sy = ((*y / scale as f32) / source_h as f32 * base.unwrap().height as f32) as u32;
                let bx = sx.min(base.unwrap().width.saturating_sub(1));
                let by = sy.min(base.unwrap().height.saturating_sub(1));
                let target = gray[(*y as u32 * width + *x as u32) as usize];
                let base_value = base_gray[(by * base.unwrap().width + bx) as usize];
                if target.saturating_add(10) < base_value { missing += 1; }
                total += 1;
            }
            if total > 0 && (missing as f32 / total as f32) < options.min_missing_ratio { continue; }
        }
        kept += 1;
        strokes.push(stroke);
    }
    let mut layers = Vec::new();
    let mut path_count = 0usize;
    strokes.sort_by(|a, b| {
        let length = |stroke: &Stroke| stroke.points.windows(2).map(|pair| {
            let dx = pair[1].0 - pair[0].0; let dy = pair[1].1 - pair[0].1;
            (dx * dx + dy * dy).sqrt()
        }).sum::<f32>();
        length(b).partial_cmp(&length(a)).unwrap_or(std::cmp::Ordering::Equal)
    });
    for stroke in strokes {
        if path_count >= options.max_strokes { break; }
        let simplified = rdp(&stroke.points, 0.9);
        if simplified.len() < 2 { continue; }
        let max_radius = stroke.radii.iter().copied().fold(0.1f32, f32::max);
        let base_width = (max_radius * 2.0 / scale as f32).max(0.65);
        let width_profile: Vec<f32> = simplified.iter().map(|point| {
            let mut best = 0.0f32;
            for (index, original) in stroke.points.iter().enumerate() {
                let dx = point.0 - original.0;
                let dy = point.1 - original.1;
                if dx * dx + dy * dy <= 2.0 {
                    best = best.max(stroke.radii.get(index).copied().unwrap_or(0.0));
                }
            }
            (best / max_radius).clamp(0.25, 1.0)
        }).collect();
        let (min_x, min_y, max_x, max_y) = bounds(&simplified, scale);
        let w = (max_x - min_x).max(1.0);
        let h = (max_y - min_y).max(1.0);
        let normalize = |p: (f32, f32)| {
            [((p.0 / scale as f32 - min_x) / w).clamp(0.0, 1.0),
             ((p.1 / scale as f32 - min_y) / h).clamp(0.0, 1.0)]
        };
        let first = normalize(simplified[0]);
        let mut curves = Vec::new();
        for index in 1..simplified.len() {
            let p0 = simplified[index.saturating_sub(1)];
            let p1 = simplified[index];
            let before = simplified[index.saturating_sub(2)];
            let after = simplified[(index + 1).min(simplified.len() - 1)];
            let c1 = (p0.0 + (p1.0 - before.0) / 6.0, p0.1 + (p1.1 - before.1) / 6.0);
            let c2 = (p1.0 - (after.0 - p0.0) / 6.0, p1.1 - (after.1 - p0.1) / 6.0);
            let a = normalize(c1);
            let b = normalize(c2);
            let c = normalize(p1);
            curves.push([a[0], a[1], b[0], b[1], c[0], c[1]]);
        }
        if curves.is_empty() { continue; }
        let mut spec = LayerSpec::new(LayerKind::Path, min_x, min_y, w, h);
        spec.id = Some(format!("lineart-{:03}", path_count));
        spec.name = Some("lineart".to_string());
        spec.path = Some(PathSpec {
            points: vec![first],
            subpaths: Vec::new(),
            fill: None,
            holes: Vec::new(),
            fill_rule: "nonzero".to_string(),
            stroke: options.color.clone(),
            width: options.width.max(base_width),
            closed: false,
            progress: 1.0,
            curves,
            width_profile,
            dash: Vec::new(),
        });
        layers.push(spec);
        path_count += 1;
    }
    let elapsed = started.elapsed().as_millis();
    Ok(LineArtOutput {
        layers,
        metrics: serde_json::json!({
            "scale": scale,
            "threshold": options.threshold,
            "strokes": path_count,
            "candidates": kept,
            "maskPixels": mask_pixels,
            "skeletonPixels": skeleton_pixels,
            "workWidth": width,
            "workHeight": height,
            "elapsedMs": elapsed
        }),
    })
}

fn bounds(points: &[(f32, f32)], scale: u32) -> (f32, f32, f32, f32) {
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for (x, y) in points {
        min_x = min_x.min(x / scale as f32);
        min_y = min_y.min(y / scale as f32);
        max_x = max_x.max(x / scale as f32);
        max_y = max_y.max(y / scale as f32);
    }
    (min_x, min_y, max_x, max_y)
}

fn min_filter(input: &[u8], width: u32, height: u32, radius: usize) -> Vec<u8> {
    let mut out = vec![0u8; input.len()];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let mut value = 255u8;
            for dy in y.saturating_sub(radius)..=(y + radius).min(height as usize - 1) {
                for dx in x.saturating_sub(radius)..=(x + radius).min(width as usize - 1) {
                    value = value.min(input[dy * width as usize + dx]);
                }
            }
            out[y * width as usize + x] = value;
        }
    }
    out
}

fn max_filter(input: &[u8], width: u32, height: u32, radius: usize) -> Vec<u8> {
    let mut out = vec![0u8; input.len()];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let mut value = 0u8;
            for dy in y.saturating_sub(radius)..=(y + radius).min(height as usize - 1) {
                for dx in x.saturating_sub(radius)..=(x + radius).min(width as usize - 1) {
                    value = value.max(input[dy * width as usize + dx]);
                }
            }
            out[y * width as usize + x] = value;
        }
    }
    out
}

/// Zhang-Suen thinning.  One-pixel skeleton for line fitting.
fn skeletonize(mask: &mut [u8], width: u32, height: u32) {
    let mut changed = true;
    while changed {
        changed = false;
        for phase in 0..2 {
            let mut remove = Vec::new();
            for y in 1..height as usize - 1 {
                for x in 1..width as usize - 1 {
                    let index = y * width as usize + x;
                    if mask[index] == 0 { continue; }
                    let p = |dx: i32, dy: i32| mask[(y as i32 + dy) as usize * width as usize + (x as i32 + dx) as usize];
                    let neighbours = [p(0, -1), p(1, -1), p(1, 0), p(1, 1), p(0, 1), p(-1, 1), p(-1, 0), p(-1, -1)];
                    let count: u8 = neighbours.iter().sum();
                    if !(2..=6).contains(&count) { continue; }
                    let transitions = (0..8).filter(|i| neighbours[*i] == 0 && neighbours[(*i + 1) % 8] == 1).count();
                    if transitions != 1 { continue; }
                    let (a, b) = if phase == 0 { (neighbours[0] * neighbours[2] * neighbours[4], neighbours[2] * neighbours[4] * neighbours[6]) } else { (neighbours[0] * neighbours[2] * neighbours[6], neighbours[0] * neighbours[4] * neighbours[6]) };
                    if a == 0 && b == 0 { remove.push(index); }
                }
            }
            if !remove.is_empty() {
                changed = true;
                for index in remove { mask[index] = 0; }
            }
        }
    }
}

fn distance_transform(mask: &[u8], width: u32, height: u32) -> Vec<f32> {
    let mut distance = vec![0.0f32; mask.len()];
    for (index, value) in mask.iter().enumerate() {
        distance[index] = if *value == 0 { 0.0 } else { 1_000_000.0 };
    }
    let w = width as usize;
    let h = height as usize;
    let diagonal = std::f32::consts::SQRT_2;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if distance[i] == 0.0 { continue; }
            if x > 0 { distance[i] = distance[i].min(distance[i - 1] + 1.0); }
            if y > 0 { distance[i] = distance[i].min(distance[i - w] + 1.0); }
            if x > 0 && y > 0 { distance[i] = distance[i].min(distance[i - w - 1] + diagonal); }
            if x + 1 < w && y > 0 { distance[i] = distance[i].min(distance[i - w + 1] + diagonal); }
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let i = y * w + x;
            if distance[i] == 0.0 { continue; }
            if x + 1 < w { distance[i] = distance[i].min(distance[i + 1] + 1.0); }
            if y + 1 < h { distance[i] = distance[i].min(distance[i + w] + 1.0); }
            if x + 1 < w && y + 1 < h { distance[i] = distance[i].min(distance[i + w + 1] + diagonal); }
            if x > 0 && y + 1 < h { distance[i] = distance[i].min(distance[i + w - 1] + diagonal); }
        }
    }
    distance
}

fn trace_skeleton(mask: &[u8], width: u32, height: u32, distances: &[f32], min_length: usize) -> Vec<Stroke> {
    let w = width as usize;
    let h = height as usize;
    let neighbours = |index: usize| -> Vec<usize> {
        let x = index % w;
        let y = index / w;
        let mut out = Vec::new();
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                if dx == 0 && dy == 0 { continue; }
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 { continue; }
                let ni = ny as usize * w + nx as usize;
                if mask[ni] == 1 { out.push(ni); }
            }
        }
        out
    };
    let mut used_edges = std::collections::HashSet::new();
    let mut strokes = Vec::new();
    let walk = |start: usize, first: usize, used: &mut std::collections::HashSet<(usize, usize)>, strokes: &mut Vec<Stroke>| {
        let mut path = vec![start, first];
        used.insert((start.min(first), start.max(first)));
        let mut previous = start;
        let mut current = first;
        loop {
            let next: Vec<usize> = neighbours(current).into_iter().filter(|n| *n != previous).collect();
            if neighbours(current).len() != 2 || next.len() != 1 { break; }
            let next = next[0];
            used.insert((current.min(next), current.max(next)));
            path.push(next);
            previous = current;
            current = next;
        }
        let points: Vec<(f32, f32)> = path.iter().map(|index| ((*index % w) as f32, (*index / w) as f32)).collect();
        if points.len() < min_length { return; }
        let radii = path.iter().map(|index| distances[*index]).collect();
        strokes.push(Stroke { points, radii });
    };
    // Branch at every endpoint/junction; an edge is walked exactly once.
    for index in 0..mask.len() {
        if mask[index] == 0 || neighbours(index).len() == 2 { continue; }
        for next in neighbours(index) {
            let edge = (index.min(next), index.max(next));
            if used_edges.contains(&edge) { continue; }
            walk(index, next, &mut used_edges, &mut strokes);
        }
    }
    // Remaining closed loops.
    for index in 0..mask.len() {
        if mask[index] == 0 { continue; }
        for next in neighbours(index) {
            let edge = (index.min(next), index.max(next));
            if used_edges.contains(&edge) { continue; }
            walk(index, next, &mut used_edges, &mut strokes);
        }
    }
    strokes
}

fn rdp(points: &[(f32, f32)], epsilon: f32) -> Vec<(f32, f32)> {
    if points.len() <= 2 { return points.to_vec(); }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 { continue; }
        let first = points[start];
        let last = points[end];
        let mut max_distance = 0.0;
        let mut index = start;
        for i in start + 1..end {
            let d = point_line_distance(points[i], first, last);
            if d > max_distance { max_distance = d; index = i; }
        }
        if max_distance > epsilon {
            keep[index] = true;
            stack.push((start, index));
            stack.push((index, end));
        }
    }
    points.iter().enumerate().filter_map(|(index, point)| keep[index].then_some(*point)).collect()
}

fn point_line_distance(point: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    if dx == 0.0 && dy == 0.0 {
        return ((point.0 - a.0).powi(2) + (point.1 - a.1).powi(2)).sqrt();
    }
    ((dy * point.0 - dx * point.1 + b.0 * a.1 - b.1 * a.0) / (dx * dx + dy * dy).sqrt()).abs()
}
