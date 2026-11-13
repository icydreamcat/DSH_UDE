//! Visual check for function-level face merge across one shared edge.

use ude_matte::region_graph::{extract, face_loop_paths, faces, fit_graph_edges, merge_faces_across_edge, LabelMap};

const W: u32 = 32;

fn render(faces_list: &[ude_matte::region_graph::Face], graph: &ude_matte::region_graph::Graph, colors: &[[u8;3]], path: &str) {
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 {W} {W}"><rect width="100%" height="100%" fill="black"/>"#);
    for face in faces_list {
        let c = face.color.unwrap_or_else(|| colors.get(face.region % colors.len()).copied().unwrap_or([200,200,200]));
        let mut d = String::new();
        for function in face_loop_paths(graph, face) {
            for (i, s) in function.segments.iter().enumerate() {
                if i == 0 { d.push_str(&format!("M{:.2},{:.2} ", s.p0[0], s.p0[1])); }
                d.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ", s.p1[0], s.p1[1], s.p2[0], s.p2[1], s.p3[0], s.p3[1]));
            }
            d.push('Z');
        }
        if !d.is_empty() {
            svg.push_str(&format!("<path d=\"{d}\" fill=\"#{:02x}{:02x}{:02x}\" stroke=\"white\" stroke-width=\"0.4\"/>", c[0], c[1], c[2]));
        }
    }
    svg.push_str("</svg>");
    std::fs::write(path, svg).unwrap();
}

fn main() {
    let mut labels = vec![0usize; (W*W) as usize];
    for y in 0..W { for x in 0..W { labels[(y*W+x) as usize] = if x < W/2 {0} else {1}; } }
    let map = LabelMap::new(W, W, labels).padded(1);
    let mut graph = extract(&map);
    fit_graph_edges(&mut graph, 0.5);
    let mut face_list = faces(&graph, &map);
    let colors = [[220,70,60],[60,120,220],[80,190,120]];
    render(&face_list, &graph, &colors, "face-merge-before.svg");
    let shared = graph.segments.iter().position(|s| s.left != usize::MAX && s.right != usize::MAX).expect("shared");
    let ok = merge_faces_across_edge(&mut face_list, &graph, shared, &colors, 500.0);
    render(&face_list, &graph, &colors, "face-merge-after.svg");
    println!("shared={shared} merged={ok} faces={}", face_list.len());
}
