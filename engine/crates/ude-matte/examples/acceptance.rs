//! B3-A: synthetic ground-truth acceptance for the matte boundary.
//!
//! Builds a deliberately rough selection (inside the true shape), turns it into
//! a narrow-band trimap, runs matte -> shared graph, and reports alpha IoU plus
//! boundary Chamfer.  No per-image parameter tuning.

use image::{Rgba, RgbaImage};
use ude_matte::boundary::build_boundary_graph;
use ude_matte::boundary_denoise::{denoise_boundary, BoundaryDenoiseOptions};
use ude_matte::pen::{fit_pen, fit_pen_cornered, path_max_error};
use ude_matte::selection::{MatteService, RefineSpec};
use ude_matte::trimap::trimap_from_mask;
use ude_matte::{FitPolicy, MatteOptions};

struct Fixture {
    name: &'static str,
    image: RgbaImage,
    true_alpha: Vec<f32>,
    initial_mask: Vec<bool>,
    truth: Vec<[f32; 2]>,
}

fn blend(fg: [u8; 3], bg: [u8; 3], a: f32) -> Rgba<u8> {
    let a = a.clamp(0.0, 1.0);
    Rgba([
        (bg[0] as f32 + (fg[0] as f32 - bg[0] as f32) * a).round() as u8,
        (bg[1] as f32 + (fg[1] as f32 - bg[1] as f32) * a).round() as u8,
        (bg[2] as f32 + (fg[2] as f32 - bg[2] as f32) * a).round() as u8,
        255,
    ])
}

fn circle_points(cx: f32, cy: f32, rx: f32, ry: f32, count: usize) -> Vec<[f32; 2]> {
    (0..count).map(|i| {
        let a = i as f32 / count as f32 * std::f32::consts::TAU;
        [cx + rx * a.cos(), cy + ry * a.sin()]
    }).collect()
}

