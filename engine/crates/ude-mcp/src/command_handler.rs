//! MCP command handler: translates protocol/tool names into service commands.

use serde_json::Value;
use ude_core::Result;
use ude_service::{CommandHandler, CommandRequest, Session};
use crate::{execute_on_session, server};

pub(crate) struct McpCommandHandler;

impl CommandHandler for McpCommandHandler {
    fn execute(&mut self, session: &mut Session, request: CommandRequest) -> Result<Value> {
        execute_on_session(session, &request.name, &request.args)
    }

    fn handle_message(&mut self, session: &mut Session, message: Value) -> Option<Value> {
        server::handle_message(session, message)
    }
}
