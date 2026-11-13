//! Standalone raster → editable vector regions.
//!
//! This crate is deliberately independent of MCP, agents and the UDE document.
//! It can be tested as a library or CLI: segmentation → soft mask → marching
//! squares (subpixel contour) → simplified closed paths.

use std::collections::HashMap;
use std::path::Path;

use image::GenericImageView;
use serde::Serialize;

pub mod cluster_tree;
pub mod geometric;
pub mod gradient_merge;
pub mod hierarchical;
pub mod line_chain;
pub mod layers;
pub mod mesh;
pub mod prefilter;
pub mod region_denoise;
pub mod segment_fit;
pub mod subpixel;
pub mod ude_export;

mod mosaic_graph;

pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone)]
pub struct VectorizeOptions {
    pub tolerance: f32,
    pub min_area: usize,
    pub max_objects: usize,
    pub max_dimension: u32,
    pub simplify: f32,
    pub bleed: u32,
    pub detail_edges: bool,
    pub edge_barrier: bool,
    pub region_consistency: bool,
    pub competitive_bleed: bool,
    pub guided_bleed: bool,
    pub edge_percentile: f32,
    pub edge_threshold: f32,
    pub min_stroke_support: f32,
    pub snap_radius: f32,
    pub hierarchical: String,
    pub good_min_area: usize,
    pub merge_diff: f32,
    pub underlay: bool,
    pub absorb_thin: bool,
    pub color_bits: u8,
    pub frontend: String,
    pub boundary_lines: bool,
    pub legacy_fit: bool,
    pub evenodd: bool,
    pub smooth: String,
    pub smooth_sigma: f32,
    pub no_underlay: bool,
    pub boundary_chains: bool,
    pub gradient_merge: bool,
    pub line_layer: bool,
    pub palette_colors: usize,
    pub guided_radius: u32,
    pub guided_eps: f32,
    pub ude_point_budget: usize,
    pub fit_epsilon: f32,
    pub contour_smoothing: usize,
    pub geometric: bool,
    pub subpixel: bool,
    pub region_denoise: bool,
    pub denoise_detail: f32,
    pub edge_refine: bool,
}

