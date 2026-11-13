use image::{Rgba, RgbaImage};
use ude_matte::magic_wand::magic_wand;

fn save_overlay(image: &RgbaImage, alpha: &[f32], out: &str) {
    let mut canvas = image.clone();
    for (i, p) in canvas.pixels_mut().enumerate() {
        let a = alpha[i];
        if a > 0.0 {
            let r = (p[0] as f32 * (1.0 - 0.55 * a) + 255.0 * 0.55 * a) as u8;
            let g = (p[1] as f32 * (1.0 - 0.55 * a) + 40.0 * 0.55 * a) as u8;
            let b = (p[2] as f32 * (1.0 - 0.55 * a) + 60.0 * 0.55 * a) as u8;
            *p = Rgba([r, g, b, 255]);
        }
    }
    canvas.save(out).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 7 { eprintln!("usage: magic_wand_demo <image> <out-prefix> <x> <y> <tol> [x2 y2 tol2]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let x: u32 = args[3].parse().unwrap(); let y: u32 = args[4].parse().unwrap(); let tol: f32 = args[5].parse().unwrap();
    let wand = magic_wand(&image, (x, y), tol);
    let selected = wand.alpha.iter().filter(|a| **a > 0.5).count();
    println!("seed=({x},{y}) tol={tol} selected={selected} partial={}", wand.alpha.iter().filter(|a| **a > 0.0 && **a < 1.0).count());
    save_overlay(&image, &wand.alpha, &format!("{}-a.png", args[2]));
    if args.len() >= 9 {
        let x2: u32 = args[6].parse().unwrap(); let y2: u32 = args[7].parse().unwrap(); let tol2: f32 = args[8].parse().unwrap();
        let wand2 = magic_wand(&image, (x2, y2), tol2);
        println!("seed2=({x2},{y2}) tol2={tol2} selected={}", wand2.alpha.iter().filter(|a| **a > 0.5).count());
        save_overlay(&image, &wand2.alpha, &format!("{}-b.png", args[2]));
    }
}
