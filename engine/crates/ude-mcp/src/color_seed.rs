//! Colour-seeded line extraction.
//!
//! Quantise the reference into colour regions, take their boundaries, and emit
//! closed stroke paths.  These are topology seeds for LLM refinement — not the
//! final colour blocks.

use std::collections::HashMap;
use std::path::Path;

use image::GenericImageView;
use ude_core::{LayerKind, LayerSpec, PathSpec, Result, UdeError};

pub struct SeedOutput {
    pub layers: Vec<LayerSpec>,
    pub strokes: usize,
    pub regions: usize,
}

pub fn extract(
    reference: &Path,
    width: u32,
    height: u32,
    tolerance: f32,
    min_area: usize,
    max_regions: usize,
    max_strokes: usize,
    simplify: f32,
) -> Result<SeedOutput> {
    let source = image::open(reference)
        .map_err(|error| UdeError::InvalidDocument(format!("cannot open reference: {error}")))?
        .to_rgba8();
    let source = image::imageops::resize(&source, width, height, image::imageops::FilterType::Lanczos3);
    let tolerance2 = (tolerance.max(1.0) * tolerance.max(1.0)) as i32;
    let mut labels = vec![usize::MAX; (width * height) as usize];
    let mut visited = vec![false; labels.len()];
    let mut components: Vec<Vec<usize>> = Vec::new();
    let mut limit_hit = false;
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            if visited[index] { continue; }
            let label = components.len();
            let seed = source.get_pixel(x, y);
            let mut sum = [seed[0] as i64, seed[1] as i64, seed[2] as i64];
            let mut count = 1i64;
            let mut component = Vec::new();
            let mut stack = vec![(x, y)];
            visited[index] = true;
            labels[index] = label;
            while let Some((cx, cy)) = stack.pop() {
                component.push((cy * width + cx) as usize);
                let mean = [sum[0] / count, sum[1] / count, sum[2] / count];
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as i32 + dx;
                    let ny = cy as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                    let ni = (ny as u32 * width + nx as u32) as usize;
                    if visited[ni] { continue; }
                    let p = source.get_pixel(nx as u32, ny as u32);
                    let dr = p[0] as i64 - mean[0];
                    let dg = p[1] as i64 - mean[1];
                    let db = p[2] as i64 - mean[2];
                    if (dr * dr + dg * dg + db * db) as i32 > tolerance2 { continue; }
                    visited[ni] = true;
                    labels[ni] = label;
                    sum[0] += p[0] as i64; sum[1] += p[1] as i64; sum[2] += p[2] as i64;
                    count += 1;
                    stack.push((nx as u32, ny as u32));
                }
            }
            if component.len() >= min_area {
                components.push(component);
                if components.len() >= max_regions {
                    limit_hit = true;
                    break;
                }
            }
        }
        if limit_hit { break; }
    }

    let mut layers = Vec::new();
    for (region, component) in components.iter().enumerate() {
        let loops = loops_for(component, width);
        for points in loops {
            let points = simplify_closed(&points, simplify);
            if points.len() < 3 { continue; }
            let (min_x, min_y, max_x, max_y) = bbox(&points);
            let w = (max_x - min_x).max(1.0); let h = (max_y - min_y).max(1.0);
            if w < 3.0 && h < 3.0 { continue; }
            let normalize = |point: (f32, f32)| [
                ((point.0 - min_x) / w).clamp(0.0, 1.0),
                ((point.1 - min_y) / h).clamp(0.0, 1.0),
            ];
            let normalized: Vec<[f32; 2]> = points.iter().map(|p| normalize((p[0], p[1]))).collect();
            let closed_points: Vec<(f32, f32)> = points.iter().map(|p| (p[0], p[1])).chain(std::iter::once((points[0][0], points[0][1]))).collect();
            let mut curves = Vec::new();
            for index in 1..closed_points.len() {
                let p0 = closed_points[index - 1];
                let p1 = closed_points[index];
                let before = closed_points[index.saturating_sub(2)];
                let after = closed_points[(index + 1).min(closed_points.len() - 1)];
                let c1 = (p0.0 + (p1.0 - before.0) / 6.0, p0.1 + (p1.1 - before.1) / 6.0);
                let c2 = (p1.0 - (after.0 - p0.0) / 6.0, p1.1 - (after.1 - p0.1) / 6.0);
                let a = normalize(c1); let b = normalize(c2); let c = normalize(p1);
                curves.push([a[0], a[1], b[0], b[1], c[0], c[1]]);
            }
            let mut spec = LayerSpec::new(LayerKind::Path, min_x, min_y, w, h);
            spec.id = Some(format!("seed-{:04}", layers.len()));
            spec.name = Some("anchor/seed".to_string());
            spec.path = Some(PathSpec {
                points: vec![normalized[0]],
                subpaths: Vec::new(),
                fill: None,
                holes: Vec::new(),
                fill_rule: "nonzero".to_string(),
                stroke: "#17161A".to_string(),
                width: 2.2,
                closed: true,
                progress: 1.0,
                curves,
                width_profile: Vec::new(),
                dash: Vec::new(),
            });
            layers.push(spec);
        }
        let _ = region;
    }
    layers.sort_by(|a, b| {
        let length = |spec: &LayerSpec| {
            let Some(path) = &spec.path else { return 0.0; };
            path.points.windows(2).map(|pair| {
                let dx = (pair[1][0] - pair[0][0]) * spec.w;
                let dy = (pair[1][1] - pair[0][1]) * spec.h;
                (dx * dx + dy * dy).sqrt()
            }).sum::<f32>()
        };
        length(b).partial_cmp(&length(a)).unwrap_or(std::cmp::Ordering::Equal)
    });
    if max_strokes > 0 {
        layers.truncate(max_strokes);
    }
    for (index, layer) in layers.iter_mut().enumerate() {
        layer.id = Some(format!("seed-{:04}", index));
    }
    let strokes = layers.len();
    Ok(SeedOutput { strokes, regions: components.len(), layers })
}

