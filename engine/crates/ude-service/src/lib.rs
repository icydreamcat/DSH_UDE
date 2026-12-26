//! Engine service boundary for rendering.
//!
//! MCP/CLI/panel adapters talk to this module; they must not construct
//! `GpuRenderer` or call render functions directly.

use std::path::Path;

pub mod benchmark;
pub mod command;
pub mod font_catalog;
pub mod ffmpeg;
pub mod render_frames;
pub mod vulkan_runtime;
pub mod recording;
pub mod render_runtime;
pub mod jobs;
pub mod recorder;
pub mod session;
pub mod vector;
pub mod trace_algo;
pub mod skills;
pub mod doctor;
pub mod review_overlay;
pub mod brand_kit;
pub mod perception;
pub mod vulkan_bridge;

use crate::vulkan_bridge::VulkanBridge;
use ude_core::{Document, LayerKind, LayerSpec};
use ude_gpu::{GpuRenderer, RenderOutput};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderKind {
    Preview,
    Export,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderStage {
    /// Cheap frame for AI/human inspection; never the final deliverable.
    Review,
    /// Full-quality frame after the review gate is accepted.
    Final,
}

#[derive(Debug, Clone)]
pub struct RenderRequest {
    pub kind: RenderKind,
    pub scale: f32,
    pub stage: RenderStage,
}

impl RenderRequest {
    /// Review frames are deliberately cheap; Final is the same graph at full scale.
    pub fn effective_scale(&self) -> f32 {
        match self.stage {
            RenderStage::Review => self.scale.min(0.5),
            RenderStage::Final => self.scale,
        }
    }
}

impl Default for RenderRequest {
    fn default() -> Self {
        Self {
            kind: RenderKind::Preview,
            scale: 1.0,
            stage: RenderStage::Review,
        }
    }
}

/// Service owning the GPU renderer. Adapters only pass documents/requests.
pub struct RenderService {
    renderer: GpuRenderer,
    base_dir: Option<std::path::PathBuf>,
}

impl RenderService {
    pub fn new() -> ude_core::Result<Self> {
        Self::with_config(&RuntimeConfig::default())
    }

    pub fn with_config(config: &RuntimeConfig) -> ude_core::Result<Self> {
        Ok(Self {
            renderer: GpuRenderer::with_config(config)?,
            base_dir: None,
        })
    }

    pub fn with_base_dir(mut self, base_dir: impl Into<std::path::PathBuf>) -> Self {
        self.base_dir = Some(base_dir.into());
        self
    }

    pub fn set_base_dir(&mut self, base_dir: Option<std::path::PathBuf>) {
        self.base_dir = base_dir;
    }

    pub fn render_document(
        &self,
        document: &Document,
        request: &RenderRequest,
        base_dir: &Path,
    ) -> ude_core::Result<RenderOutput> {
        self.renderer
            .render(document, request.effective_scale(), base_dir)
    }

    pub fn render_with_cancel(
        &self,
        document: &Document,
        request: &RenderRequest,
        base_dir: &Path,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> ude_core::Result<RenderOutput> {
        self.renderer
            .render_with_cancel(document, request.effective_scale(), base_dir, cancel)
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

    pub fn renderer_name(&self) -> String { self.renderer.renderer_name() }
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
        let port = ude_scene3d::CpuScenePort;
        Self::preview_with_port(&port, scene, width, height)
            .unwrap_or_else(|_| ude_scene3d::render_with_stats(scene, width, height))
    }

    pub fn preview_with_port(
        port: &dyn ude_scene3d::ScenePort,
        scene: &ude_scene3d::Scene3d,
        width: u32,
        height: u32,
    ) -> Result<(Vec<u8>, ude_scene3d::RenderStats), String> {
        let request = ude_scene3d::SceneRequest {
            scene,
            width,
            height,
            frame: 0,
        };
        port.render_scene_with_stats(&request)
    }
}

impl ude_scene3d::ScenePort for RenderService {
    fn backend(&self) -> &'static str {
        "wgpu"
    }

    fn render_scene(&self, request: &ude_scene3d::SceneRequest<'_>) -> Result<Vec<u8>, String> {
        request.validate()?;
        let mut document = Document::new(request.width, request.height, "#000000")
            .map_err(|error| error.to_string())?;
        let mut spec = LayerSpec::new(
            LayerKind::Scene3d,
            0.0,
            0.0,
            request.width as f32,
            request.height as f32,
        );
        spec.scene3d = Some(request.scene.clone());
        document
            .add_layer(spec)
            .map_err(|error| error.to_string())?;
        let render_request = RenderRequest {
            kind: RenderKind::Preview,
            scale: 1.0,
            stage: RenderStage::Final,
        };
        self.render_document(
            &document,
            &render_request,
            self.base_dir.as_deref().unwrap_or(Path::new(".")),
        )
        .map(|output| output.rgba)
            .map_err(|error| error.to_string())
    }
}

pub use session::{JobQueue, JobView, Session};
pub use ude_gpu::{FontFace, FontFamily, FontSummary, RuntimeConfig, has_font_family, measure_text_advances, system_font_families, system_font_summary};
pub use command::{CommandApplied, EngineCommand, EngineService, LayerPlacement, LayerUpdate, ObjectPatch, RenderToolRequest};
pub use perception::{
    ClassicalPerceptionBackend, ColorFeeling, HierarchyFeeling, MountainExpectation,
    ObservationDecision, PerceptionDelta, PerceptionPort, PerceptionSnapshot, extract_qa_flags,
    format_aspect_payload, parse_aspects,
};
pub use ude_core::{RenderPass, RenderPassKind, RenderPlan, RenderPlanner};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wgpu_scene_port_reports_backend() {
        if let Ok(service) = RenderService::new() {
            use ude_scene3d::ScenePort;
            assert_eq!(service.backend(), "wgpu");
        }
    }

    #[test]
    fn planner_lists_visible_layer_passes_in_document_order() {
        let mut document = Document::new(100, 100, "#000000").unwrap();
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 0.0, 0.0, 50.0, 50.0);
        spec.fill = Some("#000000".to_string());
        document.add_layer(spec).unwrap();
        let plan = RenderPlanner::plan(&document);
        assert_eq!(plan.pass_count(), 2);
        assert_eq!(plan.passes[0].kind, RenderPassKind::Layer);
        assert_eq!(plan.passes[1].kind, RenderPassKind::Blend);
    }

    #[test]
    fn compare_cpu_wgpu_keeps_full_frame_size() {
        let Ok(render) = RenderService::new() else { return };
        let scene = ude_scene3d::Scene3d {
            camera: ude_scene3d::Camera {
                position: [3.0, 2.0, 4.0],
                target: [0.0, 0.5, 0.0],
                up: [0.0, 1.0, 0.0],
                fov: 45.0,
                near: 0.1,
                far: 100.0,
                keyframes: Vec::new(),
            },
            light: Default::default(),
            objects: vec![ude_scene3d::Object {
                shape: "box".into(),
                position: [0.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0],
                size: [1.0, 1.0, 1.0],
                color: "#C83232".into(),
                reflectivity: 0.1,
                emissive: 0.0,
                material: None,
                material_graph: None,
            }],
            background: "#000000".to_string(),
            render: Default::default(),
            environment: Default::default(),
        };
        let result = MaterialService::compare_cpu_wgpu(&scene, 64, 48, &render, Path::new("."))
            .expect("compare");
        assert_eq!(result.cpu.len(), 64 * 48 * 4);
        assert_eq!(result.wgpu.len(), 64 * 48 * 4);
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
                &RenderRequest {
                    kind: RenderKind::Preview,
                    scale: 1.0,
                    stage: RenderStage::Final,
                },
                base_dir,
            )?
            .rgba;
        let (mae, rmse, psnr) = image_metrics(&cpu, &wgpu);
        Ok(CompareCpuWgpu {
            cpu,
            wgpu,
            mae,
            rmse,
            psnr,
        })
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
    let psnr = if mse <= 1e-9 {
        99.0
    } else {
        10.0 * (255.0 * 255.0 / mse).log10()
    };
    (mae, mse.sqrt(), psnr)
}

