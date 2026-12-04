//! MCP tool family (moved from lib.rs).

use crate::EngineService;
use serde_json::{Value, json};
use ude_core::{Document, Result, UdeError};
use crate::{CommandApplied, EngineCommand, Session, string_arg, text_result};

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
    match ude_service::command::apply_command(session, EngineCommand::CreateDocument {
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

pub(crate) fn tool_doc_get(session: &EngineService) -> Result<Value> {
    let document = session.require_doc()?;
    Ok(text_result(json!({
        "document": serde_json::to_value(document)?,
        "revision": session.revision(),
        "canUndo": !session.undo.is_empty(),
        "canRedo": !session.redo.is_empty(),
        "undoDepth": session.undo.len(),
        "redoDepth": session.redo.len()
    })))
}

pub(crate) fn tool_doc_save(session: &mut EngineService, args: &Value) -> Result<Value> {
    let requested = args.get("path").and_then(Value::as_str);
    let path = session.resolve_workspace_path(requested, "projects/default/design.json")?;
    match ude_service::command::apply_command(session, EngineCommand::SaveDocument { path })? {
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
    match ude_service::command::apply_command(session, EngineCommand::LoadDocument { path })? {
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
    match ude_service::command::apply_command(session, EngineCommand::RecoverDocument)? {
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
    match ude_service::command::apply_command(session, EngineCommand::Undo)? {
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
    match ude_service::command::apply_command(session, EngineCommand::Redo)? {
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
