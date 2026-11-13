//! CPU-planned frame graph skeleton.
//!
//! Phase 1: turn the core RenderPlan into typed pass records with resource
//! identities. The executor migration follows; no pass function may submit its
//! own command buffer in the final design.

use ude_core::{Document, RenderPassKind, RenderPlan, RenderPlanner};

pub type ResourceId = u32;
pub type FramePassId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePassKind {
    Layer,
    Scene3d,
    LayerEffect,
    CanvasFilter,
    Composite,
    Readback,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FramePass {
    pub id: FramePassId,
    pub kind: FramePassKind,
    pub inputs: Vec<ResourceId>,
    pub output: ResourceId,
    pub layer_id: Option<String>,
    /// Index into layer.effects or document.filters for effect/filter passes.
    pub index: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameGraph {
    pub width: u32,
    pub height: u32,
    pub passes: Vec<FramePass>,
    pub output: ResourceId,
}

impl FrameGraph {
    /// Build resource identities from the core plan. Ping-pong textures are
    /// represented as explicit resources so the executor can reuse them.
    pub fn build(doc: &Document, width: u32, height: u32) -> Self {
        let plan: RenderPlan = RenderPlanner::plan(doc);
        Self::from_plan(&plan, width, height)
    }

    /// Consume the existing CPU plan instead of traversing the document again.
    pub fn from_plan(plan: &RenderPlan, width: u32, height: u32) -> Self {
        let mut passes = Vec::new();
        let mut next_resource = 0u32;
        let mut current = next_resource;
        next_resource += 1;
        let _background = current;
        for (index, pass) in plan.passes.iter().enumerate() {
            let kind = match pass.kind {
                RenderPassKind::Layer => FramePassKind::Layer,
                RenderPassKind::Scene3d => FramePassKind::Scene3d,
                RenderPassKind::LayerEffect => FramePassKind::LayerEffect,
                RenderPassKind::CanvasFilter => FramePassKind::CanvasFilter,
            };
            let output = next_resource;
            next_resource += 1;
            passes.push(FramePass {
                id: index as u32,
                kind,
                inputs: vec![current],
                output,
                layer_id: pass.layer_id.clone(),
                index: pass.index,
            });
            current = output;
        }
        passes.push(FramePass {
            id: passes.len() as u32,
            kind: FramePassKind::Readback,
            inputs: vec![current],
            output: next_resource,
            layer_id: None,
            index: None,
        });
        Self {
            width,
            height,
            passes,
            output: current,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.passes.is_empty() {
            return Err("frame graph has no passes".to_string());
        }
        for pass in &self.passes {
            if pass.inputs.iter().any(|input| *input > pass.output) {
                return Err(format!(
                    "pass {} has a forward resource dependency",
                    pass.id
                ));
            }
        }
        if self.passes.last().map(|pass| pass.kind) != Some(FramePassKind::Readback) {
            return Err("frame graph must end with readback".to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_plan_matches_build() {
        let mut doc = Document::new(16, 16, "#000000").unwrap();
        doc.add_filter(ude_core::FilterEntry::Plain(ude_core::CanvasFilter::Posterize { levels: 2 })).unwrap();
        let plan = RenderPlanner::plan(&doc);
        let built = FrameGraph::build(&doc, 16, 16);
        let from_plan = FrameGraph::from_plan(&plan, 16, 16);
        assert_eq!(built.passes, from_plan.passes);
    }

    #[test]
    fn graph_starts_with_layer_and_ends_with_readback() {
        let mut doc = Document::new(100, 100, "#000000").unwrap();
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 0.0, 0.0, 50.0, 50.0);
        spec.fill = Some("#000000".to_string());
        doc.add_layer(spec).unwrap();
        let graph = FrameGraph::build(&doc, 100, 100);
        assert!(matches!(graph.passes[0].kind, FramePassKind::Layer));
        assert_eq!(
            graph.passes.last().map(|p| p.kind),
            Some(FramePassKind::Readback)
        );
        graph.validate().unwrap();
    }

    #[test]
    fn graph_carries_layer_effect_order() {
        let mut doc = Document::new(32, 32, "#000000").unwrap();
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 0.0, 0.0, 20.0, 20.0);
        spec.fill = Some("#ffffff".to_string());
        let id = doc.add_layer(spec).unwrap().id.clone();
        doc.add_effect(&id, ude_core::EffectEntry::Plain(ude_core::LayerEffect::ColorOverlay { color: "#ff0000".into(), opacity: 1.0, blend: ude_core::BlendMode::Normal })).unwrap();
        doc.add_effect(&id, ude_core::EffectEntry::Plain(ude_core::LayerEffect::ColorOverlay { color: "#0000ff".into(), opacity: 1.0, blend: ude_core::BlendMode::Normal })).unwrap();
        let graph = FrameGraph::build(&doc, 32, 32);
        let effects: Vec<_> = graph.passes.iter()
            .filter(|p| p.kind == FramePassKind::LayerEffect && p.layer_id.as_deref() == Some(id.as_str()))
            .filter_map(|p| p.index).collect();
        assert_eq!(effects, vec![0, 1]);
    }

    #[test]
    fn graph_carries_filter_indices() {
        let mut doc = Document::new(32, 32, "#000000").unwrap();
        doc.add_filter(ude_core::FilterEntry::Plain(ude_core::CanvasFilter::Posterize { levels: 4 })).unwrap();
        let graph = FrameGraph::build(&doc, 32, 32);
        let filter = graph.passes.iter().find(|p| p.kind == FramePassKind::CanvasFilter).expect("filter pass");
        assert_eq!(filter.index, Some(0));
    }
}
