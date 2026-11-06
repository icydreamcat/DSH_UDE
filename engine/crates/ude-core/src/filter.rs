//! Canvas filters applied after the layer composite. These mirror the old
//! engine's filter/preset vocabulary; the GPU fast path can replace the CPU
//! reference implementation later without changing the tool schema.

use serde::{Deserialize, Serialize};

use crate::color::parse_hex;
use crate::error::{Result, UdeError};
use crate::mask::MaskSpec;

/// One post-composite filter.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CanvasFilter {
    Blur {
        #[serde(default = "default_blur_radius")]
        radius: f32,
    },
    Posterize {
        #[serde(default = "default_posterize_levels")]
        levels: u8,
    },
    Duotone {
        #[serde(default = "default_duotone_shadows")]
        shadows: String,
        #[serde(default = "default_duotone_midtones")]
        midtones: String,
        #[serde(default = "default_duotone_highlights")]
        highlights: String,
        #[serde(default = "default_strength")]
        strength: f32,
    },
    Levels {
        #[serde(default = "default_black")]
        black: f32,
        #[serde(default = "default_white")]
        white: f32,
        #[serde(default = "default_gamma")]
        gamma: f32,
    },
    HueSaturation {
        #[serde(default)]
        hue: f32,
        #[serde(default)]
        saturation: f32,
        #[serde(default)]
        lightness: f32,
    },
    FilmGrain {
        #[serde(default = "default_grain_intensity")]
        intensity: f32,
        #[serde(default = "default_grain_amount")]
        amount: f32,
        #[serde(default)]
        seed: u32,
    },
    Sharpen {
        #[serde(default = "default_sharpen_radius")]
        radius: f32,
        #[serde(default = "default_sharpen_amount")]
        amount: f32,
    },
    MotionBlur {
        #[serde(default = "default_motion_radius")]
        radius: f32,
        #[serde(default)]
        angle: f32,
    },
    Unsharp {
        #[serde(default = "default_sharpen_radius")]
        radius: f32,
        #[serde(default = "default_sharpen_amount")]
        amount: f32,
        #[serde(default)]
        threshold: f32,
    },
    HighPass {
        #[serde(default = "default_highpass_radius")]
        radius: f32,
    },
    Curves {
        #[serde(default = "default_curve_points")]
        points: Vec<[f32; 2]>,
    },
    Vignette {
        #[serde(default = "default_vignette_amount")]
        amount: f32,
        #[serde(default = "default_vignette_radius")]
        radius: f32,
    },
    Glass {
        #[serde(default = "default_glass_blur")]
        blur: f32,
        #[serde(default = "default_glass_tint")]
        tint: String,
        #[serde(default = "default_glass_fill")]
        fill: f32,
        #[serde(default = "default_glass_reflection")]
        reflection: f32,
    },
}

/// One entry in the composition filter stack: the filter plus an optional mask.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FilterEntry {
    Scoped {
        #[serde(default)]
        id: Option<String>,
        filter: CanvasFilter,
        #[serde(default)]
        scope: Option<MaskSpec>,
    },
    Plain(CanvasFilter),
}

impl FilterEntry {
    pub fn filter(&self) -> &CanvasFilter {
        match self {
            Self::Scoped { filter, .. } | Self::Plain(filter) => filter,
        }
    }

    pub fn id(&self) -> Option<&str> {
        match self {
            Self::Scoped { id, .. } => id.as_deref(),
            Self::Plain(_) => None,
        }
    }

    pub fn scope(&self) -> Option<&MaskSpec> {
        match self {
            Self::Scoped { scope, .. } => scope.as_ref(),
            Self::Plain(_) => None,
        }
    }

    pub fn ensure_id(&mut self, fallback: &str) {
        match self {
            Self::Scoped { id, .. } => {
                if id.as_deref().is_none_or(str::is_empty) {
                    *id = Some(fallback.to_string());
                }
            }
            Self::Plain(filter) => {
                let filter = filter.clone();
                *self = Self::Scoped {
                    id: Some(fallback.to_string()),
                    filter,
                    scope: None,
                };
            }
        }
    }

    pub fn set_filter(&mut self, next: CanvasFilter) {
        match self {
            Self::Scoped { filter, .. } | Self::Plain(filter) => *filter = next,
        }
    }

    pub fn set_scope(&mut self, next: Option<MaskSpec>) {
        match self {
            Self::Scoped { scope, .. } => *scope = next,
            Self::Plain(_) => {}
        }
    }

    pub fn validate(&self) -> Result<()> {
        self.filter().validate()?;
        if let Some(scope) = self.scope() {
            scope.validate()?;
        }
        Ok(())
    }
}

impl From<CanvasFilter> for FilterEntry {
    fn from(filter: CanvasFilter) -> Self {
        Self::Plain(filter)
    }
}