impl Default for VectorizeOptions {
    fn default() -> Self {
        Self { tolerance: 18.0, min_area: 24, max_objects: 300, max_dimension: 0, simplify: 1.2, bleed: 1, detail_edges: false, edge_barrier: false, region_consistency: false, competitive_bleed: false, guided_bleed: false, edge_percentile: 0.97, edge_threshold: 18.0, min_stroke_support: 0.15, snap_radius: 2.5, hierarchical: "stacked".to_string(), good_min_area: 12, merge_diff: 12.0, underlay: false, absorb_thin: false, color_bits: 8, frontend: "regions".to_string(), boundary_lines: false, legacy_fit: false, evenodd: false, smooth: "guided".to_string(), smooth_sigma: 24.0, no_underlay: false, boundary_chains: false, gradient_merge: false, line_layer: true, palette_colors: 0, guided_radius: 4, guided_eps: 100.0, ude_point_budget: 120_000, fit_epsilon: 0.8, contour_smoothing: 2, geometric: false, subpixel: false, region_denoise: false, denoise_detail: 0.25, edge_refine: false }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct VectorStroke {
    pub stroke_id: String,
    pub points: Vec<[f32; 2]>,
    pub curves: Vec<[f32; 6]>,
    pub width: f32,
    pub color: String,
    pub colors: Vec<String>,
    pub widths: Vec<f32>,
    pub outline: Vec<[f32; 2]>,
    pub outline_curves: Vec<[f32; 6]>,
    pub support: f32,
    pub bbox: [f32; 4],
}

#[derive(Debug, Clone, Serialize)]
pub struct GradientSpec {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub from: [u8; 3],
    pub to: [u8; 3],
}

#[derive(Debug, Clone, Serialize)]
pub struct VectorObject {
    pub object_id: String,
    pub kind: String,
    pub fill: String,
    pub gradient: Option<GradientSpec>,
    pub bbox: [f32; 4],
    pub area: usize,
    pub outer: Vec<[f32; 2]>,
    pub outer_curves: Vec<[f32; 6]>,
    pub holes: Vec<Vec<[f32; 2]>>,
    pub hole_curves: Vec<Vec<[f32; 6]>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VectorMetrics {
    pub width: u32,
    pub height: u32,
    pub regions: usize,
    pub objects: usize,
    pub paths: usize,
    pub strokes: usize,
    pub layers: usize,
    pub coverage: usize,
    pub uncovered: usize,
    pub hierarchical: String,
    pub mean_area: f32,
    pub max_objects_hit: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VectorScene {
    pub width: u32,
    pub height: u32,
    pub objects: Vec<VectorObject>,
    pub strokes: Vec<VectorStroke>,
    pub fill_rule: String,
    pub metrics: VectorMetrics,
}

pub fn vectorize(path: &Path, options: &VectorizeOptions) -> Result<VectorScene> {
    let original_source = image::open(path).map_err(|e| format!("cannot open image: {e}"))?.to_rgba8();
    let (sw, sh) = original_source.dimensions();
    let scale = if options.max_dimension == 0 { 1.0 } else { (options.max_dimension as f32 / sw.max(sh) as f32).min(1.0) };
    let width = ((sw as f32 * scale).round() as u32).max(1);
    let height = ((sh as f32 * scale).round() as u32).max(1);
    let mut source = image::imageops::resize(&original_source, width, height, image::imageops::FilterType::Lanczos3);
    if options.smooth == "bilateral" {
        source = prefilter::bilateral(&source, &prefilter::BilateralOptions { sigma_color: options.smooth_sigma, ..Default::default() });
    } else if options.smooth == "guided" {
        source = prefilter::guided(&source, &prefilter::GuidedOptions { radius: options.guided_radius, eps: options.guided_eps });
    }
    if options.palette_colors > 0 {
        source = prefilter::quantize(&source, options.palette_colors, 6);
    }
    if options.color_bits > 0 && options.color_bits < 8 {
        let step = 1u16 << (8 - options.color_bits.min(7));
        for pixel in source.pixels_mut() {
            for channel in 0..3 {
                let value = pixel[channel] as u16;
                pixel[channel] = (((value + step / 2) / step) * step).min(255) as u8;
            }
        }
    }
    let mut strokes = if options.detail_edges { edge_strokes(&source, options) } else { Vec::new() };
    let mut barrier = vec![false; (width * height) as usize];
    for stroke in &strokes {
        for point in &stroke.points {
            let x = point[0].round() as i32;
            let y = point[1].round() as i32;
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let nx = x + dx; let ny = y + dy;
                if nx >= 0 && ny >= 0 && nx < width as i32 && ny < height as i32 {
                    barrier[(ny as u32 * width + nx as u32) as usize] = true;
                }
            }
        }
    }
    if options.region_denoise {
        // First pass: rough labels only to define region masks.  The final
        // segmentation runs again on the denoised/resampled image.
        let (pre_labels, _, _) = segment(&source, options.tolerance, None);
        let denoised = region_denoise::denoise(&source, &pre_labels, region_denoise::RegionDenoiseOptions {
            detail_amount: options.denoise_detail,
            ..Default::default()
        });
        source = region_denoise::restore_detail(&denoised, &source, options.denoise_detail);
    }
    if options.edge_barrier {
        let edge = edge_mask(&source, options.edge_percentile);
        for (i, e) in edge.iter().enumerate() { if *e > 0.5 { barrier[i] = true; } }
    }
    if options.region_consistency { suppress_region_outliers(&mut source, options.tolerance); }
    let barrier_opt = if options.detail_edges || options.edge_barrier { Some(barrier.as_slice()) } else { None };
    let (mut labels, mut colors, mut components) = segment_frontend(&source, &options, barrier_opt)?;
    if options.edge_barrier && !options.detail_edges {
        fill_gaps_competition(&mut labels, width, height);
        components = rebuild_components(&labels);
    }
    if options.region_denoise {
        let denoised = region_denoise::denoise(&source, &labels, region_denoise::RegionDenoiseOptions {
            detail_amount: options.denoise_detail,
            ..Default::default()
        });
        source = region_denoise::restore_detail(&denoised, &source, options.denoise_detail);
        let (next_labels, next_colors, next_components) = segment_frontend(&source, &options, barrier_opt)?;
        labels = next_labels; colors = next_colors; components = next_components;
    }
    // Layer masks are currently full-canvas bools.  At high resolution with
    // tens of thousands of components that is components * pixels memory.
    // Stacked/regions paths already have valid labels, so only build layers
    // for the mosaic path that actually consumes them.
    let (layers_count, coverage, uncovered) = if options.hierarchical == "mosaic" {
        let layered = layers::LayeredSegmentation::build(&labels, &colors, width, height)?;
        let count = layered.layers.len();
        let coverage = layered.coverage();
        labels = layered.flatten();
        (count, coverage, (width * height) as usize - coverage)
    } else {
        let coverage = labels.iter().filter(|label| **label != usize::MAX).count();
        (components.len(), coverage, (width * height) as usize - coverage)
    };
    for stroke in &mut strokes {
        stroke.support = stroke_support(stroke, &labels, width, height);
    }
    strokes.retain(|stroke| stroke.support >= options.min_stroke_support);
    components.sort_by_key(|component| std::cmp::Reverse(component.pixels.len()));
    let hit_limit = components.len() > options.max_objects;
    components.truncate(options.max_objects);

    let mut objects = if options.hierarchical == "mosaic" {
        let allowed: std::collections::HashSet<usize> = components.iter().map(|component| component.label).collect();
        let mut filled = labels.clone();
        fill_dropped_labels(&mut filled, &allowed, width, height);
        let labels: Vec<usize> = filled;
        let (objects, boundary) = mosaic_graph_objects(&labels, &colors, width, height, &source, options.boundary_lines, options.legacy_fit, options.boundary_chains, options.fit_epsilon, options.contour_smoothing, options.geometric, options.subpixel, options.edge_refine);
        strokes.extend(boundary);
        objects
    } else {
    let background_label = components.iter().max_by_key(|c| c.pixels.len()).map(|c| c.label).unwrap_or(usize::MAX);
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
        // Bleed: guided mode only invades a neighbour whose original colour is
        // closer to this region; background is never invaded. Competitive mode
        // invades another foreground region regardless of colour.
        if options.guided_bleed {
            let own = colors[component.label];
            for _ in 0..options.bleed.max(1) {
                let original = mask.clone();
                for y in 0..height { for x in 0..width {
                    if original[(y * width + x) as usize] == 0.0 { continue; }
                    for (dx, dy) in [(-1i32,0i32),(1,0),(0,-1),(0,1)] {
                        let nx = x as i32 + dx; let ny = y as i32 + dy;
                        if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                        let ni = (ny as u32 * width + nx as u32) as usize;
                        let nl = labels[ni];
                        if nl == component.label || nl == usize::MAX || nl == background_label { continue; }
                        let p = source.get_pixel(nx as u32, ny as u32);
                        let other = colors.get(nl).copied().unwrap_or((0,0,0));
                        let d_own = (p[0] as i32 - own.0 as i32).pow(2) + (p[1] as i32 - own.1 as i32).pow(2) + (p[2] as i32 - own.2 as i32).pow(2);
                        let d_other = (p[0] as i32 - other.0 as i32).pow(2) + (p[1] as i32 - other.1 as i32).pow(2) + (p[2] as i32 - other.2 as i32).pow(2);
                        if d_own < d_other { mask[ni] = 1.0; }
                    }
                }}
            }
        } else {
            for _ in 0..options.bleed {
                let original = mask.clone();
                for y in 0..height { for x in 0..width {
                    if original[(y * width + x) as usize] == 0.0 { continue; }
                    for (dx, dy) in [(-1i32,0i32),(1,0),(0,-1),(0,1)] {
                        let nx = x as i32 + dx; let ny = y as i32 + dy;
                        if nx >= 0 && ny >= 0 && nx < width as i32 && ny < height as i32 {
                            let ni = (ny as u32 * width + nx as u32) as usize;
                            if options.competitive_bleed {
                                let nl = labels[ni];
                                if nl == component.label || nl == usize::MAX || nl == background_label { continue; }
                            }
                            mask[ni] = 1.0;
                        }
                    }
                }}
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
            kind: "base".to_string(),
            fill: format!("#{:02X}{:02X}{:02X}", color.0, color.1, color.2),
            gradient: None,
            bbox: [bx, by, bw, bh],
            area: component.pixels.len(),
            outer,
            outer_curves: Vec::new(),
            holes,
            hole_curves: Vec::new(),
        });
    }
    objects
    };
    let mut snapped = 0usize;
    if options.detail_edges && !strokes.is_empty() {
        snapped = snap_objects_to_strokes(&mut objects, &strokes, options.snap_radius);
    }
    if options.hierarchical == "stacked" {
        // Native stacked coverage: draw back-to-front silhouettes without
        // holes.  A foreground region simply covers the regions below it, so
        // no sibling contour can open a background seam.
        for object in &mut objects {
            object.holes.clear();
        }
        let centers: Vec<[f32; 2]> = objects.iter().map(|object| {
            [object.bbox[0] + object.bbox[2] * 0.5, object.bbox[1] + object.bbox[3] * 0.5]
        }).collect();
        let depths: Vec<usize> = objects.iter().enumerate().map(|(index, object)| {
            objects.iter().enumerate().filter(|(other, candidate)| {
                *other != index && candidate.area > object.area && point_in_polygon(centers[index], &candidate.outer)
            }).count()
        }).collect();
        let mut order: Vec<usize> = (0..objects.len()).collect();
        order.sort_by_key(|index| (depths[*index], std::cmp::Reverse(objects[*index].area)));
        objects = order.into_iter().map(|index| objects[index].clone()).collect();
    }
    if options.underlay && !options.no_underlay && !objects.is_empty() {
        // Layered-mask coverage: a solid silhouette per region is painted
        // first, then the detailed holed shape on top.  This is the same
        // painter ordering the VT frontend uses; it is not a seam hack.
        let mut underlays: Vec<VectorObject> = objects.iter().map(|object| VectorObject {
            object_id: format!("underlay-{}", object.object_id),
            kind: "underlay".to_string(),
            fill: object.fill.clone(),
            gradient: None,
            bbox: object.bbox,
            area: object.area,
            outer: object.outer.clone(),
            outer_curves: Vec::new(),
            holes: Vec::new(),
            hole_curves: Vec::new(),
        }).collect();
        underlays.sort_by_key(|object| std::cmp::Reverse(object.area));
        underlays.extend(objects);
        objects = underlays;
    }
    let paths = objects.iter().map(|object| 1 + object.holes.len()).sum();
    let mean_area = if objects.is_empty() { 0.0 } else { objects.iter().map(|o| o.area as f32).sum::<f32>() / objects.len() as f32 };
    if options.line_layer && !options.detail_edges {
        let mut line_options = options.clone();
        line_options.edge_threshold = options.edge_threshold * 1.2;
        line_options.min_stroke_support = 0.0;
        let mut line_strokes = edge_strokes(&original_source, &line_options);
        let sx = width as f32 / sw as f32;
        let sy = height as f32 / sh as f32;
        scale_strokes(&mut line_strokes, sx, sy);
        strokes.extend(line_strokes);
    }
    let metrics = VectorMetrics {
        width, height, regions: components.len(), objects: objects.len(), paths, strokes: strokes.len(), layers: layers_count, coverage, uncovered, hierarchical: options.hierarchical.clone(),
        mean_area: (mean_area * 100.0).round() / 100.0, max_objects_hit: hit_limit,
    };
    Ok(VectorScene { width, height, objects, strokes, fill_rule: if options.evenodd { "evenodd".to_string() } else { "nonzero".to_string() }, metrics })
}

struct Component {
    label: usize,
    pixels: Vec<usize>,
}

impl Component {
    fn len(&self) -> usize { self.pixels.len() }
}

fn suppress_region_outliers(image: &mut image::RgbaImage, tolerance: f32) {
    let (labels, colors, _) = segment(image, tolerance * 2.0, None);
    let (w, h) = image.dimensions();
    let mut out = image.clone();
    for y in 0..h { for x in 0..w {
        let i = (y * w + x) as usize;
        let label = labels[i];
        if label == usize::MAX || label >= colors.len() { continue; }
        let mut interior = true;
        for (dx, dy) in [(-1i32,0i32),(1,0),(0,-1),(0,1)] {
            let nx = x as i32 + dx; let ny = y as i32 + dy;
            if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 { interior = false; break; }
            if labels[(ny as u32 * w + nx as u32) as usize] != label { interior = false; break; }
        }
        if !interior { continue; }
        let p = out.get_pixel_mut(x, y);
        let c = colors[label];
        let d = ((p[0] as i32 - c.0 as i32).pow(2) + (p[1] as i32 - c.1 as i32).pow(2) + (p[2] as i32 - c.2 as i32).pow(2)) as f32;
        if d.sqrt() > tolerance * 1.5 { *p = image::Rgba([c.0, c.1, c.2, 255]); }
    }}
    *image = out;
}

fn fill_gaps_competition(labels: &mut [usize], width: u32, height: u32) {
    let n = (width * height) as usize;
    let mut seen = vec![false; n];
    for start in 0..n {
        if labels[start] != usize::MAX || seen[start] { continue; }
        let mut comp = Vec::new();
        let mut stack = vec![start];
        seen[start] = true;
        let mut claims = std::collections::HashSet::new();
        while let Some(i) = stack.pop() {
            comp.push(i);
            let x = i as u32 % width; let y = i as u32 / width;
            for (dx, dy) in [(-1i32,0i32),(1,0),(0,-1),(0,1)] {
                let nx = x as i32 + dx; let ny = y as i32 + dy;
                if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                let ni = (ny as u32 * width + nx as u32) as usize;
                if labels[ni] != usize::MAX { claims.insert(labels[ni]); }
                else if !seen[ni] { seen[ni] = true; stack.push(ni); }
            }
        }
        if claims.len() < 2 { continue; }
        let mut in_comp = vec![false; n];
        for &i in &comp { in_comp[i] = true; }
        // Multi-source BFS: both sides invade until collision.
        let mut dist = vec![usize::MAX; n];
        let mut owner = vec![usize::MAX; n];
        let mut queue = std::collections::VecDeque::new();
        for &i in &comp {
            let x = i as u32 % width; let y = i as u32 / width;
            for (dx, dy) in [(-1i32,0i32),(1,0),(0,-1),(0,1)] {
                let nx = x as i32 + dx; let ny = y as i32 + dy;
                if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                let ni = (ny as u32 * width + nx as u32) as usize;
                let l = labels[ni];
                if l == usize::MAX { continue; }
                if dist[i] == usize::MAX { dist[i] = 1; owner[i] = l; queue.push_back(i); }
                else if dist[i] == 1 && owner[i] != l { owner[i] = usize::MAX; }
            }
        }
        while let Some(i) = queue.pop_front() {
            let d = dist[i]; let o = owner[i];
            if o == usize::MAX { continue; }
            let x = i as u32 % width; let y = i as u32 / width;
            for (dx, dy) in [(-1i32,0i32),(1,0),(0,-1),(0,1)] {
                let nx = x as i32 + dx; let ny = y as i32 + dy;
                if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                let ni = (ny as u32 * width + nx as u32) as usize;
                if !in_comp[ni] || labels[ni] != usize::MAX || dist[ni] < d + 1 { continue; }
                if dist[ni] == usize::MAX { dist[ni] = d + 1; owner[ni] = o; queue.push_back(ni); }
                else if owner[ni] != o { owner[ni] = usize::MAX; }
            }
        }
        for &i in &comp {
            if owner[i] != usize::MAX { labels[i] = owner[i]; }
        }
    }
}

fn segment(image: &image::RgbaImage, tolerance: f32, barrier: Option<&[bool]>) -> (Vec<usize>, Vec<(u8, u8, u8)>, Vec<Component>) {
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
                    if barrier.map(|barrier| barrier[ni]).unwrap_or(false) { continue; }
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
    if width < 3 || height < 3 { return Vec::new(); }
    let mut inside = vec![false; width * height];
    for (index, value) in field.iter().enumerate() { inside[index] = *value >= 0.5; }
    // A finite outer boundary keeps the distance field bounded when a
    // component fills its bbox; otherwise INF interpolation flies off-canvas.
    for x in 0..width {
        inside[x] = false;
        inside[(height - 1) * width + x] = false;
    }
    for y in 0..height {
        inside[y * width] = false;
        inside[y * width + width - 1] = false;
    }
    let sdf = signed_distance(&inside, width, height);
    // Edge IDs: (x, y, 0=horizontal cell edge, 1=vertical cell edge).
    type Edge = (i32, i32, u8);
    let point = |edge: Edge| -> (f32, f32) {
        let (x, y, kind) = edge;
        let interpolate = |a: f32, b: f32| -> f32 {
            let denom = b - a;
            if denom.abs() < 0.000001 { 0.5 } else { (-a / denom).clamp(0.0, 1.0) }
        };
        if kind == 0 {
            let a = sdf[y as usize * width + x as usize];
            let b = sdf[y as usize * width + x as usize + 1];
            ((x as f32) + interpolate(a, b), y as f32)
        } else {
            let a = sdf[y as usize * width + x as usize];
            let b = sdf[(y as usize + 1) * width + x as usize];
            (x as f32, (y as f32) + interpolate(a, b))
        }
    };
    let mut segments: Vec<(Edge, Edge)> = Vec::new();
    for y in 0..height - 1 {
        for x in 0..width - 1 {
            let tl = sdf[y * width + x];
            let tr = sdf[y * width + x + 1];
            let br = sdf[(y + 1) * width + x + 1];
            let bl = sdf[(y + 1) * width + x];
            let mut case = 0u8;
            if tl >= 0.0 { case |= 1; }
            if tr >= 0.0 { case |= 2; }
            if br >= 0.0 { case |= 4; }
            if bl >= 0.0 { case |= 8; }
            let top: Edge = (x as i32, y as i32, 0);
            let right: Edge = (x as i32 + 1, y as i32, 1);
            let bottom: Edge = (x as i32, y as i32 + 1, 0);
            let left: Edge = (x as i32, y as i32, 1);
            match case {
                1 | 14 => segments.push((left, top)),
                2 | 13 => segments.push((top, right)),
                3 | 12 => segments.push((left, right)),
                4 | 11 => segments.push((right, bottom)),
                6 | 9 => segments.push((top, bottom)),
                7 | 8 => segments.push((left, bottom)),
                5 => { segments.push((left, bottom)); segments.push((top, right)); }
                10 => { segments.push((top, left)); segments.push((right, bottom)); }
                _ => {}
            }
        }
    }
    let mut graph: HashMap<Edge, Vec<usize>> = HashMap::new();
    for (index, (a, b)) in segments.iter().enumerate() {
        graph.entry(*a).or_default().push(index);
        graph.entry(*b).or_default().push(index);
    }
    let mut used = vec![false; segments.len()];
    let mut loops = Vec::new();
    for start in 0..segments.len() {
        if used[start] { continue; }
        used[start] = true;
        let (start_edge, mut current_edge) = segments[start];
        let mut points = vec![[point(start_edge).0 + offset_x, point(start_edge).1 + offset_y]];
        let closed = loop {
            let current_point = point(current_edge);
            points.push([current_point.0 + offset_x, current_point.1 + offset_y]);
            let Some(candidates) = graph.get(&current_edge) else { break false; };
            let Some(next_index) = candidates.iter().copied().find(|index| !used[*index]) else { break false; };
            used[next_index] = true;
            let (a, b) = segments[next_index];
            current_edge = if a == current_edge { b } else { a };
            if current_edge == start_edge { break true; }
            if points.len() > segments.len() * 2 + 4 { break false; }
        };
        if closed && points.len() >= 4 {
            let simplified = simplify_closed(&points, simplify.max(0.4));
            if simplified.len() >= 3 { loops.push(simplified); }
        }
    }
    loops
}


fn signed_distance(inside: &[bool], width: usize, height: usize) -> Vec<f32> {
    let inside_distance = distance_to(inside, width, height, false);
    let outside_distance = distance_to(inside, width, height, true);
    let mut sdf = vec![0.0f32; width * height];
    for i in 0..sdf.len() {
        sdf[i] = inside_distance[i] - outside_distance[i];
    }
    // Slight smoothing of the distance field removes single-pixel steps while
    // keeping the zero level set in place.
    let mut smooth = sdf.clone();
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            let i = y * width + x;
            smooth[i] = (sdf[i] * 4.0 + sdf[i - 1] + sdf[i + 1] + sdf[i - width] + sdf[i + width]) / 8.0;
        }
    }
    smooth
}

