//! Audio track tools.
//!
//! Behavior is moved verbatim from the root MCP module; only visibility changed.

use crate::EngineService;
use serde_json::{Value, json};

use crate::{CommandApplied, EngineCommand, Result, Session, optional_string, string_arg, text_result};
use ude_core::AudioTrack;

pub(crate) fn tool_audio_set(session: &mut EngineService, args: &Value) -> Result<Value> {
    let src = string_arg(args, "src", "audio_set")?;
    let offset_frames = args
        .get("offset_frames")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let volume = args.get("volume").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    match ude_service::command::apply_command(session, EngineCommand::SetAudio {
        track: Some(AudioTrack { id: String::new(), src, offset_frames, volume, envelope: Vec::new() }),
    })? {
        CommandApplied::AudioTracks { tracks } => Ok(text_result(json!({ "ok": true, "audioTracks": tracks }))),
        _ => unreachable!("set audio command result"),
    }
}

pub(crate) fn tool_audio_clear(session: &mut EngineService) -> Result<Value> {
    match ude_service::command::apply_command(session, EngineCommand::SetAudio { track: None })? {
        CommandApplied::AudioTracks { tracks } => Ok(text_result(json!({ "ok": true, "audioTracks": tracks }))),
        _ => unreachable!("clear audio command result"),
    }
}

pub(crate) fn tool_audio_add(session: &mut EngineService, args: &Value) -> Result<Value> {
    let src = string_arg(args, "src", "audio_add")?;
    let offset_frames = args
        .get("offset_frames")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let volume = args.get("volume").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let id = optional_string(args, "id").unwrap_or_default();
    match ude_service::command::apply_command(session, EngineCommand::AddAudio {
        track: AudioTrack { id, src, offset_frames, volume, envelope: Vec::new() },
    })? {
        CommandApplied::AudioTracks { tracks } => Ok(text_result(json!({ "ok": true, "audioTracks": tracks }))),
        _ => unreachable!("add audio command result"),
    }
}

pub(crate) fn tool_audio_update(session: &mut EngineService, args: &Value) -> Result<Value> {
    let id = string_arg(args, "id", "audio_update")?;
    let src = optional_string(args, "src");
    let offset_frames = args.get("offset_frames").and_then(Value::as_i64);
    let volume = args.get("volume").and_then(Value::as_f64).map(|v| v as f32);
    match ude_service::command::apply_command(session, EngineCommand::UpdateAudio { id, src, offset_frames, volume })? {
        CommandApplied::AudioTracks { tracks } => Ok(text_result(json!({ "ok": true, "audioTracks": tracks }))),
        _ => unreachable!("update audio command result"),
    }
}

pub(crate) fn tool_audio_remove(session: &mut EngineService, args: &Value) -> Result<Value> {
    let id = string_arg(args, "id", "audio_remove")?;
    match ude_service::command::apply_command(session, EngineCommand::RemoveAudio { id })? {
        CommandApplied::AudioTracks { tracks } => Ok(text_result(json!({ "ok": true, "audioTracks": tracks }))),
        _ => unreachable!("remove audio command result"),
    }
}

pub(crate) fn tool_audio_list(session: &EngineService) -> Result<Value> {
    let document = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "audioTracks": document.composition.audio_tracks
    })))
}
