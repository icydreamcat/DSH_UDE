//! Async job inspection and resume tools.

use serde_json::{Value, json};

use crate::{Result, Session, string_arg, text_result, };
use crate::tools::render::tool_video_export;
use ude_core::{Document, UdeError};

pub(crate) fn tool_job_status(session: &Session, args: &Value) -> Result<Value> {
    let id = string_arg(args, "id", "job_status")?;
    let job = session
        .jobs
        .get(&id)
        .ok_or_else(|| UdeError::Unsupported(format!("unknown job \"{id}\"")))?;
    Ok(text_result(json!({ "ok": true, "job": job })))
}

pub(crate) fn tool_job_cancel(session: &Session, args: &Value) -> Result<Value> {
    let id = string_arg(args, "id", "job_cancel")?;
    let job = session
        .jobs
        .cancel(&id)
        .ok_or_else(|| UdeError::Unsupported(format!("unknown job \"{id}\"")))?;
    Ok(text_result(json!({ "ok": true, "job": job })))
}

pub(crate) fn tool_job_list(session: &Session) -> Result<Value> {
    Ok(text_result(json!({
        "ok": true,
        "jobs": session.jobs.list()
    })))
}

pub(crate) fn tool_job_resume(session: &mut Session, args: &Value) -> Result<Value> {
    let id = string_arg(args, "id", "job_resume")?;
    let workspace = session.workspace()?;
    let manifest_path = workspace
        .join("cache")
        .join("jobs")
        .join(&id)
        .join("job.json");
    let text = std::fs::read_to_string(&manifest_path)?;
    let manifest: Value = serde_json::from_str(&text)?;
    let document_value = manifest
        .get("document")
        .cloned()
        .ok_or_else(|| UdeError::InvalidDocument("job manifest has no document".to_string()))?;
    let mut document: Document = serde_json::from_value(document_value)?;
    document.ensure_ids();
    let mut job_args = manifest.get("args").cloned().unwrap_or_else(|| json!({}));
    job_args["cache"] = Value::Bool(true);
    let mut worker = Session::with_workspace(&workspace);
    worker.doc = Some(document);
    worker.jobs = session.jobs.clone();
    let result = tool_video_export(&mut worker, &job_args)?;
    Ok(text_result(json!({
        "ok": true,
        "resumedFrom": id,
        "result": result
    })))
}