fn distance_to(inside: &[bool], width: usize, height: usize, target_inside: bool) -> Vec<f32> {
    let finite_max = (width + height) as f32;
    let mut distance = vec![finite_max; width * height];
    for i in 0..inside.len() {
        if inside[i] == target_inside { distance[i] = 0.0; }
    }
    let diagonal = std::f32::consts::SQRT_2;
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            if distance[i] == 0.0 { continue; }
            if x > 0 { distance[i] = distance[i].min(distance[i - 1] + 1.0); }
            if y > 0 { distance[i] = distance[i].min(distance[i - width] + 1.0); }
            if x > 0 && y > 0 { distance[i] = distance[i].min(distance[i - width - 1] + diagonal); }
            if x + 1 < width && y > 0 { distance[i] = distance[i].min(distance[i - width + 1] + diagonal); }
        }
    }
    for y in (0..height).rev() {
        for x in (0..width).rev() {
            let i = y * width + x;
            if distance[i] == 0.0 { continue; }
            if x + 1 < width { distance[i] = distance[i].min(distance[i + 1] + 1.0); }
            if y + 1 < height { distance[i] = distance[i].min(distance[i + width] + 1.0); }
            if x + 1 < width && y + 1 < height { distance[i] = distance[i].min(distance[i + width + 1] + diagonal); }
            if x > 0 && y + 1 < height { distance[i] = distance[i].min(distance[i + width - 1] + diagonal); }
        }
    }
    distance
}

fn stroke_outline(points: &[[f32; 2]], widths: &[f32]) -> Vec<[f32; 2]> {
    if points.len() < 2 { return Vec::new(); }
    let mut left = Vec::new();
    let mut right = Vec::new();
    for i in 0..points.len() {
        let prev = points[i.saturating_sub(1)];
        let next = points[(i + 1).min(points.len() - 1)];
        let dx = next[0] - prev[0]; let dy = next[1] - prev[1];
        let len = (dx * dx + dy * dy).sqrt().max(0.0001);
        let nx = -dy / len; let ny = dx / len;
        let half = widths.get(i).copied().unwrap_or(1.0) * 0.5;
        left.push([points[i][0] + nx * half, points[i][1] + ny * half]);
        right.push([points[i][0] - nx * half, points[i][1] - ny * half]);
    }
    left.extend(right.into_iter().rev());
    left
}

fn scale_strokes(strokes: &mut [VectorStroke], sx: f32, sy: f32) {
    for stroke in strokes {
        for point in &mut stroke.points { point[0] *= sx; point[1] *= sy; }
        for point in &mut stroke.outline { point[0] *= sx; point[1] *= sy; }
        for width in &mut stroke.widths { *width *= (sx + sy) * 0.5; }
        stroke.width *= (sx + sy) * 0.5;
        stroke.bbox = [stroke.bbox[0] * sx, stroke.bbox[1] * sy, stroke.bbox[2] * sx, stroke.bbox[3] * sy];
        stroke.curves = curves_corner_aware(&stroke.points);
        stroke.outline_curves = if stroke.outline.len() >= 3 { curves_corner_aware(&stroke.outline) } else { Vec::new() };
    }
}

struct RawStroke {
    points: Vec<[f32; 2]>,
    radii: Vec<f32>,
}

fn edge_strokes(image: &image::RgbaImage, options: &VectorizeOptions) -> Vec<VectorStroke> {
    let (width, height) = image.dimensions();
    let mut gray = vec![0u8; (width * height) as usize];
    for y in 0..height {
        for x in 0..width {
            let p = image.get_pixel(x, y);
            gray[(y * width + x) as usize] = (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32).round() as u8;
        }
    }
    let radius = 2usize;
    let darkest = min_filter(&gray, width, height, radius);
    let brightest = max_filter(&gray, width, height, radius);
    let mut mask = vec![0u8; gray.len()];
    let enclosed_line = |x: usize, y: usize| -> bool {
        let center = image.get_pixel(x as u32, y as u32);
        let center_lum = 0.299 * center[0] as f32 + 0.587 * center[1] as f32 + 0.114 * center[2] as f32;
        for (dx, dy) in [(2i32, 0i32), (-2, 0), (0, 2), (0, -2), (2, 2), (-2, -2), (2, -2), (-2, 2)] {
            let ax = x as i32 - dx; let ay = y as i32 - dy;
            let bx = x as i32 + dx; let by = y as i32 + dy;
            if ax < 0 || ay < 0 || bx < 0 || by < 0 || ax >= width as i32 || ay >= height as i32 || bx >= width as i32 || by >= height as i32 { continue; }
            let a = image.get_pixel(ax as u32, ay as u32);
            let b = image.get_pixel(bx as u32, by as u32);
            let side_diff = (a[0] as i32 - b[0] as i32).abs() + (a[1] as i32 - b[1] as i32).abs() + (a[2] as i32 - b[2] as i32).abs();
            if side_diff > 42 { continue; }
            let a_lum = 0.299 * a[0] as f32 + 0.587 * a[1] as f32 + 0.114 * a[2] as f32;
            let b_lum = 0.299 * b[0] as f32 + 0.587 * b[1] as f32 + 0.114 * b[2] as f32;
            if center_lum + 8.0 <= a_lum && center_lum + 8.0 <= b_lum { return true; }
        }
        false
    };
    for y in 0..height as usize {
        for x in 0..width as usize {
            if enclosed_line(x, y) { mask[y * width as usize + x] = 1; }
        }
    }

    skeletonize(&mut mask, width, height);
    let distances = distance_transform(&mask, width, height);
    let mut raw = trace_skeleton(&mask, width, height, &distances, 6);
    let pieces: Vec<line_chain::LinePiece> = raw.into_iter().map(|stroke| line_chain::LinePiece {
        points: stroke.points, widths: stroke.radii,
    }).collect();
    let pieces = if pieces.len() <= 100 { line_chain::chain(pieces, 2.0, 0.35) } else { pieces };
    raw = pieces.into_iter().map(|piece| RawStroke {
        points: piece.points, radii: piece.widths,
    }).collect();
    raw.sort_by(|a, b| {
        let length = |stroke: &RawStroke| stroke.points.windows(2).map(|pair| {
            ((pair[1][0] - pair[0][0]).powi(2) + (pair[1][1] - pair[0][1]).powi(2)).sqrt()
        }).sum::<f32>();
        length(b).partial_cmp(&length(a)).unwrap_or(std::cmp::Ordering::Equal)
    });
    raw.into_iter().take(options.max_objects).filter_map(|stroke| {
        let color = sample_stroke_color(image, &stroke.points);
        let smoothed = smooth_points(&stroke.points, 2);
        let points = rdp(&smoothed, 0.7);
        if points.len() < 2 { return None; }
        let curves = catmull_rom(&points);
        let colors = sample_stroke_colors(image, &points);
        let (bx, by, bw, bh) = bbox(&points);
        let widths: Vec<f32> = points.iter().map(|p| {
            let nearest = stroke.points.iter().enumerate().min_by(|(_, a), (_, b)| {
                let da = (a[0] - p[0]).powi(2) + (a[1] - p[1]).powi(2);
                let db = (b[0] - p[0]).powi(2) + (b[1] - p[1]).powi(2);
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            }).map(|(i, _)| i).unwrap_or(0);
            (stroke.radii.get(nearest).copied().unwrap_or(1.0) * 1.8).clamp(0.8, 4.0)
        }).collect();
        let raw_outline = stroke_outline(&points, &widths);
        let (outline, outline_curves) = if options.geometric && raw_outline.len() >= 3 {
            let fitted = geometric::fit_closed(&raw_outline, 0.8);
            (fitted.points, fitted.curves)
        } else {
            let curves = if raw_outline.len() >= 3 { curves_corner_aware(&raw_outline) } else { Vec::new() };
            (raw_outline, curves)
        };
        let width = widths.iter().copied().sum::<f32>() / widths.len().max(1) as f32;
        Some(VectorStroke {
            stroke_id: String::new(),
            points,
            curves,
            width,
            color,
            colors,
            widths,
            outline,
            outline_curves,
            support: 0.0,
            bbox: [bx, by, bw, bh],
        })
    }).enumerate().map(|(index, mut stroke)| {
        stroke.stroke_id = format!("edge-{index:04}");
        stroke
    }).collect()
}

fn min_filter(input: &[u8], width: u32, height: u32, radius: usize) -> Vec<u8> {
    let mut out = vec![255u8; input.len()];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let mut value = 255u8;
            for dy in -(radius as i32)..=radius as i32 {
                for dx in -(radius as i32)..=radius as i32 {
                    let nx = x as i32 + dx; let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                    value = value.min(input[ny as usize * width as usize + nx as usize]);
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
            for dy in -(radius as i32)..=radius as i32 {
                for dx in -(radius as i32)..=radius as i32 {
                    let nx = x as i32 + dx; let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                    value = value.max(input[ny as usize * width as usize + nx as usize]);
                }
            }
            out[y * width as usize + x] = value;
        }
    }
    out
}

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
                    let (a, b) = if phase == 0 {
                        (neighbours[0] * neighbours[2] * neighbours[4], neighbours[2] * neighbours[4] * neighbours[6])
                    } else {
                        (neighbours[0] * neighbours[2] * neighbours[6], neighbours[0] * neighbours[4] * neighbours[6])
                    };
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

