//! MCP tool family (moved from lib.rs).

use crate::EngineService;
use serde_json::{Value, json};
use ude_core::{CanvasFilter, EffectEntry, FilterEntry, LayerEffect, Result, UdeError};
use crate::{CommandApplied, EngineCommand, Session, scope_arg, string_arg, text_result};

pub(crate) fn tool_effect_add(session: &mut EngineService, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_add")?;
    let effect: LayerEffect = serde_json::from_value(args.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid effect: {error}")))?;
    let scope = scope_arg(args)?;
    let entry = EffectEntry::Scoped { id: None, effect, scope };
    match ude_service::command::apply_command(session, EngineCommand::AddEffect { layer_id, entry })? {
        CommandApplied::EffectAdded { layer, effect_count } => Ok(text_result(json!({
            "ok": true,
            "layer": layer,
            "effectCount": effect_count
        }))),
        _ => unreachable!("add effect command result"),
    }
}

pub(crate) fn tool_filter_add(session: &mut EngineService, args: &Value) -> Result<Value> {
    let filter: CanvasFilter = serde_json::from_value(args.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid filter: {error}")))?;
    let scope = scope_arg(args)?;
    let entry = FilterEntry::Scoped { id: None, filter, scope };
    match ude_service::command::apply_command(session, EngineCommand::AddFilter { entry })? {
        CommandApplied::FilterAdded { filters } => Ok(text_result(json!({
            "ok": true,
            "filterCount": filters.len(),
            "filters": filters
        }))),
        _ => unreachable!("add filter command result"),
    }
}

pub(crate) fn tool_effect_update(session: &mut EngineService, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_update")?;
    let effect_id = string_arg(args, "effect_id", "effect_update")?;
    let patch = args.get("patch").cloned().unwrap_or_else(|| json!({}));
    let scope_update = if args.get("scope").is_some() {
        Some(scope_arg(args)?)
    } else {
        None
    };
    let entry = match ude_service::command::apply_command(session, EngineCommand::UpdateEffect {
        layer_id,
        effect_id,
        patch,
        scope: scope_update,
    })? {
        CommandApplied::EffectUpdated { entry, effect_count } => (entry, effect_count),
        _ => unreachable!("update effect command result"),
    };
    Ok(text_result(json!({
        "ok": true,
        "effect": entry.0,
        "effectCount": entry.1
    })))
}

pub(crate) fn tool_effect_remove(session: &mut EngineService, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_remove")?;
    let effect_id = string_arg(args, "effect_id", "effect_remove")?;
    match ude_service::command::apply_command(session, EngineCommand::RemoveEffect { layer_id, effect_id })? {
        CommandApplied::EffectRemoved { layer_id, effect_count } => Ok(text_result(json!({
            "ok": true,
            "layerId": layer_id,
            "effectCount": effect_count
        }))),
        _ => unreachable!("remove effect command result"),
    }
}

pub(crate) fn tool_effect_reorder(session: &mut EngineService, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_reorder")?;
    let effect_id = string_arg(args, "effect_id", "effect_reorder")?;
    let index = args.get("index").and_then(Value::as_u64).ok_or_else(|| {
        UdeError::InvalidDocument("effect_reorder needs integer index".to_string())
    })? as usize;
    match ude_service::command::apply_command(session, EngineCommand::ReorderEffect { layer_id, effect_id, index })? {
        CommandApplied::EffectReordered { effect_ids } => Ok(text_result(json!({
            "ok": true,
            "effectIds": effect_ids
        }))),
        _ => unreachable!("reorder effect command result"),
    }
}

pub(crate) fn tool_filter_update(session: &mut EngineService, args: &Value) -> Result<Value> {
    let filter_id = string_arg(args, "filter_id", "filter_update")?;
    let patch = args.get("patch").cloned().unwrap_or_else(|| json!({}));
    let scope_update = if args.get("scope").is_some() {
        Some(scope_arg(args)?)
    } else {
        None
    };
    let entry = match ude_service::command::apply_command(session, EngineCommand::UpdateFilter {
        filter_id,
        patch,
        scope: scope_update,
    })? {
        CommandApplied::FilterUpdated { entry } => entry,
        _ => unreachable!("update filter command result"),
    };
    Ok(text_result(json!({ "ok": true, "filter": entry })))
}

pub(crate) fn tool_filter_remove(session: &mut EngineService, args: &Value) -> Result<Value> {
    let filter_id = string_arg(args, "filter_id", "filter_remove")?;
    match ude_service::command::apply_command(session, EngineCommand::RemoveFilter { filter_id })? {
        CommandApplied::FilterRemoved { filter_count } => Ok(text_result(json!({
            "ok": true,
            "filterCount": filter_count
        }))),
        _ => unreachable!("remove filter command result"),
    }
}

pub(crate) fn tool_filter_reorder(session: &mut EngineService, args: &Value) -> Result<Value> {
    let filter_id = string_arg(args, "filter_id", "filter_reorder")?;
    let index = args.get("index").and_then(Value::as_u64).ok_or_else(|| {
        UdeError::InvalidDocument("filter_reorder needs integer index".to_string())
    })? as usize;
    match ude_service::command::apply_command(session, EngineCommand::ReorderFilter { filter_id, index })? {
        CommandApplied::FilterReordered { filter_ids } => Ok(text_result(json!({
            "ok": true,
            "filterIds": filter_ids
        }))),
        _ => unreachable!("reorder filter command result"),
    }
}
