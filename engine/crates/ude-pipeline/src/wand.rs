//! Magic-wand stage: one background selection, then a two-label partition.
//! This stage only produces labels; it does not fit or render.

use crate::sample::SampledImage;

pub fn background_labels(image: &SampledImage, tolerance: f32) -> Vec<usize> {
    let rgba = image::RgbaImage::from_raw(
        image.width,
        image.height,
        image.rgb.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
    ).expect("same dimensions");
    let wand = ude_matte::magic_wand::magic_wand(&rgba, (0, 0), tolerance);
    wand.alpha.iter().map(|a| if *a > 0.5 { 0 } else { 1 }).collect()
}