fn trace_skeleton(mask: &[u8], width: u32, height: u32, distances: &[f32], min_length: usize) -> Vec<RawStroke> {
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
    let walk = |start: usize, first: usize, used: &mut std::collections::HashSet<(usize, usize)>, strokes: &mut Vec<RawStroke>| {
        let mut path = vec![start, first];
        used.insert((start.min(first), start.max(first)));
        let mut previous = start;
        let mut current = first;
        loop {
            let next: Vec<usize> = neighbours(current).into_iter().filter(|n| *n != previous).collect();
            if neighbours(current).len() != 2 || next.len() != 1 { break; }
            let next = next[0];
            let edge = (current.min(next), current.max(next));
            if used.contains(&edge) { break; }
            used.insert(edge);
            path.push(next);
            previous = current;
            current = next;
        }
        if path.len() < min_length { return; }
        let points: Vec<[f32; 2]> = path.iter().map(|index| [(*index % w) as f32, (*index / w) as f32]).collect();
        let radii = path.iter().map(|index| distances[*index]).collect::<Vec<_>>();
        strokes.push(RawStroke { points, radii });
    };
    for index in 0..mask.len() {
        if mask[index] == 0 || neighbours(index).len() == 2 { continue; }
        for next in neighbours(index) {
            let edge = (index.min(next), index.max(next));
            if used_edges.contains(&edge) { continue; }
            walk(index, next, &mut used_edges, &mut strokes);
        }
    }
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

fn rdp(points: &[[f32; 2]], epsilon: f32) -> Vec<[f32; 2]> {
    if points.len() <= 2 { return points.to_vec(); }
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

fn snap_objects_to_strokes(objects: &mut [VectorObject], strokes: &[VectorStroke], radius: f32) -> usize {
    if strokes.is_empty() || radius <= 0.0 { return 0; }
    let cell = radius.max(1.0);
    let mut grid: std::collections::HashMap<(i32, i32), Vec<[f32; 2]>> = std::collections::HashMap::new();
    for stroke in strokes {
        for point in &stroke.points {
            let key = ((point[0] / cell).floor() as i32, (point[1] / cell).floor() as i32);
            grid.entry(key).or_default().push(*point);
        }
    }
    let mut moved = 0usize;
    for object in objects.iter_mut() {
        for point in object.outer.iter_mut().chain(object.holes.iter_mut().flatten()) {
            let key = ((point[0] / cell).floor() as i32, (point[1] / cell).floor() as i32);
            let mut best = radius * radius;
            let mut nearest = None;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let Some(points) = grid.get(&(key.0 + dx, key.1 + dy)) else { continue; };
                    for candidate in points {
                        let d = (candidate[0] - point[0]).powi(2) + (candidate[1] - point[1]).powi(2);
                        if d < best { best = d; nearest = Some(*candidate); }
                    }
                }
            }
            if let Some(target) = nearest {
                point[0] = point[0] * 0.55 + target[0] * 0.45;
                point[1] = point[1] * 0.55 + target[1] * 0.45;
                moved += 1;
            }
        }
    }
    moved
}

fn stroke_support(stroke: &VectorStroke, labels: &[usize], width: u32, height: u32) -> f32 {
    if stroke.points.len() < 2 { return 0.0; }
    let mut boundary = 0usize;
    let mut total = 0usize;
    for i in 0..stroke.points.len() {
        let prev = stroke.points[i.saturating_sub(1)];
        let next = stroke.points[(i + 1).min(stroke.points.len() - 1)];
        let dx = next[0] - prev[0]; let dy = next[1] - prev[1];
        let length = (dx * dx + dy * dy).sqrt().max(0.0001);
        let nx = -dy / length; let ny = dx / length;
        let p = stroke.points[i];
        let sample = |offset: f32| -> Option<usize> {
            let x = (p[0] + nx * offset).round();
            let y = (p[1] + ny * offset).round();
            if x < 0.0 || y < 0.0 || x >= width as f32 || y >= height as f32 { return None; }
            Some(labels[y as usize * width as usize + x as usize])
        };
        if let (Some(a), Some(b)) = (sample(-2.0), sample(2.0)) {
            total += 1;
            if a != b { boundary += 1; }
        }
    }
    if total == 0 { 0.0 } else { boundary as f32 / total as f32 }
}

fn sample_stroke_colors(image: &image::RgbaImage, points: &[[f32; 2]]) -> Vec<String> {
    let (width, height) = image.dimensions();
    points.iter().map(|point| {
        let x = (point[0].round() as u32).min(width.saturating_sub(1));
        let y = (point[1].round() as u32).min(height.saturating_sub(1));
        let p = image.get_pixel(x, y);
        let mut rgb = [p[0], p[1], p[2]];
        let luma = 0.299 * rgb[0] as f32 + 0.587 * rgb[1] as f32 + 0.114 * rgb[2] as f32;
        if luma > 225.0 { rgb = rgb.map(|v| ((v as f32) * 0.6).round() as u8); }
        format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
    }).collect()
}

fn sample_stroke_color(image: &image::RgbaImage, points: &[[f32; 2]]) -> String {
    let (width, height) = image.dimensions();
    let mut sum = [0u64; 3];
    let mut count = 0u64;
    for point in points {
        let x = (point[0].round() as u32).min(width.saturating_sub(1));
        let y = (point[1].round() as u32).min(height.saturating_sub(1));
        let p = image.get_pixel(x, y);
        sum[0] += p[0] as u64; sum[1] += p[1] as u64; sum[2] += p[2] as u64;
        count += 1;
    }
    if count == 0 { return "#17161A".to_string(); }
    let mut rgb = [sum[0] / count, sum[1] / count, sum[2] / count].map(|v| v as u8);
    // Very light edge samples are usually anti-aliasing; darken toward the
    // local line colour instead of emitting near-white strokes.
    let luma = 0.299 * rgb[0] as f32 + 0.587 * rgb[1] as f32 + 0.114 * rgb[2] as f32;
    if luma > 225.0 {
        rgb = rgb.map(|v| ((v as f32) * 0.55).round() as u8);
    }
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

fn smooth_points(points: &[[f32; 2]], radius: usize) -> Vec<[f32; 2]> {
    if points.len() < 3 { return points.to_vec(); }
    let mut out = Vec::with_capacity(points.len());
    for i in 0..points.len() {
        let start = i.saturating_sub(radius);
        let end = (i + radius + 1).min(points.len());
        let mut sum = [0.0f32; 2];
        for p in &points[start..end] { sum[0] += p[0]; sum[1] += p[1]; }
        let n = (end - start) as f32;
        out.push([sum[0] / n, sum[1] / n]);
    }
    let last = out.len() - 1;
    out[0] = points[0]; out[last] = points[points.len() - 1];
    out
}

fn catmull_rom(points: &[[f32; 2]]) -> Vec<[f32; 6]> {
    let mut curves = Vec::new();
    for i in 0..points.len().saturating_sub(1) {
        let p0 = points[i.saturating_sub(1)];
        let p1 = points[i];
        let p2 = points[i + 1];
        let p3 = points[(i + 2).min(points.len() - 1)];
        let c1 = [p1[0] + (p2[0] - p0[0]) / 6.0, p1[1] + (p2[1] - p0[1]) / 6.0];
        let c2 = [p2[0] - (p3[0] - p1[0]) / 6.0, p2[1] - (p3[1] - p1[1]) / 6.0];
        curves.push([c1[0], c1[1], c2[0], c2[1], p2[0], p2[1]]);
    }
    curves
}

fn edge_mask(image: &image::RgbaImage, percentile: f32) -> Vec<f32> {
    let (width, height) = image.dimensions();
    let mut luma = vec![0.0f32; (width * height) as usize];
    for y in 0..height {
        for x in 0..width {
            let p = image.get_pixel(x, y);
            luma[(y * width + x) as usize] = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        }
    }
    let mut magnitude = vec![0.0f32; luma.len()];
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            let at = |dx: u32, dy: u32| luma[((y + dy - 1) * width + (x + dx - 1)) as usize];
            let gx = -at(0, 0) + at(2, 0) - 2.0 * at(0, 1) + 2.0 * at(2, 1) - at(0, 2) + at(2, 2);
            let gy = -at(0, 0) - 2.0 * at(1, 0) - at(2, 0) + at(0, 2) + 2.0 * at(1, 2) + at(2, 2);
            magnitude[(y * width + x) as usize] = (gx * gx + gy * gy).sqrt();
        }
    }
    let mut sorted = magnitude.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let threshold = sorted[((sorted.len() as f32 * percentile.clamp(0.5, 0.999)) as usize).min(sorted.len().saturating_sub(1))].max(1.0);
    magnitude.into_iter().map(|value| if value >= threshold { 1.0 } else { 0.0 }).collect()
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

fn label_color_diff(sum: &[[u64; 3]], area: &[u64], a: usize, b: usize) -> f32 {
    let ca = if area[a] == 0 { [0.0; 3] } else { [sum[a][0] as f32 / area[a] as f32, sum[a][1] as f32 / area[a] as f32, sum[a][2] as f32 / area[a] as f32] };
    let cb = if area[b] == 0 { [0.0; 3] } else { [sum[b][0] as f32 / area[b] as f32, sum[b][1] as f32 / area[b] as f32, sum[b][2] as f32 / area[b] as f32] };
    (ca[0] - cb[0]).abs() + (ca[1] - cb[1]).abs() + (ca[2] - cb[2]).abs()
}

fn merge_similar_labels(labels: &[usize], colors: &[(u8, u8, u8)], width: u32, height: u32, max_diff: f32) -> (Vec<usize>, Vec<(u8, u8, u8)>, usize) {
    let w = width as usize;
    let h = height as usize;
    let n = colors.len();
    if n < 2 { return (labels.to_vec(), colors.to_vec(), 0); }
    let mut area = vec![0u64; n];
    let mut sum = vec![[0u64; 3]; n];
    for label in labels { if *label != usize::MAX { area[*label] += 1; } }
    for (label, color) in colors.iter().enumerate() {
        sum[label] = [color.0 as u64 * area[label], color.1 as u64 * area[label], color.2 as u64 * area[label]];
    }
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for y in 0..h {
        for x in 0..w {
            let a = labels[y * w + x];
            if a == usize::MAX { continue; }
            for (nx, ny) in [(x as i32 + 1, y as i32), (x as i32, y as i32 + 1)] {
                if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                let b = labels[ny as usize * w + nx as usize];
                if b == usize::MAX || a == b { continue; }
                let key = (a.min(b), a.max(b));
                if seen.insert(key) { pairs.push(key); }
            }
        }
    }
    pairs.sort_by(|a, b| label_color_diff(&sum, &area, a.0, a.1).partial_cmp(&label_color_diff(&sum, &area, b.0, b.1)).unwrap_or(std::cmp::Ordering::Equal));
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i { parent[i] = parent[parent[i]]; i = parent[i]; }
        i
    }
    let mut merged = 0usize;
    loop {
        let mut changed = false;
        for &(a, b) in &pairs {
            let ra = find(&mut parent, a);
            let rb = find(&mut parent, b);
            if ra == rb { continue; }
            let distance = label_color_diff(&sum, &area, ra, rb);
            if distance > max_diff { continue; }
            parent[rb] = ra;
            for k in 0..3 { sum[ra][k] += sum[rb][k]; }
            area[ra] += area[rb];
            merged += 1;
            changed = true;
        }
        if !changed { break; }
    }
    let mut remap = vec![usize::MAX; n];
    let mut new_colors = Vec::new();
    for label in 0..n {
        let root = find(&mut parent, label);
        if remap[root] == usize::MAX {
            remap[root] = new_colors.len();
            let a = area[root].max(1);
            new_colors.push(((sum[root][0] / a) as u8, (sum[root][1] / a) as u8, (sum[root][2] / a) as u8));
        }
        remap[label] = remap[root];
    }
    let mut new_labels = labels.to_vec();
    for label in &mut new_labels { if *label != usize::MAX { *label = remap[*label]; } }
    (new_labels, new_colors, merged)
}

