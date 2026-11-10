//! Line-constrained region fill.
//!
//! The line art is rasterised into a barrier mask.  Connected non-line pixels
//! become editable vector regions; each region samples the reference image and
//! becomes a native path fill below the line layers.  This is the line-first
//! colour path — it does not quantise the whole raster into colour families.

use std::collections::HashMap;
use std::path::Path;

use image::{GenericImageView, RgbaImage};
use ude_core::VectorSubpath;
use ude_core::{Document, Layer, LayerKind, LayerSpec, PathSpec, Result, UdeError};

pub struct RegionOutput {
    pub layers: Vec<LayerSpec>,
    pub regions: usize,
    pub pixels: usize,
}

pub fn fill(
    reference: &Path,
    document: &Document,
    line_group: &str,
    max_regions: usize,
    min_area: usize,
    simplify: f32,
) -> Result<RegionOutput> {
    let group = document
        .composition
        .layers
        .iter()
        .find(|layer| layer.id == line_group || layer.name == line_group)
        .ok_or_else(|| UdeError::InvalidDocument(format!("line group not found: {line_group}")))?;
    let width = document.composition.canvas.width.max(1);
    let height = document.composition.canvas.height.max(1);
    let source = image::open(reference)
        .map_err(|error| UdeError::InvalidDocument(format!("cannot open reference: {error}")))?
        .to_rgba8();
    let source = image::imageops::resize(&source, width, height, image::imageops::FilterType::Lanczos3);
    let mut barrier = vec![false; (width * height) as usize];
    rasterize_lines(&group.children, width, height, &mut barrier);

    let mut labels = vec![usize::MAX; (width * height) as usize];
    let mut components: Vec<Vec<usize>> = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            if barrier[index] || labels[index] != usize::MAX { continue; }
            let label = components.len();
            let mut component = Vec::new();
            let mut stack = vec![(x, y)];
            labels[index] = label;
            while let Some((cx, cy)) = stack.pop() {
                component.push((cy * width + cx) as usize);
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as i32 + dx;
                    let ny = cy as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                    let ni = (ny as u32 * width + nx as u32) as usize;
                    if !barrier[ni] && labels[ni] == usize::MAX {
                        labels[ni] = label;
                        stack.push((nx as u32, ny as u32));
                    }
                }
            }
            components.push(component);
        }
    }

    let mut order: Vec<usize> = (0..components.len()).collect();
    order.sort_by_key(|index| std::cmp::Reverse(components[*index].len()));
    let mut layers = Vec::new();
    let mut pixels = 0usize;
    for (rank, index) in order.into_iter().enumerate() {
        if layers.len() >= max_regions { break; }
        let component = &components[index];
        if component.len() < min_area { continue; }
        pixels += component.len();
        let color = average_color(&source, width, component);
        let loops = boundary_loops(component, &labels, index, width, height);
        if loops.is_empty() { continue; }
        let mut simplified: Vec<Vec<[f32; 2]>> = loops
            .into_iter()
            .map(|points| simplify_closed(&points, simplify))
            .filter(|points| points.len() >= 3)
            .collect();
        if simplified.is_empty() { continue; }
        simplified.sort_by_key(|points| std::cmp::Reverse(points.len()));
        let outer = simplified.remove(0);
        let (min_x, min_y, max_x, max_y) = bbox(&outer);
        let w = (max_x - min_x).max(1.0);
        let h = (max_y - min_y).max(1.0);
        let normalize = |points: &[[f32; 2]]| -> Vec<[f32; 2]> {
            points.iter().map(|point| [((point[0] - min_x) / w).clamp(0.0, 1.0), ((point[1] - min_y) / h).clamp(0.0, 1.0)]).collect()
        };
        let mut spec = LayerSpec::new(LayerKind::Path, min_x, min_y, w, h);
        spec.id = Some(format!("region-{:03}", rank));
        spec.name = Some(format!("region/#{:02X}{:02X}{:02X}", color.0, color.1, color.2));
        spec.path = Some(PathSpec {
            points: normalize(&outer),
            subpaths: simplified.iter().map(|points| VectorSubpath { points: normalize(points), ..Default::default() }).collect(),
            fill: Some(format!("#{:02X}{:02X}{:02X}", color.0, color.1, color.2)),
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
        layers.push(spec);
    }
    let regions = layers.len();
    Ok(RegionOutput { layers, regions, pixels })
}

fn rasterize_lines(layers: &[Layer], width: u32, height: u32, mask: &mut [bool]) {
    for layer in layers {
        if !layer.visible { continue; }
        if let Some(path) = &layer.path {
            let mut previous: Option<(f32, f32)> = None;
            for [px, py] in &path.points {
                let point = (layer.x + px * layer.w, layer.y + py * layer.h);
                if let Some(from) = previous { draw_mask(mask, width, height, from, point, 0); }
                previous = Some(point);
            }
            for curve in &path.curves {
                let point = (layer.x + curve[4] * layer.w, layer.y + curve[5] * layer.h);
                if let Some(from) = previous { draw_mask(mask, width, height, from, point, 0); }
                previous = Some(point);
            }
            if path.closed {
                if let Some(from) = previous {
                    let first = (layer.x + path.points[0][0] * layer.w, layer.y + path.points[0][1] * layer.h);
                    draw_mask(mask, width, height, from, first, 0);
                }
            }
        }
        rasterize_lines(&layer.children, width, height, mask);
    }
}

fn draw_mask(mask: &mut [bool], width: u32, height: u32, from: (f32, f32), to: (f32, f32), radius: i32) {
    let steps = ((to.0 - from.0).abs().max((to.1 - from.1).abs())).max(1.0) as usize;
    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let x = (from.0 + (to.0 - from.0) * t).round() as i32;
        let y = (from.1 + (to.1 - from.1) * t).round() as i32;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let nx = x + dx;
                let ny = y + dy;
                if nx >= 0 && ny >= 0 && nx < width as i32 && ny < height as i32 {
                    mask[(ny as u32 * width + nx as u32) as usize] = true;
                }
            }
        }
    }
}

