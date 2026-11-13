//! Continuous two-region equilibrium field.
//!
//! A = magic-wand background, B = foreground.  f = d_A - d_B is a continuous
//! field; heat diffusion relaxes it; the zero level set is the interface.

use std::collections::VecDeque;
use ude_matte::contour::{chain_segments, iso_segments};
use ude_matte::curve::{ParametricCurve, PathFunction};
use ude_matte::pen::fit_pen;
use ude_matte::AlphaPlane;

fn distance(mask: &[bool], w: usize, h: usize) -> Vec<f32> {
    let mut d = vec![f32::MAX; w * h];
    let mut q = VecDeque::new();
    for i in 0..w*h { if mask[i] { d[i] = 0.0; q.push_back(i); } }
    while let Some(i) = q.pop_front() {
        let x = i % w; let y = i / w;
        for (dx, dy) in [(-1i32,0i32),(1,0),(0,-1),(0,1)] {
            let nx = x as i32 + dx; let ny = y as i32 + dy;
            if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 { continue; }
            let ni = ny as usize * w + nx as usize;
            if d[ni] > d[i] + 1.0 { d[ni] = d[i] + 1.0; q.push_back(ni); }
        }
    }
    d
}

fn diffuse(f: &mut [f32], w: usize, h: usize, steps: usize) {
    let mut tmp = vec![0.0f32; w*h];
    for _ in 0..steps {
        for y in 0..h { for x in 0..w {
            let i = y*w+x;
            let mut s = f[i]; let mut n = 1.0;
            if x>0 { s += f[i-1]; n+=1.0; }
            if x+1<w { s += f[i+1]; n+=1.0; }
            if y>0 { s += f[i-w]; n+=1.0; }
            if y+1<h { s += f[i+w]; n+=1.0; }
            tmp[i] = s/n;
        }}
        f.copy_from_slice(&tmp);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: continuous_equilibrium <image> <out.svg> [tol] [steps]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let tol: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let steps: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(12);
    let (w, h) = image.dimensions();
    let (wu, hu) = (w as usize, h as usize);
    let wand = ude_matte::magic_wand::magic_wand(&image, (0,0), tol);
    let a: Vec<bool> = wand.alpha.iter().map(|v| *v > 0.5).collect();
    let b: Vec<bool> = a.iter().map(|v| !*v).collect();
    let da = distance(&a, wu, hu);
    let db = distance(&b, wu, hu);
    let mut f: Vec<f32> = (0..wu*hu).map(|i| da[i] - db[i]).collect();
    diffuse(&mut f, wu, hu, steps);
    let plane = AlphaPlane { width: w, height: h, alpha: f, confidence: vec![1.0; wu*hu] };
    let loops = chain_segments(&iso_segments(&plane, 0.0));
    let raw = chain_segments(&iso_segments(&AlphaPlane{ width:w, height:h, alpha: wand.alpha.clone(), confidence: vec![1.0; wu*hu] }, 0.5));
    let raw_loop = raw.into_iter().max_by_key(|p| p.len()).unwrap_or_default();
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><image href="{}" width="{w}" height="{h}"/>"##,
        std::path::Path::new(&args[1]).file_name().unwrap().to_string_lossy());
    svg.push_str(&format!("<polyline points=\"{}\" fill=\"none\" stroke=\"red\" stroke-width=\"0.8\" opacity=\"0.6\"/>",
        raw_loop.iter().map(|p| format!("{:.2},{:.2}", p[0],p[1])).collect::<Vec<_>>().join(" ")));
    let mut loops_total = 0usize; let mut segs_total = 0usize;
    for points in &loops {
        if points.len() < 8 { continue; }
        let pen = fit_pen(points, 0.4);
        if pen.nodes.len() < 2 { continue; }
        let path = PathFunction::from_pen(&pen).merge_adjacent(0.3);
        if path.segments.is_empty() { continue; }
        loops_total += 1; segs_total += path.segments.len();
        svg.push_str(&format!("<path d=\"M{:.2},{:.2} ", path.segments[0].p0[0], path.segments[0].p0[1]));
        for s in &path.segments {
            svg.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ", s.p1[0],s.p1[1],s.p2[0],s.p2[1],s.p3[0],s.p3[1]));
        }
        svg.push_str("Z\" fill=\"none\" stroke=\"lime\" stroke-width=\"1.2\"/>");
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2], svg).unwrap();
    println!("loops={loops_total} segments={segs_total} raw_points={}", raw_loop.len());
}