fn absorb_thin_dark_labels(labels: &mut [usize], colors: &[(u8, u8, u8)], width: u32, height: u32) -> usize {
    let mut groups: std::collections::HashMap<usize, (Vec<usize>, u32, u32, u32, u32, u64)> = std::collections::HashMap::new();
    for (index, label) in labels.iter().enumerate() {
        if *label == usize::MAX { continue; }
        let x = (index % width as usize) as u32;
        let y = (index / width as usize) as u32;
        let entry = groups.entry(*label).or_insert((Vec::new(), u32::MAX, u32::MAX, 0, 0, 0));
        entry.0.push(index);
        entry.1 = entry.1.min(x); entry.2 = entry.2.min(y);
        entry.3 = entry.3.max(x); entry.4 = entry.4.max(y);
        entry.5 += 1;
    }
    let mut absorbed = 0usize;
    for (label, (pixels, min_x, min_y, max_x, max_y, area)) in groups {
        let Some(color) = colors.get(label).copied() else { continue; };
        let luma = 0.299 * color.0 as f32 + 0.587 * color.1 as f32 + 0.114 * color.2 as f32;
        if luma > 110.0 { continue; }
        let span = (max_x - min_x + 1).max(max_y - min_y + 1).max(1);
        let thickness = area as f32 / span as f32;
        if thickness > 2.2 || area > 4000 { continue; }
        let mut votes: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        for index in &pixels {
            let x = (*index % width as usize) as i32;
            let y = (*index / width as usize) as i32;
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let nx = x + dx; let ny = y + dy;
                if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                let other = labels[ny as usize * width as usize + nx as usize];
                if other != label && other != usize::MAX { *votes.entry(other).or_default() += 1; }
            }
        }
        // Brightest frequent neighbour: dark line-ends belong to the adjacent
        // garment/skin layer, not to a separate black shape.
        let target = votes.into_iter().max_by_key(|(other, count)| {
            let luma = colors.get(*other).map(|c| 0.299 * c.0 as f32 + 0.587 * c.1 as f32 + 0.114 * c.2 as f32).unwrap_or(0.0);
            (*count, luma as i32)
        }).map(|(other, _)| other);
        if let Some(target) = target {
            for index in pixels { labels[index] = target; }
            absorbed += 1;
        }
    }
    absorbed
}

fn absorb_small_labels(labels: &mut [usize], colors: &[(u8, u8, u8)], width: u32, height: u32, min_area: usize) -> usize {
    let mut groups: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
    for (index, label) in labels.iter().enumerate() {
        if *label != usize::MAX { groups.entry(*label).or_default().push(index); }
    }
    let mut absorbed = 0usize;
    for (label, pixels) in groups {
        if pixels.len() >= min_area { continue; }
        let mut votes: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        for index in &pixels {
            let x = (*index % width as usize) as i32;
            let y = (*index / width as usize) as i32;
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let nx = x + dx; let ny = y + dy;
                if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                let other = labels[ny as usize * width as usize + nx as usize];
                if other != label && other != usize::MAX { *votes.entry(other).or_default() += 1; }
            }
        }
        let Some((target, _)) = votes.into_iter().max_by_key(|(_, count)| *count) else { continue; };
        for index in pixels { labels[index] = target; }
        absorbed += 1;
    }
    absorbed
}

fn fill_dropped_labels(labels: &mut [usize], allowed: &std::collections::HashSet<usize>, width: u32, height: u32) {
    let w = width as i32;
    let h = height as i32;
    let mut queue = std::collections::VecDeque::new();
    for y in 0..h {
        for x in 0..w {
            let index = (y * w + x) as usize;
            if allowed.contains(&labels[index]) { continue; }
            let mut found = None;
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let nx = x + dx; let ny = y + dy;
                if nx < 0 || ny < 0 || nx >= w || ny >= h { continue; }
                let neighbor = labels[(ny * w + nx) as usize];
                if allowed.contains(&neighbor) { found = Some(neighbor); break; }
            }
            if let Some(label) = found {
                labels[index] = label;
                queue.push_back((x, y));
            }
        }
    }
    while let Some((x, y)) = queue.pop_front() {
        let label = labels[(y * w + x) as usize];
        for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
            let nx = x + dx; let ny = y + dy;
            if nx < 0 || ny < 0 || nx >= w || ny >= h { continue; }
            let index = (ny * w + nx) as usize;
            if allowed.contains(&labels[index]) { continue; }
            labels[index] = label;
            queue.push_back((nx, ny));
        }
    }
}

fn pixel_components(source: &image::RgbaImage) -> (Vec<usize>, Vec<(u8, u8, u8)>) {
    let width = source.width() as usize;
    let height = source.height() as usize;
    let n = width * height;
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x { parent[x] = parent[parent[x]]; x = parent[x]; }
        x
    }
    fn union(parent: &mut [usize], a: usize, b: usize) {
        let ra = find(parent, a); let rb = find(parent, b);
        if ra != rb { parent[rb] = ra; }
    }
    let px = |x: usize, y: usize| source.get_pixel(x as u32, y as u32).0;
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            if x + 1 < width && px(x, y)[..3] == px(x + 1, y)[..3] { union(&mut parent, i, i + 1); }
            if y + 1 < height && px(x, y)[..3] == px(x, y + 1)[..3] { union(&mut parent, i, i + width); }
        }
    }
    let mut roots: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let mut labels = vec![0usize; n];
    let mut colors = Vec::new();
    for i in 0..n {
        let root = find(&mut parent, i);
        let label = *roots.entry(root).or_insert_with(|| {
            let p = source.get_pixel((i % width) as u32, (i / width) as u32).0;
            colors.push((p[0], p[1], p[2]));
            colors.len() - 1
        });
        labels[i] = label;
    }
    (labels, colors)
}

fn rebuild_components(labels: &[usize]) -> Vec<Component> {
    let mut groups: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
    for (index, label) in labels.iter().enumerate() {
        if *label != usize::MAX { groups.entry(*label).or_default().push(index); }
    }
    let mut components: Vec<Component> = groups.into_iter().map(|(label, pixels)| Component { label, pixels }).collect();
    components.sort_by_key(|component| std::cmp::Reverse(component.pixels.len()));
    components
}

fn region_gradients(source: &image::RgbaImage, labels: &[usize], width: u32, height: u32) -> std::collections::HashMap<usize, GradientSpec> {
    #[derive(Clone)]
    struct Stats {
        n: f64,
        sx: f64, sy: f64, sxx: f64, sxy: f64, syy: f64,
        sc: [f64; 3], scx: [f64; 3], scy: [f64; 3],
        min_x: f64, max_x: f64, min_y: f64, max_y: f64,
    }
    let mut stats: std::collections::HashMap<usize, Stats> = std::collections::HashMap::new();
    for y in 0..height as usize {
        for x in 0..width as usize {
            let label = labels[y * width as usize + x];
            if label == usize::MAX { continue; }
            let p = source.get_pixel(x as u32, y as u32);
            let fx = x as f64; let fy = y as f64;
            let entry = stats.entry(label).or_insert(Stats {
                n: 0.0, sx: 0.0, sy: 0.0, sxx: 0.0, sxy: 0.0, syy: 0.0,
                sc: [0.0; 3], scx: [0.0; 3], scy: [0.0; 3],
                min_x: fx, max_x: fx, min_y: fy, max_y: fy,
            });
            entry.n += 1.0; entry.sx += fx; entry.sy += fy;
            entry.sxx += fx * fx; entry.sxy += fx * fy; entry.syy += fy * fy;
            for c in 0..3 {
                let v = p[c] as f64;
                entry.sc[c] += v; entry.scx[c] += v * fx; entry.scy[c] += v * fy;
            }
            entry.min_x = entry.min_x.min(fx); entry.max_x = entry.max_x.max(fx);
            entry.min_y = entry.min_y.min(fy); entry.max_y = entry.max_y.max(fy);
        }
    }
    fn solve3(a: [[f64; 3]; 3], b: [f64; 3]) -> Option<[f64; 3]> {
        let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
            - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
            + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
        if det.abs() < 1e-9 { return None; }
        let mut out = [0.0; 3];
        for col in 0..3 {
            let mut m = a;
            for row in 0..3 { m[row][col] = b[row]; }
            let d = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
                - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
                + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
            out[col] = d / det;
        }
        Some(out)
    }
    let mut directions: std::collections::HashMap<usize, ((f64, f64), (f64, f64, f64, f64))> = std::collections::HashMap::new();
    for (label, s) in &stats {
        if s.n < 8.0 { continue; }
        let a = [[s.n, s.sx, s.sy], [s.sx, s.sxx, s.sxy], [s.sy, s.sxy, s.syy]];
        let mut direction = [0.0f64; 2];
        for c in 0..3 {
            let Some(p) = solve3(a, [s.sc[c], s.scx[c], s.scy[c]]) else { continue; };
            direction[0] += p[0]; direction[1] += p[1];
        }
        let norm = (direction[0] * direction[0] + direction[1] * direction[1]).sqrt();
        if norm < 0.02 { continue; }
        directions.insert(*label, ((direction[0] / norm, direction[1] / norm), (s.min_x, s.max_x, s.min_y, s.max_y)));
    }
    let mut bounds: std::collections::HashMap<usize, (f64, f64)> = std::collections::HashMap::new();
    for y in 0..height as usize {
        for x in 0..width as usize {
            let label = labels[y * width as usize + x];
            let Some(((dx, dy), (min_x, max_x, min_y, max_y))) = directions.get(&label) else { continue; };
            let cx = (min_x + max_x) * 0.5; let cy = (min_y + max_y) * 0.5;
            let t = (x as f64 - cx) * dx + (y as f64 - cy) * dy;
            let entry = bounds.entry(label).or_insert((t, t));
            entry.0 = entry.0.min(t); entry.1 = entry.1.max(t);
        }
    }
    let mut ends: std::collections::HashMap<usize, ([u64; 3], u64, [u64; 3], u64)> = std::collections::HashMap::new();
    for y in 0..height as usize {
        for x in 0..width as usize {
            let label = labels[y * width as usize + x];
            let Some(((dx, dy), (min_x, max_x, min_y, max_y))) = directions.get(&label) else { continue; };
            let Some((t0, t1)) = bounds.get(&label).copied() else { continue; };
            let cx = (min_x + max_x) * 0.5; let cy = (min_y + max_y) * 0.5;
            let t = (x as f64 - cx) * dx + (y as f64 - cy) * dy;
            let span = (t1 - t0).max(1.0);
            let p = source.get_pixel(x as u32, y as u32);
            let entry = ends.entry(label).or_insert(([0; 3], 0, [0; 3], 0));
            if t <= t0 + span * 0.2 {
                for c in 0..3 { entry.0[c] += p[c] as u64; } entry.1 += 1;
            } else if t >= t1 - span * 0.2 {
                for c in 0..3 { entry.2[c] += p[c] as u64; } entry.3 += 1;
            }
        }
    }
    let mut out = std::collections::HashMap::new();
    for (label, ((dx, dy), (min_x, max_x, min_y, max_y))) in directions {
        let Some((t0, t1)) = bounds.get(&label).copied() else { continue; };
        let Some((a, ca, b, cb)) = ends.get(&label).copied() else { continue; };
        if ca == 0 || cb == 0 { continue; }
        let from = [(a[0] / ca) as u8, (a[1] / ca) as u8, (a[2] / ca) as u8];
        let to = [(b[0] / cb) as u8, (b[1] / cb) as u8, (b[2] / cb) as u8];
        let diff = (from[0] as i32 - to[0] as i32).abs() + (from[1] as i32 - to[1] as i32).abs() + (from[2] as i32 - to[2] as i32).abs();
        if diff < 18 { continue; }
        let cx = (min_x + max_x) * 0.5; let cy = (min_y + max_y) * 0.5;
        out.insert(label, GradientSpec { x1: (cx + dx * t0) as f32, y1: (cy + dy * t0) as f32, x2: (cx + dx * t1) as f32, y2: (cy + dy * t1) as f32, from, to });
    }
    out
}

