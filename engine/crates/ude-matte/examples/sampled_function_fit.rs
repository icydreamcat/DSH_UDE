//! Apply the working local-fit-then-merge pipeline to sampled region loops.
//!
//! Sampling provides region loops (JSON outer/holes).  Each loop is fitted
//! locally, converted to PathFunction, then adjacent segments are merged.

use ude_matte::boundary_denoise::{denoise_boundary, BoundaryDenoiseOptions};
use ude_matte::curve::PathFunction;
use ude_matte::pen::{fit_pen_cornered, path_max_error};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: sampled_function_fit <scene.json> <out.svg>"); std::process::exit(2); }
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let w = v["width"].as_u64().unwrap_or(1024) as u32;
    let h = v["height"].as_u64().unwrap_or(1024) as u32;
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="black"/>"#);
    let mut loops = 0usize; let mut before = 0usize; let mut after = 0usize; let mut max_err = 0.0f32;
    for o in v["objects"].as_array().into_iter().flatten() {
        let fill = o["fill"].as_str().unwrap_or("#888888");
        let mut d = String::new();
        let mut contours: Vec<Vec<[f32; 2]>> = Vec::new();
        if let Some(a) = o["outer"].as_array() {
            let pts: Vec<[f32; 2]> = a.iter().filter_map(|p| {
                let a = p.as_array()?; Some([a.get(0)?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])
            }).collect();
            contours.push(pts);
        }
        if let Some(hs) = o["holes"].as_array() {
            for h in hs {
                let pts: Vec<[f32; 2]> = h.as_array().into_iter().flatten().filter_map(|p| {
                    let a = p.as_array()?; Some([a.get(0)?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])
                }).collect();
                contours.push(pts);
            }
        }
        for points in contours {
            if points.len() < 4 { continue; }
            loops += 1;
            let regular = denoise_boundary(&points, BoundaryDenoiseOptions { sigma: 4.0, ..Default::default() });
            let mut corners = Vec::new();
            for corner in &regular.corners {
                let c = regular.points[*corner];
                let mut best = 0usize; let mut bd = f32::MAX;
                for (i, p) in points.iter().enumerate() {
                    let dd = (p[0]-c[0]).powi(2) + (p[1]-c[1]).powi(2);
                    if dd < bd { bd = dd; best = i; }
                }
                corners.push(best);
            }
            let pen = fit_pen_cornered(&points, &corners, 0.5);
            if pen.nodes.len() < 2 { continue; }
            max_err = max_err.max(path_max_error(&pen, &points));
            let function = PathFunction::from_pen(&pen);
            let merged = function.merge_adjacent(0.5);
            before += function.segments.len();
            after += merged.segments.len();
            if merged.segments.is_empty() { continue; }
            d.push_str(&format!("M{:.3},{:.3} ", merged.segments[0].p0[0], merged.segments[0].p0[1]));
            for s in &merged.segments {
                d.push_str(&format!("C{:.3},{:.3} {:.3},{:.3} {:.3},{:.3} ", s.p1[0], s.p1[1], s.p2[0], s.p2[1], s.p3[0], s.p3[1]));
            }
            d.push('Z');
        }
        if !d.is_empty() {
            svg.push_str(&format!("<path d=\"{d}\" fill=\"{fill}\" fill-opacity=\"0.92\" stroke=\"#111\" stroke-width=\"0.4\"/>" ));
        }
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2], svg).unwrap();
    println!("loops={loops} segments_before={before} segments_after={after} pen_max_err={max_err:.3}");
}
