//! Magic-wand labels -> RegionGraph -> one function per shared edge -> SVG.

use std::collections::VecDeque;
use ude_matte::region_graph::{extract, face_loop_paths, faces, fit_graph_edges_equilibrium, LabelMap};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: wand_vectorize <image> <out.svg> [tol] [step]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let tol: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(24.0);
    let step: u32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(16);
    let (w, h) = image.dimensions();
    let mut labels = vec![usize::MAX; (w * h) as usize];
    let mut palette: Vec<[u8; 3]> = Vec::new();
    for y in (0..h).step_by(step as usize) {
        for x in (0..w).step_by(step as usize) {
            let idx = (y * w + x) as usize;
            if labels[idx] != usize::MAX { continue; }
            let wand = ude_matte::magic_wand::magic_wand(&image, (x, y), tol);
            let mut members = Vec::new();
            for (i, a) in wand.alpha.iter().enumerate() {
                if *a > 0.5 && labels[i] == usize::MAX { members.push(i); }
            }
            if members.is_empty() { continue; }
            let mut rs = Vec::new(); let mut gs = Vec::new(); let mut bs = Vec::new();
            for &i in &members {
                let p = image.get_pixel((i as u32) % w, (i as u32) / w);
                rs.push(p[0]); gs.push(p[1]); bs.push(p[2]);
            }
            rs.sort_unstable(); gs.sort_unstable(); bs.sort_unstable();
            let median = [rs[rs.len()/2], gs[gs.len()/2], bs[bs.len()/2]];
            let id = palette.len();
            palette.push(median);
            for &i in &members { labels[i] = id; }
        }
    }
    // Unassigned boundary/background pixels take their nearest assigned label.
    let mut queue: VecDeque<usize> = labels.iter().enumerate().filter_map(|(i, l)| (*l != usize::MAX).then_some(i)).collect();
    while let Some(i) = queue.pop_front() {
        let x = i as u32 % w; let y = i as u32 / w;
        for (dx, dy) in [(-1i32,0i32),(1,0),(0,-1),(0,1)] {
            let nx = x as i32 + dx; let ny = y as i32 + dy;
            if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 { continue; }
            let ni = (ny as u32 * w + nx as u32) as usize;
            if labels[ni] == usize::MAX { labels[ni] = labels[i]; queue.push_back(ni); }
        }
    }
    let map = LabelMap::new(w, h, labels).padded(1);
    let mut graph = extract(&map);
    fit_graph_edges_equilibrium(&mut graph, &map);
    let face_list = faces(&graph, &map);
    let missing = face_list.iter().flat_map(|f| f.contours.iter()).flat_map(|c| c.iter())
        .filter(|r| graph.segments[r.seg].function.is_none()).count();
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="black"/>"#);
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
    println!("regions={} faces={} segments={} functions={} missing={missing}", palette.len(), face_list.len(), graph.segments.len(), graph.segments.iter().filter(|s| s.function.is_some()).count());
}
