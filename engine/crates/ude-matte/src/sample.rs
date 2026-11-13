//! Sampling stage: hard indexed colour space.  No AA, no dithering.
//! Anti-aliasing belongs to the bilateral/function stage, not here.

use std::collections::HashMap;
use image::RgbaImage;

pub struct SampledImage {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<[u8; 3]>,
    pub palette: Vec<[u8; 3]>,
    pub indices: Vec<u16>,
}

pub fn from_rgba(image: &RgbaImage) -> SampledImage {
    quantize(image, 256)
}

pub fn quantize(image: &RgbaImage, max_colors: usize) -> SampledImage {
    let width = image.width();
    let height = image.height();
    let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
    for p in image.pixels() { *counts.entry([p[0],p[1],p[2]]).or_default() += 1; }
    let mut palette: Vec<[u8;3]> = counts.keys().copied().collect();
    palette.sort_by_key(|c| std::cmp::Reverse(counts[c]));
    palette.truncate(max_colors.max(2));
    let mut indices = Vec::with_capacity((width*height) as usize);
    let mut rgb = Vec::with_capacity((width*height) as usize);
    for p in image.pixels() {
        let c=[p[0],p[1],p[2]];
        let mut best=0usize; let mut bd=u32::MAX;
        for (j,q) in palette.iter().enumerate() {
            let d=(c[0] as i32-q[0] as i32).pow(2) as u32
                +(c[1] as i32-q[1] as i32).pow(2) as u32
                +(c[2] as i32-q[2] as i32).pow(2) as u32;
            if d<bd { bd=d; best=j; }
        }
        indices.push(best as u16);
        rgb.push(palette[best]);
    }
    SampledImage { width, height, rgb, palette, indices }
}
