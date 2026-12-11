//! Rect/ellipse masks and effect scopes. Path masks can be added as a new
//! tagged variant without changing existing documents.

use serde::{Deserialize, Serialize};

use crate::error::{Result, UdeError};

/// A local mask in document pixel coordinates.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case", deny_unknown_fields)]
pub enum MaskSpec {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        #[serde(default)]
        corner_radius: f32,
        #[serde(default)]
        feather: f32,
        #[serde(default)]
        invert: bool,
        #[serde(default = "default_opacity")]
        opacity: f32,
    },
    Ellipse {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        #[serde(default)]
        feather: f32,
        #[serde(default)]
        invert: bool,
        #[serde(default = "default_opacity")]
        opacity: f32,
    },
    Path {
        /// Absolute document-space points; the polygon is implicitly closed.
        points: Vec<[f32; 2]>,
        #[serde(default)]
        feather: f32,
        #[serde(default)]
        invert: bool,
        #[serde(default = "default_opacity")]
        opacity: f32,
    },
}

impl MaskSpec {
    pub fn validate(&self) -> Result<()> {
        if let Self::Path {
            points,
            feather,
            opacity,
            ..
        } = self
        {
            if points.len() < 3 || points.len() > 4096 {
                return Err(UdeError::InvalidDocument(
                    "path mask needs 3..=4096 points".to_string(),
                ));
            }
            for point in points {
                if !point[0].is_finite() || !point[1].is_finite() {
                    return Err(UdeError::InvalidDocument(
                        "path mask points must be finite".to_string(),
                    ));
                }
            }
            if !feather.is_finite() || *feather < 0.0 {
                return Err(UdeError::InvalidDocument(
                    "mask feather must be >= 0".to_string(),
                ));
            }
            if !opacity.is_finite() || !(0.0..=1.0).contains(opacity) {
                return Err(UdeError::InvalidDocument(
                    "mask opacity must be in [0, 1]".to_string(),
                ));
            }
            return Ok(());
        }
        let (x, y, w, h, radius, feather, opacity) = match self {
            Self::Rect {
                x,
                y,
                w,
                h,
                corner_radius,
                feather,
                opacity,
                ..
            } => (*x, *y, *w, *h, *corner_radius, *feather, *opacity),
            Self::Ellipse {
                x,
                y,
                w,
                h,
                feather,
                opacity,
                ..
            } => (*x, *y, *w, *h, 0.0, *feather, *opacity),
            Self::Path { .. } => unreachable!(),
        };
        if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() {
            return Err(UdeError::InvalidDocument(
                "mask geometry must be finite".to_string(),
            ));
        }
        if w <= 0.0 || h <= 0.0 {
            return Err(UdeError::InvalidDocument(
                "mask width/height must be positive".to_string(),
            ));
        }
        if !radius.is_finite() || radius < 0.0 {
            return Err(UdeError::InvalidDocument(
                "mask corner_radius must be finite and >= 0".to_string(),
            ));
        }
        if !feather.is_finite() || feather < 0.0 {
            return Err(UdeError::InvalidDocument(
                "mask feather must be >= 0".to_string(),
            ));
        }
        if !opacity.is_finite() || !(0.0..=1.0).contains(&opacity) {
            return Err(UdeError::InvalidDocument(
                "mask opacity must be in [0, 1]".to_string(),
            ));
        }
        Ok(())
    }
}

fn default_opacity() -> f32 {
    1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_rejects_unknown_fields() {
        let value = serde_json::json!({
            "shape": "rect", "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0,
            "bogus": true
        });
        assert!(serde_json::from_value::<MaskSpec>(value).is_err());
    }

    #[test]
    fn corner_radius_is_only_a_rect_field() {
        let value = serde_json::json!({
            "shape": "path",
            "points": [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            "corner_radius": 4.0
        });
        assert!(serde_json::from_value::<MaskSpec>(value).is_err());
    }

    #[test]
    fn path_mask_validates_points() {
        let mask = MaskSpec::Path {
            points: vec![[10.0, 10.0], [80.0, 20.0], [40.0, 70.0]],
            feather: 2.0,
            invert: false,
            opacity: 1.0,
        };
        mask.validate().unwrap();
        let bad = MaskSpec::Path {
            points: vec![[10.0, 10.0], [80.0, 20.0]],
            feather: 0.0,
            invert: false,
            opacity: 1.0,
        };
        assert!(bad.validate().is_err());
    }
}
