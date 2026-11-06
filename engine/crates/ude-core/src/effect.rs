//! Adobe-style layer effects. M2.5 implements the four most-used styles in the
//! CPU reference path; more can be added without changing the tool contract.

use serde::{Deserialize, Serialize};

use crate::blend::BlendMode;
use crate::color::parse_hex;
use crate::error::{Result, UdeError};
use crate::mask::MaskSpec;

/// Where a stroke sits relative to the layer silhouette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StrokePosition {
    #[default]
    Outside,
    Inside,
    Center,
}

/// A linear gradient from the old engine's `gradient` spec.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradientSpec {
    #[serde(default = "default_gradient_angle")]
    pub angle: f32,
    #[serde(default = "default_gradient_stops")]
    pub stops: Vec<String>,
    #[serde(default = "default_gradient_scale")]
    pub scale: f32,
    #[serde(default)]
    pub reverse: bool,
}

impl Default for GradientSpec {
    fn default() -> Self {
        Self {
            angle: 90.0,
            stops: vec!["#FFFFFF".to_string(), "#000000".to_string()],
            scale: 1.0,
            reverse: false,
        }
    }
}

/// Procedural patterns from the old engine's `patternTile`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PatternKind {
    Grid,
    #[default]
    Dots,
    Hatch,
    Crosshatch,
    Checker,
    Lines,
}

/// Relief style for `bevel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum BevelStyle {
    #[default]
    InnerBevel,
    OuterBevel,
    Emboss,
    Pillow,
    Stroke,
}

/// One layer style, applied to the layer's rendered pixels.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum LayerEffect {
    DropShadow {
        #[serde(default = "default_shadow_color")]
        color: String,
        #[serde(default = "default_shadow_opacity")]
        opacity: f32,
        #[serde(default = "default_angle")]
        angle: f32,
        #[serde(default = "default_distance")]
        distance: f32,
        #[serde(default)]
        spread: f32,
        #[serde(default = "default_shadow_size")]
        size: f32,
        #[serde(default)]
        blend: BlendMode,
    },
    OuterGlow {
        #[serde(default = "default_glow_color")]
        color: String,
        #[serde(default = "default_glow_opacity")]
        opacity: f32,
        #[serde(default)]
        spread: f32,
        #[serde(default = "default_glow_size")]
        size: f32,
        #[serde(default = "default_glow_blend")]
        blend: BlendMode,
    },
    InnerShadow {
        #[serde(default = "default_shadow_color")]
        color: String,
        #[serde(default = "default_inner_shadow_opacity")]
        opacity: f32,
        #[serde(default = "default_angle")]
        angle: f32,
        #[serde(default = "default_inner_distance")]
        distance: f32,
        #[serde(default)]
        choke: f32,
        #[serde(default = "default_inner_size")]
        size: f32,
        #[serde(default)]
        blend: BlendMode,
    },
    InnerGlow {
        #[serde(default = "default_glow_color")]
        color: String,
        #[serde(default = "default_inner_glow_opacity")]
        opacity: f32,
        #[serde(default)]
        choke: f32,
        #[serde(default = "default_inner_glow_size")]
        size: f32,
        #[serde(default = "default_glow_blend")]
        blend: BlendMode,
    },
    ColorOverlay {
        #[serde(default = "default_shadow_color")]
        color: String,
        #[serde(default = "default_overlay_opacity")]
        opacity: f32,
        #[serde(default)]
        blend: BlendMode,
    },
    Stroke {
        #[serde(default = "default_shadow_color")]
        color: String,
        #[serde(default = "default_overlay_opacity")]
        opacity: f32,
        #[serde(default = "default_stroke_size")]
        size: f32,
        #[serde(default)]
        position: StrokePosition,
        #[serde(default)]
        blend: BlendMode,
    },
    GradientOverlay {
        #[serde(default)]
        gradient: GradientSpec,
        #[serde(default = "default_overlay_opacity")]
        opacity: f32,
        #[serde(default)]
        blend: BlendMode,
    },
    PatternOverlay {
        #[serde(default)]
        pattern: PatternKind,
        #[serde(default = "default_pattern_size")]
        size: f32,
        #[serde(default = "default_shadow_color")]
        ink: String,
        #[serde(default = "default_pattern_ground")]
        ground: String,
        #[serde(default = "default_pattern_opacity")]
        opacity: f32,
        #[serde(default = "default_gradient_scale")]
        scale: f32,
        #[serde(default)]
        blend: BlendMode,
    },
    Bevel {
        #[serde(default)]
        style: BevelStyle,
        #[serde(default = "default_bevel_depth")]
        depth: f32,
        #[serde(default = "default_bevel_size")]
        size: f32,
        #[serde(default = "default_bevel_soften")]
        soften: f32,
        #[serde(default = "default_angle")]
        angle: f32,
        #[serde(default = "default_altitude")]
        altitude: f32,
        #[serde(default = "default_glow_color")]
        highlight: String,
        #[serde(default = "default_highlight_opacity")]
        highlight_opacity: f32,
        #[serde(default = "default_shadow_color")]
        shadow: String,
        #[serde(default = "default_shadow_strong_opacity")]
        shadow_opacity: f32,
        #[serde(default)]
        blend: BlendMode,
    },
    Satin {
        #[serde(default = "default_shadow_color")]
        color: String,
        #[serde(default = "default_satin_opacity")]
        opacity: f32,
        #[serde(default = "default_angle")]
        angle: f32,
        #[serde(default = "default_satin_distance")]
        distance: f32,
        #[serde(default = "default_satin_size")]
        size: f32,
        #[serde(default)]
        invert: bool,
        #[serde(default)]
        blend: BlendMode,
    },
}