fn polygon_points(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        for step in 0..256 {
            let t = step as f32 / 256.0;
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}

fn make(name: &'static str, size: u32, fg: [u8; 3], bg: [u8; 3], inside: impl Fn(f32, f32) -> bool, rough: impl Fn(f32, f32) -> bool, truth: Vec<[f32; 2]>) -> Fixture {
    let mut image = RgbaImage::new(size, size);
    let mut true_alpha = vec![0.0f32; (size * size) as usize];
    let mut initial_mask = vec![false; (size * size) as usize];
    for y in 0..size {
        for x in 0..size {
            let a = if inside(x as f32 + 0.5, y as f32 + 0.5) { 1.0 } else { 0.0 };
            true_alpha[(y * size + x) as usize] = a;
            image.put_pixel(x, y, blend(fg, bg, a));
            initial_mask[(y * size + x) as usize] = rough(x as f32 + 0.5, y as f32 + 0.5);
        }
    }
    Fixture { name, image, true_alpha, initial_mask, truth }
}

fn fixtures() -> Vec<Fixture> {
    let mut out = Vec::new();
    out.push(make(
        "circle", 128, [220, 60, 60], [30, 40, 180],
        |x, y| (x - 64.0).powi(2) + (y - 64.0).powi(2) <= 30.0 * 30.0,
        |x, y| (x - 64.0).powi(2) + (y - 64.0).powi(2) <= 27.0 * 27.0,
        circle_points(64.0, 64.0, 30.0, 30.0, 2048),
    ));
    out.push(make(
        "ellipse", 128, [220, 160, 40], [30, 90, 180],
        |x, y| ((x - 64.0) / 38.0).powi(2) + ((y - 64.0) / 20.0).powi(2) <= 1.0,
        |x, y| ((x - 64.0) / 35.0).powi(2) + ((y - 64.0) / 17.0).powi(2) <= 1.0,
        circle_points(64.0, 64.0, 38.0, 20.0, 2048),
    ));
    out.push(make(
        "concave_c", 128, [230, 100, 40], [20, 60, 160],
        |x, y| (20.0..108.0).contains(&x) && (20.0..108.0).contains(&y)
            && !((70.0..108.0).contains(&x) && (42.0..86.0).contains(&y)),
        |x, y| (24.0..104.0).contains(&x) && (24.0..104.0).contains(&y)
            && !((68.0..104.0).contains(&x) && (44.0..84.0).contains(&y)),
        polygon_points(&[[20.0, 20.0], [108.0, 20.0], [108.0, 42.0], [70.0, 42.0], [70.0, 86.0], [108.0, 86.0], [108.0, 108.0], [20.0, 108.0]]),
    ));
    out.push(make(
        "thin", 128, [240, 240, 240], [20, 20, 20],
        |x, y| (60.0..68.0).contains(&x) && (16.0..112.0).contains(&y),
        |x, y| (62.0..66.0).contains(&x) && (18.0..110.0).contains(&y),
        polygon_points(&[[60.0, 16.0], [68.0, 16.0], [68.0, 112.0], [60.0, 112.0]]),
    ));
    out
}

fn alpha_iou(alpha: &[f32], truth: &[f32]) -> f32 {
    let mut inter = 0.0f32; let mut union = 0.0f32;
    for (a, b) in alpha.iter().zip(truth.iter()) {
        let aa = if *a >= 0.5 { 1.0 } else { 0.0 };
        let bb = if *b >= 0.5 { 1.0 } else { 0.0 };
        inter += aa * bb;
        union += aa.max(bb);
    }
    inter / union.max(1.0)
}

fn chamfer(points: &[[f32; 2]], truth: &[[f32; 2]]) -> f32 {
    if points.is_empty() { return f32::MAX; }
    let mut sum = 0.0f32;
    for p in points {
        let mut best = f32::MAX;
        for q in truth {
            let d = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
            if d < best { best = d; }
        }
        sum += best;
    }
    sum / points.len() as f32
}

fn main() {
    println!("fixture       IoU     chamfer  loops  dropped  refs  pen_nodes  pen_err  dn_nodes  dn_err  corners  cn_nodes  cn_err");
    for fixture in fixtures() {
        let trimap = trimap_from_mask(&fixture.initial_mask, 128, 128, 5);
        let selection = MatteService::select(fixture.name, &fixture.image, &trimap, MatteOptions::default());
        let refined = MatteService::refine(&selection, RefineSpec { smoothness: 0.0, ..Default::default() });
        let graph = build_boundary_graph(&refined.alpha, FitPolicy::default());
        let points: Vec<[f32; 2]> = graph.all_points().into_iter().flatten().collect();
        let refs: usize = graph.loops.iter().map(|l| l.segments.len()).sum();
        let mut pen_nodes = 0;
        let mut pen_error = 0.0f32;
        let mut denoise_nodes = 0;
        let mut denoise_error = 0.0f32;
        let mut cornered_nodes = 0;
        let mut cornered_error = 0.0f32;
        let mut corner_count = 0;
        for loop_index in 0..graph.loops.len() {
            let loop_points = graph.loop_points(loop_index);
            let pen = fit_pen(&loop_points, 0.5);
            pen_nodes += pen.nodes.len();
            pen_error = pen_error.max(pen.max_error);
            let regular = denoise_boundary(&loop_points, BoundaryDenoiseOptions { sigma: 4.0, ..Default::default() });
            corner_count += regular.corners.len();
            let smooth_pen = fit_pen(&regular.points, 0.5);
            denoise_nodes += smooth_pen.nodes.len();
            let original_error = path_max_error(&smooth_pen, &loop_points);
            denoise_error = denoise_error.max(original_error);
            let mut original_corners = Vec::new();
            for corner in &regular.corners {
                let c = regular.points[*corner];
                let mut best = 0usize; let mut best_d = f32::MAX;
                for (i, p) in loop_points.iter().enumerate() {
                    let d = (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2);
                    if d < best_d { best_d = d; best = i; }
                }
                original_corners.push(best);
            }
            let cornered = fit_pen_cornered(&loop_points, &original_corners, 0.5);
            cornered_nodes += cornered.nodes.len();
            cornered_error = cornered_error.max(cornered.max_error);
        }
        println!("{:<12} {:.3}  {:.3}    {:<5}  {:<7}  {:<4}  {:<9}  {:.3}  {:<6}  {:<9}  {:.3}  {:<8}  {:.3}",
            fixture.name,
            alpha_iou(&refined.alpha.alpha, &fixture.true_alpha),
            chamfer(&points, &fixture.truth),
            graph.loops.len(),
            graph.dropped_segments,
            refs,
            pen_nodes,
            pen_error,
            denoise_nodes,
            denoise_error,
            corner_count,
            cornered_nodes,
            cornered_error,
        );
    }
}