impl CanvasFilter {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Blur { radius } => non_negative("radius", *radius),
            Self::Posterize { levels } => {
                if !(2..=255).contains(levels) {
                    return Err(UdeError::InvalidDocument(
                        "posterize levels must be 2..=255".to_string(),
                    ));
                }
                Ok(())
            }
            Self::Duotone {
                shadows,
                midtones,
                highlights,
                strength,
            } => {
                parse_hex(shadows)?;
                parse_hex(midtones)?;
                parse_hex(highlights)?;
                range("strength", *strength, 0.0, 1.0)
            }
            Self::Levels {
                black,
                white,
                gamma,
            } => {
                finite("black", *black)?;
                finite("white", *white)?;
                if !(0.0..=1.0).contains(black) || !(0.0..=1.0).contains(white) {
                    return Err(UdeError::InvalidDocument(
                        "levels black/white must be in [0, 1]".to_string(),
                    ));
                }
                if black >= white {
                    return Err(UdeError::InvalidDocument(
                        "levels black must be < white".to_string(),
                    ));
                }
                if !gamma.is_finite() || *gamma <= 0.0 {
                    return Err(UdeError::InvalidDocument(
                        "levels gamma must be positive".to_string(),
                    ));
                }
                Ok(())
            }
            Self::HueSaturation {
                hue,
                saturation,
                lightness,
            } => {
                finite("hue", *hue)?;
                finite("saturation", *saturation)?;
                finite("lightness", *lightness)?;
                Ok(())
            }
            Self::FilmGrain {
                intensity, amount, ..
            } => {
                range("intensity", *intensity, 0.0, 1.0)?;
                range("amount", *amount, 0.0, 1.0)
            }
            Self::Sharpen { radius, amount } => {
                non_negative("radius", *radius)?;
                non_negative("amount", *amount)
            }
            Self::MotionBlur { radius, angle } => {
                non_negative("radius", *radius)?;
                finite("angle", *angle)
            }
            Self::Unsharp {
                radius,
                amount,
                threshold,
            } => {
                non_negative("radius", *radius)?;
                non_negative("amount", *amount)?;
                range("threshold", *threshold, 0.0, 1.0)
            }
            Self::HighPass { radius } => non_negative("radius", *radius),
            Self::Curves { points } => {
                if points.len() < 2 {
                    return Err(UdeError::InvalidDocument(
                        "curves needs at least two points".to_string(),
                    ));
                }
                for [x, y] in points {
                    range("curve x", *x, 0.0, 1.0)?;
                    range("curve y", *y, 0.0, 1.0)?;
                }
                Ok(())
            }
            Self::Vignette { amount, radius } => {
                range("amount", *amount, 0.0, 1.0)?;
                range("radius", *radius, 0.0, 1.0)
            }
            Self::Glass {
                blur,
                tint,
                fill,
                reflection,
            } => {
                non_negative("blur", *blur)?;
                parse_hex(tint)?;
                range("fill", *fill, 0.0, 1.0)?;
                range("reflection", *reflection, 0.0, 1.0)
            }
        }
    }
}

fn finite(name: &str, value: f32) -> Result<()> {
    if !value.is_finite() {
        return Err(UdeError::InvalidDocument(format!(
            "filter {name} must be finite"
        )));
    }
    Ok(())
}

fn non_negative(name: &str, value: f32) -> Result<()> {
    finite(name, value)?;
    if value < 0.0 {
        return Err(UdeError::InvalidDocument(format!(
            "filter {name} must be >= 0"
        )));
    }
    Ok(())
}

fn range(name: &str, value: f32, low: f32, high: f32) -> Result<()> {
    finite(name, value)?;
    if !(low..=high).contains(&value) {
        return Err(UdeError::InvalidDocument(format!(
            "filter {name} must be in [{low}, {high}]"
        )));
    }
    Ok(())
}

fn default_glass_blur() -> f32 {
    24.0
}
fn default_glass_tint() -> String {
    "#EAF3FF".to_string()
}
fn default_glass_reflection() -> f32 {
    0.25
}
fn default_glass_fill() -> f32 {
    0.08
}

fn default_blur_radius() -> f32 {
    4.0
}

fn default_posterize_levels() -> u8 {
    8
}

fn default_duotone_shadows() -> String {
    "#2E3324".to_string()
}

fn default_duotone_midtones() -> String {
    "#6E7742".to_string()
}

fn default_duotone_highlights() -> String {
    "#EFEFE2".to_string()
}

fn default_strength() -> f32 {
    1.0
}

fn default_black() -> f32 {
    0.0
}

fn default_white() -> f32 {
    1.0
}

fn default_gamma() -> f32 {
    1.0
}

fn default_grain_intensity() -> f32 {
    0.12
}

fn default_grain_amount() -> f32 {
    0.6
}

fn default_sharpen_radius() -> f32 {
    2.0
}

fn default_sharpen_amount() -> f32 {
    0.6
}

fn default_motion_radius() -> f32 {
    12.0
}

fn default_highpass_radius() -> f32 {
    10.0
}

fn default_curve_points() -> Vec<[f32; 2]> {
    vec![[0.0, 0.0], [1.0, 1.0]]
}

fn default_vignette_amount() -> f32 {
    0.35
}

fn default_vignette_radius() -> f32 {
    0.7
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hue_saturation_defaults() {
        let filter: CanvasFilter =
            serde_json::from_value(serde_json::json!({"type": "hueSaturation"})).unwrap();
        assert!(filter.validate().is_ok());
    }

    #[test]
    fn rejects_bad_levels() {
        let filter: CanvasFilter = serde_json::from_value(
            serde_json::json!({"type": "levels", "black": 0.8, "white": 0.2}),
        )
        .unwrap();
        assert!(filter.validate().is_err());
    }

    #[test]
    fn parses_duotone() {
        let filter: CanvasFilter =
            serde_json::from_value(serde_json::json!({"type": "duotone"})).unwrap();
        assert!(filter.validate().is_ok());
    }
}
