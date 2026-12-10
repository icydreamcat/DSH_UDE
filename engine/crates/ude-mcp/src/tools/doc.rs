//! MCP tool family (moved from lib.rs).

use crate::EngineService;
use serde_json::{Value, json};
use ude_core::{Document, Result, UdeError};
use crate::{CommandApplied, EngineCommand, string_arg, text_result};

pub(crate) fn tool_doc_create(session: &mut EngineService, args: &Value) -> Result<Value> {
    let requested_width = args.get("width").and_then(Value::as_u64);
    let requested_height = args.get("height").and_then(Value::as_u64);
    let (width, height) = match (requested_width, requested_height) {
        (Some(width), Some(height)) => (width, height),
        (None, None) => {
            let (width, height) = session.canvas_dimensions();
            (u64::from(width), u64::from(height))
        }
        _ => {
            return Err(UdeError::InvalidDocument(
                "doc_create needs both width and height, or neither".to_string(),
            ));
        }
    };
    let background = args
        .get("background")
        .and_then(Value::as_str)
        .unwrap_or("#FFFFFF");

    let width = u32::try_from(width)
        .map_err(|_| UdeError::InvalidDocument("width is too large".to_string()))?;
    let height = u32::try_from(height)
        .map_err(|_| UdeError::InvalidDocument("height is too large".to_string()))?;
    match session.apply_command(EngineCommand::CreateDocument {
        width,
        height,
        background: background.to_string(),
    })? {
        CommandApplied::DocumentCreated { width, height, background, revision } => Ok(text_result(json!({
            "ok": true,
            "canvas": { "width": width, "height": height, "background": background },
            "layerCount": 0,
            "revision": revision
        }))),
        _ => unreachable!("create document command result"),
    }
}

fn document_summary(document: &Document, session: &EngineService) -> Value {
    let layers: Vec<Value> = document.layers().iter().map(|layer| json!({
        "id": layer.id,
        "kind": format!("{:?}", layer.kind).to_lowercase(),
        "name": layer.name,
        "visible": layer.visible,
        "bounds": { "x": layer.x, "y": layer.y, "w": layer.w, "h": layer.h }
    })).collect();
    json!({
        "canvas": document.canvas(),
        "revision": session.revision(),
        "layerCount": layers.len(),
        "layers": layers,
        "effectCount": document.layers().iter().map(|layer| layer.effects.len()).sum::<usize>(),
        "filterCount": document.filters().len()
    })
}

pub(crate) fn tool_doc_get(session: &EngineService, args: &Value) -> Result<Value> {
    let document = session.require_doc()?;
    let mode = args.get("mode").and_then(Value::as_str).unwrap_or("inline");
    let summary = document_summary(document, session);
    match mode {
        "inline" => Ok(text_result(json!({
            "ok": true,
            "mode": "inline",
            "document": serde_json::to_value(document)?,
            "revision": session.revision(),
            "canUndo": session.undo_depth() > 0,
            "canRedo": session.redo_depth() > 0,
            "undoDepth": session.undo_depth(),
            "redoDepth": session.redo_depth()
        }))),
        "summary" => Ok(text_result(json!({ "ok": true, "mode": "summary", "summary": summary }))),
        "file" => {
            let workspace = session.workspace()?;
            let revision = session.revision();
            let path = workspace.join("cache").join(format!("doc-r{revision}.json"));
            if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
            let bytes = serde_json::to_vec_pretty(document)?;
            std::fs::write(&path, &bytes)?;
            Ok(text_result(json!({
                "ok": true, "mode": "file", "path": path.display().to_string(),
                "bytes": bytes.len(), "revision": revision,
                "layerCount": document.layers().len(), "summary": summary
            })))
        }
        other => Err(UdeError::InvalidDocument(format!("unsupported doc_get mode: {other}"))),
    }
}

pub(crate) fn tool_doc_save(session: &mut EngineService, args: &Value) -> Result<Value> {
    let requested = args.get("path").and_then(Value::as_str);
    let path = session.resolve_workspace_path(requested, "projects/default/design.json")?;
    match session.apply_command(EngineCommand::SaveDocument { path })? {
        CommandApplied::DocumentSaved { path, bytes } => Ok(text_result(json!({
            "ok": true,
            "path": path,
            "bytes": bytes
        }))),
        _ => unreachable!("save document command result"),
    }
}

pub(crate) fn tool_doc_load(session: &mut EngineService, args: &Value) -> Result<Value> {
    let requested = string_arg(args, "path", "doc_load")?;
    let path = session.resolve_workspace_path(Some(&requested), "projects/default/design.json")?;
    match session.apply_command(EngineCommand::LoadDocument { path })? {
        CommandApplied::DocumentLoaded { path, schema_version, layer_count, revision } => Ok(text_result(json!({
            "ok": true,
            "path": path,
            "schemaVersion": schema_version,
            "layerCount": layer_count,
            "revision": revision
        }))),
        _ => unreachable!("load document command result"),
    }
}

pub(crate) fn tool_doc_recover(session: &mut EngineService) -> Result<Value> {
    match session.apply_command(EngineCommand::RecoverDocument)? {
        CommandApplied::DocumentLoaded { path, schema_version, layer_count, revision } => Ok(text_result(json!({
            "ok": true,
            "path": path,
            "schemaVersion": schema_version,
            "layerCount": layer_count,
            "revision": revision
        }))),
        _ => unreachable!("recover document command result"),
    }
}

pub(crate) fn tool_undo(session: &mut EngineService) -> Result<Value> {
    match session.apply_command(EngineCommand::Undo)? {
        CommandApplied::History { revision, layer_count, can_undo, can_redo } => Ok(text_result(json!({
            "ok": true,
            "revision": revision,
            "layerCount": layer_count,
            "canUndo": can_undo,
            "canRedo": can_redo
        }))),
        _ => unreachable!("undo command result"),
    }
}

pub(crate) fn tool_redo(session: &mut EngineService) -> Result<Value> {
    match session.apply_command(EngineCommand::Redo)? {
        CommandApplied::History { revision, layer_count, can_undo, can_redo } => Ok(text_result(json!({
            "ok": true,
            "revision": revision,
            "layerCount": layer_count,
            "canUndo": can_undo,
            "canRedo": can_redo
        }))),
        _ => unreachable!("redo command result"),
    }
}

// ---------------------------------------------------------------------------
// Design-verb facade
//
// The primitives above are the renderer's internal vocabulary. These tools are
// the first slice of the design-verb layer: a compact shot plan is validated
// and compiled as one transaction, so callers do not need to hand-write a
// document JSON or replay dozens of layer/keyframe calls.
// ---------------------------------------------------------------------------
