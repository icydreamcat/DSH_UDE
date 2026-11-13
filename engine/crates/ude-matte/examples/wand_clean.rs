//! Clean wand labels: fill unassigned, remove isolated label noise, validate.

use std::collections::VecDeque;
use image::Rgba;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: wand_clean <image> <out.png> [tol] [step]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let tol: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(24.0);
    let step: u32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(16);
    let (w, h) = image.dimensions();
    let mut labels = vec![usize::MAX; (w * h) as usize];
    let mut palette: Vec<[u8; 3]> = Vec::new();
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
            let id = palette.len();
            palette.push([rs[rs.len()/2], gs[gs.len()/2], bs[bs.len()/2]]);
            for &i in &members { labels[i] = id; }
        }
    }
    // Fill unassigned to nearest label.
    let mut q: VecDeque<usize> = labels.iter().enumerate().filter_map(|(i, l)| (*l != usize::MAX).then_some(i)).collect();
    while let Some(i) = q.pop_front() {
        let x = i as u32 % w; let y = i as u32 / w;
        for (dx, dy) in [(-1i32,0i32),(1,0),(0,-1),(0,1)] {
            let nx = x as i32 + dx; let ny = y as i32 + dy;
            if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 { continue; }
            let ni = (ny as u32 * w + nx as u32) as usize;
            if labels[ni] == usize::MAX { labels[ni] = labels[i]; q.push_back(ni); }
        }
    }
    // Majority filter: remove isolated single-pixel label noise, two passes.
    let mut changed = 0usize;
    for _ in 0..2 {
        let old = labels.clone();
        for y in 1..h-1 { for x in 1..w-1 {
            let i = (y*w+x) as usize;
            let mut counts: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
            for yy in y-1..=y+1 { for xx in x-1..=x+1 {
                *counts.entry(old[(yy*w+xx) as usize]).or_default() += 1;
            }}
            let (best, n) = counts.into_iter().max_by_key(|(_, c)| *c).unwrap();
            if n >= 6 && best != old[i] { labels[i] = best; changed += 1; }
        }}
    }
    let mut out = image.clone();
    for (i, p) in out.pixels_mut().enumerate() {
        let c = palette.get(labels[i]).copied().unwrap_or([0,0,0]);
        *p = Rgba([c[0], c[1], c[2], 255]);
    }
    out.save(&args[2]).unwrap();
    println!("regions={} filled_unassigned={} majority_changed={}", palette.len(), labels.iter().filter(|l| **l == usize::MAX).count(), changed);
}
