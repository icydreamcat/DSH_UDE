//! MCP tool family (moved from lib.rs).

use crate::EngineService;
use serde_json::{Value, json};
use ude_core::{Result, UdeError};
use crate::{CommandApplied, EngineCommand, Session, dispatch_tool, effect_template_map, is_edit_tool, result_receipt, skill_is_approved, string_arg, text_result};

pub(crate) fn tool_engine_batch(session: &mut EngineService, args: &Value) -> Result<Value> {
    if let Some(skill) = args.get("skill") {
        let id = skill
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| UdeError::InvalidDocument("skill.id required".to_string()))?;
        let version = skill
            .get("version")
            .and_then(Value::as_str)
            .ok_or_else(|| UdeError::InvalidDocument("skill.version required".to_string()))?;
        let hash = skill
            .get("hash")
            .and_then(Value::as_str)
            .ok_or_else(|| UdeError::InvalidDocument("skill.hash required".to_string()))?;
        if !skill_is_approved(session, id, version, hash)? {
            return Err(UdeError::Unsupported(format!(
                "skill_not_approved: {id}@{version} hash {hash}"
            )));
        }
    }
    let operations = args
        .get("operations")
        .and_then(Value::as_array)
        .ok_or_else(|| UdeError::InvalidDocument("engine_batch needs operations[]".to_string()))?;
    if operations.is_empty() || operations.len() > 64 {
        return Err(UdeError::InvalidDocument(
            "engine_batch needs 1..=64 operations".to_string(),
        ));
    }
    let atomic = args.get("atomic").and_then(Value::as_bool).unwrap_or(true);
    let before = session.snapshot();
    let before_for_commit = before.clone();
    let before_plan = session.design_plan().cloned();
    let before_concept = session.design_concept().cloned();
    let before_revision = session.revision();
    let mut results = Vec::new();
    let mut changed: Vec<String> = Vec::new();
    let mut render_receipt: Option<Value> = None;
    let mut has_edit = false;
    let mut failed = false;
    for operation in operations {
        let name = operation.get("name").and_then(Value::as_str).unwrap_or("");
        let op_args = operation
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        has_edit |= is_edit_tool(name);
        if let Some(id) = op_args
            .get("id")
            .or_else(|| op_args.get("layer_id"))
            .and_then(Value::as_str)
        {
            if !changed.iter().any(|existing| existing == id) {
                changed.push(id.to_string());
            }
        }
        match dispatch_tool(session, name, &op_args) {
            Ok(value) => results.push(json!({ "name": name, "ok": true, "result": value })),
            Err(error) => {
                results.push(json!({ "name": name, "ok": false, "error": error.to_string() }));
                failed = true;
                break;
            }
        }
    }
    if failed && atomic {
        ude_service::command::apply_command(session, EngineCommand::RestoreState {
            doc: before,
            design_plan: before_plan,
            design_concept: before_concept,
            revision: before_revision,
        })?;
    }
    if !failed {
        if has_edit && session.revision() == before_revision {
            session.commit("engine_apply", before_for_commit);
        }
        if let Some(render) = args.get("render") {
            match dispatch_tool(session, "render_preview", render) {
                Ok(value) => {
                    render_receipt = result_receipt(&value);
                    results.push(json!({
                        "name": "render_preview(auto)",
                        "ok": true,
                        "receipt": render_receipt
                    }));
                }
                Err(error) => {
                    results.push(json!({ "name": "render_preview(auto)", "ok": false, "error": error.to_string() }));
                    failed = true;
                }
            }
        }
    }
    Ok(text_result(json!({
        "ok": !failed,
        "ok": !failed,
        "atomic": atomic,
        "operations": results.len(),
        "revision": session.revision(),
        "dirty": session.revision() != session.last_render_revision,
        "changed": changed,
        "frame": render_receipt,
        "results": results
    })))
}

