//! Selection is a first-class object, not a one-off threshold result.
//!
//! Minimal vertical slice for S1/S2: alpha plane + confidence + provenance +
//! revision, with a semantic refine step.  Vector integration comes later.

use crate::{AlphaPlane, MatteOptions, TrimapValue, alpha_from_trimap};
use image::RgbaImage;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SelectionId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provenance {
    User,
    Algorithm,
    Ai,
}

#[derive(Debug, Clone)]
pub struct BoundarySegment {
    pub points: Vec<[f32; 2]>,
    pub confidence: Vec<f32>,
    pub left: u32,
    pub right: u32,
}

#[derive(Debug, Clone, Default)]
pub struct VectorBoundary {
    pub loops: Vec<Vec<[f32; 2]>>,
    pub segments: Vec<BoundarySegment>,
    pub revision: u64,
}

#[derive(Debug, Clone)]
pub struct Selection {
    pub id: SelectionId,
    pub alpha: AlphaPlane,
    pub vector: Option<VectorBoundary>,
    pub provenance: Provenance,
    pub revision: u64,
}

impl Selection {
    pub fn from_trimap(
        id: impl Into<String>,
        image: &RgbaImage,
        trimap: &[TrimapValue],
        options: MatteOptions,
    ) -> Self {
        Self {
            id: SelectionId(id.into()),
            alpha: alpha_from_trimap(image, trimap, options),
            vector: None,
            provenance: Provenance::Algorithm,
            revision: 1,
        }
    }

    pub fn invalidate_vector(&mut self) {
        self.vector = None;
    }
}

/// Semantic refine parameters.  No per-image thresholds are exposed here.
#[derive(Debug, Clone, Copy)]
pub struct RefineSpec {
    pub smoothness: f32,
    pub feather: f32,
    pub decontaminate: bool,
    pub edge_shift: f32,
    pub confidence_floor: f32,
}

