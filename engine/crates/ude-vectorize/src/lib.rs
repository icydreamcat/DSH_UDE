//! Standalone raster → editable vector regions.
//!
//! This crate is deliberately independent of MCP, agents and the UDE document.
//! It can be tested as a library or CLI: segmentation → soft mask → marching
//! squares (subpixel contour) → simplified closed paths.

use std::collections::HashMap;
use std::path::Path;

use image::GenericImageView;
use serde::Serialize;

pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone)]
pub struct VectorizeOptions {
    pub tolerance: f32,
    pub min_area: usize,
    pub max_objects: usize,
    pub max_dimension: u32,
    pub simplify: f32,
}

impl Default for VectorizeOptions {
    fn default() -> Self {
        Self { tolerance: 18.0, min_area: 24, max_objects: 300, max_dimension: 768, simplify: 1.2 }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct VectorObject {
    pub object_id: String,
    pub fill: String,
    pub bbox: [f32; 4],
    pub area: usize,
    pub outer: Vec<[f32; 2]>,
    pub holes: Vec<Vec<[f32; 2]>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VectorMetrics {
    pub width: u32,
    pub height: u32,
    pub regions: usize,
    pub objects: usize,
    pub paths: usize,
    pub mean_area: f32,
    pub max_objects_hit: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VectorScene {
    pub width: u32,
    pub height: u32,
    pub objects: Vec<VectorObject>,
    pub metrics: VectorMetrics,
}

pub fn vectorize(path: &Path, options: &VectorizeOptions) -> Result<VectorScene> {
    let source = image::open(path).map_err(|e| format!("cannot open image: {e}"))?.to_rgba8();
    let (sw, sh) = source.dimensions();
    let scale = (options.max_dimension as f32 / sw.max(sh) as f32).min(1.0);
    let width = ((sw as f32 * scale).round() as u32).max(1);
    let height = ((sh as f32 * scale).round() as u32).max(1);
    let source = image::imageops::resize(&source, width, height, image::imageops::FilterType::Lanczos3);
    let (labels, colors, mut components) = segment(&source, options.tolerance);
    components.sort_by_key(|component| std::cmp::Reverse(component.pixels.len()));
    let hit_limit = components.len() > options.max_objects;
    components.truncate(options.max_objects);

    let mut objects = Vec::new();
    for (index, component) in components.iter().enumerate() {
        if component.pixels.len() < options.min_area { continue; }
        let mut mask = vec![0.0f32; (width * height) as usize];
        let mut min_x = width; let mut min_y = height; let mut max_x = 0; let mut max_y = 0;
        for pixel in &component.pixels {
            mask[*pixel] = 1.0;
            let x = (*pixel as u32) % width;
            let y = (*pixel as u32) / width;
            min_x = min_x.min(x); min_y = min_y.min(y);
            max_x = max_x.max(x); max_y = max_y.max(y);
        }
        // Bleed one pixel into neighbours.  Adjacent contours smooth inward;
        // without overlap the white background shows as seams between paths.
        let original = mask.clone();
        for y in 0..height {
            for x in 0..width {
                if original[(y * width + x) as usize] == 0.0 { continue; }
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let nx = x as i32 + dx; let ny = y as i32 + dy;
                    if nx >= 0 && ny >= 0 && nx < width as i32 && ny < height as i32 {
                        mask[(ny as u32 * width + nx as u32) as usize] = 1.0;
                    }
                }
            }
        }
        let pad = 2u32;
        let x0 = min_x.saturating_sub(pad);
        let y0 = min_y.saturating_sub(pad);
        let x1 = (max_x + pad).min(width.saturating_sub(1));
        let y1 = (max_y + pad).min(height.saturating_sub(1));
        let fw = (x1 - x0 + 1) as usize;
        let fh = (y1 - y0 + 1) as usize;
        let mut field = vec![0.0f32; fw * fh];
        for y in 0..fh {
            for x in 0..fw {
                field[y * fw + x] = mask[((y + y0 as usize) * width as usize) + x + x0 as usize];
            }
        }
        blur(&mut field, fw, fh);
        let mut loops = contours(&field, fw, fh, x0 as f32, y0 as f32, options.simplify);
        if loops.is_empty() { continue; }
        loops.sort_by_key(|points| std::cmp::Reverse(polygon_area(points).abs() as i64));
        let outer = loops.remove(0);
        let holes = loops.into_iter().filter(|points| points.len() >= 3).collect::<Vec<_>>();
        let (bx, by, bw, bh) = bbox(&outer);
        let color = colors[component.label];
        objects.push(VectorObject {
            object_id: format!("region-{index:04}"),
            fill: format!("#{:02X}{:02X}{:02X}", color.0, color.1, color.2),
            bbox: [bx, by, bw, bh],
            area: component.pixels.len(),
            outer,
            holes,
        });
    }
    let paths = objects.iter().map(|object| 1 + object.holes.len()).sum();
    let mean_area = if objects.is_empty() { 0.0 } else { objects.iter().map(|o| o.area as f32).sum::<f32>() / objects.len() as f32 };
    let metrics = VectorMetrics {
        width, height, regions: components.len(), objects: objects.len(), paths,
        mean_area: (mean_area * 100.0).round() / 100.0, max_objects_hit: hit_limit,
    };
    Ok(VectorScene { width, height, objects, metrics })
}

struct Component {
    label: usize,
    pixels: Vec<usize>,
}

impl Component {
    fn len(&self) -> usize { self.pixels.len() }
}

fn segment(image: &image::RgbaImage, tolerance: f32) -> (Vec<usize>, Vec<(u8, u8, u8)>, Vec<Component>) {
    let (width, height) = image.dimensions();
    let mut labels = vec![usize::MAX; (width * height) as usize];
    let tolerance = tolerance.max(1.0);
    let tolerance2 = tolerance * tolerance;
    let mut components = Vec::new();
    let mut colors = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            if labels[index] != usize::MAX { continue; }
            let label = components.len();
            labels[index] = label;
            let mut stack = vec![(x, y)];
            let mut pixels = Vec::new();
            let mut sum = [0u64; 3];
            while let Some((cx, cy)) = stack.pop() {
                let ci = (cy * width + cx) as usize;
                pixels.push(ci);
                let p = image.get_pixel(cx, cy);
                sum[0] += p[0] as u64; sum[1] += p[1] as u64; sum[2] += p[2] as u64;
                let count = pixels.len() as u64;
                let mean = [(sum[0] / count) as i32, (sum[1] / count) as i32, (sum[2] / count) as i32];
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as i32 + dx; let ny = cy as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                    let ni = (ny as u32 * width + nx as u32) as usize;
                    if labels[ni] != usize::MAX { continue; }
                    let q = image.get_pixel(nx as u32, ny as u32);
                    let dr = q[0] as i32 - mean[0]; let dg = q[1] as i32 - mean[1]; let db = q[2] as i32 - mean[2];
                    if (dr * dr + dg * dg + db * db) as f32 > tolerance2 { continue; }
                    labels[ni] = label;
                    stack.push((nx as u32, ny as u32));
                }
            }
            let n = pixels.len().max(1) as u64;
            colors.push(((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8));
            components.push(Component { label, pixels });
        }
    }
    (labels, colors, components)
}

fn blur(field: &mut [f32], width: usize, height: usize) {
    let kernel = [1.0f32, 4.0, 6.0, 4.0, 1.0];
    let mut temp = vec![0.0f32; field.len()];
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0.0; let mut weight = 0.0;
            for (k, v) in kernel.iter().enumerate() {
                let xx = x as i32 + k as i32 - 2;
                if xx < 0 || xx >= width as i32 { continue; }
                sum += field[y * width + xx as usize] * v;
                weight += v;
            }
            temp[y * width + x] = sum / weight;
        }
    }
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0.0; let mut weight = 0.0;
            for (k, v) in kernel.iter().enumerate() {
                let yy = y as i32 + k as i32 - 2;
                if yy < 0 || yy >= height as i32 { continue; }
                sum += temp[yy as usize * width + x] * v;
                weight += v;
            }
            field[y * width + x] = sum / weight;
        }
    }
}

