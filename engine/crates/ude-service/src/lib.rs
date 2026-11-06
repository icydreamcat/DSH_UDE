//! Engine service boundary for rendering.
//!
//! MCP/CLI/panel adapters talk to this module; they must not construct
//! `GpuRenderer` or call render functions directly.

use std::path::Path;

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