impl Default for RefineSpec {
    fn default() -> Self {
        Self { smoothness: 1.0, feather: 0.0, decontaminate: false, edge_shift: 0.0, confidence_floor: 0.0 }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FitPolicy {
    /// Maximum allowed deviation in output pixels.  The fitter derives its
    /// internal tolerance from this and the output scale.
    pub error_budget_px: f32,
    pub primitive_policy: PrimitivePolicy,
    pub min_feature_px: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimitivePolicy {
    LinesArcsCubics,
    CubicsOnly,
}

impl Default for FitPolicy {
    fn default() -> Self {
        Self { error_budget_px: 0.35, primitive_policy: PrimitivePolicy::LinesArcsCubics, min_feature_px: 1.0 }
    }
}

pub struct MatteService;

impl MatteService {
    pub fn select(
        id: impl Into<String>,
        image: &RgbaImage,
        trimap: &[TrimapValue],
        options: MatteOptions,
    ) -> Selection {
        Selection::from_trimap(id, image, trimap, options)
    }

    /// Refine alpha without touching the source selection.  Any cached vector
    /// boundary is invalidated because the geometry changed.
    pub fn refine(selection: &Selection, spec: RefineSpec) -> Selection {
        let mut alpha = selection.alpha.clone();
        let radius = spec.smoothness.max(0.0).round() as i32;
        if radius > 0 {
            let src = alpha.alpha.clone();
            for y in 0..alpha.height as i32 {
                for x in 0..alpha.width as i32 {
                    let mut sum = 0.0f32;
                    let mut count = 0.0f32;
                    for dy in -radius..=radius {
                        for dx in -radius..=radius {
                            let nx = x + dx; let ny = y + dy;
                            if nx < 0 || ny < 0 || nx >= alpha.width as i32 || ny >= alpha.height as i32 { continue; }
                            sum += src[(ny * alpha.width as i32 + nx) as usize];
                            count += 1.0;
                        }
                    }
                    alpha.alpha[(y * alpha.width as i32 + x) as usize] = sum / count.max(1.0);
                }
            }
        }
        if spec.feather > 0.0 {
            let amount = spec.feather.clamp(0.0, 1.0);
            for value in &mut alpha.alpha {
                *value = (*value * (1.0 - amount) + 0.5 * amount).clamp(0.0, 1.0);
            }
        }
        if spec.edge_shift != 0.0 {
            let shift = spec.edge_shift;
            for value in &mut alpha.alpha {
                *value = (*value + shift).clamp(0.0, 1.0);
            }
        }
        if spec.confidence_floor > 0.0 {
            for confidence in &mut alpha.confidence {
                *confidence = confidence.max(spec.confidence_floor);
            }
        }
        Selection {
            id: selection.id.clone(),
            alpha,
            vector: None,
            provenance: selection.provenance,
            revision: selection.revision + 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn fixture() -> (RgbaImage, Vec<TrimapValue>) {
        let mut image = RgbaImage::new(16, 4);
        for y in 0..4 {
            for x in 0..16 {
                let v = (x * 16).min(255) as u8;
                image.put_pixel(x, y, Rgba([v, v, v, 255]));
            }
        }
        let mut trimap = vec![TrimapValue::Background; 64];
        for y in 0..4 { for x in 11..16 { trimap[y * 16 + x] = TrimapValue::Foreground; } }
        for y in 0..4 { for x in 6..11 { trimap[y * 16 + x] = TrimapValue::Unknown; } }
        (image, trimap)
    }

    #[test]
    fn selection_carries_alpha_confidence_and_revision() {
        let (image, trimap) = fixture();
        let selection = MatteService::select("sel-1", &image, &trimap, MatteOptions::default());
        assert_eq!(selection.id.0, "sel-1");
        assert_eq!(selection.revision, 1);
        assert!(selection.alpha.alpha.iter().any(|v| *v > 0.0 && *v < 1.0));
        assert!(selection.alpha.confidence.iter().any(|v| *v > 0.0));
    }

    #[test]
    fn synthetic_circle_full_pipeline_preserves_radius() {
        use crate::contour::alpha_to_boundary;
        use crate::FitPolicy;
        let size = 128u32;
        let mut image = RgbaImage::from_pixel(size, size, Rgba([0, 0, 255, 255]));
        let mut trimap = vec![TrimapValue::Background; (size * size) as usize];
        for y in 0..size {
            for x in 0..size {
                let d = ((x as f32 - 64.0).powi(2) + (y as f32 - 64.0).powi(2)).sqrt();
                if d < 25.0 {
                    image.put_pixel(x, y, Rgba([255, 0, 0, 255]));
                    trimap[(y * size + x) as usize] = TrimapValue::Foreground;
                } else if d < 35.0 {
                    image.put_pixel(x, y, Rgba([(255.0 * (35.0 - d) / 10.0) as u8, 0, (255.0 * (d - 25.0) / 10.0) as u8, 255]));
                    trimap[(y * size + x) as usize] = TrimapValue::Unknown;
                }
            }
        }
        let selection = MatteService::select("circle", &image, &trimap, MatteOptions::default());
        let refined = MatteService::refine(&selection, RefineSpec { smoothness: 1.0, ..Default::default() });
        let boundary = alpha_to_boundary(&refined.alpha, FitPolicy::default());
        assert_eq!(boundary.loops.len(), 1);
        let points = &boundary.loops[0];
        let mean_r = points.iter().map(|p| ((p[0] - 64.0).powi(2) + (p[1] - 64.0).powi(2)).sqrt()).sum::<f32>() / points.len() as f32;
        assert!((mean_r - 30.0).abs() < 2.0, "mean radius {mean_r}");
    }

    #[test]
    fn refine_increments_revision_and_invalidates_vector() {
        let (image, trimap) = fixture();
        let selection = MatteService::select("sel-1", &image, &trimap, MatteOptions::default());
        let refined = MatteService::refine(&selection, RefineSpec { smoothness: 1.0, ..Default::default() });
        assert_eq!(refined.revision, selection.revision + 1);
        assert!(refined.vector.is_none());
        assert_eq!(refined.id, selection.id);
    }
}
