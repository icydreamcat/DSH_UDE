//! Shared-edge region graph validation.
//!
//! Labels -> planar graph -> maximal shared segments -> faces.  Each interior
//! segment must have two sides and be referenced by faces; no per-region
//! duplicate tracing.

use std::collections::HashMap;
use ude_matte::region_graph::{extract, faces, LabelMap, OUTSIDE};

const W: u32 = 128;

fn validate(name: &str, labels: Vec<usize>) {
    let map = LabelMap::new(W, W, labels).padded(1);
    let graph = extract(&map);
    let face_list = faces(&graph, &map);
    let mut refs: HashMap<usize, usize> = HashMap::new();
    for face in &face_list {
        for contour in &face.contours {
            for reference in contour { *refs.entry(reference.seg).or_default() += 1; }
        }
    }
    let shared = graph.segments.iter().filter(|s| s.left != OUTSIDE && s.right != OUTSIDE).count();
    let duplicated = graph.segments.iter().enumerate().filter(|(i, _)| refs.get(i).copied().unwrap_or(0) > 2).count();
    println!("{name:<10} segments={:<5} faces={:<4} shared={:<5} over_referenced={duplicated}", graph.segments.len(), face_list.len(), shared);
}

fn main() {
    let mut checker = vec![0usize; (W * W) as usize];
    for y in 0..W { for x in 0..W { checker[(y*W+x) as usize] = (((x/16)+(y/16))%2) as usize; } }
    validate("checker", checker);

    let mut rings = vec![0usize; (W * W) as usize];
    for y in 0..W { for x in 0..W {
        let d = ((x as f32-64.0).powi(2)+(y as f32-64.0).powi(2)).sqrt();
        rings[(y*W+x) as usize] = ((d/12.0).floor() as usize) % 4;
    }}
    validate("rings", rings);

    let mut blocks = vec![0usize; (W * W) as usize];
    for y in 0..W { for x in 0..W { blocks[(y*W+x) as usize] = ((x>=64) as usize) + ((y>=64) as usize)*2; } }
    validate("blocks", blocks);

    let mut thin = vec![0usize; (W * W) as usize];
    for y in 0..W { for x in 0..W { thin[(y*W+x) as usize] = if x>=62 && x<64 {1} else {0}; } }
    validate("thin_gap", thin);
}
