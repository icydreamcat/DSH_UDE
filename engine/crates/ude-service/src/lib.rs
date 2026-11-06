//! Engine service boundary for rendering.
//!
//! MCP/CLI/panel adapters talk to this module; they must not construct
//! `GpuRenderer` or call render functions directly.

use std::path::Path;

pub mod vulkan_bridge;

use ude_core::Document;
use ude_gpu::{GpuRenderer, RenderOutput};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderKind {
    Preview,
    Export,
}

#[derive(Debug, Clone)]
pub struct RenderRequest {
    pub kind: RenderKind,
    pub scale: f32,
}

impl Default for RenderRequest {
    fn default() -> Self {
        Self { kind: RenderKind::Preview, scale: 1.0 }
    }
}

/// Service owning the GPU renderer. Adapters only pass documents/requests.
pub struct RenderService {
    renderer: GpuRenderer,
}

impl RenderService {
    pub fn new() -> ude_core::Result<Self> {
        Ok(Self { renderer: GpuRenderer::new()? })
    }

    pub fn render_document(
        &self,
        document: &Document,
        request: &RenderRequest,
        base_dir: &Path,
    ) -> ude_core::Result<RenderOutput> {
        self.renderer.render(document, request.scale, base_dir)
    }

    pub fn render_with_cancel(
        &self,
        document: &Document,
        request: &RenderRequest,
        base_dir: &Path,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> ude_core::Result<RenderOutput> {
        self.renderer.render_with_cancel(document, request.scale, base_dir, cancel)
    }

    pub fn render_layer(
        &self,
        document: &Document,
        layer: &ude_core::Layer,
        base_dir: &Path,
    ) -> ude_core::Result<Option<ude_gpu::LayerRender>> {
        self.renderer.render_layer(document, layer, base_dir)
    }

    pub fn is_ready(&self) -> bool {
        true
    }
}



/// Material rendering is part of the same service boundary as scene rendering.
pub struct MaterialService;

impl MaterialService {
    pub fn preview(
        graph: &ude_scene3d::MaterialGraph,
        width: u32,
        height: u32,
        base_dir: &Path,
    ) -> ude_core::Result<Vec<u8>> {
        ude_scene3d::material_graph::render_material_preview(graph, width, height, base_dir)
            .map_err(ude_core::UdeError::InvalidDocument)
    }

    pub fn swatch(
        graph: &ude_scene3d::MaterialGraph,
        width: u32,
        height: u32,
        base_dir: &Path,
    ) -> ude_core::Result<Vec<u8>> {
        ude_scene3d::material_graph::render_material_swatch(graph, width, height, base_dir)
            .map_err(ude_core::UdeError::InvalidDocument)
    }
}


/// CPU scene reference/oracle; production GPU rendering goes through RenderService.
pub struct SceneService;

impl SceneService {
    pub fn preview(
        scene: &ude_scene3d::Scene3d,
        width: u32,
        height: u32,
    ) -> (Vec<u8>, ude_scene3d::RenderStats) {
        ude_scene3d::render_with_stats(scene, width, height)
    }
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderPassKind {
    Layer,
    LayerEffect,
    CanvasFilter,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderPass {
    pub kind: RenderPassKind,
    pub layer_id: Option<String>,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderPlan {
    pub passes: Vec<RenderPass>,
}

impl RenderPlan {
    pub fn pass_count(&self) -> usize {
        self.passes.len()
    }
}

/// Mechanical plan: document order for layers, then effects, then canvas filters.
/// This is the first CPU-side pass list; the renderer consumes it once the
/// 2D/3D graph is merged.
pub struct RenderPlanner;

impl RenderPlanner {
    pub fn plan(document: &Document) -> RenderPlan {
        let mut passes = Vec::new();
        for layer in document.layers() {
            if !layer.visible { continue; }
            passes.push(RenderPass {
                kind: RenderPassKind::Layer,
                layer_id: Some(layer.id.clone()),
                label: format!("{:?}", layer.kind).to_lowercase(),
            });
            for (index, _) in layer.effects.iter().enumerate() {
                passes.push(RenderPass {
                    kind: RenderPassKind::LayerEffect,
                    layer_id: Some(layer.id.clone()),
                    label: format!("effect[{index}]"),
                });
            }
        }
        for (index, _) in document.filters().iter().enumerate() {
            passes.push(RenderPass {
                kind: RenderPassKind::CanvasFilter,
                layer_id: None,
                label: format!("filter[{index}]"),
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
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 0.0, 0.0, 50.0, 50.0);
        spec.fill = Some("#000000".to_string());
        document.add_layer(spec).unwrap();
        let plan = RenderPlanner::plan(&document);
        assert_eq!(plan.pass_count(), 1);
        assert_eq!(plan.passes[0].kind, RenderPassKind::Layer);
    }
}


#[derive(Debug, Clone)]
pub struct CompareCpuWgpu {
    pub cpu: Vec<u8>,
    pub wgpu: Vec<u8>,
    pub mae: f64,
    pub rmse: f64,
    pub psnr: f64,
}

impl MaterialService {
    pub fn compare_cpu_wgpu(
        scene: &ude_scene3d::Scene3d,
        width: u32,
        height: u32,
        render: &RenderService,
        base_dir: &Path,
    ) -> ude_core::Result<CompareCpuWgpu> {
        let cpu = SceneService::preview(scene, width, height).0;
        let mut document = Document::new(width, height, "#000000")?;
        let mut spec = ude_core::LayerSpec::new(
            ude_core::LayerKind::Scene3d,
            0.0,
            0.0,
            width as f32,
            height as f32,
        );
        spec.scene3d = Some(scene.clone());
        document.add_layer(spec)?;
        let wgpu = render
            .render_document(
                &document,
                &RenderRequest { kind: RenderKind::Preview, scale: 1.0 },
                base_dir,
            )?
            .rgba;
        let (mae, rmse, psnr) = image_metrics(&cpu, &wgpu);
        Ok(CompareCpuWgpu { cpu, wgpu, mae, rmse, psnr })
    }
}

fn image_metrics(a: &[u8], b: &[u8]) -> (f64, f64, f64) {
    let length = a.len().min(b.len());
    if length == 0 {
        return (0.0, 0.0, 0.0);
    }
    let mut sum = 0.0f64;
    let mut squared = 0.0f64;
    let mut count = 0u64;
    for index in 0..length {
        if index % 4 == 3 {
            continue;
        }
        let delta = a[index] as f64 - b[index] as f64;
        sum += delta.abs();
        squared += delta * delta;
        count += 1;
    }
    let mae = sum / count.max(1) as f64;
    let mse = squared / count.max(1) as f64;
    let psnr = if mse <= 1e-9 { 99.0 } else { 10.0 * (255.0 * 255.0 / mse).log10() };
    (mae, mse.sqrt(), psnr)
}
