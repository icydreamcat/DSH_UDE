//! Function-path validation on a real image.
//!
//! matte -> BoundaryGraph -> pen -> PathFunction -> function-domain merge -> SVG.

use image::RgbaImage;
use ude_matte::boundary::build_boundary_graph;
use ude_matte::boundary_denoise::{denoise_boundary, BoundaryDenoiseOptions};
use ude_matte::curve::PathFunction;
use ude_matte::pen::{fit_pen_cornered, path_max_error};
use ude_matte::selection::{MatteService, RefineSpec};
use ude_matte::{FitPolicy, MatteOptions, TrimapValue};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 { eprintln!("usage: function_validate <image> <trimap> <out.svg>"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let trimap_img = image::open(&args[2]).expect("trimap").to_rgba8();
    assert_eq!(image.dimensions(), trimap_img.dimensions());
    let trimap: Vec<TrimapValue> = trimap_img.pixels().map(|p| {
        if p[0] > 200 && p[1] > 200 && p[2] > 200 { TrimapValue::Foreground }
        else if p[0] < 50 && p[1] < 50 && p[2] < 50 { TrimapValue::Background }
        else { TrimapValue::Unknown }
    }).collect();
    let selection = MatteService::select("function", &image, &trimap, MatteOptions::default());
    let refined = MatteService::refine(&selection, RefineSpec { smoothness: 0.0, ..Default::default() });
    let graph = build_boundary_graph(&refined.alpha, FitPolicy::default());
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}"><rect width="100%" height="100%" fill="black"/>"#,
        image.width(), image.height(), image.width(), image.height()
    );
    let mut total_before = 0usize;
    let mut total_after = 0usize;
    let mut max_err = 0.0f32;
    for loop_index in 0..graph.loops.len() {
        let points = graph.loop_points(loop_index);
        if points.len() < 4 { continue; }
        let regular = denoise_boundary(&points, BoundaryDenoiseOptions { sigma: 4.0, ..Default::default() });
        let mut original_corners = Vec::new();
        for corner in &regular.corners {
            let c = regular.points[*corner];
            let mut best = 0usize; let mut best_d = f32::MAX;
            for (i, p) in points.iter().enumerate() {
                let d = (p[0]-c[0]).powi(2) + (p[1]-c[1]).powi(2);
                if d < best_d { best_d = d; best = i; }
            }
            original_corners.push(best);
        }
        let pen = fit_pen_cornered(&points, &original_corners, 0.5);
        if pen.nodes.len() < 2 { continue; }
        max_err = max_err.max(path_max_error(&pen, &points));
        let function = PathFunction::from_pen(&pen);
        let merged = function.merge_adjacent(0.5);
        total_before += function.segments.len();
        total_after += merged.segments.len();
        if merged.segments.is_empty() { continue; }
        svg.push_str(&format!("<path d=\"M{:.3},{:.3} ", merged.segments[0].p0[0], merged.segments[0].p0[1]));
        for s in &merged.segments { svg.push_str(&format!("C{:.3},{:.3} {:.3},{:.3} {:.3},{:.3} ", s.p1[0], s.p1[1], s.p2[0], s.p2[1], s.p3[0], s.p3[1])); }
        svg.push_str("Z\" fill=\"none\" stroke=\"#ff3355\" stroke-width=\"1.2\"/>");
    }
    svg.push_str("</svg>");
    std::fs::write(&args[3], svg).expect("write svg");
    println!("loops={} segments_before={} segments_after={} pen_max_err={:.3}",
        graph.loops.len(), total_before, total_after, max_err);
}
