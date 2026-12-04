//! Job inspection/cancellation facade owned by the engine service.

use serde_json::{Value, json};

use crate::session::Session;
use ude_core::{Result, UdeError};

pub fn status(session: &Session, id: &str) -> Result<Value> {
    let job = session.jobs.get(id)
        .ok_or_else(|| UdeError::Unsupported(format!("unknown job \"{id}\"")))?;
    Ok(json!({ "ok": true, "job": job }))
}

pub fn cancel(session: &Session, id: &str) -> Result<Value> {
    let job = session.jobs.cancel(id)
        .ok_or_else(|| UdeError::Unsupported(format!("unknown job \"{id}\"")))?;
    Ok(json!({ "ok": true, "job": job }))
}

pub fn list(session: &Session) -> Value {
    json!({ "ok": true, "jobs": session.jobs.list() })
}
