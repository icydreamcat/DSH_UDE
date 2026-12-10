//! CPU-planned frame graph.
//!
//! The GPU renderer consumes this pass list directly: Layer/Scene3d content,
//! LayerEffect, Mask, Blend, CanvasFilter and Readback. There is no separate
//! `ordered_layers` execution loop.

use std::cell::{Cell, RefCell};

use ude_core::{Document, RenderPassKind, RenderPlan, RenderPlanner};


/// Frame-local command queue. The renderer records into it; only this executor
/// may take the buffers and account for a queue submission.
pub struct FrameExecutor {
    deferred: Cell<bool>,
    pending: RefCell<Vec<wgpu::CommandBuffer>>,
    submits: Cell<u32>,
}

impl FrameExecutor {
    pub fn new() -> Self {
        Self { deferred: Cell::new(false), pending: RefCell::new(Vec::new()), submits: Cell::new(0) }
    }

    pub fn begin(&self) {
        self.deferred.set(true);
        self.pending.borrow_mut().clear();
        self.submits.set(0);
    }

    pub fn end(&self) {
        self.deferred.set(false);
    }

    pub fn is_deferred(&self) -> bool {
        self.deferred.get()
    }

    pub fn set_deferred(&self, value: bool) {
        self.deferred.set(value);
    }

    pub fn push(&self, buffer: wgpu::CommandBuffer) {
        self.pending.borrow_mut().push(buffer);
    }

    pub fn extend(&self, buffers: Vec<wgpu::CommandBuffer>) {
        self.pending.borrow_mut().extend(buffers);
    }

    pub fn pending_mut(&self) -> std::cell::RefMut<'_, Vec<wgpu::CommandBuffer>> {
        self.pending.borrow_mut()
    }

    pub fn take(&self) -> Vec<wgpu::CommandBuffer> {
        std::mem::take(&mut *self.pending.borrow_mut())
    }

    pub fn mark_submit(&self) {
        self.submits.set(self.submits.get() + 1);
    }

    pub fn count(&self) -> u32 {
        self.submits.get()
    }
}

