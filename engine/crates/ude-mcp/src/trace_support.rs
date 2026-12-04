//! Trace artifact paths and trace-specific helpers.

use std::path::PathBuf;

use serde_json::{Value, json};

use ude_core::{LayerKind, LayerSpec, PathSpec, Result, UdeError};

use crate::{EngineService, design_artifact_path, lineart};
use ude_service::{RenderKind, RenderRequest as ServiceRenderRequest, RenderStage};

pub(crate) fn trace_dir(session: &EngineService, project: &str, trace_id: &str) -> Result<PathBuf> {
    let safe: String = trace_id.chars().map(|ch| if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') { ch } else { '-' }).collect();
    Ok(design_artifact_path(session, project)?
        .parent()
        .ok_or_else(|| UdeError::WorkspaceNotSet)?
        .join("trace")
        .join(safe))
}

pub(crate) fn read_trace_file(session: &EngineService, project: &str, trace_id: &str, name: &str) -> Result<Value> {
    let path = trace_dir(session, project, trace_id)?.join(name);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| UdeError::InvalidDocument(format!("cannot read {}: {error}", path.display())))?;
    Ok(serde_json::from_str(&text)?)
}

pub(crate) fn write_trace_file(session: &EngineService, project: &str, trace_id: &str, name: &str, value: &Value) -> Result<PathBuf> {
    let dir = trace_dir(session, project, trace_id)?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    std::fs::write(&path, serde_json::to_string_pretty(value)?)?;
    Ok(path)
}

pub(crate) fn now_millis() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub(crate) fn trace_line_options(plan: &Value) -> lineart::LineArtOptions {
    lineart::LineArtOptions {
        scale: plan.get("lineScale").and_then(Value::as_u64).unwrap_or(2) as u32,
        threshold: plan.get("lineThreshold").and_then(Value::as_u64).unwrap_or(14) as u8,
        max_strokes: plan.get("lineMaxStrokes").and_then(Value::as_u64).unwrap_or(400) as usize,
        width: plan.get("lineWidth").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        ..Default::default()
    }
}

pub(crate) fn path_spec_from_absolute(points: &[(f32, f32)], color: &str, width: f32) -> Result<LayerSpec> {
    if points.len() < 2 {
        return Err(UdeError::InvalidDocument("path needs at least 2 points".to_string()));
    }
    let min_x = points.iter().map(|p| p.0).fold(f32::MAX, f32::min);
    let min_y = points.iter().map(|p| p.1).fold(f32::MAX, f32::min);
    let max_x = points.iter().map(|p| p.0).fold(f32::MIN, f32::max);
    let max_y = points.iter().map(|p| p.1).fold(f32::MIN, f32::max);
    let w = (max_x - min_x).max(1.0);
    let h = (max_y - min_y).max(1.0);
    let normalized: Vec<[f32; 2]> = points.iter().map(|(x, y)| {
        [((x - min_x) / w).clamp(0.0, 1.0), ((y - min_y) / h).clamp(0.0, 1.0)]
    }).collect();
    let mut spec = LayerSpec::new(LayerKind::Path, min_x, min_y, w, h);
    spec.path = Some(PathSpec {
        points: normalized,
        subpaths: Vec::new(),
        fill: None,
        holes: Vec::new(),
        fill_rule: "nonzero".to_string(),
        stroke: color.to_string(),
        width: width.max(0.3),
        closed: false,
        progress: 1.0,
        curves: Vec::new(),
        width_profile: Vec::new(),
        dash: Vec::new(),
    });
    Ok(spec)
}

pub(crate) fn pool_path(session: &EngineService, project: &str, plan_id: &str) -> Result<PathBuf> {
    Ok(trace_dir(session, project, plan_id)?.join("pool.json"))
}

pub(crate) fn find_layer<'a>(layers: &'a [ude_core::Layer], id: &str) -> Option<&'a ude_core::Layer> {
    for layer in layers {
        if layer.id == id { return Some(layer); }
        if let Some(found) = find_layer(&layer.children, id) { return Some(found); }
    }
    None
}

pub(crate) fn component_bbox(value: &Value) -> Option<(f32, f32, f32, f32)> {
    let array = value.as_array()?;
    Some((
        array.first()?.as_f64()? as f32,
        array.get(1)?.as_f64()? as f32,
        array.get(2)?.as_f64()? as f32,
        array.get(3)?.as_f64()? as f32,
    ))
}

pub(crate) fn render_base_for_trace(session: &mut EngineService) -> Result<(lineart::BaseImage, u128)> {
    let started = std::time::Instant::now();
    let document = session.require_doc()?.clone();
    let workspace = session.workspace()?;
    let output = ude_service::render_runtime::render_document(
        session,
        &document,
        &ServiceRenderRequest {
            kind: RenderKind::Preview,
            scale: 1.0,
            stage: RenderStage::Review,
        },
        &workspace,
    )?;
    Ok((
        lineart::BaseImage { width: output.width, height: output.height, rgba: output.rgba },
        started.elapsed().as_millis(),
    ))
}