fn loops_for(component: &[usize], width: u32) -> Vec<Vec<[f32; 2]>> {
    let set: std::collections::HashSet<(i32, i32)> = component.iter()
        .map(|index| ((*index as u32 % width) as i32, (*index as u32 / width) as i32))
        .collect();
    let mut edges: HashMap<(i32, i32), Vec<(i32, i32)>> = HashMap::new();
    for (x, y) in &set {
        let mut add = |from, to| edges.entry(from).or_insert_with(Vec::new).push(to);
        if !set.contains(&(*x, *y - 1)) { add((*x, *y), (*x + 1, *y)); }
        if !set.contains(&(*x + 1, *y)) { add((*x + 1, *y), (*x + 1, *y + 1)); }
        if !set.contains(&(*x, *y + 1)) { add((*x + 1, *y + 1), (*x, *y + 1)); }
        if !set.contains(&(*x - 1, *y)) { add((*x, *y + 1), (*x, *y)); }
    }
    let mut loops = Vec::new();
    while let Some(start) = edges.keys().next().copied() {
        let mut points = Vec::new();
        let mut current = start;
        loop {
            let Some(nexts) = edges.get_mut(&current) else { break; };
            let next = nexts.pop().unwrap();
            if nexts.is_empty() { edges.remove(&current); }
            points.push([current.0 as f32, current.1 as f32]);
            current = next;
            if current == start { break; }
            if points.len() > set.len() * 4 { break; }
        }
        if points.len() >= 3 { loops.push(points); }
    }
    loops
}

fn simplify_closed(points: &[[f32; 2]], epsilon: f32) -> Vec<[f32; 2]> {
    if points.len() <= 4 { return points.to_vec(); }
    let mut keep = vec![false; points.len()];
    keep[0] = true; keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 { continue; }
        let (a, b) = (points[start], points[end]);
        let dx = b[0] - a[0]; let dy = b[1] - a[1];
        let denom = (dx * dx + dy * dy).sqrt().max(0.0001);
        let mut best = 0.0; let mut index = start;
        for i in start + 1..end {
            let p = points[i];
            let d = ((dy * p[0] - dx * p[1] + b[0] * a[1] - b[1] * a[0]) / denom).abs();
            if d > best { best = d; index = i; }
        }
        if best > epsilon { keep[index] = true; stack.push((start, index)); stack.push((index, end)); }
    }
    points.iter().enumerate().filter_map(|(index, point)| keep[index].then_some(*point)).collect()
}

fn bbox(points: &[[f32; 2]]) -> (f32, f32, f32, f32) {
    let mut min_x = f32::MAX; let mut min_y = f32::MAX;
    let mut max_x = f32::MIN; let mut max_y = f32::MIN;
    for p in points { min_x = min_x.min(p[0]); min_y = min_y.min(p[1]); max_x = max_x.max(p[0]); max_y = max_y.max(p[1]); }
    (min_x, min_y, max_x, max_y)
}
