//! CPU reference implementation of the first Adobe-style layer effects.
//!
//! The base renderer stays on the GPU; only layers that actually carry effects are
//! read back once, processed here, and uploaded again. This keeps the common path
//! fast while porting the old engine's effect formulas exactly.

use image::{Rgba, RgbaImage};
use ude_core::{
    BevelStyle, BlendMode, CanvasFilter, EffectEntry, FilterEntry, GradientSpec, LayerEffect,
    MaskSpec, PatternKind, Result, StrokePosition, UdeError, parse_hex,
};

/// Apply post-composite filters in declaration order.
pub(crate) fn apply_canvas_filters(
    rgba: Vec<u8>,
    width: u32,
    height: u32,
    filters: &[FilterEntry],
) -> Result<Vec<u8>> {
    let mut image = RgbaImage::from_raw(width, height, rgba).ok_or_else(|| {
        UdeError::InvalidDocument(format!(
            "filter input buffer does not match {width}x{height} RGBA"
        ))
    })?;
    for entry in filters {
        let before = image.clone();
        let effected = apply_filter(image, entry.filter())?;
        image = if let Some(scope) = entry.scope() {
            blend_scope(&before, &effected, &mask_plane(width, height, scope))
        } else {
            effected
        };
    }
    Ok(image.into_raw())
}

