//! Standalone magic wand: image + seed + tolerance -> selected overlay.

use image::{Rgba, RgbaImage};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 6 {
        eprintln!("usage: ude-wand <image> <seed-x> <seed-y> <tolerance> <out.png>");
        std::process::exit(2);
    }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let x: u32 = args[2].parse().unwrap();
    let y: u32 = args[3].parse().unwrap();
    let tol: f32 = args[4].parse().unwrap();
    let wand = ude_matte::magic_wand::magic_wand(&image, (x, y), tol);
    let mut out = image.clone();
    for (i, p) in out.pixels_mut().enumerate() {
        let a = wand.alpha[i];
        if a > 0.0 {
            let mix = |src: u8, dst: u8| (src as f32 * (1.0 - 0.6 * a) + dst as f32 * 0.6 * a) as u8;
            *p = Rgba([mix(p[0], 255), mix(p[1], 40), mix(p[2], 60), 255]);
        }
    }
    out.save(&args[5]).unwrap();
    println!("selected={} partial={}", wand.alpha.iter().filter(|a| **a > 0.5).count(), wand.alpha.iter().filter(|a| **a > 0.0 && **a < 1.0).count());
}
