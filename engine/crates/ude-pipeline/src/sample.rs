//! Sampling stage.  The caller supplies the 4x / 256-colour image; this module
//! only gives the pipeline a stable, owned representation.

use image::RgbaImage;

pub struct SampledImage {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<[u8; 3]>,
}

pub fn from_rgba(image: &RgbaImage) -> SampledImage {
    let width = image.width();
    let height = image.height();
    let rgb = image.pixels().map(|p| [p[0], p[1], p[2]]).collect();
    SampledImage { width, height, rgb }
}
