//! Independent vector pipeline.
//!
//! Execution is a fixed composition of the modules we keep:
//! sample -> wand -> graph -> bilateral -> render.
//! No examples, no ad-hoc stitching, no point-fit fallback.

pub mod bilateral;
pub mod graph;
pub mod render;
pub mod sample;
pub mod wand;

use image::RgbaImage;

#[derive(Debug, Clone, Copy)]
pub struct PipelineOptions {
    /// Magic-wand tolerance; the only caller-facing selection parameter.
    pub tolerance: f32,
}

impl Default for PipelineOptions {
    fn default() -> Self { Self { tolerance: 20.0 } }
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
    let labels = wand::background_labels(&sampled, options.tolerance);
    let map = graph::build(&labels, sampled.width, sampled.height);
    let faces = bilateral::fit(&map).map_err(|e| match e {
        bilateral::Error::Unavailable => PipelineError::BilateralUnavailable,
    })?;
    let svg = render::to_svg(&map, &faces);
    Ok(PipelineOutput { width: map.width, height: map.height, svg, faces: faces.len() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    #[test]
    fn missing_bilateral_is_an_error_not_a_fallback() {
        let image = RgbaImage::new(8, 8);
        let result = run(&image, PipelineOptions::default());
        assert!(matches!(result, Err(PipelineError::BilateralUnavailable)));
    }
}
