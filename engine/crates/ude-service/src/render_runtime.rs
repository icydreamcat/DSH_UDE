//! RenderService lifecycle owned by the engine service.

use std::path::Path;

use ude_core::{Document, Result};
use ude_gpu::{LayerRender, RenderOutput};

use crate::session::Session;
use crate::{RenderRequest, RenderService};

pub fn new_renderer() -> Result<RenderService> { RenderService::new() }

pub fn ensure_renderer(session: &mut Session) -> Result<()> {
    if session.renderer.is_none() {
        session.renderer = Some(RenderService::new()?);
    }
    Ok(())
}

pub fn renderer_ready(session: &Session) -> bool {
    session.renderer.is_some()
}

pub fn take_renderer(session: &mut Session) -> Option<RenderService> {
    session.renderer.take()
}

pub fn restore_renderer(session: &mut Session, renderer: Option<RenderService>) {
    session.renderer = renderer;
}


pub fn render_document(
    session: &mut Session,
    document: &Document,
    request: &RenderRequest,
    base_dir: &Path,
) -> Result<RenderOutput> {
    ensure_renderer(session)?;
    session
        .renderer
        .as_ref()
        .ok_or_else(|| ude_core::UdeError::Gpu("renderer was not initialised".to_string()))?
        .render_document(document, request, base_dir)
}

pub fn render_layer(
    session: &mut Session,
    document: &Document,
    layer: &ude_core::Layer,
    base_dir: &Path,
) -> Result<Option<LayerRender>> {
    ensure_renderer(session)?;
    session
        .renderer
        .as_ref()
        .ok_or_else(|| ude_core::UdeError::Gpu("renderer was not initialised".to_string()))?
        .render_layer(document, layer, base_dir)
}

pub fn render_with_cancel(
    session: &mut Session,
    document: &Document,
    request: &RenderRequest,
    base_dir: &Path,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<RenderOutput> {
    ensure_renderer(session)?;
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
