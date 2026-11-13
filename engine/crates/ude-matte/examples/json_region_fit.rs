//! Fit every coloured region object from the pixel-sampling vectorizer JSON.

use ude_matte::curve::PathFunction;
use ude_matte::pen::fit_pen;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: json_region_fit <scene.json> <out.svg> [tolerance]"); std::process::exit(2); }
    let tolerance: f32 = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let raw = std::fs::read_to_string(&args[1]).expect("json");
    let v: serde_json::Value = serde_json::from_str(&raw).expect("parse");
    let w = v["width"].as_u64().unwrap_or(1024) as u32;
    let h = v["height"].as_u64().unwrap_or(1024) as u32;
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><rect width="100%" height="100%" fill="black"/>"#);
    let mut objects = 0usize; let mut fitted = 0usize; let mut segments = 0usize;
    for o in v["objects"].as_array().into_iter().flatten() {
        objects += 1;
        let fill = o["fill"].as_str().unwrap_or("#888888");
        let pts: Vec<[f32;2]> = o["outer"].as_array().into_iter().flatten().filter_map(|p| {
            let a = p.as_array()?; Some([a.get(0)?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])
        }).collect();
        if pts.len() < 4 { continue; }
        let pen = fit_pen(&pts, tolerance);
        if pen.nodes.len() < 2 { continue; }
        let func = PathFunction::from_pen(&pen);
        fitted += 1; segments += func.segments.len();
        svg.push_str(&format!("<path d=\""));
        for (i,c) in func.segments.iter().enumerate() {
            if i == 0 { svg.push_str(&format!("M{:.2},{:.2} ", c.p0[0], c.p0[1])); }
            svg.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ", c.p1[0],c.p1[1],c.p2[0],c.p2[1],c.p3[0],c.p3[1]));
        }
        svg.push_str(&format!("Z\" fill=\"{fill}\" fill-opacity=\"0.92\" stroke=\"#111\" stroke-width=\"0.4\"/>"));
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2], svg).unwrap();
    println!("objects={objects} fitted={fitted} segments={segments}");
}