fn segment_frontend(source: &image::RgbaImage, options: &VectorizeOptions, barrier: Option<&[bool]>) -> Result<(Vec<usize>, Vec<(u8, u8, u8)>, Vec<Component>)> {
    let width = source.width();
    let height = source.height();
    let (mut labels, mut colors, mut components);
    if options.frontend == "tree" {
        let tree = cluster_tree::ClusterTree::build(&source, options.tolerance);
        let hierarchy = layers::LayerMaskHierarchy::from_tree(&tree, 0);
        let map = hierarchy.to_label_map();
        labels = map.labels;
        colors = map.colors;
        let mut min_area = options.good_min_area.max(1);
        for _ in 0..12 {
            absorb_small_labels(&mut labels, &colors, width, height, min_area);
            let count = labels.iter().copied().filter(|label| *label != usize::MAX).collect::<std::collections::HashSet<_>>().len();
            if count <= options.max_objects.max(1) { break; }
            min_area = (min_area * 2).max(2);
        }
        components = rebuild_components(&labels);
    } else if options.frontend == "hierarchical" {
        let segmented = hierarchical::cluster_segmentation(&source, hierarchical::ClusterOptions {
            tolerance: options.tolerance,
            merge_diff: options.merge_diff,
            good_min_area: options.good_min_area,
        });
        labels = segmented.flatten();
        let max_label = labels.iter().copied().filter(|label| *label != usize::MAX).max().unwrap_or(0);
        colors = vec![(0u8, 0u8, 0u8); max_label + 1];
        for layer in &segmented.layers { colors[layer.label] = layer.color; }
        components = rebuild_components(&labels);
    } else if options.frontend == "pixel" {
        let (mut pixel_labels, mut pixel_colors) = pixel_components(&source);
        if options.good_min_area > 0 {
            absorb_small_labels(&mut pixel_labels, &pixel_colors, width, height, options.good_min_area);
        }
        if options.merge_diff >= 0.0 {
            let (merged_labels, merged_colors, _) = merge_similar_labels(&pixel_labels, &pixel_colors, width, height, options.merge_diff);
            pixel_labels = merged_labels; pixel_colors = merged_colors;
        }
        labels = pixel_labels; colors = pixel_colors;
        components = rebuild_components(&labels);
    } else {
        let (mut region_labels, mut region_colors, mut region_components) = segment(&source, options.tolerance, if options.detail_edges || options.edge_barrier { barrier } else { None });
        if options.good_min_area > 0 {
            let absorbed = absorb_small_labels(&mut region_labels, &region_colors, width, height, options.good_min_area);
            if absorbed > 0 { region_components = rebuild_components(&region_labels); }
        }
        if options.absorb_thin {
            let absorbed = absorb_thin_dark_labels(&mut region_labels, &region_colors, width, height);
            if absorbed > 0 { region_components = rebuild_components(&region_labels); }
        }
        if options.merge_diff >= 0.0 {
            let (merged_labels, merged_colors, merged) = merge_similar_labels(&region_labels, &region_colors, width, height, options.merge_diff);
            region_labels = merged_labels;
            region_colors = merged_colors;
            if merged > 0 { region_components = rebuild_components(&region_labels); }
        }
        labels = region_labels;
        colors = region_colors;
        components = region_components;
    }
    if options.gradient_merge {
        let (merged_labels, merged_colors, _) = gradient_merge::merge(&labels, &colors, &source, width, height, &gradient_merge::GradientMergeOptions::default());
        labels = merged_labels;
        colors = merged_colors;
        components = rebuild_components(&labels);
    }
    Ok((labels, colors, components))
}

fn mosaic_graph_objects(labels: &[usize], colors: &[(u8, u8, u8)], width: u32, height: u32, source: &image::RgbaImage, boundary_lines: bool, legacy_fit_mode: bool, boundary_chains: bool, fit_epsilon: f32, contour_smoothing: usize, geometric: bool, subpixel: bool, edge_refine: bool) -> (Vec<VectorObject>, Vec<VectorStroke>) {
    let map = mosaic_graph::LabelMap::new(width, height, labels.to_vec());
    let graph = mosaic_graph::extract(&map);
    let faces = mosaic_graph::faces(&graph, &map);
    let gradients = region_gradients(source, labels, width, height);
    let fitted: Vec<Vec<[f32; 2]>> = graph.segments.iter()
        .map(|segment| {
            let mut points: Vec<[f32; 2]> = segment.points.iter().map(|(x, y)| [*x as f32, *y as f32]).collect();
            if edge_refine && points.len() >= 3 { subpixel::refine_open(source, &mut points, 0.35); }
            if legacy_fit_mode { legacy_fit(&segment.points) } else { segment_fit::fit_f32(&points, fit_epsilon.max(0.2)).points }
        })
        .collect();
    let mut objects = Vec::new();
    for face in faces {
        if face.region == mosaic_graph::OUTSIDE { continue; }
        let mut paths = Vec::new();
        for contour in face.contours {
            let mut points: Vec<[f32; 2]> = Vec::new();
            for reference in contour {
                let geometry = &fitted[reference.seg];
                let ordered: Vec<&[f32; 2]> = if reference.forward {
                    geometry.iter().collect()
                } else {
                    geometry.iter().rev().collect()
                };
                for point in ordered {
                    if points.last() == Some(point) { continue; }
                    points.push(*point);
                }
            }
            if points.len() >= 4 { paths.push(points); }
        }
        if paths.is_empty() { continue; }
        if subpixel {
            for path in &mut paths { subpixel::refine_closed(source, path, 1.0); }
        }
        paths.sort_by_key(|points| std::cmp::Reverse(polygon_area(points).abs() as i64));
        let (outer, outer_curves, holes, hole_curves) = if geometric {
            let first = paths.remove(0);
            let fitted = geometric::fit_closed(&first, fit_epsilon.max(0.3));
            let holes: Vec<_> = paths.into_iter().map(|points| smooth_contour_corner_aware(&points, contour_smoothing.max(1))).collect();
            let hole_curves = holes.iter().map(|hole| curves_corner_aware(hole)).collect();
            (fitted.points, fitted.curves, holes, hole_curves)
        } else {
            let outer = smooth_contour_corner_aware(&paths.remove(0), contour_smoothing.max(1));
            let holes: Vec<_> = paths.into_iter().map(|points| smooth_contour_corner_aware(&points, contour_smoothing.max(1))).collect();
            let hole_curves = holes.iter().map(|hole| curves_corner_aware(hole)).collect();
            (outer.clone(), curves_corner_aware(&outer), holes, hole_curves)
        };
        let (bx, by, bw, bh) = bbox(&outer);
        let color = colors.get(face.region).copied().unwrap_or((0, 0, 0));
        objects.push(VectorObject {
            object_id: format!("mosaic-{:04}", objects.len()),
            kind: "mosaic".to_string(),
            fill: format!("#{:02X}{:02X}{:02X}", color.0, color.1, color.2),
            gradient: gradients.get(&face.region).cloned(),
            bbox: [bx, by, bw, bh],
            area: outer.len(),
            outer_curves,
            outer,
            holes,
            hole_curves,
        });
    }
    objects.sort_by_key(|object| std::cmp::Reverse(object.area));
    let mut boundary = Vec::new();
    if boundary_chains {
        let mut strong: Vec<usize> = Vec::new();
        let mut color_of: std::collections::HashMap<usize, (u8, u8, u8)> = std::collections::HashMap::new();
        for (index, segment) in graph.segments.iter().enumerate() {
            if segment.left == usize::MAX || segment.right == usize::MAX || fitted[index].len() < 2 { continue; }
            let left = colors.get(segment.left).copied().unwrap_or((0, 0, 0));
            let right = colors.get(segment.right).copied().unwrap_or((0, 0, 0));
            let diff = (left.0 as i32 - right.0 as i32).abs() + (left.1 as i32 - right.1 as i32).abs() + (left.2 as i32 - right.2 as i32).abs();
            if diff < 60 { continue; }
            strong.push(index);
            color_of.insert(index, if 0.299 * left.0 as f32 + 0.587 * left.1 as f32 + 0.114 * left.2 as f32 <=
                0.299 * right.0 as f32 + 0.587 * right.1 as f32 + 0.114 * right.2 as f32 { left } else { right });
        }
        let mut endpoints: std::collections::HashMap<(i32, i32), Vec<usize>> = std::collections::HashMap::new();
        for id in &strong {
            let segment = &graph.segments[*id];
            if let (Some(first), Some(last)) = (segment.points.first(), segment.points.last()) {
                endpoints.entry(*first).or_default().push(*id);
                endpoints.entry(*last).or_default().push(*id);
            }
        }
        let mut used = std::collections::HashSet::new();
        for seed in strong {
            if used.contains(&seed) { continue; }
            used.insert(seed);
            let pair = (graph.segments[seed].left, graph.segments[seed].right);
            let mut points = fitted[seed].clone();
            let mut first_lattice = graph.segments[seed].points.first().copied();
            let mut last_lattice = graph.segments[seed].points.last().copied();
            // grow forward
            while let Some(last) = last_lattice {
                let Some(candidates) = endpoints.get(&last) else { break; };
                let Some(next) = candidates.iter().copied().find(|id| !used.contains(id)
                    && graph.segments[*id].left == pair.0 && graph.segments[*id].right == pair.1) else { break; };
                used.insert(next);
                let geom = &fitted[next];
                let forward = graph.segments[next].points.first().copied() == Some(last);
                let ordered: Vec<[f32;2]> = if forward { geom.clone() } else { geom.iter().rev().copied().collect() };
                for point in ordered.into_iter().skip(1) { points.push(point); }
                last_lattice = graph.segments[next].points.last().copied().filter(|_| forward)
                    .or_else(|| graph.segments[next].points.first().copied().filter(|_| !forward));
            }
            // grow backward
            while let Some(first) = first_lattice {
                let Some(candidates) = endpoints.get(&first) else { break; };
                let Some(prev) = candidates.iter().copied().find(|id| !used.contains(id)
                    && graph.segments[*id].left == pair.0 && graph.segments[*id].right == pair.1) else { break; };
                used.insert(prev);
                let geom = &fitted[prev];
                let forward = graph.segments[prev].points.last().copied() == Some(first);
                let mut ordered: Vec<[f32;2]> = if forward { geom.clone() } else { geom.iter().rev().copied().collect() };
                ordered.pop();
                let old = std::mem::take(&mut points);
                points = ordered; points.extend(old);
                first_lattice = graph.segments[prev].points.first().copied().filter(|_| forward)
                    .or_else(|| graph.segments[prev].points.last().copied().filter(|_| !forward));
            }
            if points.len() < 4 { continue; }
            let color = color_of.get(&seed).copied().unwrap_or((20, 20, 20));
            let (bx, by, bw, bh) = bbox(&points);
            boundary.push(VectorStroke {
                stroke_id: format!("chain-{seed:04}"),
                points: points.clone(),
                curves: curves_corner_aware(&points),
                width: 1.2,
                color: format!("#{:02X}{:02X}{:02X}", color.0, color.1, color.2),
                colors: Vec::new(),
                widths: Vec::new(),
                outline: Vec::new(),
                outline_curves: Vec::new(),
                support: 1.0,
                bbox: [bx, by, bw, bh],
            });
        }
    }
    if boundary_lines {
        for (index, segment) in graph.segments.iter().enumerate() {
            if segment.left == usize::MAX || segment.right == usize::MAX { continue; }
            let left = colors.get(segment.left).copied().unwrap_or((0, 0, 0));
            let right = colors.get(segment.right).copied().unwrap_or((0, 0, 0));
            let diff = (left.0 as i32 - right.0 as i32).abs() + (left.1 as i32 - right.1 as i32).abs() + (left.2 as i32 - right.2 as i32).abs();
            if diff < 60 || fitted[index].len() < 2 { continue; }
            let color = if 0.299 * left.0 as f32 + 0.587 * left.1 as f32 + 0.114 * left.2 as f32 <=
                0.299 * right.0 as f32 + 0.587 * right.1 as f32 + 0.114 * right.2 as f32 { left } else { right };
            let geometry = fitted[index].clone();
            let (bx, by, bw, bh) = bbox(&geometry);
            boundary.push(VectorStroke {
                stroke_id: format!("boundary-{index:04}"),
                points: geometry.clone(),
                curves: curves_corner_aware(&geometry),
                width: 1.0,
                color: format!("#{:02X}{:02X}{:02X}", color.0, color.1, color.2),
                colors: Vec::new(),
                widths: Vec::new(),
                outline: Vec::new(),
                outline_curves: Vec::new(),
                support: 1.0,
                bbox: [bx, by, bw, bh],
            });
        }
    }
    (objects, boundary)
}

