//! MCP tool family (moved from lib.rs).

use crate::*;

pub(crate) fn tool_doc_create(session: &mut Session, args: &Value) -> Result<Value> {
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
    let document = Document::new(width, height, background)?;
    session.doc = Some(document);
    session.reset_history();
    session.autosave();
    Ok(text_result(json!({
        "ok": true,
        "canvas": { "width": width, "height": height, "background": background },
        "layerCount": 0,
        "revision": session.revision
    })))
}

pub(crate) fn tool_doc_get(session: &Session) -> Result<Value> {
    let document = session.require_doc()?;
    Ok(text_result(json!({
        "document": serde_json::to_value(document)?,
        "revision": session.revision,
        "canUndo": !session.undo.is_empty(),
        "canRedo": !session.redo.is_empty(),
        "undoDepth": session.undo.len(),
        "redoDepth": session.redo.len()
    })))
}

pub(crate) fn tool_doc_save(session: &Session, args: &Value) -> Result<Value> {
    let document = session.require_doc()?;
    let requested = args.get("path").and_then(Value::as_str);
    let path = session.resolve_workspace_path(requested, "projects/default/design.json")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = document.to_json()?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text.as_bytes())?;
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    std::fs::rename(&tmp, &path)?;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "bytes": text.len()
    })))
}

pub(crate) fn tool_doc_load(session: &mut Session, args: &Value) -> Result<Value> {
    let requested = string_arg(args, "path", "doc_load")?;
    let path = session.resolve_workspace_path(Some(&requested), "projects/default/design.json")?;
    let text = std::fs::read_to_string(&path)?;
    let mut document: Document = serde_json::from_str(&text)?;
    document.ensure_ids();
    document.validate()?;
    session.doc = Some(document);
    session.reset_history();
    session.autosave();
    let doc = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "schemaVersion": doc.schema_version,
        "layerCount": doc.layers().len(),
        "revision": session.revision
    })))
}

pub(crate) fn tool_doc_recover(session: &mut Session) -> Result<Value> {
    let root = session.workspace()?;
    let mut path = root.join("cache").join("autosave.json");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(primary_error) => {
            let backup = path.with_extension("json.bak");
            match std::fs::read_to_string(&backup) {
                Ok(text) => {
                    path = backup;
                    text
                }
                Err(_) => return Err(primary_error.into()),
            }
        }
    };
    let mut document: Document = serde_json::from_str(&text)?;
    document.ensure_ids();
    document.validate()?;
    session.doc = Some(document);
    session.reset_history();
    let doc = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "schemaVersion": doc.schema_version,
        "layerCount": doc.layers().len(),
        "revision": session.revision
    })))
}

pub(crate) fn tool_undo(session: &mut Session) -> Result<Value> {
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

pub(crate) fn tool_redo(session: &mut Session) -> Result<Value> {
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
