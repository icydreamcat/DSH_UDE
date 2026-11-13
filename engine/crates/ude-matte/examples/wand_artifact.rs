//! Stage 1 of the fixed workflow: magic-wand boundaries -> regions.json.
//! No function fitting here.

use ude_matte::contour::{chain_segments, iso_segments};
use ude_matte::AlphaPlane;

struct Region {
    color: [u8; 3],
    loops: Vec<Vec<[f32; 2]>>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: wand_artifact <sampled.png> <regions.json> [tol]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let tol: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(24.0);
    let (w, h) = image.dimensions();
    let mut assigned = vec![false; (w * h) as usize];
    let mut regions = Vec::new();
    for idx in 0..(w * h) as usize {
        if assigned[idx] { continue; }
        let x = idx as u32 % w; let y = idx as u32 / w;
        let wand = ude_matte::magic_wand::magic_wand(&image, (x, y), tol);
        let mut members = Vec::new();
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
        for (i, a) in wand.alpha.iter().enumerate() {
            if *a > 0.5 {
                members.push(i);
                let px = i as u32 % w; let py = i as u32 / w;
                x0 = x0.min(px); y0 = y0.min(py); x1 = x1.max(px); y1 = y1.max(py);
            }
        }
        if members.is_empty() { assigned[idx] = true; continue; }
        for &i in &members { assigned[i] = true; }
        let mut rs = Vec::new(); let mut gs = Vec::new(); let mut bs = Vec::new();
        for &i in &members {
            let p = image.get_pixel((i as u32) % w, (i as u32) / w);
            rs.push(p[0]); gs.push(p[1]); bs.push(p[2]);
        }
        rs.sort_unstable(); gs.sort_unstable(); bs.sort_unstable();
        let margin = 2u32;
        let lx0 = x0.saturating_sub(margin); let ly0 = y0.saturating_sub(margin);
        let lx1 = (x1 + margin).min(w - 1); let ly1 = (y1 + margin).min(h - 1);
        let lw = lx1 - lx0 + 1; let lh = ly1 - ly0 + 1;
        let mut alpha = vec![0.0f32; (lw * lh) as usize];
        for yy in 0..lh { for xx in 0..lw {
            alpha[(yy * lw + xx) as usize] = wand.alpha[((ly0 + yy) * w + lx0 + xx) as usize];
        }}
        let plane = AlphaPlane { width: lw, height: lh, alpha, confidence: vec![1.0; (lw * lh) as usize] };
        let loops: Vec<Vec<[f32;2]>> = chain_segments(&iso_segments(&plane, 0.5)).into_iter()
            .map(|pts| pts.into_iter().map(|p| [p[0] + lx0 as f32, p[1] + ly0 as f32]).collect())
            .collect();
        regions.push(Region {
            color: [rs[rs.len()/2], gs[gs.len()/2], bs[bs.len()/2]],
            loops,
        });
    }
    let json_regions: Vec<serde_json::Value> = regions.iter().map(|r| serde_json::json!({
        "color": r.color, "loops": r.loops
    })).collect();
    let out = serde_json::json!({"width": w, "height": h, "regions": json_regions});
    std::fs::write(&args[2], serde_json::to_string(&out).unwrap()).unwrap();
    println!("regions={} bytes={}", regions.len(), std::fs::metadata(&args[2]).map(|m| m.len()).unwrap_or(0));
}
