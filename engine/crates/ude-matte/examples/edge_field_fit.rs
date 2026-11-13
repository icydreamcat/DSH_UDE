//! Fit every contour (outer + holes) of every JSON region at high-res edge field.

use ude_matte::curve::PathFunction;
use ude_matte::pen::fit_pen;
use ude_matte::EdgeField;

fn bilinear(field: &EdgeField, x: f32, y: f32) -> f32 {
    let x = x.clamp(0.0, field.width as f32 - 1.001);
    let y = y.clamp(0.0, field.height as f32 - 1.001);
    let x0 = x.floor() as u32; let y0 = y.floor() as u32;
    let fx = x - x0 as f32; let fy = y - y0 as f32;
    let a = field.at(x0, y0); let b = field.at(x0 + 1, y0);
    let c = field.at(x0, y0 + 1); let d = field.at(x0 + 1, y0 + 1);
    (a * (1.0-fx) + b * fx) * (1.0-fy) + (c * (1.0-fx) + d * fx) * fy
}

fn fit_contour(raw: &[[f32; 2]], scale: f32, field: &EdgeField) -> Option<(PathFunction, f32)> {
    if raw.len() < 4 { return None; }
    let pts: Vec<[f32; 2]> = raw.iter().map(|p| [p[0] * scale, p[1] * scale]).collect();
    let mut response_sum = 0.0f32;
    let mut candidates: Vec<Vec<(f32, f32)>> = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        let prev = pts[(i + pts.len() - 1) % pts.len()];
        let next = pts[(i + 1) % pts.len()];
        let mut tx = next[0] - prev[0]; let mut ty = next[1] - prev[1];
        let l = (tx*tx + ty*ty).sqrt().max(1e-6); tx /= l; ty /= l;
        let (nx, ny) = (-ty, tx);
        let mut samples = Vec::new();
        let mut s = -6.0f32 * scale;
        while s <= 6.0 * scale {
            let x = pts[i][0] + nx * s; let y = pts[i][1] + ny * s;
            samples.push((s, bilinear(field, x, y)));
            s += 0.1 * scale;
        }
        let mut cand = Vec::new();
        for j in 1..samples.len().saturating_sub(1) {
            let (sv, ev) = samples[j];
            if ev >= samples[j-1].1 && ev >= samples[j+1].1 && ev > 0.08 { cand.push((sv, ev)); }
        }
        cand.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        cand.truncate(5);
        if cand.is_empty() { cand.push((0.0, bilinear(field, pts[i][0], pts[i][1]) * 0.5)); }
        candidates.push(cand);
    }
    let neg = f32::NEG_INFINITY;
    let mut dp = vec![neg; candidates[0].len()];
    let mut parent: Vec<Vec<usize>> = candidates.iter().map(|c| vec![usize::MAX; c.len()]).collect();
    for (j, (_, e)) in candidates[0].iter().enumerate() { dp[j] = *e * 4.0; }
    for i in 1..candidates.len() {
        let mut next_dp = vec![neg; candidates[i].len()];
        for (j, (sj, ej)) in candidates[i].iter().enumerate() {
            for (k, (sk, _)) in candidates[i-1].iter().enumerate() {
                if !dp[k].is_finite() { continue; }
                let cost = dp[k] + *ej * 4.0 - 1.2 * (sj - sk).powi(2) - 0.15 * sj.abs();
                if cost > next_dp[j] { next_dp[j] = cost; parent[i][j] = k; }
            }
        }
        dp = next_dp;
    }
    let mut state = dp.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).map(|(i, _)| i).unwrap_or(0);
    let mut chosen = vec![0usize; candidates.len()];
    for i in (0..candidates.len()).rev() {
        if state >= candidates[i].len() { state = 0; }
        chosen[i] = state;
        if i > 0 { state = parent[i][state]; if state == usize::MAX { state = 0; } }
    }
    let mut snapped = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        let prev = pts[(i + pts.len() - 1) % pts.len()];
        let next = pts[(i + 1) % pts.len()];
        let mut tx = next[0] - prev[0]; let mut ty = next[1] - prev[1];
        let l = (tx*tx + ty*ty).sqrt().max(1e-6); tx /= l; ty /= l;
        let (nx, ny) = (-ty, tx);
        let s = candidates[i][chosen[i]].0;
        snapped.push([pts[i][0] + nx * s, pts[i][1] + ny * s]);
        response_sum += candidates[i][chosen[i]].1;
    }
    let pen = fit_pen(&snapped, 0.5 * scale);
    if pen.nodes.len() < 2 { return None; }
    Some((PathFunction::from_pen(&pen), response_sum / pts.len() as f32))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 { eprintln!("usage: edge_field_fit <image> <scene.json> <out.svg> [sigma]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let sigma: f32 = std::env::args().nth(4).and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let field = EdgeField::from_image(&image).smoothed(sigma);
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    let scene_w = v["width"].as_f64().unwrap_or(image.width() as f64) as f32;
    let scale = image.width() as f32 / scene_w.max(1.0);
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 {} {}"><image href="{}" x="0" y="0" width="{}" height="{}"/>"#,
        image.width(), image.height(), std::path::Path::new(&args[1]).file_name().unwrap().to_string_lossy(), image.width(), image.height());
    let mut objects = 0usize; let mut contours = 0usize; let mut fitted = 0usize; let mut sum_response = 0.0f32;
    for o in v["objects"].as_array().into_iter().flatten() {
        objects += 1;
        let fill = o["fill"].as_str().unwrap_or("#00ff66");
        let mut loops: Vec<Vec<[f32;2]>> = Vec::new();
        for key in ["outer", "holes"] {
            if key == "outer" {
                if let Some(a) = o["outer"].as_array() {
                    let pts: Vec<[f32;2]> = a.iter().filter_map(|p| {
                        let a = p.as_array()?; Some([a.get(0)?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])
                    }).collect();
                    loops.push(pts);
                }
            } else if let Some(hs) = o["holes"].as_array() {
                for h in hs {
                    let pts: Vec<[f32;2]> = h.as_array().into_iter().flatten().filter_map(|p| {
                        let a = p.as_array()?; Some([a.get(0)?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])
                    }).collect();
                    loops.push(pts);
                }
            }
        }
        for raw in loops {
            contours += 1;
            if let Some((func, response)) = fit_contour(&raw, scale, &field) {
                fitted += 1; sum_response += response;
                svg.push_str("<path d=\"");
                for (i,c) in func.segments.iter().enumerate() {
                    if i==0 { svg.push_str(&format!("M{:.2},{:.2} ",c.p0[0],c.p0[1])); }
                    svg.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ",c.p1[0],c.p1[1],c.p2[0],c.p2[1],c.p3[0],c.p3[1]));
                }
                svg.push_str(&format!("Z\" fill=\"none\" stroke=\"{fill}\" stroke-width=\"1.2\" stroke-opacity=\"0.85\"/>"));
            }
        }
    }
    svg.push_str("</svg>");
    std::fs::write(&args[3], svg).unwrap();
    println!("scale={scale} objects={objects} contours={contours} fitted={fitted} mean_response={:.3}", sum_response / fitted.max(1) as f32);
}
