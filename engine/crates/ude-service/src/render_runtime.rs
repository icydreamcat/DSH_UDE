//! RenderService lifecycle owned by the engine service.

use ude_core::Result;

use crate::session::Session;
use crate::RenderService;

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
