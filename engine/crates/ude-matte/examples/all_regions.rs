//! Full-image region partition experiment.
//!
//! Quantize the whole image into K colour regions, build the shared planar
//! graph, and render every face/segment.  No subject/background selection.

use image::RgbaImage;
use ude_matte::curve::PathFunction;
use ude_matte::pen::fit_pen;
use ude_matte::region_graph::{extract, faces, fit_edge_chains, merge_small_regions, Face, Graph, LabelMap, OUTSIDE};

fn quantize(image: &RgbaImage, k: usize) -> (Vec<usize>, Vec<[u8; 3]>) {
    let w = image.width() as usize;
    let h = image.height() as usize;
    let mut centers: Vec<[f32; 3]> = Vec::new();
    for i in 0..k {
        let x = (i * 37 + 11) % w;
        let y = (i * 53 + 7) % h;
        let p = image.get_pixel(x as u32, y as u32);
        centers.push([p[0] as f32, p[1] as f32, p[2] as f32]);
    }
    for _ in 0..8 {
        let mut sum = vec![[0.0f64; 3]; k];
        let mut count = vec![0u64; k];
        for y in 0..h { for x in 0..w {
            let p = image.get_pixel(x as u32, y as u32);
            let c = [p[0] as f32, p[1] as f32, p[2] as f32];
            let mut best = 0; let mut bd = f32::MAX;
            for (i, center) in centers.iter().enumerate() {
                let d = (center[0]-c[0]).powi(2)+(center[1]-c[1]).powi(2)+(center[2]-c[2]).powi(2);
                if d < bd { bd = d; best = i; }
            }
            for ch in 0..3 { sum[best][ch] += c[ch] as f64; }
            count[best] += 1;
        }}
        for i in 0..k { if count[i] > 0 { centers[i] = [(sum[i][0]/count[i] as f64) as f32, (sum[i][1]/count[i] as f64) as f32, (sum[i][2]/count[i] as f64) as f32]; } }
    }
    let mut labels = vec![0usize; w*h];
    for y in 0..h { for x in 0..w {
        let p = image.get_pixel(x as u32, y as u32);
        let mut best = 0; let mut bd = f32::MAX;
        for (i, c) in centers.iter().enumerate() {
            let d = (c[0]-p[0] as f32).powi(2)+(c[1]-p[1] as f32).powi(2)+(c[2]-p[2] as f32).powi(2);
            if d < bd { bd = d; best = i; }
        }
        labels[y*w+x] = best;
    }}
    let colors = centers.iter().map(|c| [c[0] as u8, c[1] as u8, c[2] as u8]).collect();
    (labels, colors)
}

fn face_points(graph: &Graph, face: &Face) -> Vec<Vec<[f32; 2]>> {
    let mut out = Vec::new();
    for contour in &face.contours {
        let mut points = Vec::new();
        for reference in contour {
            let segment = &graph.segments[reference.seg];
            let ordered: Vec<[f32; 2]> = if reference.forward {
                segment.points.iter().map(|(x,y)| [*x as f32, *y as f32]).collect()
            } else {
                segment.points.iter().rev().map(|(x,y)| [*x as f32, *y as f32]).collect()
            };
            for p in ordered { if points.last() != Some(&p) { points.push(p); } }
        }
        if points.len() >= 3 { out.push(points); }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: all_regions <image> <out.svg> [k] [min_area]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let k = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(10);
    let min_area = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(24);
    let (labels, colors) = quantize(&image, k);
    let mut map = LabelMap::new(image.width(), image.height(), labels);
    let merged = merge_small_regions(&mut map, min_area);
    let map = map.padded(1);
    let graph = extract(&map);
    let chains = fit_edge_chains(&graph, 0.5);
    let face_list = faces(&graph, &map);
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}"><rect width="100%" height="100%" fill="black"/>"#,
        image.width(), image.height(), image.width(), image.height());
    for face in &face_list {
        if face.region == OUTSIDE { continue; }
        let contours = face_points(&graph, face);
        if contours.is_empty() { continue; }
        let c = colors.get(face.region).copied().unwrap_or([128,128,128]);
        svg.push_str("<path fill-rule=\"evenodd\" d=\"");
        for points in &contours {
            let pen = fit_pen(points, 0.5);
            if pen.nodes.len() < 2 { continue; }
            let func = PathFunction::from_pen(&pen);
            for (si, segment) in func.segments.iter().enumerate() {
                if si == 0 {
                    svg.push_str(&format!("M{:.2},{:.2} ", segment.p0[0], segment.p0[1]));
                }
                svg.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ",
                    segment.p1[0], segment.p1[1], segment.p2[0], segment.p2[1], segment.p3[0], segment.p3[1]));
            }
            svg.push('Z');
        }
        svg.push_str(&format!("\" fill=\"#{:02x}{:02x}{:02x}\" fill-opacity=\"0.9\" stroke=\"none\"/>", c[0], c[1], c[2]));
    }
    for chain in &chains {
        let Some(function) = &chain.function else { continue; };
        if function.segments.is_empty() { continue; }
        svg.push_str("<path d=\"");
        for (i, curve) in function.segments.iter().enumerate() {
            if i == 0 { svg.push_str(&format!("M{:.2},{:.2} ", curve.p0[0], curve.p0[1])); }
            svg.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ",
                curve.p1[0], curve.p1[1], curve.p2[0], curve.p2[1], curve.p3[0], curve.p3[1]));
        }
        svg.push_str("\" fill=\"none\" stroke=\"white\" stroke-opacity=\"0.35\" stroke-width=\"0.5\"/>");
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2], svg).unwrap();
    println!("image={}x{} regions={} merged={} min_area={} segments={} chains={} faces={}", image.width(), image.height(), k, merged, min_area, graph.segments.len(), chains.len(), face_list.len());
}
