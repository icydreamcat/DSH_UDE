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
    pub peak_texture_bytes: u64,
    pub submit_count: u32,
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
    let mut peak_texture_bytes = 0u64;
    let mut submit_count = 0u32;
    for _ in 0..options.frames {
        let start = Instant::now();
        let output = service.render_document(document, &request, base_dir)?;
        peak_texture_bytes = peak_texture_bytes.max(output.report.peak_texture_bytes);
        submit_count = submit_count.max(output.report.submit_count);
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
        peak_texture_bytes,
        submit_count,
    })
}

pub fn run_json(document_json: &Path, base_dir: &Path, options: &BenchmarkOptions) -> Result<BenchmarkReport> {
    let document: Document = serde_json::from_slice(&std::fs::read(document_json)?)?;
    run(&document, base_dir, options)
}


#[cfg(test)]
mod tests {
    use super::*;
    use ude_core::{FilterEntry, LayerKind, LayerSpec, MaskSpec, CanvasFilter, PathSpec};

    #[test]
    fn r5_benchmark_reports_pipeline_metrics() {
        let Ok(_) = RenderService::new() else { return; };
        let base = std::env::temp_dir().join(format!("ude-bench-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&base);
        let asset = base.join("bench.png");
        let _ = image::RgbaImage::from_pixel(16, 16, image::Rgba([40, 120, 220, 255])).save(&asset);

        let mut doc = Document::new(1920, 1080, "#101820").unwrap();
        let mut bg = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 1920.0, 1080.0);
        bg.fill = Some("#202830".into());
        doc.add_layer(bg).unwrap();
        let mut image_layer = LayerSpec::new(LayerKind::Image, 80.0, 80.0, 480.0, 270.0);
        image_layer.image = Some(ude_core::ImageSpec { src: "bench.png".into(), fit: ude_core::ImageFit::Cover });
        doc.add_layer(image_layer).unwrap();
        let mut path = LayerSpec::new(LayerKind::Path, 640.0, 120.0, 640.0, 480.0);
        path.path = Some(PathSpec {
            points: vec![[0.0, 0.0], [1.0, 0.0], [0.8, 1.0], [0.2, 1.0]],
            subpaths: Vec::new(), fill: Some("#C83232".into()), holes: Vec::new(),
            fill_rule: "evenodd".into(), stroke: "#00000000".into(), width: 0.0,
            closed: true, progress: 1.0, curves: Vec::new(), width_profile: Vec::new(), dash: Vec::new(),
        });
        path.mask = Some(MaskSpec::Rect { x: 700.0, y: 160.0, w: 520.0, h: 400.0, corner_radius: 24.0, feather: 8.0, invert: false, opacity: 1.0 });
        doc.add_layer(path).unwrap();
        doc.add_filter(FilterEntry::Plain(CanvasFilter::Posterize { levels: 6 })).unwrap();

        let report = run(&doc, &base, &BenchmarkOptions { frames: 2, scale: 1.0 }).expect("benchmark");
        assert_eq!(report.frames, 2);
        assert!(report.mean_ms > 0.0);
        assert!(report.p95_ms > 0.0);
        assert!(report.peak_texture_bytes > 0);
        assert!(report.submit_count >= 1);
        eprintln!("R5 1920x1080: mean={:.2}ms p95={:.2}ms peak={}B submits={}",
            report.mean_ms, report.p95_ms, report.peak_texture_bytes, report.submit_count);
        let _ = std::fs::remove_dir_all(&base);
    }
}