/// One entry in a layer's effect stack: the effect plus an optional mask.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum EffectEntry {
    Scoped {
        #[serde(default)]
        id: Option<String>,
        effect: LayerEffect,
        #[serde(default)]
        scope: Option<MaskSpec>,
    },
    Plain(LayerEffect),
}

impl EffectEntry {
    pub fn effect(&self) -> &LayerEffect {
        match self {
            Self::Scoped { effect, .. } | Self::Plain(effect) => effect,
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

    /// Give legacy/plain entries a stable id without changing their parameters.
    pub fn ensure_id(&mut self, fallback: &str) {
        match self {
            Self::Scoped { id, .. } => {
                if id.as_deref().is_none_or(str::is_empty) {
                    *id = Some(fallback.to_string());
                }
            }
            Self::Plain(effect) => {
                let effect = effect.clone();
                *self = Self::Scoped {
                    id: Some(fallback.to_string()),
                    effect,
                    scope: None,
                };
            }
        }
    }

    pub fn set_effect(&mut self, next: LayerEffect) {
        match self {
            Self::Scoped { effect, .. } | Self::Plain(effect) => *effect = next,
        }
    }

    pub fn set_scope(&mut self, next: Option<MaskSpec>) {
        match self {
            Self::Scoped { scope, .. } => *scope = next,
            Self::Plain(_) => {}
        }
    }

    pub fn validate(&self) -> Result<()> {
        self.effect().validate()?;
        if let Some(scope) = self.scope() {
            scope.validate()?;
        }
        Ok(())
    }
}

impl From<LayerEffect> for EffectEntry {
    fn from(effect: LayerEffect) -> Self {
        Self::Plain(effect)
    }
}

impl LayerEffect {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::DropShadow {
                color,
                opacity,
                angle,
                distance,
                spread,
                size,
                ..
            } => {
                parse_hex(color)?;
                validate_opacity(*opacity)?;
                validate_finite("angle", *angle)?;
                validate_non_negative("distance", *distance)?;
                validate_non_negative("spread", *spread)?;
                validate_non_negative("size", *size)?;
            }
            Self::OuterGlow {
                color,
                opacity,
                spread,
                size,
                ..
            } => {
                parse_hex(color)?;
                validate_opacity(*opacity)?;
                validate_non_negative("spread", *spread)?;
                validate_non_negative("size", *size)?;
            }
            Self::InnerShadow {
                color,
                opacity,
                angle,
                distance,
                choke,
                size,
                ..
            } => {
                parse_hex(color)?;
                validate_opacity(*opacity)?;
                validate_finite("angle", *angle)?;
                validate_non_negative("distance", *distance)?;
                validate_non_negative("choke", *choke)?;
                validate_non_negative("size", *size)?;
            }
            Self::InnerGlow {
                color,
                opacity,
                choke,
                size,
                ..
            } => {
                parse_hex(color)?;
                validate_opacity(*opacity)?;
                validate_non_negative("choke", *choke)?;
                validate_non_negative("size", *size)?;
            }
            Self::ColorOverlay { color, opacity, .. } => {
                parse_hex(color)?;
                validate_opacity(*opacity)?;
            }
            Self::Stroke {
                color,
                opacity,
                size,
                ..
            } => {
                parse_hex(color)?;
                validate_opacity(*opacity)?;
                validate_non_negative("size", *size)?;
            }
            Self::GradientOverlay {
                gradient, opacity, ..
            } => {
                validate_gradient(gradient)?;
                validate_opacity(*opacity)?;
            }
            Self::PatternOverlay {
                size,
                ink,
                ground,
                opacity,
                scale,
                ..
            } => {
                parse_hex(ink)?;
                parse_hex(ground)?;
                validate_opacity(*opacity)?;
                validate_non_negative("size", *size)?;
                if *size <= 0.0 {
                    return Err(UdeError::InvalidDocument(
                        "pattern size must be positive".to_string(),
                    ));
                }
                if !scale.is_finite() || *scale <= 0.0 {
                    return Err(UdeError::InvalidDocument(
                        "pattern scale must be positive".to_string(),
                    ));
                }
            }
            Self::Bevel {
                depth,
                size,
                soften,
                angle,
                altitude,
                highlight,
                highlight_opacity,
                shadow,
                shadow_opacity,
                ..
            } => {
                parse_hex(highlight)?;
                parse_hex(shadow)?;
                validate_non_negative("depth", *depth)?;
                validate_non_negative("size", *size)?;
                validate_non_negative("soften", *soften)?;
                validate_finite("angle", *angle)?;
                validate_finite("altitude", *altitude)?;
                validate_opacity(*highlight_opacity)?;
                validate_opacity(*shadow_opacity)?;
            }
            Self::Satin {
                color,
                opacity,
                angle,
                distance,
                size,
                ..
            } => {
                parse_hex(color)?;
                validate_opacity(*opacity)?;
                validate_finite("angle", *angle)?;
                validate_non_negative("distance", *distance)?;
                validate_non_negative("size", *size)?;
            }
        }
        Ok(())
    }
}

