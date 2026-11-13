//! Frozen vectorisation baseline: hard 4x nearest, adaptive 256, wand regions,
//! median flatten.  No function fitting.

use ude_pipeline::{sample, wand_multi};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: ude-flatten <image> <out.png> [scale] [tol] [colors]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let scale: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(4);
    let tol: f32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let colors: usize = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(256);
    let up = image::imageops::resize(&image, image.width() * scale, image.height() * scale, image::imageops::FilterType::Nearest);
    let sampled = sample::quantize(&up, colors);
    let wand = wand_multi::labels(&sampled, tol, &vec![false; sampled.rgb.len()]);
    let mut out = image::RgbaImage::new(sampled.width, sampled.height);
    for (i, p) in out.pixels_mut().enumerate() {
        let c = wand.colors.get(wand.labels[i]).copied().unwrap_or([0,0,0]);
        *p = image::Rgba([c[0],c[1],c[2],255]);
    }
    out.save(&args[2]).unwrap();
    println!("scale={scale} colors={colors} tol={tol} regions={} size={}x{}", wand.colors.len(), sampled.width, sampled.height);
}
