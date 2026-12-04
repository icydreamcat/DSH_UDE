//! MCP tool family (moved from lib.rs).

use crate::EngineService;
use serde_json::{Value, json};
use ude_core::{Easing, Keyframe, LayerTiming, Result, UdeError};
use crate::{CommandApplied, EngineCommand, Session, optional_string, string_arg, text_result};

pub(crate) fn tool_timeline_set_duration(session: &mut EngineService, args: &Value) -> Result<Value> {
    let frames = args.get("frames").and_then(Value::as_u64).ok_or_else(|| {
        UdeError::InvalidDocument("timeline_set_duration needs frames".to_string())
    })? as u32;
    let fps = optional_string(args, "fps");
    match ude_service::command::apply_command(session, EngineCommand::SetDuration { frames, fps })? {
        CommandApplied::Duration { frames, fps } => Ok(text_result(json!({
            "ok": true,
            "frames": frames,
            "fps": fps
        }))),
        _ => unreachable!("duration command result"),
    }
}

pub(crate) fn tool_keyframe_set(session: &mut EngineService, args: &Value) -> Result<Value> {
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
    let keyframe = Keyframe { frame, value, easing };
    match ude_service::command::apply_command(session, EngineCommand::SetKeyframe { layer_id, property, keyframe })? {
        CommandApplied::KeyframeChanged { layer_id, property, frame } => Ok(text_result(json!({
            "ok": true,
            "layerId": layer_id,
            "property": property,
            "frame": frame
        }))),
        _ => unreachable!("keyframe command result"),
    }
}

pub(crate) fn tool_keyframe_remove(session: &mut EngineService, args: &Value) -> Result<Value> {
    let layer_id = optional_string(args, "layer_id");
    let property = string_arg(args, "property", "keyframe_remove")?;
    let frame = args
        .get("frame")
        .and_then(Value::as_u64)
        .ok_or_else(|| UdeError::InvalidDocument("keyframe_remove needs frame".to_string()))?
        as u32;
    match ude_service::command::apply_command(session, EngineCommand::RemoveKeyframe { layer_id, property, frame })? {
        CommandApplied::KeyframeChanged { .. } => Ok(text_result(json!({ "ok": true }))),
        _ => unreachable!("remove keyframe command result"),
    }
}

pub(crate) fn tool_keyframe_list(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_layer_timing_set(session: &mut EngineService, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "layer_timing_set")?;
    let start_frame = args.get("start_frame").and_then(Value::as_u64).unwrap_or(0) as u32;
    let end_frame = args
        .get("end_frame")
        .and_then(Value::as_u64)
        .map(|v| v as u32);
    match ude_service::command::apply_command(session, EngineCommand::SetLayerTiming {
        layer_id,
        timing: LayerTiming { start_frame, end_frame },
    })? {
        CommandApplied::LayerTimingSet { layer } => Ok(text_result(json!({ "ok": true, "layer": layer }))),
        _ => unreachable!("timing command result"),
    }
}
