//! Edge-field refit of one region interface.
//!
//! The region polygon is only used to locate the interface and its normal.
//! The actual fit samples the continuous EdgeField of the original image
//! inside a narrow normal band, then fits one closed cubic path.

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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 { eprintln!("usage: edge_field_fit <image> <scene.json> <out.svg>"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let sigma: f32 = std::env::args().nth(4).and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let field = EdgeField::from_image(&image).smoothed(sigma);
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    let scene_w = v["width"].as_f64().unwrap_or(image.width() as f64) as f32;
    let scale = image.width() as f32 / scene_w.max(1.0);
    let obj = v["objects"].as_array().unwrap().iter()
        .filter(|o| o["object_id"] != "region-0000")
        .max_by(|a, b| a["area"].as_f64().unwrap_or(0.0).partial_cmp(&b["area"].as_f64().unwrap_or(0.0)).unwrap())
        .expect("object");
    let pts: Vec<[f32;2]> = obj["outer"].as_array().unwrap().iter().map(|p| {
        let a = p.as_array().unwrap();
        [a[0].as_f64().unwrap() as f32 * scale, a[1].as_f64().unwrap() as f32 * scale]
    }).collect();
    let mut snapped = Vec::with_capacity(pts.len());
    let mut response_sum = 0.0f32;
    for i in 0..pts.len() {
        let prev = pts[(i + pts.len() - 1) % pts.len()];
        let next = pts[(i + 1) % pts.len()];
        let mut tx = next[0] - prev[0]; let mut ty = next[1] - prev[1];
        let l = (tx*tx + ty*ty).sqrt().max(1e-6); tx /= l; ty /= l;
        let (nx, ny) = (-ty, tx);
        let mut best_s = 0.0f32; let mut best_v = -1.0f32;
        let mut s = -2.0f32 * scale;
        while s <= 2.0 * scale {
            let x = pts[i][0] + nx * s; let y = pts[i][1] + ny * s;
            let e = bilinear(&field, x, y);
            if e > best_v { best_v = e; best_s = s; }
            s += 0.1 * scale;
        }
        response_sum += best_v;
        snapped.push([pts[i][0] + nx * best_s, pts[i][1] + ny * best_s]);
    }
    let pen = fit_pen(&snapped, 0.5 * scale);
    let func = PathFunction::from_pen(&pen);
    let mut minx = f32::MAX; let mut miny = f32::MAX; let mut maxx = 0.0f32; let mut maxy = 0.0f32;
    for p in &pts { minx = minx.min(p[0]); miny = miny.min(p[1]); maxx = maxx.max(p[0]); maxy = maxy.max(p[1]); }
    let pad = 30.0 * scale;
    let (x0, y0, w, h) = (minx-pad, miny-pad, maxx-minx+pad*2.0, maxy-miny+pad*2.0);
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="{x0} {y0} {w} {h}"><image href="{}" x="0" y="0" width="{}" height="{}"/>"#,
        std::path::Path::new(&args[1]).file_name().unwrap().to_string_lossy(), image.width(), image.height());
    svg.push_str("<path d=\"M");
    for (i,p) in pts.iter().enumerate() { if i>0 { svg.push('L'); } svg.push_str(&format!("{:.2},{:.2} ",p[0],p[1])); }
    svg.push_str("Z\" fill=\"none\" stroke=\"#ff3355\" stroke-width=\"1.5\"/>");
    svg.push_str("<path d=\"");
    for (i,c) in func.segments.iter().enumerate() {
        if i==0 { svg.push_str(&format!("M{:.2},{:.2} ",c.p0[0],c.p0[1])); }
        svg.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ",c.p1[0],c.p1[1],c.p2[0],c.p2[1],c.p3[0],c.p3[1]));
    }
    svg.push_str("Z\" fill=\"none\" stroke=\"#00ff66\" stroke-width=\"1.2\"/>");
    svg.push_str("</svg>");
    std::fs::write(&args[3], svg).unwrap();
    println!("object={} scale={} points={} nodes={} segments={} mean_response={:.3}",
        obj["object_id"].as_str().unwrap_or("?"), scale, pts.len(), pen.nodes.len(), func.segments.len(), response_sum / pts.len() as f32);
}
