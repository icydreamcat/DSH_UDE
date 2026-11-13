//! Project-level frame benchmark: full document -> RenderService, not shader-only.

use std::path::Path;
use std::time::Instant;
use ude_core::{Document, Result, UdeError};
use crate::RenderService;

#[derive(Debug, Clone, Copy)]
pub struct BenchmarkOptions {
    pub frames: usize,
    pub scale: f32,
}

impl Default for BenchmarkOptions {
    fn default() -> Self { Self { frames: 5, scale: 1.0 } }
}

#[derive(Debug, Clone)]
pub struct BenchmarkReport {
    pub frames: usize,
    pub total_ms: f64,
    pub mean_ms: f64,
    pub p95_ms: f64,
    pub min_ms: f64,
    pub max_ms: f64,
}

pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() { return 0.0; }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

pub fn run(document: &Document, base_dir: &Path, options: &BenchmarkOptions) -> Result<BenchmarkReport> {
    if options.frames == 0 { return Err(UdeError::InvalidDocument("frames must be > 0".into())); }
    let service = RenderService::new()?;
    let request = crate::RenderRequest {
        kind: crate::RenderKind::Preview,
        scale: options.scale,
        stage: crate::RenderStage::Final,
    };
    let mut times = Vec::with_capacity(options.frames);
    for _ in 0..options.frames {
        let start = Instant::now();
        service.render_document(document, &request, base_dir)?;
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let mut sorted = times.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let total: f64 = times.iter().sum();
    Ok(BenchmarkReport {
        frames: options.frames,
        total_ms: total,
        mean_ms: total / options.frames as f64,
        p95_ms: percentile(&sorted, 0.95),
        min_ms: *sorted.first().unwrap_or(&0.0),
        max_ms: *sorted.last().unwrap_or(&0.0),
    })
}

pub fn run_json(document_json: &Path, base_dir: &Path, options: &BenchmarkOptions) -> Result<BenchmarkReport> {
    let document: Document = serde_json::from_slice(&std::fs::read(document_json)?)?;
    run(&document, base_dir, options)
}
