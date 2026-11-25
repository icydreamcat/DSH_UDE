//! MCP tool family (moved from lib.rs).

use crate::*;

pub(crate) fn tool_timeline_set_duration(session: &mut Session, args: &Value) -> Result<Value> {
    let frames = args.get("frames").and_then(Value::as_u64).ok_or_else(|| {
        UdeError::InvalidDocument("timeline_set_duration needs frames".to_string())
    })? as u32;
    let fps = optional_string(args, "fps");
    let document = session.require_doc_mut()?;
    document.set_duration(frames, fps)?;
    Ok(text_result(json!({
        "ok": true,
        "frames": document.composition.duration.frames,
        "fps": document.composition.duration.fps
    })))
}

pub(crate) fn tool_keyframe_set(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = optional_string(args, "layer_id");
    let property = string_arg(args, "property", "keyframe_set")?;
    let frame = args
        .get("frame")
        .and_then(Value::as_u64)
        .ok_or_else(|| UdeError::InvalidDocument("keyframe_set needs frame".to_string()))?
        as u32;
    let value = args
        .get("value")
        .and_then(Value::as_f64)
        .ok_or_else(|| UdeError::InvalidDocument("keyframe_set needs value".to_string()))?
        as f32;
    let easing = match args.get("easing") {
        None => Easing::Linear,
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|error| UdeError::InvalidDocument(format!("invalid easing: {error}")))?,
    };
    let document = session.require_doc_mut()?;
    let keyframe = Keyframe {
        frame,
        value,
        easing,
    };
    if let Some(layer_id) = &layer_id {
        document.set_keyframe(layer_id, &property, keyframe)?;
    } else if property.starts_with("filters.") {
        document.set_filter_keyframe(&property, keyframe)?;
    } else {
        return Err(UdeError::InvalidDocument(
            "keyframe_set needs layer_id for layer properties".to_string(),
        ));
    }
    Ok(text_result(json!({
        "ok": true,
        "layerId": layer_id,
        "property": property,
        "frame": frame
    })))
}

pub(crate) fn tool_keyframe_remove(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = optional_string(args, "layer_id");
    let property = string_arg(args, "property", "keyframe_remove")?;
    let frame = args
        .get("frame")
        .and_then(Value::as_u64)
        .ok_or_else(|| UdeError::InvalidDocument("keyframe_remove needs frame".to_string()))?
        as u32;
    let document = session.require_doc_mut()?;
    if let Some(layer_id) = &layer_id {
        document.remove_keyframe(layer_id, &property, frame)?;
    } else if property.starts_with("filters.") {
        document.remove_filter_keyframe(&property, frame)?;
    } else {
        return Err(UdeError::InvalidDocument(
            "keyframe_remove needs layer_id for layer properties".to_string(),
        ));
    }
    Ok(text_result(json!({ "ok": true })))
}

pub(crate) fn tool_keyframe_list(session: &Session, args: &Value) -> Result<Value> {
    let document = session.require_doc()?;
    let layer_id = args.get("layer_id").and_then(Value::as_str);
    let keyframes: Vec<Value> = document
        .layers()
        .iter()
        .filter(|layer| layer_id.is_none_or(|id| layer.id == id))
        .map(|layer| {
            json!({
                "layerId": layer.id,
                "keyframes": layer.keyframes
            })
        })
        .collect();
    Ok(text_result(json!({
        "ok": true,
        "frames": document.composition.duration.frames,
        "fps": document.composition.duration.fps,
        "tracks": keyframes,
        "filterTracks": document.composition.filter_keyframes
    })))
}

pub(crate) fn tool_layer_timing_set(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "layer_timing_set")?;
    let start_frame = args.get("start_frame").and_then(Value::as_u64).unwrap_or(0) as u32;
    let end_frame = args
        .get("end_frame")
        .and_then(Value::as_u64)
        .map(|v| v as u32);
    let document = session.require_doc_mut()?;
    let layer = document
        .set_layer_timing(
            &layer_id,
            LayerTiming {
                start_frame,
                end_frame,
            },
        )?
        .clone();
    Ok(text_result(json!({ "ok": true, "layer": layer })))
}
