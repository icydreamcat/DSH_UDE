//! Colour-class vectorization: one global class per sampled colour.
//!
//! No seed/tolerance decides region identity; identical sampled colours are the
//! same class across the whole image.  Boundaries are class-mask edges.

use std::collections::HashMap;
use ude_matte::region_graph::{extract, face_loop_paths, faces, fit_graph_edges, LabelMap};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: color_class_vectorize <clean.png> <out.svg>"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let (w, h) = image.dimensions();
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut index: HashMap<[u8; 3], usize> = HashMap::new();
    let mut labels = vec![0usize; (w * h) as usize];
    for (i, p) in image.pixels().enumerate() {
        let c = [p[0], p[1], p[2]];
        let id = *index.entry(c).or_insert_with(|| { palette.push(c); palette.len() - 1 });
        labels[i] = id;
    }
    let map = LabelMap::new(w, h, labels).padded(1);
    let mut graph = extract(&map);
    fit_graph_edges(&mut graph, 0.5);
    let face_list = faces(&graph, &map);
    let missing = face_list.iter().flat_map(|f| f.contours.iter()).flat_map(|c| c.iter())
        .filter(|r| graph.segments[r.seg].function.is_none()).count();
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="black"/>"##);
    for face in &face_list {
        let c = palette.get(face.region).copied().unwrap_or([0,0,0]);
        let mut d = String::new();
        for function in face_loop_paths(&graph, face) {
            for (i, s) in function.segments.iter().enumerate() {
                if i == 0 { d.push_str(&format!("M{:.2},{:.2} ", s.p0[0], s.p0[1])); }
                d.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ", s.p1[0], s.p1[1], s.p2[0], s.p2[1], s.p3[0], s.p3[1]));
            }
            d.push('Z');
        }
        if !d.is_empty() {
            svg.push_str(&format!("<path d=\"{d}\" fill=\"#{:02x}{:02x}{:02x}\" stroke=\"none\"/>", c[0], c[1], c[2]));
        }
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2], svg).unwrap();
    println!("colors={} faces={} segments={} functions={} missing={missing}", palette.len(), face_list.len(), graph.segments.len(), graph.segments.iter().filter(|s| s.function.is_some()).count());
}
