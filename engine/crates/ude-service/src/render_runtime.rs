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

// ── Persistent asynchronous export worker ──────────────────────────────────
//
// One lazily-started thread owns one RenderService. Jobs are processed in FIFO
// order; the renderer (device, pipelines, fonts) is reused across jobs.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;

pub struct ExportJob {
    pub document: Document,
    pub request: RenderRequest,
    pub base_dir: std::path::PathBuf,
    pub cancelled: std::sync::Arc<AtomicBool>,
    pub reply: Sender<Result<RenderOutput>>,
}

static EXPORT_SENDER: OnceLock<Sender<ExportJob>> = OnceLock::new();
static EXPORT_WORKER_STARTS: AtomicU64 = AtomicU64::new(0);

pub fn export_worker_starts() -> u64 {
    EXPORT_WORKER_STARTS.load(Ordering::SeqCst)
}

fn export_sender() -> &'static Sender<ExportJob> {
    EXPORT_SENDER.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<ExportJob>();
        std::thread::Builder::new()
            .name("ude-export-worker".to_string())
            .spawn(move || {
                EXPORT_WORKER_STARTS.fetch_add(1, Ordering::SeqCst);
                let mut renderer: Option<RenderService> = None;
                for job in receiver {
                    if job.cancelled.load(Ordering::SeqCst) {
                        let _ = job.reply.send(Err(ude_core::UdeError::Unsupported("cancelled".into())));
                        continue;
                    }
                    if renderer.is_none() {
                        match RenderService::new() {
                            Ok(mut created) => {
                                created.set_base_dir(Some(job.base_dir.clone()));
                                renderer = Some(created);
                            }
                            Err(error) => {
                                let _ = job.reply.send(Err(error));
                                continue;
                            }
                        }
                    }
                    let Some(active) = renderer.as_mut() else { continue; };
                    active.set_base_dir(Some(job.base_dir.clone()));
                    let result = active.render_with_cancel(&job.document, &job.request, &job.base_dir, &job.cancelled);
                    let _ = job.reply.send(result);
                }
            })
            .expect("spawn export worker");
        sender
    })
}

/// Queue one export on the persistent worker and wait for its result. The
/// caller still decides encoding/writing, keeping the worker free of adapter
/// policy.
pub fn export_with_cancel(
    document: &Document,
    request: &RenderRequest,
    base_dir: &Path,
    cancelled: &std::sync::Arc<AtomicBool>,
) -> Result<RenderOutput> {
    let (reply, receiver) = mpsc::channel();
    export_sender()
        .send(ExportJob {
            document: document.clone(),
            request: request.clone(),
            base_dir: base_dir.to_path_buf(),
            cancelled: cancelled.clone(),
            reply,
        })
        .map_err(|_| ude_core::UdeError::Gpu("export worker unavailable".into()))?;
    receiver
        .recv()
        .map_err(|_| ude_core::UdeError::Gpu("export worker dropped".into()))?
}

#[cfg(test)]
mod export_worker_tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn export_worker_reuses_one_renderer_and_honours_cancel() {
        if RenderService::new().is_err() { return; }
        let document = Document::new(8, 8, "#808080").unwrap();
        let request = RenderRequest { kind: crate::RenderKind::Preview, scale: 1.0, stage: crate::RenderStage::Final };
        let base = std::env::temp_dir();
        let before = export_worker_starts();
        let cancelled = Arc::new(AtomicBool::new(false));
        export_with_cancel(&document, &request, &base, &cancelled).expect("first");
        export_with_cancel(&document, &request, &base, &cancelled).expect("second");
        assert_eq!(export_worker_starts(), before + 1, "worker must be reused");
        let cancelled = Arc::new(AtomicBool::new(true));
        let error = export_with_cancel(&document, &request, &base, &cancelled).unwrap_err();
        assert!(error.to_string().contains("cancelled"), "{error}");
    }
}