pub type ResourceId = u32;
pub type FramePassId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassBackend {
    Gpu,
    Cpu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePassKind {
    Layer,
    Scene3d,
    LayerEffect,
    Mask,
    Blend,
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
    /// CPU-planned backend. The renderer dispatches; it does not re-decide.
    pub backend: PassBackend,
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
        Self::from_plan(doc, &plan, width, height)
    }

    /// Consume the existing CPU plan instead of traversing the document again.
    /// The document is used only to classify the already-planned passes.
    pub fn from_plan(doc: &Document, plan: &RenderPlan, width: u32, height: u32) -> Self {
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
                RenderPassKind::Mask => FramePassKind::Mask,
                RenderPassKind::Blend => FramePassKind::Blend,
                RenderPassKind::CanvasFilter => FramePassKind::CanvasFilter,
            };
            let output = next_resource;
            next_resource += 1;
            let backend = match pass.kind {
                RenderPassKind::LayerEffect => pass
                    .layer_id
                    .as_deref()
                    .and_then(|id| doc.layers().iter().find(|layer| layer.id == id))
                    .and_then(|layer| pass.index.and_then(|i| layer.effects.get(i)))
                    .map(effect_backend)
                    .unwrap_or(PassBackend::Cpu),
                RenderPassKind::CanvasFilter => pass
                    .index
                    .and_then(|i| doc.filters().get(i))
                    .map(filter_backend)
                    .unwrap_or(PassBackend::Cpu),
                RenderPassKind::Mask => {
                    if std::env::var_os("UDE_CPU_FILTER_ORACLE").is_some() {
                        PassBackend::Cpu
                    } else {
                        PassBackend::Gpu
                    }
                }
                RenderPassKind::Blend => PassBackend::Gpu,
                RenderPassKind::Layer | RenderPassKind::Scene3d => PassBackend::Gpu,
            };
            passes.push(FramePass {
                id: index as u32,
                kind,
                inputs: vec![current],
                output,
                layer_id: pass.layer_id.clone(),
                index: pass.index,
                backend,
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
            backend: PassBackend::Gpu,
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

fn filter_backend(entry: &ude_core::FilterEntry) -> PassBackend {
    if std::env::var_os("UDE_CPU_FILTER_ORACLE").is_some() {
        return PassBackend::Cpu;
    }
    match entry.filter() {
        ude_core::CanvasFilter::Blur { .. }
        | ude_core::CanvasFilter::Curves { .. }
        | ude_core::CanvasFilter::Duotone { .. }
        | ude_core::CanvasFilter::Vignette { .. }
        | ude_core::CanvasFilter::HueSaturation { .. }
        | ude_core::CanvasFilter::Levels { .. }
        | ude_core::CanvasFilter::Posterize { .. }
        | ude_core::CanvasFilter::Glass { .. } => PassBackend::Gpu,
        _ => PassBackend::Cpu,
    }
}

fn effect_backend(entry: &ude_core::EffectEntry) -> PassBackend {
    if std::env::var_os("UDE_CPU_FILTER_ORACLE").is_some() {
        return PassBackend::Cpu;
    }
    match entry.effect() {
        ude_core::LayerEffect::ColorOverlay { blend, .. }
            if matches!(
                blend,
                ude_core::BlendMode::Normal
                    | ude_core::BlendMode::Multiply
                    | ude_core::BlendMode::Screen
                    | ude_core::BlendMode::Overlay
                    | ude_core::BlendMode::Darken
                    | ude_core::BlendMode::Lighten
            ) =>
        {
            PassBackend::Gpu
        }
        ude_core::LayerEffect::GradientOverlay { gradient, blend: ude_core::BlendMode::Normal, .. }
            if gradient.stops.len() <= 16 =>
        {
            PassBackend::Gpu
        }
        ude_core::LayerEffect::Stroke { blend: ude_core::BlendMode::Normal, .. }
        | ude_core::LayerEffect::DropShadow { blend: ude_core::BlendMode::Normal, .. }
        | ude_core::LayerEffect::OuterGlow { blend: ude_core::BlendMode::Normal, .. }
        | ude_core::LayerEffect::InnerShadow { blend: ude_core::BlendMode::Normal, .. }
        | ude_core::LayerEffect::InnerGlow { blend: ude_core::BlendMode::Normal, .. } => PassBackend::Gpu,
        _ => PassBackend::Cpu,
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
        let from_plan = FrameGraph::from_plan(&doc, &plan, 16, 16);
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
    fn scoped_filter_is_planned_gpu_by_default() {
        let mut doc = Document::new(16, 16, "#000000").unwrap();
        doc.add_filter(ude_core::FilterEntry::Plain(ude_core::CanvasFilter::Posterize { levels: 2 })).unwrap();
        doc.add_filter(ude_core::FilterEntry::Scoped {
            id: None,
            filter: ude_core::CanvasFilter::Posterize { levels: 2 },
            scope: Some(ude_core::MaskSpec::Rect { x: 0.0, y: 0.0, w: 8.0, h: 8.0, corner_radius: 0.0, feather: 0.0, invert: false, opacity: 1.0 }),
        }).unwrap();
        let graph = FrameGraph::build(&doc, 16, 16);
        let filters: Vec<_> = graph.passes.iter().filter(|p| p.kind == FramePassKind::CanvasFilter).collect();
        assert_eq!(filters[0].backend, PassBackend::Gpu);
        assert_eq!(filters[1].backend, PassBackend::Gpu);
        let masks: Vec<_> = graph.passes.iter().filter(|p| p.kind == FramePassKind::Mask).collect();
        assert!(masks.iter().all(|pass| pass.backend == PassBackend::Gpu));
    }

    #[test]
    fn cpu_oracle_forces_scoped_filter_and_mask_to_cpu() {
        struct EnvGuard;
        impl Drop for EnvGuard {
            fn drop(&mut self) {
                unsafe { std::env::remove_var("UDE_CPU_FILTER_ORACLE"); }
            }
        }
        unsafe { std::env::set_var("UDE_CPU_FILTER_ORACLE", "1"); }
        let _guard = EnvGuard;
        let mut doc = Document::new(16, 16, "#000000").unwrap();
        let mut layer = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 0.0, 0.0, 8.0, 8.0);
        layer.fill = Some("#ffffff".into());
        layer.mask = Some(ude_core::MaskSpec::Rect { x: 0.0, y: 0.0, w: 8.0, h: 8.0, corner_radius: 0.0, feather: 0.0, invert: false, opacity: 1.0 });
        doc.add_layer(layer).unwrap();
        doc.add_filter(ude_core::FilterEntry::Scoped {
            id: None,
            filter: ude_core::CanvasFilter::Posterize { levels: 2 },
            scope: Some(ude_core::MaskSpec::Rect { x: 0.0, y: 0.0, w: 8.0, h: 8.0, corner_radius: 0.0, feather: 0.0, invert: false, opacity: 1.0 }),
        }).unwrap();
        let graph = FrameGraph::build(&doc, 16, 16);
        assert!(graph.passes.iter().filter(|p| p.kind == FramePassKind::CanvasFilter).all(|p| p.backend == PassBackend::Cpu));
        assert!(graph.passes.iter().filter(|p| p.kind == FramePassKind::Mask).all(|p| p.backend == PassBackend::Cpu));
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