fn curves_corner_aware(points: &[[f32; 2]]) -> Vec<[f32; 6]> {
    let mut curves = Vec::new();
    if points.len() < 2 { return curves; }
    let corner = |i: usize| -> bool {
        if i == 0 || i + 1 >= points.len() { return true; }
        let a = [points[i][0] - points[i - 1][0], points[i][1] - points[i - 1][1]];
        let b = [points[i + 1][0] - points[i][0], points[i + 1][1] - points[i][1]];
        let la = (a[0] * a[0] + a[1] * a[1]).sqrt().max(0.0001);
        let lb = (b[0] * b[0] + b[1] * b[1]).sqrt().max(0.0001);
        (a[0] * b[0] + a[1] * b[1]) / (la * lb) < 0.35
    };
    for i in 0..points.len() - 1 {
        let p1 = points[i]; let p2 = points[i + 1];
        if corner(i) || corner(i + 1) {
            curves.push([p1[0] + (p2[0] - p1[0]) / 3.0, p1[1] + (p2[1] - p1[1]) / 3.0,
                         p1[0] + (p2[0] - p1[0]) * 2.0 / 3.0, p1[1] + (p2[1] - p1[1]) * 2.0 / 3.0,
                         p2[0], p2[1]]);
        } else {
            let p0 = points[i - 1]; let p3 = points[i + 2];
            curves.push([p1[0] + (p2[0] - p0[0]) / 6.0, p1[1] + (p2[1] - p0[1]) / 6.0,
                         p2[0] - (p3[0] - p1[0]) / 6.0, p2[1] - (p3[1] - p1[1]) / 6.0,
                         p2[0], p2[1]]);
        }
    }
    curves
}

fn smooth_contour_corner_aware(points: &[[f32; 2]], iterations: usize) -> Vec<[f32; 2]> {
    if points.len() < 4 { return points.to_vec(); }
    let corner = |i: usize| -> bool {
        if i == 0 || i + 1 >= points.len() { return true; }
        let a = [points[i][0] - points[i - 1][0], points[i][1] - points[i - 1][1]];
        let b = [points[i + 1][0] - points[i][0], points[i + 1][1] - points[i][1]];
        let la = (a[0] * a[0] + a[1] * a[1]).sqrt().max(0.0001);
        let lb = (b[0] * b[0] + b[1] * b[1]).sqrt().max(0.0001);
        (a[0] * b[0] + a[1] * b[1]) / (la * lb) < 0.35
    };
    let corners: Vec<usize> = (0..points.len()).filter(|i| corner(*i)).collect();
    let mut out: Vec<[f32; 2]> = Vec::new();
    for pair in corners.windows(2) {
        let a = pair[0]; let b = pair[1];
        let mut chain = points[a..=b].to_vec();
        if chain.len() >= 3 {
            for _ in 0..iterations {
                if chain.len() < 3 { break; }
                let mut next = Vec::with_capacity(chain.len() * 2);
                next.push(chain[0]);
                for i in 0..chain.len() - 1 {
                    let p = chain[i]; let q = chain[i + 1];
                    next.push([p[0] * 0.75 + q[0] * 0.25, p[1] * 0.75 + q[1] * 0.25]);
                    next.push([p[0] * 0.25 + q[0] * 0.75, p[1] * 0.25 + q[1] * 0.75]);
                }
                next.push(*chain.last().unwrap());
                chain = next;
            }
        }
        if out.is_empty() { out.extend(chain); } else { out.extend(chain.into_iter().skip(1)); }
    }
    if out.len() < 3 { points.to_vec() } else { out }
}

fn legacy_fit(points: &[(i32, i32)]) -> Vec<[f32; 2]> {
    let mut points: Vec<[f32; 2]> = points.iter().map(|p| [p.0 as f32, p.1 as f32]).collect();
    if points.len() > 2 {
        let original = points.clone();
        let count = points.len();
        for i in 0..count {
            if i == 0 || i == count - 1 { continue; }
            let prev = original[(i + count - 1) % count];
            let next = original[(i + 1) % count];
            points[i] = [original[i][0] * 0.5 + (prev[0] + next[0]) * 0.25, original[i][1] * 0.5 + (prev[1] + next[1]) * 0.25];
        }
        let simplified = rdp(&points, 0.8);
        if simplified.len() >= 2 { points = simplified; }
    }
    points
}

fn darken_hex(color: &str, factor: f32) -> String {
    let hex = color.trim_start_matches('#');
    if hex.len() != 6 { return "#1A1A1A".to_string(); }
    let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0);
    let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0);
    let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0);
    format!("#{:02X}{:02X}{:02X}", (r as f32 * factor) as u8, (g as f32 * factor) as u8, (b as f32 * factor) as u8)
}