fn validate_gradient(gradient: &GradientSpec) -> Result<()> {
    if gradient.stops.len() < 2 {
        return Err(UdeError::InvalidDocument(
            "gradient needs at least two stops".to_string(),
        ));
    }
    for stop in &gradient.stops {
        parse_hex(stop)?;
    }
    validate_finite("gradient angle", gradient.angle)?;
    if !gradient.scale.is_finite() || gradient.scale <= 0.0 {
        return Err(UdeError::InvalidDocument(
            "gradient scale must be positive".to_string(),
        ));
    }
    Ok(())
}

fn validate_finite(name: &str, value: f32) -> Result<()> {
    if !value.is_finite() {
        return Err(UdeError::InvalidDocument(format!(
            "effect {name} must be finite"
        )));
    }
    Ok(())
}

fn validate_non_negative(name: &str, value: f32) -> Result<()> {
    validate_finite(name, value)?;
    if value < 0.0 {
        return Err(UdeError::InvalidDocument(format!(
            "effect {name} must be >= 0"
        )));
    }
    Ok(())
}

fn validate_opacity(value: f32) -> Result<()> {
    validate_finite("opacity", value)?;
    if !(0.0..=1.0).contains(&value) {
        return Err(UdeError::InvalidDocument(
            "effect opacity must be in [0, 1]".to_string(),
        ));
    }
    Ok(())
}

fn default_shadow_color() -> String {
    "#000000".to_string()
}

fn default_glow_color() -> String {
    "#FFFFFF".to_string()
}

fn default_shadow_opacity() -> f32 {
    0.35
}

fn default_glow_opacity() -> f32 {
    0.5
}

fn default_overlay_opacity() -> f32 {
    1.0
}

fn default_angle() -> f32 {
    135.0
}

fn default_distance() -> f32 {
    8.0
}

fn default_shadow_size() -> f32 {
    12.0
}

fn default_glow_size() -> f32 {
    16.0
}

fn default_inner_shadow_opacity() -> f32 {
    0.4
}

fn default_inner_glow_opacity() -> f32 {
    0.45
}

fn default_inner_distance() -> f32 {
    5.0
}

fn default_inner_size() -> f32 {
    8.0
}

fn default_inner_glow_size() -> f32 {
    12.0
}

fn default_gradient_angle() -> f32 {
    90.0
}

fn default_gradient_stops() -> Vec<String> {
    vec!["#FFFFFF".to_string(), "#000000".to_string()]
}

fn default_gradient_scale() -> f32 {
    1.0
}

fn default_pattern_size() -> f32 {
    16.0
}

fn default_pattern_ground() -> String {
    "#00000000".to_string()
}

fn default_pattern_opacity() -> f32 {
    0.5
}

fn default_bevel_depth() -> f32 {
    1.0
}

fn default_bevel_size() -> f32 {
    8.0
}

fn default_bevel_soften() -> f32 {
    2.0
}

fn default_altitude() -> f32 {
    45.0
}

fn default_highlight_opacity() -> f32 {
    0.7
}

fn default_shadow_strong_opacity() -> f32 {
    0.6
}

fn default_satin_opacity() -> f32 {
    0.5
}

fn default_satin_distance() -> f32 {
    11.0
}

fn default_satin_size() -> f32 {
    14.0
}

fn default_stroke_size() -> f32 {
    3.0
}

fn default_glow_blend() -> BlendMode {
    BlendMode::Screen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_drop_shadow_defaults() {
        let effect: LayerEffect =
            serde_json::from_value(serde_json::json!({"type": "dropShadow"})).unwrap();
        match effect {
            LayerEffect::DropShadow {
                color,
                opacity,
                angle,
                distance,
                size,
                ..
            } => {
                assert_eq!(color, "#000000");
                assert!((opacity - 0.35).abs() < 1e-6);
                assert_eq!(angle, 135.0);
                assert_eq!(distance, 8.0);
                assert_eq!(size, 12.0);
            }
            other => panic!("unexpected effect: {other:?}"),
        }
    }

    #[test]
    fn validates_bad_colour() {
        let effect: LayerEffect = serde_json::from_value(json_effect()).unwrap();
        assert!(effect.validate().is_err());
    }

    fn json_effect() -> serde_json::Value {
        serde_json::json!({"type": "colorOverlay", "color": "nope"})
    }

    #[test]
    fn stroke_positions_roundtrip() {
        let effect: LayerEffect =
            serde_json::from_value(serde_json::json!({"type": "stroke", "position": "center"}))
                .unwrap();
        let value = serde_json::to_value(&effect).unwrap();
        assert_eq!(value["position"], "center");
    }
}
