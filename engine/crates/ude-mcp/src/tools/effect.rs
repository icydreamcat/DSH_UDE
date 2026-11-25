//! MCP tool family (moved from lib.rs).

use crate::*;

pub(crate) fn tool_effect_add(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_add")?;
    let effect: LayerEffect = serde_json::from_value(args.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid effect: {error}")))?;
    let scope = scope_arg(args)?;
    let document = session.require_doc_mut()?;
    let layer = document
        .add_effect(
            &layer_id,
            EffectEntry::Scoped {
                id: None,
                effect,
                scope,
            },
        )?
        .clone();
    Ok(text_result(json!({
        "ok": true,
        "layer": layer,
        "effectCount": layer.effects.len()
    })))
}

pub(crate) fn tool_filter_add(session: &mut Session, args: &Value) -> Result<Value> {
    let filter: CanvasFilter = serde_json::from_value(args.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid filter: {error}")))?;
    let scope = scope_arg(args)?;
    let document = session.require_doc_mut()?;
    document.add_filter(FilterEntry::Scoped {
        id: None,
        filter,
        scope,
    })?;
    Ok(text_result(json!({
        "ok": true,
        "filterCount": document.filters().len(),
        "filters": document.filters()
    })))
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
    let document = session.require_doc_mut()?;
    let layer = document
        .layers_mut()
        .iter_mut()
        .find(|layer| layer.id == layer_id)
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
    let index = layer
        .effects
        .iter()
        .position(|entry| entry.id() == Some(effect_id.as_str()))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown effect id \"{effect_id}\"")))?;
    layer.effects.remove(index);
    Ok(text_result(json!({
        "ok": true,
        "layerId": layer_id,
        "effectCount": layer.effects.len()
    })))
}

pub(crate) fn tool_effect_reorder(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_reorder")?;
    let effect_id = string_arg(args, "effect_id", "effect_reorder")?;
    let index = args.get("index").and_then(Value::as_u64).ok_or_else(|| {
        UdeError::InvalidDocument("effect_reorder needs integer index".to_string())
    })? as usize;
    let document = session.require_doc_mut()?;
    let layer = document
        .layers_mut()
        .iter_mut()
        .find(|layer| layer.id == layer_id)
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
    let current = layer
        .effects
        .iter()
        .position(|entry| entry.id() == Some(effect_id.as_str()))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown effect id \"{effect_id}\"")))?;
    let target = index.min(layer.effects.len().saturating_sub(1));
    let entry = layer.effects.remove(current);
    layer.effects.insert(target, entry);
    Ok(text_result(json!({
        "ok": true,
        "layerId": layer_id,
        "effectIds": layer.effects.iter().filter_map(|entry| entry.id()).collect::<Vec<_>>()
    })))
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
    let document = session.require_doc_mut()?;
    let index = document
        .filters()
        .iter()
        .position(|entry| entry.id() == Some(filter_id.as_str()))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown filter id \"{filter_id}\"")))?;
    document.filters_mut().remove(index);
    Ok(text_result(json!({
        "ok": true,
        "filterCount": document.filters().len()
    })))
}

pub(crate) fn tool_filter_reorder(session: &mut Session, args: &Value) -> Result<Value> {
    let filter_id = string_arg(args, "filter_id", "filter_reorder")?;
    let index = args.get("index").and_then(Value::as_u64).ok_or_else(|| {
        UdeError::InvalidDocument("filter_reorder needs integer index".to_string())
    })? as usize;
    let document = session.require_doc_mut()?;
    let current = document
        .filters()
        .iter()
        .position(|entry| entry.id() == Some(filter_id.as_str()))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown filter id \"{filter_id}\"")))?;
    let target = index.min(document.filters().len().saturating_sub(1));
    let entry = document.filters_mut().remove(current);
    document.filters_mut().insert(target, entry);
    Ok(text_result(json!({
        "ok": true,
        "filterIds": document.filters().iter().filter_map(|entry| entry.id()).collect::<Vec<_>>()
    })))
}
