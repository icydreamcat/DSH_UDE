//! Global magic-wand flattening.
//!
//! Seeds on a coarse grid; each seed claims unassigned pixels in its contiguous
//! tolerance region, then the region is flattened to its median colour.

use image::Rgba;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: wand_global <image> <out.png> [tol] [step]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let tol: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(24.0);
    let step: u32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(16);
    let (w, h) = image.dimensions();
    let mut labels = vec![usize::MAX; (w * h) as usize];
    let mut out = image.clone();
    let mut regions = 0usize;
    for y in (0..h).step_by(step as usize) {
        for x in (0..w).step_by(step as usize) {
            let idx = (y * w + x) as usize;
            if labels[idx] != usize::MAX { continue; }
            let wand = ude_matte::magic_wand::magic_wand(&image, (x, y), tol);
            let mut members = Vec::new();
            for (i, a) in wand.alpha.iter().enumerate() {
                if *a > 0.5 && labels[i] == usize::MAX { members.push(i); }
            }
            if members.is_empty() { continue; }
            let mut rs = Vec::new(); let mut gs = Vec::new(); let mut bs = Vec::new();
            for &i in &members {
                let p = image.get_pixel((i as u32) % w, (i as u32) / w);
                rs.push(p[0]); gs.push(p[1]); bs.push(p[2]);
            }
            rs.sort_unstable(); gs.sort_unstable(); bs.sort_unstable();
            let median = [rs[rs.len()/2], gs[gs.len()/2], bs[bs.len()/2]];
            for &i in &members {
                labels[i] = regions;
                let px = out.get_pixel_mut((i as u32) % w, (i as u32) / w);
                *px = Rgba([median[0], median[1], median[2], 255]);
            }
            regions += 1;
        }
    }
    out.save(&args[2]).unwrap();
    println!("regions={regions} tol={tol} step={step} assigned={} unassigned={}", labels.iter().filter(|l| **l != usize::MAX).count(), labels.iter().filter(|l| **l == usize::MAX).count());
}
