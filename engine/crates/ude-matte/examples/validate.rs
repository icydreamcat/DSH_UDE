//! Independent matte -> contour validation.
//!
//! `cargo run -p ude-matte --example validate -- <image> <out.svg>`
//!
//! Builds a trimap from luminance (foreground / background / unknown band),
//! runs Selection -> alpha -> 0.5 iso-contour -> RDP boundary, writes SVG, and
//! prints loop/point counts plus mean confidence.

use image::RgbaImage;
use ude_matte::boundary::build_boundary_graph;
use ude_matte::contour::iso_segments;
use ude_matte::selection::{MatteService, RefineSpec};
use ude_matte::{FitPolicy, MatteOptions, TrimapValue};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: validate <image> <out.svg> [threshold]");
        std::process::exit(2);
    }
    let image = image::open(&args[1]).expect("open image").to_rgba8();
    let threshold = args.get(3).and_then(|v| v.parse::<f32>().ok()).unwrap_or(40.0);
    let mut trimap = Vec::with_capacity((image.width() * image.height()) as usize);
    if let Some(path) = args.get(4) {
        let map = image::open(path).expect("open trimap").to_rgba8();
        assert_eq!(map.dimensions(), image.dimensions(), "trimap size mismatch");
        for p in map.pixels() {
            trimap.push(if p[0] > 200 && p[1] > 200 && p[2] > 200 {
                TrimapValue::Foreground
            } else if p[0] < 50 && p[1] < 50 && p[2] < 50 {
                TrimapValue::Background
            } else {
                TrimapValue::Unknown
            });
        }
    } else {
        for p in image.pixels() {
            let luma = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
            trimap.push(if luma > threshold + 30.0 {
                TrimapValue::Foreground
            } else if luma < threshold {
                TrimapValue::Background
            } else {
                TrimapValue::Unknown
            });
        }
    }
    let selection = MatteService::select("validate", &image, &trimap, MatteOptions::default());
    let refined = MatteService::refine(&selection, RefineSpec { smoothness: 1.0, ..Default::default() });
    let segments = iso_segments(&refined.alpha, 0.5);
    let graph = build_boundary_graph(&refined.alpha, FitPolicy::default());
    let loops = graph.all_points();
    write_svg(&args[2], &image, &loops);
    if let Some(alpha_path) = args[2].strip_suffix(".svg") {
        let mut gray = image::GrayImage::new(refined.alpha.width, refined.alpha.height);
        for y in 0..refined.alpha.height {
            for x in 0..refined.alpha.width {
                let v = (refined.alpha.alpha[(y * refined.alpha.width + x) as usize] * 255.0).clamp(0.0, 255.0) as u8;
                gray.put_pixel(x, y, image::Luma([v]));
            }
        }
        gray.save(format!("{alpha_path}-alpha.png")).ok();
    }
    let points: usize = loops.iter().map(|l| l.len()).sum();
    let refs: usize = graph.loops.iter().map(|l| l.segments.len()).sum();
    let mean_conf = refined.alpha.confidence.iter().copied().sum::<f32>() / refined.alpha.confidence.len().max(1) as f32;
    println!("image={}x{} revision={} raw_segments={} shared_segments={} refs={} loops={} dropped={} points={} mean_conf={:.3}",
        image.width(), image.height(), refined.revision, segments.len(), graph.segments.len(), refs, graph.loops.len(), graph.dropped_segments, points, mean_conf);
}

fn write_svg(path: &str, image: &RgbaImage, loops: &[Vec<[f32; 2]>]) {
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}"><rect width="100%" height="100%" fill="black"/>"#,
        image.width(), image.height(), image.width(), image.height()
    );
    for loop_points in loops {
        if loop_points.is_empty() { continue; }
        svg.push_str("<path d=\"");
        for (i, p) in loop_points.iter().enumerate() {
            let cmd = if i == 0 { "M" } else { "L" };
            svg.push_str(&format!("{cmd}{:.3},{:.3} ", p[0], p[1]));
        }
        svg.push_str("Z\" fill=\"none\" stroke=\"#ff3355\" stroke-width=\"1.2\"/>");
    }
    svg.push_str("</svg>");
    std::fs::write(path, svg).expect("write svg");
}
