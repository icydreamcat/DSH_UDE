//! CPU-side render plan shared by the service and GPU renderer.
//!
//! The plan is deliberately mechanical: visible layers in document order, their
//! effects, mask, blend, then canvas filters. The GPU renderer executes this
//! pass order directly.

use crate::Document;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderPassKind {
    Layer,
    Scene3d,
    LayerEffect,
    Mask,
    Blend,
    CanvasFilter,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderPass {
    pub kind: RenderPassKind,
    pub layer_id: Option<String>,
    pub label: String,
    /// Index into layer.effects or document.filters for effect/filter passes.
    pub index: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderPlan {
    pub passes: Vec<RenderPass>,
}

impl RenderPlan {
    pub fn pass_count(&self) -> usize {
        self.passes.len()
    }

    pub fn effect_indices(&self, layer_id: &str) -> Vec<usize> {
        self.passes
            .iter()
            .filter(|pass| {
                pass.kind == RenderPassKind::LayerEffect
                    && pass.layer_id.as_deref() == Some(layer_id)
            })
            .filter_map(|pass| pass.index)
            .collect()
    }

    pub fn filter_indices(&self) -> Vec<usize> {
        self.passes
            .iter()
            .filter(|pass| pass.kind == RenderPassKind::CanvasFilter)
            .filter_map(|pass| pass.index)
            .collect()
    }

    pub fn effect_count(&self, layer_id: &str) -> usize {
        self.passes
            .iter()
            .filter(|pass| {
                pass.kind == RenderPassKind::LayerEffect
                    && pass.layer_id.as_deref() == Some(layer_id)
            })
            .count()
    }

    pub fn scene3d_count(&self) -> usize {
        self.passes
            .iter()
            .filter(|pass| pass.kind == RenderPassKind::Scene3d)
            .count()
    }

    pub fn filter_count(&self) -> usize {
        self.passes
            .iter()
            .filter(|pass| pass.kind == RenderPassKind::CanvasFilter)
            .count()
    }

    pub fn layer_ids(&self) -> Vec<&str> {
        self.passes
            .iter()
            .filter(|pass| matches!(pass.kind, RenderPassKind::Layer | RenderPassKind::Scene3d))
            .filter_map(|pass| pass.layer_id.as_deref())
            .collect()
    }
}

pub struct RenderPlanner;

impl RenderPlanner {
    pub fn plan(document: &Document) -> RenderPlan {
        let mut passes = Vec::new();
        for layer in document.renderable_layers() {
            passes.push(RenderPass {
                kind: if layer.kind == crate::LayerKind::Scene3d {
                    RenderPassKind::Scene3d
                } else {
                    RenderPassKind::Layer
                },
                layer_id: Some(layer.id.clone()),
                label: format!("{:?}", layer.kind).to_lowercase(),
                index: None,
            });
            for (index, _) in layer.effects.iter().enumerate() {
                passes.push(RenderPass {
                    kind: RenderPassKind::LayerEffect,
                    layer_id: Some(layer.id.clone()),
                    label: format!("effect[{index}]"),
                    index: Some(index),
                });
            }
            if layer.mask.is_some() {
                passes.push(RenderPass {
                    kind: RenderPassKind::Mask,
                    layer_id: Some(layer.id.clone()),
                    label: "mask".to_string(),
                    index: None,
                });
            }
            passes.push(RenderPass {
                kind: RenderPassKind::Blend,
                layer_id: Some(layer.id.clone()),
                label: "blend".to_string(),
                index: None,
            });
        }
        for (index, _) in document.filters().iter().enumerate() {
            passes.push(RenderPass {
                kind: RenderPassKind::CanvasFilter,
                layer_id: None,
                label: format!("filter[{index}]"),
                index: Some(index),
            });
        }
        RenderPlan { passes }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planner_lists_visible_layer_passes_in_document_order() {
        let mut document = Document::new(100, 100, "#000000").unwrap();
        let mut spec = crate::LayerSpec::new(crate::LayerKind::Rect, 0.0, 0.0, 50.0, 50.0);
        spec.fill = Some("#000000".to_string());
        document.add_layer(spec).unwrap();
        let plan = RenderPlanner::plan(&document);
        assert_eq!(plan.pass_count(), 2);
        assert_eq!(plan.passes[0].kind, RenderPassKind::Layer);
        assert_eq!(plan.passes[1].kind, RenderPassKind::Blend);
        assert_eq!(plan.layer_ids(), vec![document.layers()[0].id.as_str()]);
        assert_eq!(plan.scene3d_count(), 0);
    }
}
