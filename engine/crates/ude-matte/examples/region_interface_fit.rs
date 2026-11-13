//! Region-interface fitting on the clean pixel-sampled bitmap.
//!
//! Process: clean raster -> per-colour labels -> shared region graph ->
//! fit each shared interface once -> render every coloured face.
//! This deliberately does NOT run the global all_regions k-means again.

use std::collections::HashMap;
use ude_matte::region_graph::{extract, face_loop_paths, faces, fit_graph_edges, LabelMap};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: region_interface_fit <clean.png> <out.svg>"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let w = image.width(); let h = image.height();
    let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
    for p in image.pixels() {
        let key = [p[0], p[1], p[2]];
        *counts.entry(key).or_default() += 1;
    }
    let mut palette: Vec<[u8; 3]> = counts.keys().copied().collect();
    palette.sort_by_key(|c| std::cmp::Reverse(counts[c]));
    palette.truncate(16);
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
    fit_graph_edges(&mut graph, 0.5);
    let face_list = faces(&graph, &map);
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><rect width="100%" height="100%" fill="black"/>"#);
    for face in &face_list {
        if face.region >= palette.len() { continue; }
        let c = palette[face.region];
        let mut d = String::new();
        for function in face_loop_paths(&graph, face) {
            for (i, curve) in function.segments.iter().enumerate() {
                if i == 0 { d.push_str(&format!("M{:.2},{:.2} ", curve.p0[0], curve.p0[1])); }
                d.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ",
                    curve.p1[0], curve.p1[1], curve.p2[0], curve.p2[1], curve.p3[0], curve.p3[1]));
            }
            d.push('Z');
        }
        if !d.is_empty() {
            svg.push_str(&format!("<path fill-rule=\"evenodd\" d=\"{d}\" fill=\"#{:02x}{:02x}{:02x}\" stroke=\"none\"/>", c[0], c[1], c[2]));
        }
    }
    for segment in &graph.segments {
        if let Some(function) = &segment.function {
            if function.segments.is_empty() { continue; }
            svg.push_str("<path d=\"");
            for (i, curve) in function.segments.iter().enumerate() {
                if i == 0 { svg.push_str(&format!("M{:.2},{:.2} ", curve.p0[0], curve.p0[1])); }
                svg.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ",
                    curve.p1[0], curve.p1[1], curve.p2[0], curve.p2[1], curve.p3[0], curve.p3[1]));
            }
            svg.push_str("\" fill=\"none\" stroke=\"white\" stroke-opacity=\"0.25\" stroke-width=\"0.4\"/>");
        }
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2], svg).unwrap();
    println!("palette={} faces={} segments={} shared={}", palette.len(), face_list.len(), graph.segments.len(), graph.segments.iter().filter(|s| s.left != usize::MAX && s.right != usize::MAX).count());
}
