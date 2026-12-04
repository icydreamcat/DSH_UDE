//! Recording tools: adapter keeps only MCP argument/result glue.

use crate::EngineService;
use serde_json::Value;

use crate::{Result, Session, text_result};

pub(crate) fn tool_recording_sources(session: &mut EngineService, args: &Value) -> Result<Value> {
    Ok(text_result(ude_service::recording::sources(session, args)?))
}

pub(crate) fn tool_recording_start(session: &mut EngineService, args: &Value) -> Result<Value> {
    Ok(text_result(ude_service::recording::start(session, args)?))
}

pub(crate) fn tool_recording_status(session: &mut EngineService, args: &Value) -> Result<Value> {
    Ok(text_result(ude_service::recording::status(session, args)?))
}

pub(crate) fn tool_recording_stop(session: &mut EngineService, args: &Value) -> Result<Value> {
    Ok(text_result(ude_service::recording::stop(session, args)?))
}
