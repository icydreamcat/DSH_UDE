//! MCP tool family (moved from lib.rs).

use crate::*;

pub(crate) fn tool_effect_add(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_add")?;
    let effect: LayerEffect = serde_json::from_value(args.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid effect: {error}")))?;
    let scope = scope_arg(args)?;
    let entry = EffectEntry::Scoped { id: None, effect, scope };
    match session.apply_command(EngineCommand::AddEffect { layer_id, entry })? {
        CommandApplied::EffectAdded { layer, effect_count } => Ok(text_result(json!({
            "ok": true,
            "layer": layer,
            "effectCount": effect_count
        }))),
        _ => unreachable!("add effect command result"),
    }
}

pub(crate) fn tool_filter_add(session: &mut Session, args: &Value) -> Result<Value> {
    let filter: CanvasFilter = serde_json::from_value(args.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid filter: {error}")))?;
    let scope = scope_arg(args)?;
    let entry = FilterEntry::Scoped { id: None, filter, scope };
    match session.apply_command(EngineCommand::AddFilter { entry })? {
        CommandApplied::FilterAdded { filters } => Ok(text_result(json!({
            "ok": true,
            "filterCount": filters.len(),
            "filters": filters
        }))),
        _ => unreachable!("add filter command result"),
    }
}

pub(crate) fn tool_effect_update(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_update")?;
    let effect_id = string_arg(args, "effect_id", "effect_update")?;
    let patch = args.get("patch").cloned().unwrap_or_else(|| json!({}));
    let scope_update = if args.get("scope").is_some() {
        Some(scope_arg(args)?)
    } else {
        None
    };
    let document = session.require_doc_mut()?;
    let layer = document
        .layers_mut()
        .iter_mut()
        .find(|layer| layer.id == layer_id)
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
    let entry = layer
        .effects
        .iter_mut()
        .find(|entry| entry.id() == Some(effect_id.as_str()))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown effect id \"{effect_id}\"")))?;
    let mut value = serde_json::to_value(entry.effect())?;
    if let Some(next_type) = patch.get("type")
        && value.get("type") != Some(next_type)
    {
        return Err(UdeError::Unsupported(
            "effect_update cannot change effect type; add a new effect instead".to_string(),
        ));
    }
    merge_object(&mut value, &patch)?;
    let next: LayerEffect = serde_json::from_value(value)
        .map_err(|error| UdeError::InvalidDocument(format!("invalid effect: {error}")))?;
    next.validate()?;
    entry.set_effect(next);
    if let Some(scope) = scope_update {
        entry.set_scope(scope);
    }
    Ok(text_result(json!({
        "ok": true,
        "effect": entry,
        "effectCount": layer.effects.len()
    })))
}

pub(crate) fn tool_effect_remove(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_remove")?;
    let effect_id = string_arg(args, "effect_id", "effect_remove")?;
    match session.apply_command(EngineCommand::RemoveEffect { layer_id, effect_id })? {
        CommandApplied::EffectRemoved { layer_id, effect_count } => Ok(text_result(json!({
            "ok": true,
            "layerId": layer_id,
            "effectCount": effect_count
        }))),
        _ => unreachable!("remove effect command result"),
    }
}

pub(crate) fn tool_effect_reorder(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_reorder")?;
    let effect_id = string_arg(args, "effect_id", "effect_reorder")?;
    let index = args.get("index").and_then(Value::as_u64).ok_or_else(|| {
        UdeError::InvalidDocument("effect_reorder needs integer index".to_string())
    })? as usize;
    match session.apply_command(EngineCommand::ReorderEffect { layer_id, effect_id, index })? {
        CommandApplied::EffectReordered { effect_ids } => Ok(text_result(json!({
            "ok": true,
            "effectIds": effect_ids
        }))),
        _ => unreachable!("reorder effect command result"),
    }
}

pub(crate) fn tool_filter_update(session: &mut Session, args: &Value) -> Result<Value> {
    let filter_id = string_arg(args, "filter_id", "filter_update")?;
    let patch = args.get("patch").cloned().unwrap_or_else(|| json!({}));
    let scope_update = if args.get("scope").is_some() {
        Some(scope_arg(args)?)
    } else {
        None
    };
    let document = session.require_doc_mut()?;
    let entry = document
        .filters_mut()
        .iter_mut()
        .find(|entry| entry.id() == Some(filter_id.as_str()))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown filter id \"{filter_id}\"")))?;
    let mut value = serde_json::to_value(entry.filter())?;
    if let Some(next_type) = patch.get("type")
        && value.get("type") != Some(next_type)
    {
        return Err(UdeError::Unsupported(
            "filter_update cannot change filter type; add a new filter instead".to_string(),
        ));
    }
    merge_object(&mut value, &patch)?;
    let next: CanvasFilter = serde_json::from_value(value)
        .map_err(|error| UdeError::InvalidDocument(format!("invalid filter: {error}")))?;
    next.validate()?;
    entry.set_filter(next);
    if let Some(scope) = scope_update {
        entry.set_scope(scope);
    }
    Ok(text_result(json!({ "ok": true, "filter": entry })))
}

pub(crate) fn tool_filter_remove(session: &mut Session, args: &Value) -> Result<Value> {
    let filter_id = string_arg(args, "filter_id", "filter_remove")?;
    match session.apply_command(EngineCommand::RemoveFilter { filter_id })? {
        CommandApplied::FilterRemoved { filter_count } => Ok(text_result(json!({
            "ok": true,
            "filterCount": filter_count
        }))),
        _ => unreachable!("remove filter command result"),
    }
}

pub(crate) fn tool_filter_reorder(session: &mut Session, args: &Value) -> Result<Value> {
    let filter_id = string_arg(args, "filter_id", "filter_reorder")?;
    let index = args.get("index").and_then(Value::as_u64).ok_or_else(|| {
        UdeError::InvalidDocument("filter_reorder needs integer index".to_string())
    })? as usize;
    match session.apply_command(EngineCommand::ReorderFilter { filter_id, index })? {
        CommandApplied::FilterReordered { filter_ids } => Ok(text_result(json!({
            "ok": true,
            "filterIds": filter_ids
        }))),
        _ => unreachable!("reorder filter command result"),
    }
}
