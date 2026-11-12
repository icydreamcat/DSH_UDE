//! Multi-region partition validation.
//!
//! Full-image partition is the real target: every region boundary must be
//! accurate, not just one outer silhouette.  This harness builds several label
//! maps, extracts each region independently, and reports per-region boundary
//! error, loop count and dropped fragments against the true pixel boundary.

use ude_matte::boundary::build_boundary_graph;
use ude_matte::{AlphaPlane, FitPolicy};

const W: usize = 128;

fn alpha_for(labels: &[u32], region: u32) -> AlphaPlane {
    let alpha = labels.iter().map(|l| if *l == region { 1.0 } else { 0.0 }).collect();
    AlphaPlane { width: W as u32, height: W as u32, alpha, confidence: vec![1.0; W * W] }
}

fn true_boundary(labels: &[u32]) -> Vec<[f32; 2]> {
    let mut points = Vec::new();
    for y in 0..W {
        for x in 0..W {
            let l = labels[y * W + x];
            if x + 1 < W && labels[y * W + x + 1] != l { points.push([x as f32 + 1.0, y as f32 + 0.5]); }
            if y + 1 < W && labels[(y + 1) * W + x] != l { points.push([x as f32 + 0.5, y as f32 + 1.0]); }
        }
    }
    points
}

fn nearest(points: &[[f32; 2]], target: &[[f32; 2]]) -> (f32, f32) {
    let mut sum = 0.0f32; let mut worst = 0.0f32;
    for p in points {
        let mut best = f32::MAX;
        for q in target {
            let d = ((p[0]-q[0]).powi(2) + (p[1]-q[1]).powi(2)).sqrt();
            if d < best { best = d; }
        }
        sum += best; worst = worst.max(best);
    }
    (sum / points.len().max(1) as f32, worst)
}

fn run(name: &str, labels: &[u32], regions: u32) {
    let true_edges = true_boundary(labels);
    let mut worst_mean = 0.0f32;
    let mut worst_max = 0.0f32;
    let mut total_dropped = 0usize;
    let mut total_loops = 0usize;
    for region in 0..regions {
        let alpha = alpha_for(labels, region);
        let graph = build_boundary_graph(&alpha, FitPolicy::default());
        let points: Vec<[f32; 2]> = graph.all_points().into_iter().flatten().collect();
        if points.is_empty() { continue; }
        let (mean, max) = nearest(&points, &true_edges);
        worst_mean = worst_mean.max(mean);
        worst_max = worst_max.max(max);
        total_dropped += graph.dropped_segments;
        total_loops += graph.loops.len();
    }
    println!("{name:<12} regions={regions:<3} loops={total_loops:<5} dropped={total_dropped:<6} worst_mean={worst_mean:.3} worst_max={worst_max:.3}");
}

fn main() {
    // Checkerboard: many small regions, every edge is internal.
    let mut checker = vec![0u32; W * W];
    for y in 0..W { for x in 0..W { checker[y*W+x] = if ((x/16)+(y/16))%2==0 {0} else {1}; } }
    run("checker", &checker, 2);

    // Concentric rings: nested holes and many loop directions.
    let mut rings = vec![0u32; W * W];
    for y in 0..W { for x in 0..W {
        let d = ((x as f32-64.0).powi(2)+(y as f32-64.0).powi(2)).sqrt();
        rings[y*W+x] = (d/12.0).floor() as u32 % 4;
    }}
    run("rings", &rings, 4);

    // Four quadrants: large regions, straight shared edges.
    let mut blocks = vec![0u32; W * W];
    for y in 0..W { for x in 0..W { blocks[y*W+x] = ((x>=64) as u32) + ((y>=64) as u32)*2; } }
    run("blocks", &blocks, 4);

    // Thin gap: a 2px background slit inside one foreground region.
    let mut thin = vec![0u32; W * W];
    for y in 0..W { for x in 0..W { thin[y*W+x] = if x>=62 && x<64 {1} else {0}; } }
    run("thin_gap", &thin, 2);
}
