//! RenderService lifecycle owned by the engine service.

use std::path::Path;

use ude_core::{Document, Result};
use ude_gpu::{LayerRender, RenderOutput};

use crate::command::EngineService;
use crate::{RenderRequest, RenderService};

pub fn new_renderer() -> Result<RenderService> { RenderService::new() }

pub fn ensure_renderer(engine: &mut EngineService) -> Result<()> {
    if engine.session().renderer.is_some() {
        return Ok(());
    }
    let config = engine.session().runtime_config().clone();
    let base_dir = engine.session().workspace().ok();
    let mut renderer = RenderService::with_config(&config)?;
    if let Some(base_dir) = base_dir {
        renderer = renderer.with_base_dir(base_dir);
    }
    engine.session_mut().renderer = Some(renderer);
    Ok(())
}

pub fn renderer_ready(engine: &EngineService) -> bool {
    engine.session().renderer.is_some()
}

pub fn take_renderer(engine: &mut EngineService) -> Option<RenderService> {
    engine.session_mut().renderer.take()
}

pub fn restore_renderer(engine: &mut EngineService, renderer: Option<RenderService>) {
    engine.session_mut().renderer = renderer;
}


pub fn render_document(
    engine: &mut EngineService,
    document: &Document,
    request: &RenderRequest,
    base_dir: &Path,
) -> Result<RenderOutput> {
    ensure_renderer(engine)?;
    let session = engine.session_mut();
    session
        .renderer
        .as_ref()
        .ok_or_else(|| ude_core::UdeError::Gpu("renderer was not initialised".to_string()))?
        .render_document(document, request, base_dir)
}

pub fn render_layer(
    engine: &mut EngineService,
    document: &Document,
    layer: &ude_core::Layer,
    base_dir: &Path,
) -> Result<Option<LayerRender>> {
    ensure_renderer(engine)?;
    let session = engine.session_mut();
    session
        .renderer
        .as_ref()
        .ok_or_else(|| ude_core::UdeError::Gpu("renderer was not initialised".to_string()))?
        .render_layer(document, layer, base_dir)
}

pub fn render_with_cancel(
    engine: &mut EngineService,
    document: &Document,
    request: &RenderRequest,
    base_dir: &Path,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<RenderOutput> {
    ensure_renderer(engine)?;
    let session = engine.session_mut();
    session
        .renderer
        .as_ref()
        .ok_or_else(|| ude_core::UdeError::Gpu("renderer was not initialised".to_string()))?
        .render_with_cancel(document, request, base_dir, cancel)
}


pub fn render_with_cancel_on(
    renderer: &RenderService,
    document: &Document,
    request: &RenderRequest,
    base_dir: &Path,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<RenderOutput> {
    renderer.render_with_cancel(document, request, base_dir, cancel)
}