fn contours(field: &[f32], width: usize, height: usize, offset_x: f32, offset_y: f32, simplify: f32) -> Vec<Vec<[f32; 2]>> {
    if width < 2 || height < 2 { return Vec::new(); }
    let inside = |x: usize, y: usize| field[y * width + x] >= 0.5;
    let mut edges: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
    for y in 0..height {
        for x in 0..width {
            if !inside(x, y) { continue; }
            let (xi, yi) = (x as i32, y as i32);
            if y == 0 || !inside(x, y - 1) { edges.insert((xi, yi), (xi + 1, yi)); }
            if x + 1 == width || !inside(x + 1, y) { edges.insert((xi + 1, yi), (xi + 1, yi + 1)); }
            if y + 1 == height || !inside(x, y + 1) { edges.insert((xi + 1, yi + 1), (xi, yi + 1)); }
            if x == 0 || !inside(x - 1, y) { edges.insert((xi, yi + 1), (xi, yi)); }
        }
    }
    let mut loops = Vec::new();
    while let Some(start) = edges.keys().next().copied() {
        let mut points = Vec::new();
        let mut current = start;
        for _ in 0..edges.len() * 2 {
            let Some(next) = edges.remove(&current) else { break; };
            points.push([current.0 as f32 + offset_x, current.1 as f32 + offset_y]);
            current = next;
            if current == start { break; }
        }
        if points.len() >= 4 {
            let smooth = chaikin(&points, 2);
            let simplified = simplify_closed(&smooth, simplify);
            if simplified.len() >= 3 { loops.push(simplified); }
        }
    }
    loops
}