fn dilate(mask: &mut [bool], width: u32, height: u32) {
    let original = mask.to_vec();
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            if original[index] { continue; }
            let mut hit = false;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx >= 0 && ny >= 0 && nx < width as i32 && ny < height as i32
                        && original[(ny as u32 * width + nx as u32) as usize] { hit = true; }
                }
            }
            if hit { mask[index] = true; }
        }
    }
}

fn average_color(source: &RgbaImage, width: u32, component: &[usize]) -> (u8, u8, u8) {
    let mut sum = [0u64; 3];
    for index in component {
        let x = (*index as u32 % width) as u32;
        let y = (*index as u32 / width) as u32;
        let p = source.get_pixel(x, y);
        sum[0] += p[0] as u64; sum[1] += p[1] as u64; sum[2] += p[2] as u64;
    }
    let n = component.len().max(1) as u64;
    ((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8)
}

fn boundary_loops(component: &[usize], labels: &[usize], label: usize, width: u32, height: u32) -> Vec<Vec<[f32; 2]>> {
    let set: std::collections::HashSet<(i32, i32)> = component.iter().map(|index| ((*index as u32 % width) as i32, (*index as u32 / width) as i32)).collect();
    let mut edges: HashMap<(i32, i32), Vec<(i32, i32)>> = HashMap::new();
    for (x, y) in &set {
        let mut add = |from: (i32, i32), to: (i32, i32)| { edges.entry(from).or_default().push(to); };
        if !set.contains(&(*x, *y - 1)) { add((*x, *y), (*x + 1, *y)); }
        if !set.contains(&(*x + 1, *y)) { add((*x + 1, *y), (*x + 1, *y + 1)); }
        if !set.contains(&(*x, *y + 1)) { add((*x + 1, *y + 1), (*x, *y + 1)); }
        if !set.contains(&(*x - 1, *y)) { add((*x, *y + 1), (*x, *y)); }
    }
    let _ = (labels, label, height);
    let mut loops = Vec::new();
    while let Some(start) = edges.keys().next().copied() {
        let mut loop_points = Vec::new();
        let mut current = start;
        loop {
            let Some(nexts) = edges.get_mut(&current) else { break; };
            let next = nexts.pop().unwrap();
            if nexts.is_empty() { edges.remove(&current); }
            loop_points.push([current.0 as f32, current.1 as f32]);
            current = next;
            if current == start { break; }
            if loop_points.len() > set.len() * 4 { break; }
        }
        if loop_points.len() >= 3 { loops.push(loop_points); }
    }
    loops
}

fn simplify_closed(points: &[[f32; 2]], epsilon: f32) -> Vec<[f32; 2]> {
    if points.len() <= 4 { return points.to_vec(); }
    let mut out = Vec::new();
    let mut stack = vec![(0usize, points.len() - 1)];
    let mut keep = vec![false; points.len()];
    keep[0] = true; keep[points.len() - 1] = true;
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
    for (index, point) in points.iter().enumerate() { if keep[index] { out.push(*point); } }
    out
}

fn bbox(points: &[[f32; 2]]) -> (f32, f32, f32, f32) {
    let mut min_x = f32::MAX; let mut min_y = f32::MAX;
    let mut max_x = f32::MIN; let mut max_y = f32::MIN;
    for point in points {
        min_x = min_x.min(point[0]); min_y = min_y.min(point[1]);
        max_x = max_x.max(point[0]); max_y = max_y.max(point[1]);
    }
    (min_x, min_y, max_x, max_y)
}
