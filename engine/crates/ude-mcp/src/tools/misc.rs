//! MCP tool family (moved from lib.rs).

use crate::EngineService;
use serde_json::{Value, json};
use ude_core::{Result, UdeError};
use crate::{load_skill_approvals, save_skill_approvals, skill_is_approved, text_result};

pub(crate) fn tool_skill_approval(session: &mut EngineService, args: &Value) -> Result<Value> {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("list");
    match action {
        "list" | "check" => {
            let approvals = load_skill_approvals(session)?;
            let approved = if action == "check" {
                let id = args.get("id").and_then(Value::as_str).unwrap_or("");
                let version = args.get("version").and_then(Value::as_str).unwrap_or("");
                let hash = args.get("hash").and_then(Value::as_str).unwrap_or("");
                Some(skill_is_approved(session, id, version, hash)?)
            } else {
                None
            };
            Ok(text_result(json!({
                "ok": true,
                "approvals": approvals,
                "approved": approved
            })))
        }
        "approve" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("approve needs id".to_string()))?;
            let version = args
                .get("version")
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("approve needs version".to_string()))?;
            let hash = args
                .get("hash")
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("approve needs hash".to_string()))?;
            if id.is_empty() || version.is_empty() || hash.is_empty() {
                return Err(UdeError::InvalidDocument(
                    "id/version/hash must be non-empty".to_string(),
                ));
            }
            let mut approvals = load_skill_approvals(session)?;
            approvals.retain(|entry| {
                !(entry.get("id").and_then(Value::as_str) == Some(id)
                    && entry.get("version").and_then(Value::as_str) == Some(version))
            });
            approvals.push(json!({
                "id": id,
                "version": version,
                "hash": hash,
                "scope": args.get("scope").and_then(Value::as_str).unwrap_or("local"),
                "approvedBy": args.get("approvedBy").and_then(Value::as_str).unwrap_or("local-user"),
                "approvedAt": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
            }));
            save_skill_approvals(session, &approvals)?;
            Ok(text_result(
                json!({ "ok": true, "approved": true, "id": id, "version": version, "hash": hash }),
            ))
        }
        "revoke" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("revoke needs id".to_string()))?;
            let version = args.get("version").and_then(Value::as_str);
            let mut approvals = load_skill_approvals(session)?;
            let before = approvals.len();
            approvals.retain(|entry| {
                let same_id = entry.get("id").and_then(Value::as_str) == Some(id);
                let same_version =
                    version.is_none() || entry.get("version").and_then(Value::as_str) == version;
                !(same_id && same_version)
            });
            save_skill_approvals(session, &approvals)?;
            Ok(text_result(
                json!({ "ok": true, "revoked": before - approvals.len() }),
            ))
        }
        other => Err(UdeError::InvalidDocument(format!(
            "unknown skill_approval action \"{other}\""
        ))),
    }
}

pub(crate) fn tool_selection_set(session: &mut EngineService, args: &Value) -> Result<Value> {
    let kind = args.get("kind").and_then(Value::as_str).unwrap_or("none");
    let ids = args.get("ids").cloned().unwrap_or_else(|| json!([]));
    if !ids.is_array() {
        return Err(UdeError::InvalidDocument(
            "selection ids must be an array".to_string(),
        ));
    }
    let revision = session.revision();
    session.set_selection(json!({
        "kind": kind,
        "ids": ids,
        "bounds": args.get("bounds").cloned().unwrap_or(Value::Null),
        "revision": revision
    }));
    Ok(text_result(json!({
        "ok": true,
        "revision": session.revision(),
        "selection": session.selection()
    })))
}

fn skill_group(name: &str) -> &'static str {
    if name.starts_with("skill_") || name.starts_with("tools_") { "skill" }
    else if name.starts_with("project_") { "project" }
    else if name.starts_with("trace_") || name.starts_with("reference_trace") { "trace" }
    else if name.starts_with("scene3d_") || name.starts_with("material_") { "scene3d" }
    else if name.starts_with("render_") || name.starts_with("video_") || name.starts_with("proxy_") || name.starts_with("job_") { "render" }
    else if name.starts_with("layer_") || name.starts_with("path_") || name.starts_with("text_") { "layer" }
    else { "document" }
}

fn skill_mode(name: &str) -> &'static str {
    if matches!(name, "render_export" | "video_export" | "proxy_export") { "async" }
    else if name == "doc_get" { "file" }
    else { "inline" }
}

fn first_brief(description: &str) -> String {
    let sentence = description.split_once(". ").map(|(head, _)| head).unwrap_or(description);
    let mut brief: String = sentence.chars().take(60).collect();
    if brief.len() < sentence.len() { brief.push('…'); }
    brief
}

pub(crate) fn tool_tools_index(_session: &mut EngineService, args: &Value) -> Result<Value> {
    let group = args.get("group").and_then(Value::as_str);
    let query = args.get("query").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase();
    let all = crate::schemas::all_tools();
    let mut tools = Vec::new();
    let mut total = 0usize;
    for tool in all["tools"].as_array().into_iter().flatten() {
        let name = tool["name"].as_str().unwrap_or("");
        if name.is_empty() { continue; }
        total += 1;
        if let Some(group) = group && skill_group(name) != group { continue; }
        if !query.is_empty() && !name.to_ascii_lowercase().contains(&query) { continue; }
        tools.push(json!({
            "name": name,
            "group": skill_group(name),
            "brief": first_brief(tool["description"].as_str().unwrap_or("")),
            "mode": skill_mode(name),
        }));
    }
    Ok(text_result(json!({
        "ok": true,
        "tools": tools,
        "totalCount": total,
        "returnedCount": tools.len(),
    })))
}

pub(crate) fn tool_tools_schema(_session: &mut EngineService, args: &Value) -> Result<Value> {
    let mut names: Vec<String> = args.get("names").and_then(Value::as_array)
        .map(|values| values.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    if let Some(name) = args.get("name").and_then(Value::as_str) { names.push(name.to_string()); }
    let all = crate::schemas::all_tools();
    let tools: Vec<Value> = all["tools"].as_array().into_iter().flatten()
        .filter(|tool| tool["name"].as_str().is_some_and(|name| names.iter().any(|wanted| wanted == name)))
        .cloned().collect();
    let unknown: Vec<String> = names.into_iter().filter(|name| {
        !tools.iter().any(|tool| tool["name"].as_str() == Some(name.as_str()))
    }).collect();
    Ok(text_result(json!({ "ok": true, "tools": tools, "unknown": unknown })))
}