fn chaikin(points: &[[f32; 2]], iterations: usize) -> Vec<[f32; 2]> {
    let mut current = points.to_vec();
    for _ in 0..iterations {
        if current.len() < 3 { break; }
        let mut next = Vec::with_capacity(current.len() * 2);
        for i in 0..current.len() {
            let a = current[i];
            let b = current[(i + 1) % current.len()];
            next.push([a[0] * 0.75 + b[0] * 0.25, a[1] * 0.75 + b[1] * 0.25]);
            next.push([a[0] * 0.25 + b[0] * 0.75, a[1] * 0.25 + b[1] * 0.75]);
        }
        current = next;
    }
    current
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
    points.iter().enumerate().filter_map(|(i, p)| keep[i].then_some(*p)).collect()
}

fn polygon_area(points: &[[f32; 2]]) -> f32 {
    let mut area = 0.0;
    for i in 0..points.len() {
        let j = (i + 1) % points.len();
        area += points[i][0] * points[j][1] - points[j][0] * points[i][1];
    }
    area * 0.5
}

fn bbox(points: &[[f32; 2]]) -> (f32, f32, f32, f32) {
    let mut min_x = f32::MAX; let mut min_y = f32::MAX; let mut max_x = f32::MIN; let mut max_y = f32::MIN;
    for p in points { min_x = min_x.min(p[0]); min_y = min_y.min(p[1]); max_x = max_x.max(p[0]); max_y = max_y.max(p[1]); }
    (min_x, min_y, (max_x - min_x).max(1.0), (max_y - min_y).max(1.0))
}

pub fn to_svg(scene: &VectorScene) -> String {
    let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n", scene.width, scene.height, scene.width, scene.height);
    for object in &scene.objects {
        let mut d = String::new();
        for (index, point) in object.outer.iter().enumerate() {
            d.push(if index == 0 { 'M' } else { 'L' });
            d.push_str(&format!("{:.2} {:.2} ", point[0], point[1]));
        }
        d.push('Z');
        for hole in &object.holes {
            d.push(' ');
            for (index, point) in hole.iter().enumerate() {
                d.push(if index == 0 { 'M' } else { 'L' });
                d.push_str(&format!("{:.2} {:.2} ", point[0], point[1]));
            }
            d.push('Z');
        }
        out.push_str(&format!("<path d=\"{}\" fill=\"{}\" fill-rule=\"evenodd\"/>\n", d, object.fill));
    }
    out.push_str("</svg>\n");
    out
}

pub fn write_svg(scene: &VectorScene, path: &Path) -> Result<()> {
    std::fs::write(path, to_svg(scene)).map_err(|e| format!("cannot write svg: {e}"))
}

// Keep GenericImageView in the public dependency surface for callers that need
// dimensions without re-opening the image.
pub fn image_dimensions(path: &Path) -> Result<(u32, u32)> {
    Ok(image::open(path).map_err(|e| format!("cannot open image: {e}"))?.dimensions())
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vectorizes_a_simple_two_region_image() {
        let mut image = image::RgbaImage::from_pixel(80, 60, image::Rgba([255, 255, 255, 255]));
        for y in 10..50 {
            for x in 10..40 {
                image.put_pixel(x, y, image::Rgba([220, 40, 40, 255]));
            }
        }
        let path = std::env::temp_dir().join(format!("ude-vectorize-{}.png", std::process::id()));
        image.save(&path).expect("save fixture");
        let scene = vectorize(&path, &VectorizeOptions { max_dimension: 80, min_area: 5, ..Default::default() }).expect("vectorize");
        let _ = std::fs::remove_file(&path);
        assert!(scene.objects.len() >= 2, "expected foreground and background: {}", scene.objects.len());
        assert!(scene.objects.iter().all(|object| object.outer.len() >= 3));
        assert!(scene.metrics.paths >= scene.objects.len());
    }
}
