//! M3 encoders: PNG / JPEG / WebP / PSD. Video arrives later.

pub mod psd;

use std::io::Cursor;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::{ExtendedColorType, ImageEncoder, RgbaImage};
use ude_core::{Result, UdeError};

/// Image container written by `render_preview`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    WebP,
}

impl ImageFormat {
    /// Parse the MCP `format` parameter. Unknown values are rejected.
    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "png" => Some(Self::Png),
            "jpeg" | "jpg" => Some(Self::Jpeg),
            "webp" => Some(Self::WebP),
            _ => None,
        }
    }

    pub const fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::WebP => "image/webp",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::WebP => "webp",
        }
    }
}

/// Encode RGBA8 pixels into the requested container.
pub fn encode_image(
    format: ImageFormat,
    width: u32,
    height: u32,
    rgba: &[u8],
    quality: Option<u8>,
) -> Result<Vec<u8>> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| UdeError::Encode("image dimensions overflow".to_string()))?;
    if rgba.len() != expected {
        return Err(UdeError::Encode(format!(
            "pixel buffer length {} does not match {width}x{height} RGBA",
            rgba.len()
        )));
    }
    let image = RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| UdeError::Encode("could not wrap RGBA buffer".to_string()))?;
    let mut cursor = Cursor::new(Vec::new());

    match format {
        ImageFormat::Png => {
            PngEncoder::new(&mut cursor)
                .write_image(rgba, width, height, ExtendedColorType::Rgba8)
                .map_err(|error| UdeError::Encode(format!("PNG encode failed: {error}")))?;
        }
        ImageFormat::Jpeg => {
            let rgb = image::DynamicImage::ImageRgba8(image).to_rgb8();
            let mut encoder =
                JpegEncoder::new_with_quality(&mut cursor, quality.unwrap_or(85).clamp(1, 100));
            encoder
                .encode(rgb.as_raw(), width, height, ExtendedColorType::Rgb8)
                .map_err(|error| UdeError::Encode(format!("JPEG encode failed: {error}")))?;
        }
        ImageFormat::WebP => {
            WebPEncoder::new_lossless(&mut cursor)
                .write_image(rgba, width, height, ExtendedColorType::Rgba8)
                .map_err(|error| UdeError::Encode(format!("WebP encode failed: {error}")))?;
        }
    }
    Ok(cursor.into_inner())
}

/// M1-compatible PNG helper.
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    encode_image(ImageFormat::Png, width, height, rgba, None)
}

/// Encode RGBA8 pixels and write an image, creating parent directories.
pub fn save_image(
    path: &Path,
    format: ImageFormat,
    width: u32,
    height: u32,
    rgba: &[u8],
    quality: Option<u8>,
) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let bytes = encode_image(format, width, height, rgba, quality)?;
    std::fs::write(path, bytes)?;
    Ok(())
}

/// M1-compatible PNG helper.
pub fn save_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<()> {
    save_image(path, ImageFormat::Png, width, height, rgba, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels() -> [u8; 16] {
        [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ]
    }

    #[test]
    fn encodes_png_signature() {
        let png = encode_image(ImageFormat::Png, 2, 2, &pixels(), None).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    }

    #[test]
    fn encodes_jpeg_signature() {
        let jpeg = encode_image(ImageFormat::Jpeg, 2, 2, &pixels(), Some(80)).unwrap();
        assert!(jpeg.starts_with(&[0xFF, 0xD8]));
        assert!(jpeg.len() > 8);
    }

    #[test]
    fn encodes_webp_signature() {
        let webp = encode_image(ImageFormat::WebP, 2, 2, &pixels(), None).unwrap();
        assert!(webp.starts_with(b"RIFF"));
        assert!(webp.len() > 12);
    }

    #[test]
    fn rejects_wrong_buffer() {
        assert!(encode_image(ImageFormat::Png, 2, 2, &[0, 0, 0, 255], None).is_err());
    }

    #[test]
    fn parses_aliases() {
        assert_eq!(ImageFormat::parse("jpg"), Some(ImageFormat::Jpeg));
        assert_eq!(ImageFormat::parse("WEBP"), Some(ImageFormat::WebP));
        assert_eq!(ImageFormat::parse("gif"), None);
    }
}