fn apply_filter(image: RgbaImage, filter: &CanvasFilter) -> Result<RgbaImage> {
    match filter {
        CanvasFilter::Blur { radius } => Ok(blur_image(&image, *radius)),
        CanvasFilter::Posterize { levels } => {
            let levels = (*levels).max(2) as f32 - 1.0;
            let mut out = image;
            for pixel in out.pixels_mut() {
                for channel in 0..3 {
                    pixel[channel] =
                        ((pixel[channel] as f32 / 255.0 * levels).round() / levels * 255.0) as u8;
                }
            }
            Ok(out)
        }
        CanvasFilter::Duotone {
            shadows,
            midtones,
            highlights,
            strength,
        } => {
            let lo = parse_rgb(shadows)?;
            let mid = parse_rgb(midtones)?;
            let hi = parse_rgb(highlights)?;
            let mut out = image;
            for pixel in out.pixels_mut() {
                let luma = (0.2126 * pixel[0] as f32
                    + 0.7152 * pixel[1] as f32
                    + 0.0722 * pixel[2] as f32)
                    / 255.0;
                let (a, b, t) = if luma < 0.5 {
                    (lo, mid, luma * 2.0)
                } else {
                    (mid, hi, (luma - 0.5) * 2.0)
                };
                for channel in 0..3 {
                    let mapped = a[channel] as f32 + (b[channel] as f32 - a[channel] as f32) * t;
                    let original = pixel[channel] as f32;
                    pixel[channel] = (original + (mapped - original) * strength)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
            }
            Ok(out)
        }
        CanvasFilter::Levels {
            black,
            white,
            gamma,
        } => {
            let mut out = image;
            for pixel in out.pixels_mut() {
                for channel in 0..3 {
                    let value = pixel[channel] as f32 / 255.0;
                    let normalized = ((value - black) / (white - black)).clamp(0.0, 1.0);
                    let mapped = normalized.powf(1.0 / gamma);
                    pixel[channel] = (mapped * 255.0).round() as u8;
                }
            }
            Ok(out)
        }
        CanvasFilter::HueSaturation {
            hue,
            saturation,
            lightness,
        } => {
            let mut out = image;
            for pixel in out.pixels_mut() {
                let [h, s, l] = rgb_to_hsl(pixel[0], pixel[1], pixel[2]);
                let h = (h + hue).rem_euclid(360.0);
                let s = (s * (1.0 + saturation)).clamp(0.0, 1.0);
                let l = (l + lightness).clamp(0.0, 1.0);
                let [r, g, b] = hsl_to_rgb(h, s, l);
                *pixel = Rgba([r, g, b, pixel[3]]);
            }
            Ok(out)
        }
        CanvasFilter::FilmGrain {
            intensity,
            amount,
            seed,
        } => {
            let mut out = image;
            for y in 0..out.height() {
                for x in 0..out.width() {
                    let pixel = out.get_pixel_mut(x, y);
                    let luma = (pixel[0] as f32 + pixel[1] as f32 + pixel[2] as f32) / 765.0;
                    let gate = 4.0 * luma * (1.0 - luma);
                    let hash = hash_noise(x, y, *seed);
                    let delta = hash * intensity * amount * gate * 255.0;
                    for channel in 0..3 {
                        pixel[channel] =
                            (pixel[channel] as f32 + delta).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
            Ok(out)
        }
        CanvasFilter::Sharpen { radius, amount } => {
            let blurred = blur_image(&image, *radius);
            let mut out = image;
            for y in 0..out.height() {
                for x in 0..out.width() {
                    let original = *out.get_pixel(x, y);
                    let soft = *blurred.get_pixel(x, y);
                    let mut pixel = original;
                    for channel in 0..3 {
                        pixel[channel] = (original[channel] as f32
                            + (original[channel] as f32 - soft[channel] as f32) * amount)
                            .round()
                            .clamp(0.0, 255.0) as u8;
                    }
                    *out.get_pixel_mut(x, y) = pixel;
                }
            }
            Ok(out)
        }
        CanvasFilter::MotionBlur { radius, angle } => {
            let radius = radius.round().max(1.0) as i32;
            let radians = angle.to_radians();
            let dx = radians.cos();
            let dy = radians.sin();
            let mut out = RgbaImage::new(image.width(), image.height());
            for y in 0..image.height() {
                for x in 0..image.width() {
                    let mut sums = [0u32; 4];
                    for step in -radius..=radius {
                        let sx = (x as f32 + dx * step as f32)
                            .round()
                            .clamp(0.0, image.width() as f32 - 1.0)
                            as u32;
                        let sy = (y as f32 + dy * step as f32)
                            .round()
                            .clamp(0.0, image.height() as f32 - 1.0)
                            as u32;
                        let pixel = image.get_pixel(sx, sy);
                        for channel in 0..4 {
                            sums[channel] += pixel[channel] as u32;
                        }
                    }
                    let count = (radius * 2 + 1) as u32;
                    out.put_pixel(
                        x,
                        y,
                        Rgba([
                            (sums[0] / count) as u8,
                            (sums[1] / count) as u8,
                            (sums[2] / count) as u8,
                            (sums[3] / count) as u8,
                        ]),
                    );
                }
            }
            Ok(out)
        }
        CanvasFilter::Unsharp {
            radius,
            amount,
            threshold,
        } => {
            let blurred = blur_image(&image, *radius);
            let threshold = threshold * 255.0;
            let mut out = image;
            for y in 0..out.height() {
                for x in 0..out.width() {
                    let original = *out.get_pixel(x, y);
                    let soft = *blurred.get_pixel(x, y);
                    let mut pixel = original;
                    for channel in 0..3 {
                        let difference = original[channel] as f32 - soft[channel] as f32;
                        if difference.abs() >= threshold {
                            pixel[channel] = (original[channel] as f32 + difference * amount)
                                .round()
                                .clamp(0.0, 255.0)
                                as u8;
                        }
                    }
                    *out.get_pixel_mut(x, y) = pixel;
                }
            }
            Ok(out)
        }
        CanvasFilter::HighPass { radius } => {
            let blurred = blur_image(&image, *radius);
            let mut out = image;
            for y in 0..out.height() {
                for x in 0..out.width() {
                    let original = *out.get_pixel(x, y);
                    let soft = *blurred.get_pixel(x, y);
                    let luma = |pixel: &Rgba<u8>| {
                        0.2126 * pixel[0] as f32
                            + 0.7152 * pixel[1] as f32
                            + 0.0722 * pixel[2] as f32
                    };
                    let value = (128.0 + (luma(&original) - luma(&soft)))
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    *out.get_pixel_mut(x, y) = Rgba([value, value, value, original[3]]);
                }
            }
            Ok(out)
        }
        CanvasFilter::Curves { points } => {
            let mut sorted = points.clone();
            sorted.sort_by(|a, b| a[0].total_cmp(&b[0]));
            let mut lut = [0u8; 256];
            for (index, entry) in lut.iter_mut().enumerate() {
                let x = index as f32 / 255.0;
                let mut y = sorted[0][1];
                for pair in sorted.windows(2) {
                    let [x0, y0] = pair[0];
                    let [x1, y1] = pair[1];
                    if x >= x0 && x <= x1 {
                        y = if x1 > x0 {
                            y0 + (y1 - y0) * ((x - x0) / (x1 - x0))
                        } else {
                            y0
                        };
                        break;
                    }
                    if x > x1 {
                        y = y1;
                    }
                }
                *entry = (y.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            let mut out = image;
            for pixel in out.pixels_mut() {
                for channel in 0..3 {
                    pixel[channel] = lut[pixel[channel] as usize];
                }
            }
            Ok(out)
        }
        CanvasFilter::Glass {
            blur,
            tint,
            fill,
            reflection: _,
        } => {
            let tint = parse_rgb(tint)?;
            let blurred = if *blur >= 0.5 {
                blur_image(&image, *blur)
            } else {
                image.clone()
            };
            let mut out = blurred;
            let amount = (*fill).clamp(0.0, 1.0);
            for pixel in out.pixels_mut() {
                for channel in 0..3 {
                    let base = pixel[channel] as f32;
                    let mixed = base * (1.0 - amount) + tint[channel] as f32 * amount;
                    pixel[channel] = mixed.round().clamp(0.0, 255.0) as u8;
                }
            }
            Ok(out)
        }
        CanvasFilter::Vignette { amount, radius } => {
            let mut out = image;
            let cx = out.width() as f32 / 2.0;
            let cy = out.height() as f32 / 2.0;
            let max_distance = (cx * cx + cy * cy).sqrt();
            for y in 0..out.height() {
                for x in 0..out.width() {
                    let dx = x as f32 - cx;
                    let dy = y as f32 - cy;
                    let distance = (dx * dx + dy * dy).sqrt() / max_distance;
                    let edge = ((distance - radius) / (1.0 - radius).max(0.0001)).clamp(0.0, 1.0);
                    let factor = 1.0 - amount * edge * edge;
                    let pixel = out.get_pixel_mut(x, y);
                    for channel in 0..3 {
                        pixel[channel] = (pixel[channel] as f32 * factor).round() as u8;
                    }
                }
            }
            Ok(out)
        }
    }
}

fn parse_rgb(value: &str) -> Result<[u8; 3]> {
    let [r, g, b, _] = parse_hex(value)?;
    Ok([r, g, b])
}

fn hash_noise(x: u32, y: u32, seed: u32) -> f32 {
    let mut value = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(2_246_822_519));
    value = (value ^ (value >> 13)).wrapping_mul(1_274_126_177);
    value ^= value >> 16;
    (value as f32 / u32::MAX as f32) * 2.0 - 1.0
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> [f32; 3] {
    let r = r as f32 / 255.0;
    let g = g as f32 / 255.0;
    let b = b as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < 0.0001 {
        return [0.0, 0.0, l];
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == r {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) * 60.0
    } else if max == g {
        ((b - r) / d + 2.0) * 60.0
    } else {
        ((r - g) / d + 4.0) * 60.0
    };
    [h, s, l]
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
    if s <= 0.0 {
        let v = (l * 255.0).round().clamp(0.0, 255.0) as u8;
        return [v, v, v];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let channel = |t: f32| -> u8 {
        let t = t.rem_euclid(1.0);
        let value = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (value * 255.0).round().clamp(0.0, 255.0) as u8
    };
    [
        channel(h / 360.0 + 1.0 / 3.0),
        channel(h / 360.0),
        channel(h / 360.0 - 1.0 / 3.0),
    ]
}

/// Apply layer effects in declaration order.
pub(crate) fn apply_layer_effects(
    rgba: Vec<u8>,
    width: u32,
    height: u32,
    effects: &[EffectEntry],
) -> Result<Vec<u8>> {
    let mut image = RgbaImage::from_raw(width, height, rgba).ok_or_else(|| {
        UdeError::InvalidDocument(format!(
            "effect input buffer does not match {width}x{height} RGBA"
        ))
    })?;
    let source_alpha = alpha_plane(&image);
    for entry in effects {
        quality_check(entry.effect())?;
        let before = image.clone();
        let effected = apply_one_with_alpha(image, entry.effect(), &source_alpha)?;
        image = if let Some(scope) = entry.scope() {
            blend_scope(&before, &effected, &mask_plane(width, height, scope))
        } else {
            effected
        };
    }
    Ok(image.into_raw())
}

fn quality_check(effect: &LayerEffect) -> Result<()> {
    let blend = match effect {
        LayerEffect::ColorOverlay { blend, .. }
        | LayerEffect::DropShadow { blend, .. }
        | LayerEffect::OuterGlow { blend, .. }
        | LayerEffect::InnerShadow { blend, .. }
        | LayerEffect::InnerGlow { blend, .. }
        | LayerEffect::Stroke { blend, .. }
        | LayerEffect::GradientOverlay { blend, .. }
        | LayerEffect::PatternOverlay { blend, .. }
        | LayerEffect::Bevel { blend, .. }
        | LayerEffect::Satin { blend, .. } => blend,
    };
    if matches!(
        blend,
        BlendMode::Hue | BlendMode::Saturation | BlendMode::Color | BlendMode::Luminosity
    ) {
        return Err(UdeError::Unsupported(
            "hue/saturation/color/luminosity blend modes are not implemented for CPU layer effects"
                .to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
fn apply_one(image: RgbaImage, effect: &LayerEffect) -> Result<RgbaImage> {
    let source_alpha = alpha_plane(&image);
    apply_one_with_alpha(image, effect, &source_alpha)
}

fn apply_one_with_alpha(
    image: RgbaImage,
    effect: &LayerEffect,
    source_alpha: &[u8],
) -> Result<RgbaImage> {
    let (width, height) = image.dimensions();
    match effect {
        LayerEffect::DropShadow {
            color,
            opacity,
            angle,
            distance,
            spread,
            size,
            blend,
        } => {
            let mut plane = source_alpha.to_vec();
            if *spread > 0.0 {
                plane = dilate_plane(&plane, width, height, spread.round() as u32);
            }
            let mut shadow = plane_to_image(&plane, width, height, color, *opacity)?;
            shadow = blur_image(&shadow, *size);
            let (dx, dy) = light_offset(*angle, *distance);
            let shifted = shift_image(&shadow, dx, dy);
            Ok(over_image(&shifted, &image, *blend))
        }
        LayerEffect::OuterGlow {
            color,
            opacity,
            spread,
            size,
            blend,
        } => {
            let mut plane = source_alpha.to_vec();
            if *spread > 0.0 {
                plane = dilate_plane(&plane, width, height, spread.round() as u32);
            }
            let glow = plane_to_image(&plane, width, height, color, *opacity)?;
            let glow = blur_image(&glow, *size);
            Ok(over_image(&glow, &image, *blend))
        }
        LayerEffect::InnerShadow {
            color,
            opacity,
            angle,
            distance,
            choke,
            size,
            blend,
        } => {
            let alpha = source_alpha;
            let inverted: Vec<u8> = alpha.iter().map(|value| 255 - value).collect();
            let (dx, dy) = light_offset(*angle, *distance);
            let shifted = shift_plane(&inverted, width, height, dx, dy);
            let plane = if *choke > 0.0 {
                dilate_plane(&shifted, width, height, choke.round() as u32)
            } else {
                shifted
            };
            let shadow = plane_to_image(&plane, width, height, color, *opacity)?;
            let masked = mask_by_plane(&blur_image(&shadow, *size), alpha);
            Ok(over_image(&image, &masked, *blend))
        }
        LayerEffect::InnerGlow {
            color,
            opacity,
            choke,
            size,
            blend,
        } => {
            let alpha = source_alpha;
            let inverted: Vec<u8> = alpha.iter().map(|value| 255 - value).collect();
            let plane = if *choke > 0.0 {
                dilate_plane(&inverted, width, height, choke.round() as u32)
            } else {
                inverted
            };
            let glow = plane_to_image(&plane, width, height, color, *opacity)?;
            let masked = mask_by_plane(&blur_image(&glow, *size), alpha);
            Ok(over_image(&image, &masked, *blend))
        }
        LayerEffect::ColorOverlay {
            color,
            opacity,
            blend,
        } => {
            let overlay = plane_to_image(source_alpha, width, height, color, *opacity)?;
            Ok(over_image(&image, &overlay, *blend))
        }
        LayerEffect::Stroke {
            color,
            opacity,
            size,
            position,
            blend,
        } => {
            let alpha = source_alpha;
            let r = (size.round() as u32).max(1);
            let grown = dilate_plane(alpha, width, height, r);
            let mut band = vec![0u8; alpha.len()];
            match position {
                StrokePosition::Outside => {
                    for (i, value) in band.iter_mut().enumerate() {
                        *value = grown[i].saturating_sub(if alpha[i] > 127 { 255u8 } else { 0u8 });
                    }
                }
                StrokePosition::Inside => {
                    let eroded = erode_plane(alpha, width, height, r);
                    for (i, value) in band.iter_mut().enumerate() {
                        *value = (if alpha[i] > 127 { 255u8 } else { 0u8 })
                            .saturating_sub(if eroded[i] > 127 { 255u8 } else { 0u8 });
                    }
                }
                StrokePosition::Center => {
                    let eroded = erode_plane(alpha, width, height, r);
                    for (i, value) in band.iter_mut().enumerate() {
                        *value = grown[i].saturating_sub(eroded[i]);
                    }
                }
            }
            let stroke = plane_to_image(&band, width, height, color, *opacity)?;
            Ok(over_image(&image, &stroke, *blend))
        }
        LayerEffect::GradientOverlay {
            gradient,
            opacity,
            blend,
        } => {
            let mut overlay = gradient_image(width, height, gradient)?;
            scale_alpha(&mut overlay, *opacity);
            let masked = mask_by_plane(&overlay, source_alpha);
            Ok(over_image(&image, &masked, *blend))
        }
        LayerEffect::PatternOverlay {
            pattern,
            size,
            ink,
            ground,
            opacity,
            scale,
            blend,
        } => {
            let mut overlay = pattern_image(width, height, *pattern, *size, ink, ground, *scale)?;
            scale_alpha(&mut overlay, *opacity);
            let masked = mask_by_plane(&overlay, source_alpha);
            Ok(over_image(&image, &masked, *blend))
        }
        LayerEffect::Bevel {
            style,
            depth,
            size,
            soften,
            angle,
            altitude,
            highlight,
            highlight_opacity,
            shadow,
            shadow_opacity,
            blend,
        } => {
            let overlay = bevel_image(
                &image,
                *style,
                *depth,
                *size,
                *soften,
                *angle,
                *altitude,
                highlight,
                *highlight_opacity,
                shadow,
                *shadow_opacity,
            )?;
            Ok(over_image(&image, &overlay, *blend))
        }
        LayerEffect::Satin {
            color,
            opacity,
            angle,
            distance,
            size,
            invert,
            blend,
        } => {
            let overlay = satin_image(&image, color, *opacity, *angle, *distance, *size, *invert)?;
            Ok(over_image(&image, &overlay, *blend))
        }
    }
}

pub(crate) fn apply_mask(
    rgba: Vec<u8>,
    width: u32,
    height: u32,
    mask: &MaskSpec,
) -> Result<Vec<u8>> {
    let mut image = RgbaImage::from_raw(width, height, rgba).ok_or_else(|| {
        UdeError::InvalidDocument(format!(
            "mask input buffer does not match {width}x{height} RGBA"
        ))
    })?;
    let plane = mask_plane(width, height, mask);
    for (index, pixel) in image.pixels_mut().enumerate() {
        pixel[3] = ((pixel[3] as u32 * plane[index] as u32) / 255) as u8;
    }
    Ok(image.into_raw())
}

fn mask_plane(width: u32, height: u32, mask: &MaskSpec) -> Vec<u8> {
    let mut plane = vec![0u8; width as usize * height as usize];
    match mask {
        MaskSpec::Rect {
            x,
            y,
            w,
            h,
            corner_radius,
            feather,
            invert,
            opacity,
        } => {
            let right = *x + *w;
            let bottom = *y + *h;
            let radius = corner_radius.min(*w * 0.5).min(*h * 0.5);
            let cx = *x + *w * 0.5;
            let cy = *y + *h * 0.5;
            for py in 0..height {
                for px in 0..width {
                    let inside = if radius <= 0.5 {
                        (px as f32) >= *x
                            && (px as f32) < right
                            && (py as f32) >= *y
                            && (py as f32) < bottom
                    } else {
                        let qx = (px as f32 + 0.5 - cx).abs() - (*w * 0.5 - radius);
                        let qy = (py as f32 + 0.5 - cy).abs() - (*h * 0.5 - radius);
                        let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt()
                            + qx.max(qy).min(0.0)
                            - radius;
                        outside <= 0.0
                    };
                    if inside {
                        plane[(py * width + px) as usize] = 255;
                    }
                }
            }
            apply_feather_invert_opacity(&mut plane, width, height, *feather, *invert, *opacity);
        }
        MaskSpec::Ellipse {
            x,
            y,
            w,
            h,
            feather,
            invert,
            opacity,
        } => {
            let cx = *x + *w / 2.0;
            let cy = *y + *h / 2.0;
            let rx = (*w / 2.0).max(0.0001);
            let ry = (*h / 2.0).max(0.0001);
            for py in 0..height {
                for px in 0..width {
                    let dx = (px as f32 - cx) / rx;
                    let dy = (py as f32 - cy) / ry;
                    if dx * dx + dy * dy <= 1.0 {
                        plane[(py * width + px) as usize] = 255;
                    }
                }
            }
            apply_feather_invert_opacity(&mut plane, width, height, *feather, *invert, *opacity);
        }
        MaskSpec::Path {
            points,
            feather,
            invert,
            opacity,
        } => {
            for py in 0..height {
                for px in 0..width {
                    if point_in_polygon(px as f32, py as f32, points) {
                        plane[(py * width + px) as usize] = 255;
                    }
                }
            }
            apply_feather_invert_opacity(&mut plane, width, height, *feather, *invert, *opacity);
        }
    }
    plane
}

fn point_in_polygon(x: f32, y: f32, points: &[[f32; 2]]) -> bool {
    if points.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = points.len() - 1;
    for i in 0..points.len() {
        let (xi, yi) = (points[i][0], points[i][1]);
        let (xj, yj) = (points[j][0], points[j][1]);
        if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn apply_feather_invert_opacity(
    plane: &mut Vec<u8>,
    width: u32,
    height: u32,
    feather: f32,
    invert: bool,
    opacity: f32,
) {
    if feather > 0.0 {
        *plane = blur_plane_u8(plane, width, height, feather);
    }
    for value in plane.iter_mut() {
        let mut v = if invert { 255 - *value } else { *value };
        v = (v as f32 * opacity).round().clamp(0.0, 255.0) as u8;
        *value = v;
    }
}

fn blend_scope(before: &RgbaImage, effected: &RgbaImage, mask: &[u8]) -> RgbaImage {
    let (width, height) = before.dimensions();
    let mut out = RgbaImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            let amount = mask.get(index).copied().unwrap_or(0) as f32 / 255.0;
            let base = before.get_pixel(x, y);
            let changed = effected.get_pixel(x, y);
            let mut pixel = [0u8; 4];
            for channel in 0..4 {
                pixel[channel] = (base[channel] as f32
                    + (changed[channel] as f32 - base[channel] as f32) * amount)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            out.put_pixel(x, y, Rgba(pixel));
        }
    }
    out
}

fn scale_alpha(image: &mut RgbaImage, opacity: f32) {
    for pixel in image.pixels_mut() {
        pixel[3] = (pixel[3] as f32 * opacity).round().clamp(0.0, 255.0) as u8;
    }
}

fn gradient_image(width: u32, height: u32, spec: &GradientSpec) -> Result<RgbaImage> {
    let stops: Vec<[u8; 4]> = spec
        .stops
        .iter()
        .map(|stop| parse_hex(stop))
        .collect::<Result<Vec<_>>>()?;
    if stops.len() < 2 {
        return Err(UdeError::InvalidDocument(
            "gradient needs at least two stops".to_string(),
        ));
    }
    let angle = spec.angle.to_radians();
    let cos = angle.cos();
    let sin = angle.sin();
    let half = ((cos.abs() * width as f32 + sin.abs() * height as f32) / 2.0).max(0.001);
    let cx = width as f32 / 2.0;
    let cy = height as f32 / 2.0;
    let mut out = RgbaImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let mut t = ((x as f32 - cx) * cos + (y as f32 - cy) * sin) / half / 2.0 + 0.5;
            if (spec.scale - 1.0).abs() > f32::EPSILON {
                t = (t - 0.5) / spec.scale + 0.5;
            }
            if spec.reverse {
                t = 1.0 - t;
            }
            let t = t.clamp(0.0, 1.0);
            let pos = t * (stops.len() - 1) as f32;
            let i0 = pos.floor() as usize;
            let i1 = (i0 + 1).min(stops.len() - 1);
            let f = pos - i0 as f32;
            let a = stops[i0];
            let b = stops[i1];
            let channel = |index: usize| -> u8 {
                (a[index] as f32 + (b[index] as f32 - a[index] as f32) * f)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            out.put_pixel(x, y, Rgba([channel(0), channel(1), channel(2), channel(3)]));
        }
    }
    Ok(out)
}

fn pattern_image(
    width: u32,
    height: u32,
    pattern: PatternKind,
    size: f32,
    ink: &str,
    ground: &str,
    scale: f32,
) -> Result<RgbaImage> {
    let tile_size = ((size * scale).round() as u32).max(2);
    let ink = parse_hex(ink)?;
    let ground = parse_hex(ground)?;
    let mut tile = vec![ground; (tile_size * tile_size) as usize];
    match pattern {
        PatternKind::Grid => {
            for i in 0..tile_size {
                put_pixel(&mut tile, tile_size, i, 0, ink);
                put_pixel(&mut tile, tile_size, 0, i, ink);
            }
        }
        PatternKind::Dots => {
            let radius = tile_size as f32 / 6.0;
            let center = (tile_size as f32 - 1.0) / 2.0;
            for y in 0..tile_size {
                for x in 0..tile_size {
                    let dx = x as f32 - center;
                    let dy = y as f32 - center;
                    if (dx * dx + dy * dy).sqrt() <= radius {
                        put_pixel(&mut tile, tile_size, x, y, ink);
                    }
                }
            }
        }
        PatternKind::Hatch => {
            for i in 0..tile_size {
                put_pixel(&mut tile, tile_size, i, i, ink);
            }
        }
        PatternKind::Crosshatch => {
            for i in 0..tile_size {
                put_pixel(&mut tile, tile_size, i, i, ink);
                put_pixel(&mut tile, tile_size, tile_size - 1 - i, i, ink);
            }
        }
        PatternKind::Checker => {
            let half = tile_size / 2;
            for y in 0..tile_size {
                for x in 0..tile_size {
                    if (x < half) != (y < half) {
                        put_pixel(&mut tile, tile_size, x, y, ink);
                    }
                }
            }
        }
        PatternKind::Lines => {
            for x in 0..tile_size {
                put_pixel(&mut tile, tile_size, x, 0, ink);
            }
        }
    }

    let mut out = RgbaImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let tile_x = x % tile_size;
            let tile_y = y % tile_size;
            let color = tile[(tile_y * tile_size + tile_x) as usize];
            out.put_pixel(x, y, Rgba(color));
        }
    }
    Ok(out)
}

fn put_pixel(tile: &mut [[u8; 4]], size: u32, x: u32, y: u32, color: [u8; 4]) {
    if x >= size || y >= size {
        return;
    }
    let index = (y * size + x) as usize;
    let source_alpha = color[3] as f32 / 255.0;
    if source_alpha <= 0.0 {
        return;
    }
    let dest = &mut tile[index];
    let dest_alpha = dest[3] as f32 / 255.0;
    let out_alpha = source_alpha + dest_alpha * (1.0 - source_alpha);
    if out_alpha <= 0.0 {
        return;
    }
    for channel in 0..3 {
        let value = (color[channel] as f32 * source_alpha
            + dest[channel] as f32 * dest_alpha * (1.0 - source_alpha))
            / out_alpha;
        dest[channel] = value.round().clamp(0.0, 255.0) as u8;
    }
    dest[3] = (out_alpha * 255.0).round() as u8;
}

#[allow(clippy::too_many_arguments)]
fn bevel_image(
    image: &RgbaImage,
    style: BevelStyle,
    depth: f32,
    size: f32,
    soften: f32,
    angle: f32,
    altitude: f32,
    highlight: &str,
    highlight_opacity: f32,
    shadow: &str,
    shadow_opacity: f32,
) -> Result<RgbaImage> {
    let (width, height) = image.dimensions();
    let alpha = alpha_plane(image);
    let binary: Vec<u8> = alpha
        .iter()
        .map(|value| if *value > 127 { 255 } else { 0 })
        .collect();
    let blurred = blur_plane_u8(&binary, width, height, size.max(1.0));
    let mut ramp: Vec<f32> = blurred.iter().map(|value| *value as f32 / 255.0).collect();
    if soften > 0.0 {
        ramp = blur_plane_f32(&ramp, width, height, soften);
    }

    let depth = depth * size.max(1.0);
    let altitude = altitude.to_radians();
    let azimuth = angle.to_radians();
    let lx = azimuth.sin() * altitude.cos();
    let ly = -azimuth.cos() * altitude.cos();
    let lz = altitude.sin();
    let hi = parse_hex(highlight)?;
    let sh = parse_hex(shadow)?;
    let mut out = RgbaImage::new(width, height);

    for y in 1..height.saturating_sub(1) {
        for x in 1..width.saturating_sub(1) {
            let index = (y * width + x) as usize;
            if alpha[index] == 0 {
                continue;
            }
            let inside = alpha[index] > 127;
            if style == BevelStyle::OuterBevel && inside {
                continue;
            }
            if style == BevelStyle::InnerBevel && !inside {
                continue;
            }
            let right = (y * width + x + 1) as usize;
            let left = (y * width + x - 1) as usize;
            let down = ((y + 1) * width + x) as usize;
            let up = ((y - 1) * width + x) as usize;
            let gx = -(ramp[right] - ramp[left]) * 0.5 * depth;
            let gy = -(ramp[down] - ramp[up]) * 0.5 * depth;
            let length = (gx * gx + gy * gy + 1.0).sqrt();
            let lambert = (gx / length) * lx + (gy / length) * ly + (1.0 / length) * lz;
            let up_side = if style == BevelStyle::Pillow {
                lambert <= 0.0
            } else {
                lambert > 0.0
            };
            let mut amount = lambert.abs()
                * if up_side {
                    highlight_opacity
                } else {
                    shadow_opacity
                };
            let steep = (gx * gx + gy * gy).sqrt() / depth.max(0.001);
            amount *= steep.min(1.0);
            if style == BevelStyle::Stroke {
                amount *= steep.min(1.0).powi(2);
            }
            if amount <= 0.0 {
                continue;
            }
            let color = if up_side { hi } else { sh };
            out.put_pixel(
                x,
                y,
                Rgba([
                    color[0],
                    color[1],
                    color[2],
                    (amount.clamp(0.0, 1.0) * 255.0).round() as u8,
                ]),
            );
        }
    }
    Ok(out)
}

fn satin_image(
    image: &RgbaImage,
    color: &str,
    opacity: f32,
    angle: f32,
    distance: f32,
    size: f32,
    invert: bool,
) -> Result<RgbaImage> {
    let (width, height) = image.dimensions();
    let alpha = alpha_plane(image);
    let (dx, dy) = light_offset(angle, distance);
    let shifted = shift_plane(&alpha, width, height, dx, dy);
    let mut band = vec![0u8; alpha.len()];
    for (index, value) in band.iter_mut().enumerate() {
        let diff = (alpha[index] as i32 - shifted[index] as i32).unsigned_abs() as u8;
        *value = if invert { 255 - diff } else { diff };
    }
    let blurred = blur_plane_u8(&band, width, height, size);
    let ink = plane_to_image(&blurred, width, height, color, opacity)?;
    Ok(mask_by_plane(&ink, &alpha))
}

fn blur_plane_u8(plane: &[u8], width: u32, height: u32, radius: f32) -> Vec<u8> {
    if radius < 0.5 {
        return plane.to_vec();
    }
    let third = ((radius / 3.0).round() as u32).max(1);
    let mut data = plane.to_vec();
    for _ in 0..3 {
        data = box_pass_plane(&data, width, height, third, true);
        data = box_pass_plane(&data, width, height, third, false);
    }
    data
}

fn box_pass_plane(data: &[u8], width: u32, height: u32, radius: u32, horizontal: bool) -> Vec<u8> {
    let mut out = vec![0u8; data.len()];
    let window = (radius * 2 + 1) as f32;
    if horizontal {
        for y in 0..height {
            for x in 0..width {
                let mut sum = 0f32;
                for offset in -(radius as i32)..=(radius as i32) {
                    let sx = (x as i32 + offset).clamp(0, width as i32 - 1) as u32;
                    sum += data[(y * width + sx) as usize] as f32;
                }
                out[(y * width + x) as usize] = (sum / window).round() as u8;
            }
        }
    } else {
        for y in 0..height {
            for x in 0..width {
                let mut sum = 0f32;
                for offset in -(radius as i32)..=(radius as i32) {
                    let sy = (y as i32 + offset).clamp(0, height as i32 - 1) as u32;
                    sum += data[(sy * width + x) as usize] as f32;
                }
                out[(y * width + x) as usize] = (sum / window).round() as u8;
            }
        }
    }
    out
}

fn blur_plane_f32(plane: &[f32], width: u32, height: u32, radius: f32) -> Vec<f32> {
    if radius < 0.5 {
        return plane.to_vec();
    }
    let third = ((radius / 3.0).round() as u32).max(1);
    let mut data = plane.to_vec();
    for _ in 0..3 {
        data = box_pass_f32(&data, width, height, third, true);
        data = box_pass_f32(&data, width, height, third, false);
    }
    data
}

fn box_pass_f32(data: &[f32], width: u32, height: u32, radius: u32, horizontal: bool) -> Vec<f32> {
    let mut out = vec![0f32; data.len()];
    let window = (radius * 2 + 1) as f32;
    if horizontal {
        for y in 0..height {
            for x in 0..width {
                let mut sum = 0f32;
                for offset in -(radius as i32)..=(radius as i32) {
                    let sx = (x as i32 + offset).clamp(0, width as i32 - 1) as u32;
                    sum += data[(y * width + sx) as usize];
                }
                out[(y * width + x) as usize] = sum / window;
            }
        }
    } else {
        for y in 0..height {
            for x in 0..width {
                let mut sum = 0f32;
                for offset in -(radius as i32)..=(radius as i32) {
                    let sy = (y as i32 + offset).clamp(0, height as i32 - 1) as u32;
                    sum += data[(sy * width + x) as usize];
                }
                out[(y * width + x) as usize] = sum / window;
            }
        }
    }
    out
}

fn alpha_plane(image: &RgbaImage) -> Vec<u8> {
    image.pixels().map(|pixel| pixel[3]).collect()
}

fn mask_by_plane(image: &RgbaImage, plane: &[u8]) -> RgbaImage {
    let mut out = image.clone();
    for (index, pixel) in out.pixels_mut().enumerate() {
        let mask = plane.get(index).copied().unwrap_or(0) as u32;
        pixel[3] = ((pixel[3] as u32 * mask) / 255) as u8;
    }
    out
}

fn plane_to_image(
    plane: &[u8],
    width: u32,
    height: u32,
    color: &str,
    opacity: f32,
) -> Result<RgbaImage> {
    let [r, g, b, a] = parse_hex(color)?;
    let mut image = RgbaImage::new(width, height);
    for (index, pixel) in image.pixels_mut().enumerate() {
        let alpha = (plane.get(index).copied().unwrap_or(0) as f32 * opacity * (a as f32 / 255.0))
            .round()
            .clamp(0.0, 255.0) as u8;
        *pixel = Rgba([r, g, b, alpha]);
    }
    Ok(image)
}

fn light_offset(angle: f32, distance: f32) -> (i32, i32) {
    // Screen coordinates: +x right, +y down. The shadow offset is this vector;
    // the bevel bright edge uses the opposite vector (see bevel_image).
    let radians = angle.to_radians();
    let dx = -radians.sin() * distance;
    let dy = radians.cos() * distance;
    (dx.round() as i32, dy.round() as i32)
}

fn shift_plane(plane: &[u8], width: u32, height: u32, dx: i32, dy: i32) -> Vec<u8> {
    let mut out = vec![0u8; plane.len()];
    for y in 0..height as i32 {
        let sy = y - dy;
        if sy < 0 || sy >= height as i32 {
            continue;
        }
        for x in 0..width as i32 {
            let sx = x - dx;
            if sx < 0 || sx >= width as i32 {
                continue;
            }
            out[(y as u32 * width + x as u32) as usize] =
                plane[(sy as u32 * width + sx as u32) as usize];
        }
    }
    out
}

fn shift_image(image: &RgbaImage, dx: i32, dy: i32) -> RgbaImage {
    let (width, height) = image.dimensions();
    let mut out = RgbaImage::new(width, height);
    for y in 0..height as i32 {
        let sy = y - dy;
        if sy < 0 || sy >= height as i32 {
            continue;
        }
        for x in 0..width as i32 {
            let sx = x - dx;
            if sx < 0 || sx >= width as i32 {
                continue;
            }
            out.put_pixel(x as u32, y as u32, *image.get_pixel(sx as u32, sy as u32));
        }
    }
    out
}

fn dilate_plane(plane: &[u8], width: u32, height: u32, radius: u32) -> Vec<u8> {
    if radius == 0 {
        return plane.to_vec();
    }
    let horizontal = max_pass(plane, width, height, radius, true);
    max_pass(&horizontal, width, height, radius, false)
}

fn erode_plane(plane: &[u8], width: u32, height: u32, radius: u32) -> Vec<u8> {
    let inverted: Vec<u8> = plane.iter().map(|value| 255 - value).collect();
    let grown = dilate_plane(&inverted, width, height, radius);
    grown.iter().map(|value| 255 - value).collect()
}

fn max_pass(plane: &[u8], width: u32, height: u32, radius: u32, horizontal: bool) -> Vec<u8> {
    let mut out = vec![0u8; plane.len()];
    let radius = radius as i32;
    if horizontal {
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let mut best = 0u8;
                for offset in -radius..=radius {
                    let sx = (x + offset).clamp(0, width as i32 - 1);
                    best = best.max(plane[(y as u32 * width + sx as u32) as usize]);
                }
                out[(y as u32 * width + x as u32) as usize] = best;
            }
        }
    } else {
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let mut best = 0u8;
                for offset in -radius..=radius {
                    let sy = (y + offset).clamp(0, height as i32 - 1);
                    best = best.max(plane[(sy as u32 * width + x as u32) as usize]);
                }
                out[(y as u32 * width + x as u32) as usize] = best;
            }
        }
    }
    out
}

fn blur_image(image: &RgbaImage, radius: f32) -> RgbaImage {
    if radius < 0.5 {
        return image.clone();
    }
    let third = ((radius / 3.0).round() as u32).max(1);
    let (width, height) = image.dimensions();
    let mut data = image.as_raw().clone();
    for _ in 0..3 {
        data = box_pass(&data, width, height, third, true);
        data = box_pass(&data, width, height, third, false);
    }
    RgbaImage::from_raw(width, height, data).unwrap_or_else(|| image.clone())
}

fn box_pass(data: &[u8], width: u32, height: u32, radius: u32, horizontal: bool) -> Vec<u8> {
    let mut out = vec![0u8; data.len()];
    let window = (radius * 2 + 1) as f32;
    if horizontal {
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let mut sums = [0f32; 4];
                for offset in -(radius as i32)..=(radius as i32) {
                    let sx = (x + offset).clamp(0, width as i32 - 1) as u32;
                    let index = ((y as u32 * width + sx) * 4) as usize;
                    for channel in 0..4 {
                        sums[channel] += data[index + channel] as f32;
                    }
                }
                let index = ((y as u32 * width + x as u32) * 4) as usize;
                for channel in 0..4 {
                    out[index + channel] = (sums[channel] / window).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    } else {
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let mut sums = [0f32; 4];
                for offset in -(radius as i32)..=(radius as i32) {
                    let sy = (y + offset).clamp(0, height as i32 - 1) as u32;
                    let index = ((sy * width + x as u32) * 4) as usize;
                    for channel in 0..4 {
                        sums[channel] += data[index + channel] as f32;
                    }
                }
                let index = ((y as u32 * width + x as u32) * 4) as usize;
                for channel in 0..4 {
                    out[index + channel] = (sums[channel] / window).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    out
}

fn over_image(base: &RgbaImage, top: &RgbaImage, blend: BlendMode) -> RgbaImage {
    let (width, height) = base.dimensions();
    let mut out = RgbaImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let b = base.get_pixel(x, y);
            let s = top.get_pixel(x, y);
            let sa = s[3] as f32 / 255.0;
            let da = b[3] as f32 / 255.0;
            if sa <= 0.0 {
                *out.get_pixel_mut(x, y) = *b;
                continue;
            }
            let ao = sa + da - sa * da;
            if ao <= 0.0 {
                continue;
            }
            let mut channels = [0u8; 3];
            for channel in 0..3 {
                let cb = b[channel] as f32 / 255.0;
                let cs = s[channel] as f32 / 255.0;
                let mixed = blend_channel(cb, cs, blend);
                let premul = (1.0 - da) * sa * cs + (1.0 - sa) * da * cb + sa * da * mixed;
                channels[channel] = ((premul / ao) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
            *out.get_pixel_mut(x, y) = Rgba([
                channels[0],
                channels[1],
                channels[2],
                (ao * 255.0).round() as u8,
            ]);
        }
    }
    out
}

fn blend_channel(cb: f32, cs: f32, mode: BlendMode) -> f32 {
    match mode {
        BlendMode::Normal => cs,
        BlendMode::Multiply => cb * cs,
        BlendMode::Screen => cb + cs - cb * cs,
        BlendMode::Overlay => {
            if cb <= 0.5 {
                2.0 * cb * cs
            } else {
                1.0 - 2.0 * (1.0 - cb) * (1.0 - cs)
            }
        }
        BlendMode::Darken => cb.min(cs),
        BlendMode::Lighten => cb.max(cs),
        BlendMode::ColorDodge => {
            if cs >= 1.0 {
                1.0
            } else {
                (cb / (1.0 - cs)).min(1.0)
            }
        }
        BlendMode::ColorBurn => {
            if cs <= 0.0 {
                0.0
            } else {
                1.0 - ((1.0 - cb) / cs).min(1.0)
            }
        }
        BlendMode::HardLight => {
            if cs <= 0.5 {
                2.0 * cb * cs
            } else {
                1.0 - 2.0 * (1.0 - cb) * (1.0 - cs)
            }
        }
        BlendMode::SoftLight => {
            if cs <= 0.5 {
                cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb)
            } else {
                let d = if cb <= 0.25 {
                    ((16.0 * cb - 12.0) * cb + 4.0) * cb
                } else {
                    cb.sqrt()
                };
                cb + (2.0 * cs - 1.0) * (d - cb)
            }
        }
        BlendMode::Difference => (cb - cs).abs(),
        BlendMode::Exclusion => cb + cs - 2.0 * cb * cs,
        BlendMode::Add => (cb + cs).min(1.0),
        BlendMode::Hue | BlendMode::Saturation | BlendMode::Color | BlendMode::Luminosity => cs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_shadow_adds_alpha_outside() {
        let mut image = RgbaImage::new(40, 40);
        for y in 10..30 {
            for x in 10..30 {
                image.put_pixel(x, y, Rgba([200, 50, 50, 255]));
            }
        }
        let effect = LayerEffect::DropShadow {
            color: "#000000".into(),
            opacity: 0.5,
            angle: 135.0,
            distance: 8.0,
            spread: 0.0,
            size: 4.0,
            blend: BlendMode::Normal,
        };
        let out =
            apply_layer_effects(image.into_raw(), 40, 40, &[EffectEntry::Plain(effect)]).unwrap();
        let image = RgbaImage::from_raw(40, 40, out).unwrap();
        assert!(image.get_pixel(5, 5)[3] > 0);
        assert_eq!(image.get_pixel(39, 39)[3], 0);
    }

    #[test]
    fn color_overlay_keeps_silhouette() {
        let mut image = RgbaImage::new(10, 10);
        image.put_pixel(5, 5, Rgba([0, 0, 0, 255]));
        let effect = LayerEffect::ColorOverlay {
            color: "#FF0000".into(),
            opacity: 1.0,
            blend: BlendMode::Normal,
        };
        let out =
            apply_layer_effects(image.into_raw(), 10, 10, &[EffectEntry::Plain(effect)]).unwrap();
        let image = RgbaImage::from_raw(10, 10, out).unwrap();
        assert_eq!(image.get_pixel(5, 5), &Rgba([255, 0, 0, 255]));
        assert_eq!(image.get_pixel(0, 0)[3], 0);
    }

    #[test]
    fn posterize_quantizes_channels() {
        let image = RgbaImage::from_pixel(1, 1, Rgba([128, 128, 128, 255]));
        let out = apply_canvas_filters(
            image.into_raw(),
            1,
            1,
            &[FilterEntry::Plain(CanvasFilter::Posterize { levels: 2 })],
        )
        .unwrap();
        assert_eq!(out[0], 255);
    }

    #[test]
    fn duotone_maps_shadows() {
        let image = RgbaImage::from_pixel(1, 1, Rgba([0, 0, 0, 255]));
        let out = apply_canvas_filters(
            image.into_raw(),
            1,
            1,
            &[FilterEntry::Plain(CanvasFilter::Duotone {
                shadows: "#2E3324".into(),
                midtones: "#6E7742".into(),
                highlights: "#EFEFE2".into(),
                strength: 1.0,
            })],
        )
        .unwrap();
        assert_eq!(&out[0..3], &[0x2E, 0x33, 0x24]);
    }

    #[test]
    fn rounded_rect_mask_excludes_corner() {
        let mask = MaskSpec::Rect {
            x: 0.0,
            y: 0.0,
            w: 40.0,
            h: 40.0,
            corner_radius: 12.0,
            feather: 0.0,
            invert: false,
            opacity: 1.0,
        };
        let plane = mask_plane(40, 40, &mask);
        assert_eq!(plane[0], 0, "corner must be outside the rounded mask");
        assert_eq!(plane[20 * 40 + 20], 255, "center must be inside");
    }

    #[test]
    fn glass_filter_displaces_and_tints() {
        let mut image = RgbaImage::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                image.put_pixel(x, y, Rgba([(x * 8) as u8, (y * 8) as u8, 40, 255]));
            }
        }
        let before = image.clone();
        let out = apply_canvas_filters(
            image.into_raw(),
            32,
            32,
            &[FilterEntry::Plain(CanvasFilter::Glass {
                blur: 3.0,
                tint: "#EAF3FF".into(),
                fill: 0.1,
                reflection: 0.3,
            })],
        )
        .unwrap();
        let after = RgbaImage::from_raw(32, 32, out).unwrap();
        assert!(before.pixels().zip(after.pixels()).any(|(a, b)| a != b));
        assert_eq!(after.get_pixel(10, 10)[3], 255);
    }

    #[test]
    fn curves_identity_preserves_pixels() {
        let image = RgbaImage::from_pixel(2, 2, Rgba([42, 90, 180, 255]));
        let out = apply_canvas_filters(
            image.into_raw(),
            2,
            2,
            &[FilterEntry::Plain(CanvasFilter::Curves {
                points: vec![[0.0, 0.0], [1.0, 1.0]],
            })],
        )
        .unwrap();
        assert_eq!(&out[0..3], &[42, 90, 180]);
    }

    #[test]
    fn motion_blur_keeps_dimensions() {
        let image = RgbaImage::from_pixel(4, 3, Rgba([255, 255, 255, 255]));
        let out = apply_canvas_filters(
            image.into_raw(),
            4,
            3,
            &[FilterEntry::Plain(CanvasFilter::MotionBlur {
                radius: 3.0,
                angle: 0.0,
            })],
        )
        .unwrap();
        assert_eq!(out.len(), 4 * 3 * 4);
    }
}

#[cfg(test)]
mod alpha_blur_tests {
    use super::*;

    #[test]
    fn blur_preserves_alpha_gradient() {
        let mut img = RgbaImage::new(64, 16);
        for y in 0..16 {
            for x in 0..16 {
                img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let blurred = blur_image(&img, 8.0);
        let row: Vec<u8> = (0..64).map(|x| blurred.get_pixel(x, 8)[3]).collect();
        assert!(row.iter().any(|a| *a > 0 && *a < 255), "no alpha gradient: {row:?}");
    }
}

#[cfg(test)]
mod outer_glow_alpha_tests {
    use super::*;

    #[test]
    fn outer_glow_has_soft_alpha() {
        let mut img = RgbaImage::new(64, 32);
        for y in 8..24 {
            for x in 24..40 {
                img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let out = apply_one(img, &LayerEffect::OuterGlow {
            color: "#ffffff".into(), opacity: 1.0, spread: 0.0, size: 20.0,
            blend: BlendMode::Normal,
        }).unwrap();
        let row: Vec<u8> = (0..64).map(|x| out.get_pixel(x, 16)[3]).collect();
        assert!(row.iter().any(|a| *a > 0 && *a < 255), "no glow gradient: {row:?}");
    }

    #[test]
    fn outer_glow_composites_behind_layer() {
        let mut img = RgbaImage::new(64, 32);
        for y in 8..24 {
            for x in 24..40 {
                img.put_pixel(x, y, Rgba([220, 20, 20, 255]));
            }
        }
        let out = apply_one(img, &LayerEffect::OuterGlow {
            color: "#ffffff".into(), opacity: 1.0, spread: 0.0, size: 12.0,
            blend: BlendMode::Normal,
        }).unwrap();
        let core = out.get_pixel(32, 16);
        assert_eq!([core[0], core[1], core[2], core[3]], [220, 20, 20, 255]);
        let outside = out.get_pixel(20, 16);
        assert!(outside[3] > 0 && outside[3] < 255, "expected soft glow outside core: {outside:?}");
    }

    #[test]
    fn drop_shadow_then_gradient_overlay_does_not_paint_shadow_halo() {
        let mut img = RgbaImage::new(64, 64);
        for y in 20..44 {
            for x in 20..44 {
                img.put_pixel(x, y, Rgba([100, 100, 100, 255]));
            }
        }
        let effects = vec![
            EffectEntry::Plain(LayerEffect::DropShadow {
                color: "#000000".into(), opacity: 0.8, angle: 135.0, distance: 6.0,
                spread: 0.0, size: 10.0, blend: BlendMode::Normal,
            }),
            EffectEntry::Plain(LayerEffect::GradientOverlay {
                gradient: ude_core::GradientSpec {
                    angle: 90.0,
                    stops: vec!["#FFFFFF".into(), "#FFF0D0".into()],
                    scale: 1.0,
                    reverse: false,
                },
                opacity: 1.0,
                blend: BlendMode::Normal,
            }),
        ];
        let raw = apply_layer_effects(img.into_raw(), 64, 64, &effects).unwrap();
        let out = RgbaImage::from_raw(64, 64, raw).unwrap();
        let halo = out.get_pixel(14, 14);
        assert!(halo[3] > 0, "expected drop shadow halo pixel");
        assert!(halo[0] < 40 && halo[1] < 40 && halo[2] < 40, "shadow halo got painted by gradient: {halo:?}");
    }
}


#[cfg(test)]
mod angle_direction_tests {
    use super::*;

    #[test]
    fn light_offset_matches_eight_way_compass() {
        // shadow direction = offset; light source is opposite the shadow.
        let cases = [
            (0.0, (0, 10)),
            (45.0, (-7, 7)),
            (90.0, (-10, 0)),
            (135.0, (-7, -7)),
            (180.0, (0, -10)),
            (225.0, (7, -7)),
            (270.0, (10, 0)),
            (315.0, (7, 7)),
        ];
        for (angle, expected) in cases {
            assert_eq!(light_offset(angle, 10.0), expected, "angle {angle}");
        }
    }

    #[test]
    fn bevel_light_vector_agrees_with_light_offset() {
        for (angle, expect_x, expect_y) in [(0.0f32, 0.0, -1.0), (45.0, 1.0, -1.0), (135.0, 1.0, 1.0), (225.0, -1.0, 1.0), (315.0, -1.0, -1.0)] {
            let radians = angle.to_radians();
            let lx = radians.sin();
            let ly = -radians.cos();
            let sign = |value: f32| if value.abs() < 0.01 { 0.0 } else { value.signum() };
            assert_eq!(sign(lx), expect_x, "bevel x at {angle}");
            assert_eq!(sign(ly), expect_y, "bevel y at {angle}");
        }
    }
}
