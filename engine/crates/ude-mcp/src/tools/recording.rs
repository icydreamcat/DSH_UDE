//! Screen/window recording tools and policy gate.

use std::path::Path;

use serde_json::{Value, json};

use crate::{Result, Session, text_result};
use ude_core::UdeError;

pub(crate) fn recording_ai_allowed(workspace: &Path) -> (bool, String) {
    if let Ok(value) = std::env::var("UDE_RECORDING_AI_ALLOWED") {
        return (
            value == "1" || value.eq_ignore_ascii_case("true"),
            "env".to_string(),
        );
    }
    let mut candidates = vec![workspace.join("cache").join("recording-policy.json")];
    if let Some(parent) = workspace.parent() {
        candidates.push(parent.join("cache").join("recording-policy.json"));
    }
    for path in candidates {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                return (
                    value
                        .get("aiAllowed")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    path.display().to_string(),
                );
            }
        }
    }
    (false, "default".to_string())
}

pub(crate) fn ensure_recorder(session: &mut Session) -> &mut ude_service::recorder::RecorderService {
    if session.recorder.is_none() {
        session.recorder = Some(ude_service::recorder::RecorderService::new());
    }
    session.recorder.as_mut().expect("recorder")
}

pub(crate) fn tool_recording_sources(session: &mut Session, _args: &Value) -> Result<Value> {
    let workspace = session.workspace()?;
    let recorder = ensure_recorder(session);
    Ok(text_result(recorder.sources(&workspace)))
}

pub(crate) fn tool_recording_start(session: &mut Session, args: &Value) -> Result<Value> {
    let settings = session.workspace_settings().cloned().unwrap_or(Value::Null);
    let recording = settings.get("recording").cloned().unwrap_or(Value::Null);
    let source = args
        .get("source")
        .and_then(Value::as_str)
        .or_else(|| recording.get("source").and_then(Value::as_str))
        .unwrap_or("desktop")
        .to_string();
    let audio = args
        .get("audio")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            recording
                .get("audio")
                .and_then(Value::as_str)
                .filter(|value| *value != "none")
                .map(str::to_string)
        });
    let fps = args.get("fps").and_then(Value::as_u64).unwrap_or(30) as u32;
    let codec = args
        .get("codec")
        .and_then(Value::as_str)
        .or_else(|| recording.get("codec").and_then(Value::as_str))
        .unwrap_or("h264")
        .to_string();
    let bitrate_kbps = args
        .get("bitrateKbps")
        .and_then(Value::as_u64)
        .or_else(|| recording.get("bitrateKbps").and_then(Value::as_u64))
        .unwrap_or(12000) as u32;
    let workspace = session.workspace()?;
    let (allowed, policy_source) = recording_ai_allowed(&workspace);
    if !allowed {
        return Err(UdeError::Unsupported(format!(
            "recording_permission_required: AI recording is disabled (source: {policy_source}); set cache/recording-policy.json aiAllowed=true or UDE_RECORDING_AI_ALLOWED=1"
        )));
    }
    let requested_dir = args
        .get("outputDir")
        .and_then(Value::as_str)
        .or_else(|| recording.get("output").and_then(Value::as_str))
        .unwrap_or("output/recordings")
        .trim_end_matches(['/', '\\']);
    let probe = format!("{requested_dir}/recording.mp4");
    let output_dir = session
        .resolve_workspace_path(Some(&probe), "output/recordings/recording.mp4")?
        .parent()
        .unwrap_or(&workspace)
        .to_path_buf();
    let recorder = ensure_recorder(session);
    let result = recorder.start(
        &workspace,
        ude_service::recorder::RecordingConfig {
            source,
            audio,
            fps,
            codec,
            bitrate_kbps,
            output_dir,
        },
    )?;
    Ok(text_result(result))
}

pub(crate) fn tool_recording_status(session: &mut Session, _args: &Value) -> Result<Value> {
    let recorder = ensure_recorder(session);
    Ok(text_result(recorder.status()))
}

pub(crate) fn tool_recording_stop(session: &mut Session, _args: &Value) -> Result<Value> {
    let recorder = ensure_recorder(session);
    let result = recorder.stop()?;
    Ok(text_result(result))
}
