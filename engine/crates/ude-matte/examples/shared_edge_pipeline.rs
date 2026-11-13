//! Structural connection layer: clean sampled raster -> shared RegionGraph ->
//! one function per shared edge -> faces reference edges only.

use std::collections::HashMap;
use ude_matte::region_graph::{extract, face_loop_paths, faces, fit_graph_edges_two_sided, LabelMap};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: shared_edge_pipeline <clean.png> <out.svg> [palette]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let max_colors: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(256);
    let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
    for p in image.pixels() { *counts.entry([p[0], p[1], p[2]]).or_default() += 1; }
    let mut palette: Vec<[u8; 3]> = counts.keys().copied().collect();
    palette.sort_by_key(|c| std::cmp::Reverse(counts[c]));
    palette.truncate(max_colors.max(2));
    let (w, h) = image.dimensions();
    let mut labels = vec![0usize; (w * h) as usize];
    for (i, p) in image.pixels().enumerate() {
        let c = [p[0], p[1], p[2]];
        let mut best = 0usize; let mut bd = u32::MAX;
        for (j, q) in palette.iter().enumerate() {
            let d = (c[0] as i32 - q[0] as i32).pow(2) as u32
                + (c[1] as i32 - q[1] as i32).pow(2) as u32
                + (c[2] as i32 - q[2] as i32).pow(2) as u32;
            if d < bd { bd = d; best = j; }
        }
        labels[i] = best;
    }
    let map = LabelMap::new(w, h, labels).padded(1);
    let mut graph = extract(&map);
    fit_graph_edges_two_sided(&mut graph, &map);
    let face_list = faces(&graph, &map);
    let mut missing = 0usize;
    for face in &face_list {
        for contour in &face.contours {
            for r in contour {
                if graph.segments[r.seg].function.is_none() { missing += 1; }
            }
        }
    }
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="black"/>"#);
    for face in &face_list {
        if face.region >= palette.len() { continue; }
        let c = palette[face.region];
        let mut d = String::new();
        for function in face_loop_paths(&graph, face) {
            for (i, s) in function.segments.iter().enumerate() {
                if i == 0 { d.push_str(&format!("M{:.2},{:.2} ", s.p0[0], s.p0[1])); }
                d.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ", s.p1[0], s.p1[1], s.p2[0], s.p2[1], s.p3[0], s.p3[1]));
            }
            d.push('Z');
        }
        if !d.is_empty() {
            svg.push_str(&format!("<path d=\"{d}\" fill=\"#{:02x}{:02x}{:02x}\" fill-opacity=\"0.9\" stroke=\"none\"/>", c[0], c[1], c[2]));
        }
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2], svg).unwrap();
    println!("palette={} faces={} segments={} edge_functions={} missing_refs={}",
        palette.len(), face_list.len(), graph.segments.len(),
        graph.segments.iter().filter(|s| s.function.is_some()).count(), missing);
}
