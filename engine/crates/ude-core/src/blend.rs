//! Layer blend modes. The numeric order is the GPU uniform value.

use serde::{Deserialize, Serialize};

/// The 17 blend modes M2 supports. Keep this order stable: the GPU shader uses
/// `as_u32` as its switch key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
    Add,
}

impl BlendMode {
    /// Stable numeric id consumed by `blend.wgsl`.
    pub const fn as_u32(self) -> u32 {
        match self {
            Self::Normal => 0,
            Self::Multiply => 1,
            Self::Screen => 2,
            Self::Overlay => 3,
            Self::Darken => 4,
            Self::Lighten => 5,
            Self::ColorDodge => 6,
            Self::ColorBurn => 7,
            Self::HardLight => 8,
            Self::SoftLight => 9,
            Self::Difference => 10,
            Self::Exclusion => 11,
            Self::Hue => 12,
            Self::Saturation => 13,
            Self::Color => 14,
            Self::Luminosity => 15,
            Self::Add => 16,
        }
    }

    pub const ALL: [Self; 17] = [
        Self::Normal,
        Self::Multiply,
        Self::Screen,
        Self::Overlay,
        Self::Darken,
        Self::Lighten,
        Self::ColorDodge,
        Self::ColorBurn,
        Self::HardLight,
        Self::SoftLight,
        Self::Difference,
        Self::Exclusion,
        Self::Hue,
        Self::Saturation,
        Self::Color,
        Self::Luminosity,
        Self::Add,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_ordered() {
        for (index, mode) in BlendMode::ALL.iter().enumerate() {
            assert_eq!(mode.as_u32(), index as u32);
        }
    }

    #[test]
    fn serde_uses_kebab_case() {
        let value = serde_json::to_value(BlendMode::ColorDodge).unwrap();
        assert_eq!(value, serde_json::json!("color-dodge"));
        let parsed: BlendMode = serde_json::from_value(serde_json::json!("hard-light")).unwrap();
        assert_eq!(parsed, BlendMode::HardLight);
    }

    #[test]
    fn add_is_kebab_case() {
        let value = serde_json::to_value(BlendMode::Add).unwrap();
        assert_eq!(value, serde_json::json!("add"));
        let parsed: BlendMode = serde_json::from_value(serde_json::json!("add")).unwrap();
        assert_eq!(parsed, BlendMode::Add);
    }

    #[test]
    fn default_is_normal() {
        assert_eq!(BlendMode::default(), BlendMode::Normal);
    }
}