fn point_in_polygon(point: [f32; 2], polygon: &[[f32; 2]]) -> bool {
    let mut inside = false;
    let mut j = polygon.len().saturating_sub(1);
    for i in 0..polygon.len() {
        let a = polygon[i]; let b = polygon[j];
        if (a[1] > point[1]) != (b[1] > point[1]) {
            let x = (b[0] - a[0]) * (point[1] - a[1]) / (b[1] - a[1]).max(0.00001) + a[0];
            if point[0] < x { inside = !inside; }
        }
        j = i;
    }
    inside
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
    let mut defs = String::new();
    for (index, object) in scene.objects.iter().enumerate() {
        if let Some(gradient) = &object.gradient {
            defs.push_str(&format!(
                "<linearGradient id=\"grad{index}\" gradientUnits=\"userSpaceOnUse\" x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\"><stop offset=\"0\" stop-color=\"#{:02X}{:02X}{:02X}\"/><stop offset=\"1\" stop-color=\"#{:02X}{:02X}{:02X}\"/></linearGradient>\n",
                gradient.x1, gradient.y1, gradient.x2, gradient.y2, gradient.from[0], gradient.from[1], gradient.from[2], gradient.to[0], gradient.to[1], gradient.to[2]
            ));
        }
    }
    let mut background = String::new();
    let mut subject = String::new();
    for (object_index, object) in scene.objects.iter().enumerate() {
        let mut d = String::new();
        let emit = |d: &mut String, points: &[[f32; 2]], curves: &[[f32; 6]]| {
            if let Some(first) = points.first() { d.push_str(&format!("M{:.2} {:.2} ", first[0], first[1])); }
            if curves.is_empty() {
                for point in points.iter().skip(1) { d.push_str(&format!("L{:.2} {:.2} ", point[0], point[1])); }
            } else {
                for curve in curves { d.push_str(&format!("C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} ", curve[0], curve[1], curve[2], curve[3], curve[4], curve[5])); }
            }
            d.push('Z');
        };
        emit(&mut d, &object.outer, &object.outer_curves);
        for (hole, curves) in object.holes.iter().zip(object.hole_curves.iter()) {
            d.push(' ');
            emit(&mut d, hole, curves);
        }
        let fill = if object.gradient.is_some() { format!("url(#grad{object_index})") } else { object.fill.clone() };
        let path = format!("<path d=\"{}\" fill=\"{}\" fill-rule=\"{}\"/>\n", d, fill, scene.fill_rule);
        let border = object.bbox[0] <= 1.0 || object.bbox[1] <= 1.0
            || object.bbox[0] + object.bbox[2] >= scene.width as f32 - 1.0
            || object.bbox[1] + object.bbox[3] >= scene.height as f32 - 1.0;
        if border { background.push_str(&path); } else { subject.push_str(&path); }
    }

    let mut lines = String::new();
    for stroke in &scene.strokes {
        if !stroke.outline.is_empty() {
            let mut d = String::new();
            if let Some(first) = stroke.outline.first() { d.push_str(&format!("M{:.2} {:.2} ", first[0], first[1])); }
            if stroke.outline_curves.is_empty() {
                for point in stroke.outline.iter().skip(1) { d.push_str(&format!("L{:.2} {:.2} ", point[0], point[1])); }
            } else {
                for curve in &stroke.outline_curves {
                    d.push_str(&format!("C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} ", curve[0], curve[1], curve[2], curve[3], curve[4], curve[5]));
                }
            }
            d.push('Z');
            lines.push_str(&format!("<path d=\"{}\" fill=\"{}\" fill-rule=\"nonzero\"/>\n", d, stroke.color));
            continue;
        }
        if let Some(first) = stroke.points.first() {
            for (index, curve) in stroke.curves.iter().enumerate() {
                let color = stroke.colors.get(index + 1).unwrap_or(&stroke.color);
                let width = stroke.widths.get(index + 1).copied().unwrap_or(stroke.width);
                lines.push_str(&format!(
                    "<path d=\"M{:.2} {:.2} C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n",
                    if index == 0 { first[0] } else { stroke.points[index][0] },
                    if index == 0 { first[1] } else { stroke.points[index][1] },
                    curve[0], curve[1], curve[2], curve[3], curve[4], curve[5], color, width
                ));
            }
        }
    }

    let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\" shape-rendering=\"crispEdges\">\n", scene.width, scene.height, scene.width, scene.height);
    if !defs.is_empty() { out.push_str("<defs>\n"); out.push_str(&defs); out.push_str("</defs>\n"); }
    out.push_str("<rect x=\"0\" y=\"0\" width=\"100%\" height=\"100%\" fill=\"#FFFFFF\"/>\n");
    if !background.is_empty() { out.push_str("<g id=\"background\">\n"); out.push_str(&background); out.push_str("</g>\n"); }
    if !subject.is_empty() { out.push_str("<g id=\"subject\">\n"); out.push_str(&subject); out.push_str("</g>\n"); }
    if !lines.is_empty() { out.push_str("<g id=\"lines\">\n"); out.push_str(&lines); out.push_str("</g>\n"); }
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

    #[test]
    fn merge_similar_adjacent_labels() {
        let labels = vec![0usize, 0, 1, 1];
        let colors = vec![(220u8, 40u8, 40u8), (216u8, 44u8, 40u8)];
        let (merged, new_colors, count) = merge_similar_labels(&labels, &colors, 2, 2, 30.0);
        assert!(count >= 1);
        assert_eq!(new_colors.len(), 1);
        assert_eq!(merged, vec![0usize, 0, 0, 0]);
    }

    #[test]
    fn merge_similar_keeps_distinct_labels() {
        let labels = vec![0usize, 0, 1, 1];
        let colors = vec![(220u8, 40u8, 40u8), (40u8, 120u8, 220u8)];
        let (merged, new_colors, count) = merge_similar_labels(&labels, &colors, 2, 2, 20.0);
        assert_eq!(count, 0);
        assert_eq!(new_colors.len(), 2);
        assert!(merged[2] != merged[0]);
    }

    #[test]
    fn mosaic_svg_emits_cubic_commands() {
        let mut image = image::RgbaImage::from_pixel(64, 64, image::Rgba([255, 255, 255, 255]));
        for y in 4..60 { for x in 4..60 { image.put_pixel(x, y, image::Rgba([220, 40, 40, 255])); } }
        let path = std::env::temp_dir().join(format!("ude-vectorize-curve-{}.png", std::process::id()));
        image.save(&path).expect("save fixture");
        let scene = vectorize(&path, &VectorizeOptions {
            max_dimension: 64,
            min_area: 4,
            hierarchical: "mosaic".to_string(),
            ..Default::default()
        }).expect("vectorize");
        let _ = std::fs::remove_file(&path);
        assert!(scene.objects.iter().any(|object| !object.outer_curves.is_empty()), "mosaic should emit curves");
        let svg = to_svg(&scene);
        assert!(svg.contains('C'), "SVG should contain cubic commands");
        assert!(svg.contains("fill-rule=\"nonzero\""), "SVG should use nonzero fill rule");
    }

    #[test]
    fn mosaic_can_emit_a_region_gradient() {
        let mut image = image::RgbaImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let t = x as f32 / 63.0;
                image.put_pixel(x, y, image::Rgba([(220.0 * (1.0 - t) + 40.0 * t) as u8, 80, (40.0 * (1.0 - t) + 220.0 * t) as u8, 255]));
            }
        }
        let path = std::env::temp_dir().join(format!("ude-vectorize-grad-{}.png", std::process::id()));
        image.save(&path).expect("save fixture");
        let scene = vectorize(&path, &VectorizeOptions {
            max_dimension: 64,
            min_area: 4,
            tolerance: 255.0,
            good_min_area: 4,
            merge_diff: 30.0,
            hierarchical: "mosaic".to_string(),
            ..Default::default()
        }).expect("vectorize");
        let _ = std::fs::remove_file(&path);
        assert!(scene.objects.iter().any(|object| object.gradient.is_some()), "expected a regional gradient");
    }

    #[test]
    fn edge_detail_can_emit_strokes() {
        let mut image = image::RgbaImage::from_pixel(64, 64, image::Rgba([255, 255, 255, 255]));
        for x in 8..56 { for y in 30..33 { image.put_pixel(x, y, image::Rgba([20, 20, 20, 255])); } }
        let path = std::env::temp_dir().join(format!("ude-vectorize-stroke-{}.png", std::process::id()));
        image.save(&path).expect("save fixture");
        let scene = vectorize(&path, &VectorizeOptions {
            max_dimension: 64,
            min_area: 4,
            detail_edges: true,
            edge_threshold: 10.0,
            min_stroke_support: 0.0,
            hierarchical: "mosaic".to_string(),
            ..Default::default()
        }).expect("vectorize");
        let _ = std::fs::remove_file(&path);
        assert!(!scene.strokes.is_empty(), "expected edge strokes");
    }

    #[test]
    fn hierarchical_frontend_drives_mosaic_pipeline() {
        let mut image = image::RgbaImage::from_pixel(64, 64, image::Rgba([255, 255, 255, 255]));
        for y in 4..60 { for x in 4..30 { image.put_pixel(x, y, image::Rgba([220, 40, 40, 255])); } }
        for y in 4..60 { for x in 30..60 { image.put_pixel(x, y, image::Rgba([40, 120, 220, 255])); } }
        let path = std::env::temp_dir().join(format!("ude-vectorize-frontend-{}.png", std::process::id()));
        image.save(&path).expect("save fixture");
        let scene = vectorize(&path, &VectorizeOptions {
            max_dimension: 64,
            min_area: 4,
            hierarchical: "mosaic".to_string(),
            frontend: "hierarchical".to_string(),
            underlay: true,
            ..Default::default()
        }).expect("vectorize");
        let _ = std::fs::remove_file(&path);
        assert!(scene.metrics.layers >= 2);
        assert_eq!(scene.metrics.uncovered, 0);
        assert!(scene.objects.len() >= 2);
    }

    #[test]
    fn boundary_lines_emit_strokes() {
        let mut image = image::RgbaImage::from_pixel(64, 64, image::Rgba([255, 255, 255, 255]));
        for y in 4..60 { for x in 4..30 { image.put_pixel(x, y, image::Rgba([220, 40, 40, 255])); } }
        for y in 4..60 { for x in 30..60 { image.put_pixel(x, y, image::Rgba([20, 40, 220, 255])); } }
        let path = std::env::temp_dir().join(format!("ude-vectorize-boundary-{}.png", std::process::id()));
        image.save(&path).expect("save fixture");
        let scene = vectorize(&path, &VectorizeOptions {
            max_dimension: 64,
            min_area: 4,
            hierarchical: "mosaic".to_string(),
            frontend: "hierarchical".to_string(),
            boundary_lines: true,
            ..Default::default()
        }).expect("vectorize");
        let _ = std::fs::remove_file(&path);
        assert!(!scene.strokes.is_empty(), "expected boundary strokes");
    }

    #[test]
    fn l3_label_map_drives_l4_l5_graph_and_faces() {
        let mut image = image::RgbaImage::from_pixel(4, 2, image::Rgba([220, 40, 40, 255]));
        for y in 0..2 { for x in 2..4 { image.put_pixel(x, y, image::Rgba([40, 40, 220, 255])); } }
        let tree = cluster_tree::ClusterTree::build(&image, 8.0);
        let hierarchy = layers::LayerMaskHierarchy::from_tree(&tree, 0);
        let map = hierarchy.to_label_map();
        let label_map = mosaic_graph::LabelMap::new(map.width, map.height, map.labels.clone());
        let graph = mosaic_graph::extract(&label_map);
        let faces = mosaic_graph::faces(&graph, &label_map);
        assert!(!graph.segments.is_empty(), "L4 should extract segments");
        let regions: std::collections::HashSet<usize> = faces.iter().map(|face| face.region).collect();
        assert!(regions.len() >= 2, "L5 should produce two face regions, got {:?}", regions);
    }

    #[test]
    fn exports_background_subject_and_lines_with_width_profiles() {
        let mut image = image::RgbaImage::from_pixel(64, 64, image::Rgba([245, 245, 245, 255]));
        for x in 8..56 { for y in 30..33 { image.put_pixel(x, y, image::Rgba([30, 30, 30, 255])); } }
        let path = std::env::temp_dir().join(format!("ude-line-layer-{}.png", std::process::id()));
        image.save(&path).expect("save fixture");
        let scene = vectorize(&path, &VectorizeOptions { max_dimension: 64, min_area: 3, detail_edges: true, min_stroke_support: 0.0, ..Default::default() }).expect("vectorize");
        let _ = std::fs::remove_file(&path);
        assert!(!scene.strokes.is_empty(), "synthetic line should produce strokes");
        assert!(scene.strokes.iter().any(|stroke| !stroke.outline.is_empty()), "line must have a variable-width outline");
        let svg = to_svg(&scene);
        assert!(svg.contains("<g id=\"background\">"));
        assert!(svg.contains("<g id=\"subject\">"));
        assert!(svg.contains("<g id=\"lines\">"));
    }

    #[test]
    fn colour_step_is_not_a_line() {
        let mut image = image::RgbaImage::from_pixel(64, 64, image::Rgba([220, 30, 30, 255]));
        for y in 0..64 { for x in 32..64 { image.put_pixel(x, y, image::Rgba([30, 30, 220, 255])); } }
        let path = std::env::temp_dir().join(format!("ude-step-not-line-{}.png", std::process::id()));
        image.save(&path).expect("save fixture");
        let scene = vectorize(&path, &VectorizeOptions { max_dimension: 64, detail_edges: true, min_stroke_support: 0.0, ..Default::default() }).expect("vectorize");
        let _ = std::fs::remove_file(&path);
        assert!(scene.strokes.is_empty(), "colour step must not become a line, got {}", scene.strokes.len());
    }

    #[test]
    fn dropped_labels_fill_from_nearest_kept_region() {
        let mut labels = vec![0usize, 9, 9, 1];
        let allowed: std::collections::HashSet<usize> = [0usize, 1].into_iter().collect();
        fill_dropped_labels(&mut labels, &allowed, 4, 1);
        assert!(labels.iter().all(|label| allowed.contains(label)), "{labels:?}");
        assert_eq!(labels[1], 0);
    }
}
