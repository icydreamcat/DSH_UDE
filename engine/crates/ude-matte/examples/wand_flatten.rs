//! Flatten each magic-wand selection to its median colour.
//!
//! Usage: wand_flatten <image> <out.png> <x,y,tol> [x,y,tol ...]

use image::Rgba;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 { eprintln!("usage: wand_flatten <image> <out.png> <x,y,tol> ..."); std::process::exit(2); }
    let mut image = image::open(&args[1]).expect("image").to_rgba8();
    for spec in &args[3..] {
        let parts: Vec<&str> = spec.split(',').collect();
        if parts.len() != 3 { continue; }
        let x: u32 = parts[0].parse().unwrap_or(0);
        let y: u32 = parts[1].parse().unwrap_or(0);
        let tol: f32 = parts[2].parse().unwrap_or(20.0);
        if x >= image.width() || y >= image.height() { continue; }
        let wand = ude_matte::magic_wand::magic_wand(&image, (x, y), tol);
        let mut rs = Vec::new(); let mut gs = Vec::new(); let mut bs = Vec::new();
        for (i, p) in image.pixels().enumerate() {
            if wand.alpha[i] > 0.5 { rs.push(p[0]); gs.push(p[1]); bs.push(p[2]); }
        }
        if rs.is_empty() { continue; }
        rs.sort_unstable(); gs.sort_unstable(); bs.sort_unstable();
        let median = [rs[rs.len()/2], gs[gs.len()/2], bs[bs.len()/2]];
        for (i, p) in image.pixels_mut().enumerate() {
            if wand.alpha[i] > 0.5 { *p = Rgba([median[0], median[1], median[2], 255]); }
        }
        println!("seed=({x},{y}) tol={tol} pixels={} median={:?}", rs.len(), median);
    }
    image.save(&args[2]).unwrap();
}
