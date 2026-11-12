//! Controlled FaceLoop assembly test on simple partitions.
//!
//! No k-means, no subject selection: blocks and rings only.  If these do not
//! render correctly, the bug is in loop orientation/holes, not the full image.

use ude_matte::region_graph::{extract, face_loop_paths, faces, fit_graph_edges, Face, Graph, LabelMap};

const W: u32 = 128;

fn face_area(graph: &Graph, face: &Face) -> f32 {
    let mut area = 0.0f32;
    for contour in &face.contours {
        let mut pts = Vec::new();
        for reference in contour {
            let s = &graph.segments[reference.seg];
            let iter: Vec<(i32,i32)> = if reference.forward { s.points.clone() } else { s.points.iter().rev().copied().collect() };
            for p in iter { if pts.last() != Some(&p) { pts.push(p); } }
        }
        for i in 0..pts.len() {
            let a = pts[i]; let b = pts[(i+1)%pts.len()];
            area += a.0 as f32 * b.1 as f32 - b.0 as f32 * a.1 as f32;
        }
    }
    area.abs() * 0.5
}

fn palette(region: usize) -> &'static str {
    const C: [&str; 8] = ["#e05a47", "#4a90d9", "#62b36b", "#d6a33a", "#9b6bc4", "#3fb5b0", "#d46aa0", "#7c8794"];
    C[region % C.len()]
}

fn render(name: &str, labels: Vec<usize>) {
    let map = LabelMap::new(W, W, labels).padded(1);
    let mut graph = extract(&map);
    fit_graph_edges(&mut graph, 0.5);
    let mut face_list = faces(&graph, &map);
    face_list.sort_by(|a, b| face_area(&graph, b).partial_cmp(&face_area(&graph, a)).unwrap_or(std::cmp::Ordering::Equal));
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 {W} {W}"><rect width="100%" height="100%" fill="white"/>"#);
    for face in &face_list {
        let loops = face.loops(&graph);
        println!("{name} region={} area={:.1} loops={} closed={} edges={:?}",
            face.region, face_area(&graph, face), loops.len(),
            loops.iter().filter(|l| l.closed).count(),
            loops.iter().map(|l| l.edges.len()).collect::<Vec<_>>());
        let paths = face_loop_paths(&graph, face);
        if paths.is_empty() { continue; }
        let mut d = String::new();
        for function in &paths {
            for (i, c) in function.segments.iter().enumerate() {
                if i == 0 { d.push_str(&format!("M{:.2},{:.2} ", c.p0[0], c.p0[1])); }
                d.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ", c.p1[0], c.p1[1], c.p2[0], c.p2[1], c.p3[0], c.p3[1]));
            }
            d.push('Z');
        }
        if d.is_empty() { continue; }
        svg.push_str(&format!("<path fill-rule=\"evenodd\" d=\"{d}\" fill=\"{}\" fill-opacity=\"0.85\" stroke=\"#222\" stroke-width=\"0.2\"/>", palette(face.region)));
    }
    svg.push_str("</svg>");
    std::fs::write(format!("face-loop-{name}.svg"), svg).unwrap();
    println!("{name}: {} faces, {} loops", face_list.len(), face_list.iter().map(|f| face_loop_paths(&graph, f).len()).sum::<usize>());
}

fn main() {
    let mut blocks = vec![0usize; (W*W) as usize];
    for y in 0..W { for x in 0..W { blocks[(y*W+x) as usize] = ((x>=64) as usize) + ((y>=64) as usize)*2; } }
    render("blocks", blocks);

    let mut rings = vec![0usize; (W*W) as usize];
    for y in 0..W { for x in 0..W {
        let d = ((x as f32-64.0).powi(2)+(y as f32-64.0).powi(2)).sqrt();
        rings[(y*W+x) as usize] = ((d/12.0).floor() as usize) % 4;
    }}
    render("rings", rings);
}