pub(crate) fn tool_effect_template(session: &mut EngineService, args: &Value) -> Result<Value> {
    const KEY: &str = "ude.effect_templates";
    let action = args.get("action").and_then(Value::as_str).unwrap_or("");
    match action {
        "list" => {
            let document = session.require_doc()?;
            let map = effect_template_map(document);
            let templates = map.iter().map(|(name, value)| {
                json!({ "name": name, "effects": value.as_array().map_or(0, Vec::len) })
            }).collect::<Vec<_>>();
            Ok(text_result(json!({ "ok": true, "templates": templates })))
        }
        "remove" => {
            let name = string_arg(args, "name", "effect_template")?;
            let mut map = effect_template_map(session.require_doc()?);
            if map.remove(name.as_str()).is_none() {
                return Err(UdeError::InvalidDocument(format!(
                    "unknown effect template \"{name}\""
                )));
            }
            ude_service::command::apply_command(session, EngineCommand::SetExtension {
                key: KEY.to_string(),
                value: Value::Object(map),
            })?;
            Ok(text_result(json!({ "ok": true, "removed": name })))
        }
        "save" => {
            let name = string_arg(args, "name", "effect_template")?;
            let from = string_arg(args, "from_layer", "effect_template")?;
            let selected: Option<Vec<String>> = args
                .get("effect_ids")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                });
            let document = session.require_doc()?;
            let layer = document
                .layers()
                .iter()
                .find(|layer| layer.id == from)
                .ok_or_else(|| {
                    UdeError::InvalidDocument(format!("unknown source layer \"{from}\""))
                })?;
            let entries = layer
                .effects
                .iter()
                .filter(|entry| {
                    selected.as_ref().is_none_or(|ids| {
                        entry
                            .id()
                            .is_some_and(|id| ids.iter().any(|item| item == id))
                    })
                })
                .cloned()
                .collect::<Vec<_>>();
            if entries.is_empty() {
                return Err(UdeError::InvalidDocument(
                    "effect_template: no matching effects".to_string(),
                ));
            }
            let count = entries.len();
            let value = serde_json::to_value(entries)
                .map_err(|error| UdeError::InvalidDocument(error.to_string()))?;
            let mut map = effect_template_map(session.require_doc()?);
            map.insert(name.to_string(), value);
            ude_service::command::apply_command(session, EngineCommand::SetExtension {
                key: KEY.to_string(),
                value: Value::Object(map),
            })?;
            Ok(text_result(
                json!({ "ok": true, "name": name, "effects": count }),
            ))
        }
        "apply" => {
            let name = string_arg(args, "name", "effect_template")?;
            let targets = args
                .get("to_layers")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    UdeError::InvalidDocument("effect_template apply needs to_layers[]".to_string())
                })?;
            let copy_scope = args
                .get("copy_scope")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let document = session.require_doc()?;
            let templates = effect_template_map(document);
            let value = templates
                .get(name.as_str())
                .ok_or_else(|| {
                    UdeError::InvalidDocument(format!("unknown effect template \"{name}\""))
                })?
                .clone();
            let entries: Vec<ude_core::EffectEntry> =
                serde_json::from_value(value).map_err(|error| {
                    UdeError::InvalidDocument(format!("invalid effect template: {error}"))
                })?;
            let mut copied = 0usize;
            for target in targets.iter().filter_map(Value::as_str) {
                for entry in &entries {
                    let fresh = match entry {
                        ude_core::EffectEntry::Scoped { effect, scope, .. } => {
                            ude_core::EffectEntry::Scoped {
                                id: None,
                                effect: effect.clone(),
                                scope: if copy_scope { scope.clone() } else { None },
                            }
                        }
                        ude_core::EffectEntry::Plain(effect) => {
                            ude_core::EffectEntry::Plain(effect.clone())
                        }
                    };
                    ude_service::command::apply_command(session, EngineCommand::AddEffect {
                        layer_id: target.to_string(),
                        entry: fresh,
                    })?;
                    copied += 1;
                }
            }
            Ok(text_result(
                json!({ "ok": true, "name": name, "copied": copied, "targets": targets.len() }),
            ))
        }
        other => Err(UdeError::InvalidDocument(format!(
            "effect_template unknown action \"{other}\""
        ))),
    }
}

pub(crate) fn tool_effect_copy(session: &mut EngineService, args: &Value) -> Result<Value> {
    let from = string_arg(args, "from_layer", "effect_copy")?;
    let targets = args
        .get("to_layers")
        .and_then(Value::as_array)
        .ok_or_else(|| UdeError::InvalidDocument("effect_copy needs to_layers[]".to_string()))?;
    let selected: Option<Vec<String>> =
        args.get("effect_ids")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            });
    let copy_scope = args
        .get("copy_scope")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let effects = {
        let document = session.require_doc()?;
        let layer = document
            .layers()
            .iter()
            .find(|layer| layer.id == from)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown source layer \"{from}\"")))?;
        layer
            .effects
            .iter()
            .filter(|entry| {
                selected.as_ref().is_none_or(|ids| {
                    entry
                        .id()
                        .is_some_and(|id| ids.iter().any(|item| item == id))
                })
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    if effects.is_empty() {
        return Err(UdeError::InvalidDocument(
            "effect_copy: source has no matching effects".to_string(),
        ));
    }
    let mut copied = 0usize;
    for target in targets.iter().filter_map(Value::as_str) {
        for entry in &effects {
            let fresh = match entry {
                ude_core::EffectEntry::Scoped { effect, scope, .. } => {
                    ude_core::EffectEntry::Scoped {
                        id: None,
                        effect: effect.clone(),
                        scope: if copy_scope { scope.clone() } else { None },
                    }
                }
                ude_core::EffectEntry::Plain(effect) => {
                    ude_core::EffectEntry::Plain(effect.clone())
                }
            };
            ude_service::command::apply_command(session, EngineCommand::AddEffect {
                layer_id: target.to_string(),
                entry: fresh,
            })?;
            copied += 1;
        }
    }
    Ok(text_result(
        json!({ "ok": true, "copied": copied, "targets": targets.len() }),
    ))
}
