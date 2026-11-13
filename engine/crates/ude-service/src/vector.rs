//! Vectorisation / magic-wand service boundary.
//!
//! CLI/MCP adapters call this module; they must not assemble pipeline stages
//! or call magic_wand directly.

use std::path::Path;
use ude_core::{UdeError, Result};
use ude_pipeline::{sample, wand_multi};

#[derive(Debug, Clone, Copy)]
pub struct FlattenOptions {
    pub scale: u32,
    pub tolerance: f32,
    pub colors: usize,
}

impl Default for FlattenOptions {
    fn default() -> Self { Self { scale: 4, tolerance: 20.0, colors: 256 } }
}

#[derive(Debug, Clone, Copy)]
pub struct FlattenReport {
    pub width: u32,
    pub height: u32,
    pub regions: usize,
}

pub fn flatten(input: &Path, output: &Path, options: &FlattenOptions) -> Result<FlattenReport> {
    let image = image::open(input)
        .map_err(|e| UdeError::Unsupported(format!("image: {e}")))?
        .to_rgba8();
    let up = image::imageops::resize(
        &image,
        image.width() * options.scale,
        image.height() * options.scale,
        image::imageops::FilterType::Nearest,
    );
    let sampled = sample::quantize(&up, options.colors);
    let wand = wand_multi::labels(&sampled, options.tolerance, &vec![false; sampled.rgb.len()]);
    let mut out = image::RgbaImage::new(sampled.width, sampled.height);
    for (i, p) in out.pixels_mut().enumerate() {
        let c = wand.colors.get(wand.labels[i]).copied().unwrap_or([0,0,0]);
        *p = image::Rgba([c[0],c[1],c[2],255]);
    }
    out.save(output).map_err(|e| UdeError::Unsupported(format!("save: {e}")))?;
    Ok(FlattenReport { width: sampled.width, height: sampled.height, regions: wand.colors.len() })
}

#[derive(Debug, Clone, Copy)]
pub struct WandOptions {
    pub x: u32,
    pub y: u32,
    pub tolerance: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct WandReport {
    pub selected: usize,
    pub partial: usize,
}

pub fn wand(input: &Path, output: &Path, options: &WandOptions) -> Result<WandReport> {
    let image = image::open(input)
        .map_err(|e| UdeError::Unsupported(format!("image: {e}")))?
        .to_rgba8();
    let wand = ude_matte::magic_wand::magic_wand(&image, (options.x, options.y), options.tolerance);
    let mut out = image.clone();
    for (i, p) in out.pixels_mut().enumerate() {
        let a = wand.alpha[i];
        if a > 0.0 {
            let mix = |src: u8, dst: u8| (src as f32 * (1.0 - 0.6 * a) + dst as f32 * 0.6 * a) as u8;
            *p = image::Rgba([mix(p[0], 255), mix(p[1], 40), mix(p[2], 60), 255]);
        }
    }
    out.save(output).map_err(|e| UdeError::Unsupported(format!("save: {e}")))?;
    Ok(WandReport {
        selected: wand.alpha.iter().filter(|a| **a > 0.5).count(),
        partial: wand.alpha.iter().filter(|a| **a > 0.0 && **a < 1.0).count(),
    })
}
