//! Render shared region graph so the topology is inspectable, not just counted.

use ude_matte::region_graph::{extract, faces, Face, Graph, LabelMap};

const W: u32 = 128;

fn face_points(graph: &Graph, face: &Face) -> Vec<Vec<[f32; 2]>> {
    let mut out = Vec::new();
    for contour in &face.contours {
        let mut points: Vec<[f32; 2]> = Vec::new();
        for reference in contour {
            let segment = &graph.segments[reference.seg];
            let ordered: Vec<[f32; 2]> = if reference.forward {
                segment.points.iter().map(|(x, y)| [*x as f32, *y as f32]).collect()
            } else {
                segment.points.iter().rev().map(|(x, y)| [*x as f32, *y as f32]).collect()
            };
            for p in ordered {
                if points.last() != Some(&p) { points.push(p); }
            }
        }
        if points.len() >= 3 { out.push(points); }
    }
    out
}

fn color(region: usize) -> &'static str {
    const COLORS: [&str; 8] = ["#e05a47", "#4a90d9", "#62b36b", "#d6a33a", "#9b6bc4", "#3fb5b0", "#d46aa0", "#7c8794"];
    COLORS[region % COLORS.len()]
}

fn render(name: &str, labels: Vec<usize>) {
    let map = LabelMap::new(W, W, labels).padded(1);
    let graph = extract(&map);
    let face_list = faces(&graph, &map);
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 128 128"><rect width="128" height="128" fill="black"/>"#);
    for face in &face_list {
        let contours = face_points(&graph, face);
        if contours.is_empty() { continue; }
        svg.push_str("<path fill-rule=\"evenodd\" d=\"");
        for points in &contours {
            svg.push('M');
            for (i, p) in points.iter().enumerate() {
                if i > 0 { svg.push('L'); }
                svg.push_str(&format!("{:.2},{:.2} ", p[0], p[1]));
            }
            svg.push('Z');
        }
        svg.push_str(&format!("\" fill=\"{}\" fill-opacity=\"0.85\" stroke=\"none\"/>", color(face.region)));
    }
    for segment in &graph.segments {
        if segment.points.len() < 2 { continue; }
        svg.push_str("<path d=\"M");
        for (i, (x, y)) in segment.points.iter().enumerate() {
            if i > 0 { svg.push('L'); }
            svg.push_str(&format!("{x},{y} "));
        }
        svg.push_str("\" fill=\"none\" stroke=\"#fff\" stroke-width=\"0.35\" stroke-opacity=\"0.8\"/>");
    }
    svg.push_str("</svg>");
    std::fs::write(format!("shared-{name}.svg"), svg).unwrap();
    println!("{name}: {} segments, {} faces", graph.segments.len(), face_list.len());
}

fn main() {
    let mut checker = vec![0usize; (W * W) as usize];
    for y in 0..W { for x in 0..W { checker[(y*W+x) as usize] = (((x/16)+(y/16))%2) as usize; } }
    render("checker", checker);

    let mut rings = vec![0usize; (W * W) as usize];
    for y in 0..W { for x in 0..W {
        let d = ((x as f32-64.0).powi(2)+(y as f32-64.0).powi(2)).sqrt();
        rings[(y*W+x) as usize] = ((d/12.0).floor() as usize) % 4;
    }}
    render("rings", rings);

    let mut blocks = vec![0usize; (W * W) as usize];
    for y in 0..W { for x in 0..W { blocks[(y*W+x) as usize] = ((x>=64) as usize) + ((y>=64) as usize)*2; } }
    render("blocks", blocks);

    let mut thin = vec![0usize; (W * W) as usize];
    for y in 0..W { for x in 0..W { thin[(y*W+x) as usize] = if x>=62 && x<64 {1} else {0}; } }
    render("thin_gap", thin);
}
