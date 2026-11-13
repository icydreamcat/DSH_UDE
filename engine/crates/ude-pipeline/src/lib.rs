//! Independent vector pipeline.
//!
//! Execution is a fixed composition of the modules we keep:
//! sample -> wand -> graph -> bilateral -> render.
//! No examples, no ad-hoc stitching, no point-fit fallback.

pub mod barrier;
pub mod bilateral_all;
pub mod graph;
pub mod render;
pub mod sample;
pub mod trace;
pub mod wand_multi;

use image::RgbaImage;

#[derive(Debug, Clone)]
pub struct PipelineOptions {
    /// Magic-wand tolerance; the only caller-facing selection parameter.
    pub tolerance: f32,
    /// Optional per-stage artifact directory.
    pub trace_dir: Option<std::path::PathBuf>,
}

impl Default for PipelineOptions {
    fn default() -> Self { Self { tolerance: 20.0, trace_dir: None } }
}

#[derive(Debug)]
pub enum PipelineError {
    EmptyImage,
    /// The bilateral module is required.  Missing it is an error, never a
    /// reason to fall back to point fitting.
    BilateralUnavailable,
}

#[derive(Debug)]
pub struct PipelineOutput {
    pub width: u32,
    pub height: u32,
    pub svg: String,
    pub faces: usize,
}

pub fn run(image: &RgbaImage, options: PipelineOptions) -> Result<PipelineOutput, PipelineError> {
    if image.width() == 0 || image.height() == 0 {
        return Err(PipelineError::EmptyImage);
    }
    let sampled = sample::from_rgba(image);
    if let Some(dir) = &options.trace_dir { trace::sample(&sampled, dir); }
    let barrier = barrier::thin_lines(&sampled);
    let wand = wand_multi::labels(&sampled, options.tolerance, &barrier);
    if let Some(dir) = &options.trace_dir { trace::wand(&sampled, &wand, dir); }
    let map = graph::build(&wand.labels, sampled.width, sampled.height);
    if let Some(dir) = &options.trace_dir { trace::graph(&map, &wand.colors, dir); }
    let out = bilateral_all::fit(&map);
    if let Some(dir) = &options.trace_dir { trace::bilateral(&out, &wand.colors, dir); }
    let svg = render::to_svg(&sampled, &out, &wand.colors);
    if let Some(dir) = &options.trace_dir { trace::render(&svg, dir); }
    Ok(PipelineOutput { width: map.width, height: map.height, svg, faces: out.faces.len() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    #[test]
    fn pipeline_runs_two_domain_bilateral_stage() {
        let mut image = RgbaImage::new(32, 32);
        for y in 0..32 { for x in 0..32 {
            *image.get_pixel_mut(x, y) = if x < 16 { image::Rgba([40, 80, 200, 255]) } else { image::Rgba([200, 120, 40, 255]) };
        }}
        let result = run(&image, PipelineOptions::default());
        assert!(result.is_ok(), "pipeline should run: {result:?}");
        let out = result.unwrap();
        assert!(out.svg.contains("<path"), "bilateral face missing");
    }
}
