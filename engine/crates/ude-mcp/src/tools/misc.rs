//! MCP tool family (moved from lib.rs).

use crate::EngineService;
use serde_json::{Value, json};
use ude_core::{Result, UdeError};
use crate::{Session, load_skill_approvals, save_skill_approvals, skill_is_approved, text_result};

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
