//! Audio track tools.
//!
//! Behavior is moved verbatim from the root MCP module; only visibility changed.

use serde_json::{Value, json};

use crate::{Result, Session, optional_string, string_arg, text_result};
use ude_core::AudioTrack;

pub(crate) fn tool_audio_set(session: &mut Session, args: &Value) -> Result<Value> {
    let src = string_arg(args, "src", "audio_set")?;
    let offset_frames = args
        .get("offset_frames")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let volume = args.get("volume").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let document = session.require_doc_mut()?;
    document.set_audio(Some(AudioTrack {
        id: String::new(),
        src,
        offset_frames,
        volume,
        envelope: Vec::new(),
    }))?;
    Ok(text_result(
        json!({ "ok": true, "audioTracks": document.composition.audio_tracks }),
    ))
}

pub(crate) fn tool_audio_clear(session: &mut Session) -> Result<Value> {
    session.require_doc_mut()?.set_audio(None)?;
    Ok(text_result(json!({ "ok": true, "audioTracks": [] })))
}

pub(crate) fn tool_audio_add(session: &mut Session, args: &Value) -> Result<Value> {
    let src = string_arg(args, "src", "audio_add")?;
    let offset_frames = args
        .get("offset_frames")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let volume = args.get("volume").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let id = optional_string(args, "id").unwrap_or_default();
    let document = session.require_doc_mut()?;
    document.add_audio_track(AudioTrack {
        id,
        src,
        offset_frames,
        volume,
        envelope: Vec::new(),
    })?;
    Ok(text_result(
        json!({ "ok": true, "audioTracks": document.composition.audio_tracks }),
    ))
}

pub(crate) fn tool_audio_update(session: &mut Session, args: &Value) -> Result<Value> {
    let id = string_arg(args, "id", "audio_update")?;
    let src = optional_string(args, "src");
    let offset_frames = args.get("offset_frames").and_then(Value::as_i64);
    let volume = args.get("volume").and_then(Value::as_f64).map(|v| v as f32);
    let document = session.require_doc_mut()?;
    document.update_audio_track(&id, src, offset_frames, volume)?;
    Ok(text_result(
        json!({ "ok": true, "audioTracks": document.composition.audio_tracks }),
    ))
}

pub(crate) fn tool_audio_remove(session: &mut Session, args: &Value) -> Result<Value> {
    let id = string_arg(args, "id", "audio_remove")?;
    let document = session.require_doc_mut()?;
    document.remove_audio_track(&id)?;
    Ok(text_result(
        json!({ "ok": true, "audioTracks": document.composition.audio_tracks }),
    ))
}

pub(crate) fn tool_audio_list(session: &Session) -> Result<Value> {
    let document = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "audioTracks": document.composition.audio_tracks
    })))
}
