//! Stage 2: fit cubic functions from regions.json only.
//! This file does not import or call magic_wand.

use ude_matte::curve::PathFunction;
use ude_matte::pen::fit_pen;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: fit_artifact <regions.json> <out.svg>"); std::process::exit(2); }
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let w = v["width"].as_u64().unwrap_or(4096);
    let h = v["height"].as_u64().unwrap_or(4096);
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="black"/>"##);
    let mut loops_total = 0usize; let mut segs_total = 0usize;
    for region in v["regions"].as_array().into_iter().flatten() {
        let c = region["color"].as_array().unwrap();
        let color = [c[0].as_u64().unwrap_or(0) as u8, c[1].as_u64().unwrap_or(0) as u8, c[2].as_u64().unwrap_or(0) as u8];
        let mut d = String::new();
        for lp in region["loops"].as_array().into_iter().flatten() {
            let pts: Vec<[f32;2]> = lp.as_array().into_iter().flatten().filter_map(|p| {
                let a = p.as_array()?; Some([a.get(0)?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])
            }).collect();
            if pts.len() < 4 { continue; }
            let pen = fit_pen(&pts, 0.5);
            if pen.nodes.len() < 2 { continue; }
            let path = PathFunction::from_pen(&pen).merge_adjacent(0.4);
            if path.segments.is_empty() { continue; }
            loops_total += 1; segs_total += path.segments.len();
            d.push_str(&format!("M{:.2},{:.2} ", path.segments[0].p0[0], path.segments[0].p0[1]));
            for s in &path.segments {
                d.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ", s.p1[0],s.p1[1],s.p2[0],s.p2[1],s.p3[0],s.p3[1]));
            }
            d.push('Z');
        }
        if !d.is_empty() {
            svg.push_str(&format!("<path d=\"{d}\" fill=\"#{:02x}{:02x}{:02x}\" fill-rule=\"evenodd\" stroke=\"none\"/>", color[0],color[1],color[2]));
        }
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2], svg).unwrap();
    println!("loops={loops_total} segments={segs_total}");
}
