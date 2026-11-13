//! Apply the working local-fit-then-merge pipeline to sampled region loops.
//!
//! Sampling provides region loops (JSON outer/holes).  Each loop is fitted
//! locally, converted to PathFunction, then adjacent segments are merged.

use ude_matte::boundary_denoise::{denoise_boundary, BoundaryDenoiseOptions};
use ude_matte::curve::PathFunction;
use ude_matte::pen::{fit_pen, fit_pen_cornered, path_max_error};


fn clean_loop(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut out: Vec<[f32; 2]> = Vec::new();
    for p in points {
        if out.last().map(|q| (q[0]-p[0]).powi(2)+(q[1]-p[1]).powi(2) < 0.25).unwrap_or(false) { continue; }
        out.push(*p);
    }
    if out.len() > 2 {
        let a = out[0]; let b = *out.last().unwrap();
        if (a[0]-b[0]).abs() < 0.01 && (a[1]-b[1]).abs() < 0.01 { out.pop(); }
    }
    out
}

fn rdp_closed(points: &[[f32; 2]], eps: f32) -> Vec<[f32; 2]> {
    if points.len() <= 4 { return points.to_vec(); }
    let mut keep = vec![false; points.len()];
    keep[0] = true; keep[points.len()-1] = true;
    let mut stack = vec![(0usize, points.len()-1)];
    while let Some((a,b)) = stack.pop() {
        if b <= a+1 { continue; }
        let (p,q) = (points[a], points[b]);
        let dx=q[0]-p[0]; let dy=q[1]-p[1]; let den=(dx*dx+dy*dy).sqrt().max(1e-6);
        let mut best=0.0; let mut idx=a;
        for i in a+1..b {
            let d=((dy*points[i][0]-dx*points[i][1]+q[0]*p[1]-q[1]*p[0])/den).abs();
            if d>best { best=d; idx=i; }
        }
        if best>eps { keep[idx]=true; stack.push((a,idx)); stack.push((idx,b)); }
    }
    points.iter().enumerate().filter_map(|(i,p)| keep[i].then_some(*p)).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: sampled_function_fit <scene.json> <out.svg>"); std::process::exit(2); }
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let w = v["width"].as_u64().unwrap_or(1024) as u32;
    let h = v["height"].as_u64().unwrap_or(1024) as u32;
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="black"/>"#);
    let mut loops = 0usize; let mut before = 0usize; let mut after = 0usize; let mut max_err = 0.0f32;
    let mut fallback = 0usize; let mut skipped = 0usize;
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
        for raw_points in contours {
            let points = rdp_closed(&clean_loop(&raw_points), 0.5);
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
            let mut pen = fit_pen_cornered(&points, &corners, 0.5);
            if pen.nodes.len() < 2 { continue; }
            let mut err = path_max_error(&pen, &points);
            if err > 2.0 {
                let alt = fit_pen(&points, 0.5);
                if alt.nodes.len() >= 2 && path_max_error(&alt, &points) < err {
                    pen = alt; err = path_max_error(&pen, &points); fallback += 1;
                }
            }
            if err > 2.0 { skipped += 1; continue; }
            max_err = max_err.max(err);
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
    println!("loops={loops} segments_before={before} segments_after={after} pen_max_err={max_err:.3} fallback={fallback} skipped={skipped}");
}