#[derive(Debug, Clone)]
pub struct CompareAll {
    pub cpu: Vec<u8>,
    pub wgpu: Vec<u8>,
    pub vulkan: Vec<u8>,
    pub cpu_wgpu: (f64, f64, f64),
    pub cpu_vulkan: (f64, f64, f64),
    pub wgpu_vulkan: (f64, f64, f64),
}

impl MaterialService {
    pub fn compare_all(
        scene: &ude_scene3d::Scene3d,
        width: u32,
        height: u32,
        render: &RenderService,
        vulkan: &VulkanBridge,
        base_dir: &Path,
    ) -> ude_core::Result<CompareAll> {
        let pair = Self::compare_cpu_wgpu(scene, width, height, render, base_dir)?;
        let vulkan_rgba = vulkan.render(scene)?;
        Ok(CompareAll {
            cpu_wgpu: (pair.mae, pair.rmse, pair.psnr),
            cpu_vulkan: image_metrics(&pair.cpu, &vulkan_rgba),
            wgpu_vulkan: image_metrics(&pair.wgpu, &vulkan_rgba),
            cpu: pair.cpu,
            wgpu: pair.wgpu,
            vulkan: vulkan_rgba,
        })
    }
}


/// Render one document snapshot to a PNG file. This is an engine capability,
/// not an MCP adapter concern.
pub fn render_frame_file(
    doc_path: &std::path::Path,
    output_path: &std::path::Path,
    frame: u32,
    scale: f32,
    base_dir: &std::path::Path,
) -> ude_core::Result<()> {
    let text = std::fs::read_to_string(doc_path)?;
    let mut document: Document = serde_json::from_str(&text)?;
    document.ensure_ids();
    let evaluated = document.evaluate(frame)?;
    let renderer = RenderService::new()?;
    let output = renderer.render_document(
        &evaluated,
        &RenderRequest { kind: RenderKind::Preview, scale, stage: RenderStage::Final },
        base_dir,
    )?;
    let bytes = ude_encode::encode_image(ude_encode::ImageFormat::Png, output.width, output.height, &output.rgba, None)?;
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(output_path, bytes)?;
    Ok(())
}
