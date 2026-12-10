//! Colour parsing: `#RRGGBB` / `#RRGGBBAA` sRGB to linear RGBA.

use crate::error::{Result, UdeError};

/// Parse `#RGB`, `#RRGGBB`, `#RRGGBBAA` (the leading `#` is optional).
pub fn parse_hex(input: &str) -> Result<[u8; 4]> {
    let s = input.trim().trim_start_matches('#');
    let (rgb, alpha) = match s.len() {
        3 => {
            let r = hex_short(&s[0..1])?;
            let g = hex_short(&s[1..2])?;
            let b = hex_short(&s[2..3])?;
            ([r, g, b], 255)
        }
        4 => {
            let r = hex_short(&s[0..1])?;
            let g = hex_short(&s[1..2])?;
            let b = hex_short(&s[2..3])?;
            let a = hex_short(&s[3..4])?;
            ([r, g, b], a)
        }
        6 => {
            let r = hex_pair(&s[0..2])?;
            let g = hex_pair(&s[2..4])?;
            let b = hex_pair(&s[4..6])?;
            ([r, g, b], 255)
        }
        8 => {
            let r = hex_pair(&s[0..2])?;
            let g = hex_pair(&s[2..4])?;
            let b = hex_pair(&s[4..6])?;
            let a = hex_pair(&s[6..8])?;
            ([r, g, b], a)
        }
        _ => {
            return Err(UdeError::InvalidColor(format!(
                "\"{input}\" is not #RGB, #RRGGBB or #RRGGBBAA"
            )));
        }
    };
    Ok([rgb[0], rgb[1], rgb[2], alpha])
}

fn hex_pair(s: &str) -> Result<u8> {
    u8::from_str_radix(s, 16)
        .map_err(|_| UdeError::InvalidColor(format!("\"{s}\" is not a hex byte")))
}

fn hex_short(s: &str) -> Result<u8> {
    let c = s
        .chars()
        .next()
        .ok_or_else(|| UdeError::InvalidColor("empty hex digit".to_string()))?;
    let pair = format!("{c}{c}");
    hex_pair(&pair)
}

/// sRGB component (0..=1) to linear.
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Parse a hex colour into sRGB-encoded RGBA (0..=1), for 2D sRGB working space.
pub fn hex_to_srgb_rgba(input: &str) -> Result<[f32; 4]> {
    let [r, g, b, a] = parse_hex(input)?;
    Ok([
        r as f32 / 255.0,
        g as f32 / 255.0,
        b as f32 / 255.0,
        a as f32 / 255.0,
    ])
}

/// Parse a hex colour into linear RGBA, which is what wgpu expects.
pub fn hex_to_linear_rgba(input: &str) -> Result<[f32; 4]> {
    let [r, g, b, a] = parse_hex(input)?;
    Ok([
        srgb_to_linear(r as f32 / 255.0),
        srgb_to_linear(g as f32 / 255.0),
        srgb_to_linear(b as f32 / 255.0),
        a as f32 / 255.0,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_six_digit() {
        assert_eq!(parse_hex("#FF8000").unwrap(), [255, 128, 0, 255]);
        assert_eq!(parse_hex("ff8000").unwrap(), [255, 128, 0, 255]);
    }

    #[test]
    fn parses_alpha_and_short() {
        assert_eq!(parse_hex("#f80a").unwrap(), [255, 136, 0, 170]);
        assert_eq!(parse_hex("#abc").unwrap(), [170, 187, 204, 255]);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse_hex("#12").is_err());
        assert!(parse_hex("#GGGGGG").is_err());
        assert!(parse_hex("").is_err());
    }

    #[test]
    fn converts_srgb_to_linear() {
        let red = hex_to_linear_rgba("#FF0000").unwrap();
        assert!((red[0] - 1.0).abs() < 1e-6);
        assert_eq!(red[1], 0.0);
        assert_eq!(red[3], 1.0);
    }
}
