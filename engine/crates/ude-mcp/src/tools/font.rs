//! Local font catalog tools: build annotation sheets and read one page.

use crate::EngineService;
use serde_json::{Value, json};
use ude_core::{Result, UdeError};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use crate::{Session, text_result};

pub(crate) fn tool_font_catalog_build(session: &mut EngineService, args: &Value) -> Result<Value> {
    let workspace = session.workspace()?;
    let output = match args.get("output").and_then(Value::as_str) {
        Some(path) => session.resolve_workspace_path(Some(path), "cache/fonts")?,
        None => workspace.join("cache").join("fonts"),
    };
    let limit = args.get("limit").and_then(Value::as_u64).map(|value| value as usize);
    let build = ude_service::font_catalog::build(
        ude_service::font_catalog::FontCatalogOptions { output, limit },
    )?;
    Ok(text_result(json!({
        "ok": true,
        "familyCount": build.families,
        "pageCount": build.pages,
        "directory": build.directory,
        "pages": build.catalog,
    })))
}

pub(crate) fn tool_font_catalog_page(session: &mut EngineService, args: &Value) -> Result<Value> {
    let workspace = session.workspace()?;
    let page = args.get("page").and_then(Value::as_u64).unwrap_or(1) as usize;
    let directory = match args.get("directory").and_then(Value::as_str) {
        Some(path) => session.resolve_workspace_path(Some(path), "cache/fonts")?,
        None => workspace.join("cache").join("fonts"),
    };
    let stem = format!("page-{page:03}");
    let image_path = directory.join(format!("{stem}.png"));
    let manifest_path = directory.join(format!("{stem}.json"));
    if !image_path.is_file() || !manifest_path.is_file() {
        return Err(UdeError::Asset(format!(
            "font catalog page {page} is missing; run font_catalog_build first"
        )));
    }
    let image = std::fs::read(&image_path)?;
    let manifest: Value = serde_json::from_slice(&std::fs::read(&manifest_path)?)?;
    let text = serde_json::to_string_pretty(&json!({
        "ok": true,
        "page": page,
        "manifest": manifest,
        "image": image_path.display().to_string(),
        "bytes": image.len(),
    }))?;
    Ok(json!({
        "content": [
            { "type": "text", "text": text },
            { "type": "image", "data": STANDARD.encode(&image), "mimeType": "image/png" }
        ],
        "isError": false
    }))
}


pub(crate) fn tool_font_catalog_import(session: &mut EngineService, args: &Value) -> Result<Value> {
    let workspace = session.workspace()?;
    let directory = match args.get("directory").and_then(Value::as_str) {
        Some(path) => session.resolve_workspace_path(Some(path), "cache/fonts")?,
        None => workspace.join("cache").join("fonts"),
    };
    let values = args.get("annotations").and_then(Value::as_array)
        .ok_or_else(|| UdeError::InvalidDocument("font_catalog_import needs annotations[]".to_string()))?;
    let annotations: Vec<ude_service::font_catalog::FontAnnotation> = values
        .iter()
        .cloned()
        .map(serde_json::from_value)
        .collect::<std::result::Result<_, _>>()
        .map_err(|error| UdeError::InvalidDocument(format!("invalid annotation: {error}")))?;
    let report = ude_service::font_catalog::import(&directory, &annotations)?;
    Ok(text_result(json!({
        "ok": true,
        "accepted": report.accepted,
        "rejected": report.rejected,
        "issues": report.issues,
        "catalog": report.catalog,
    })))
}


pub(crate) fn tool_font_catalog_lookup(session: &mut EngineService, args: &Value) -> Result<Value> {
    let workspace = session.workspace()?;
    let directory = match args.get("directory").and_then(Value::as_str) {
        Some(path) => session.resolve_workspace_path(Some(path), "cache/fonts")?,
        None => workspace.join("cache").join("fonts"),
    };
    let query = ude_service::font_catalog::FontQuery {
        tags: args.get("tags").and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default(),
        usage: args.get("usage").and_then(Value::as_str).map(str::to_string),
        serif: args.get("serif").and_then(Value::as_bool),
        cjk: args.get("cjk").and_then(Value::as_bool),
        text: args.get("text").and_then(Value::as_str).map(str::to_string),
        limit: args.get("limit").and_then(Value::as_u64).map(|value| value as usize),
    };
    let entries = ude_service::font_catalog::lookup(&directory, &query)?;
    Ok(text_result(json!({
        "ok": true,
        "count": entries.len(),
        "fonts": entries,
    })))
}
