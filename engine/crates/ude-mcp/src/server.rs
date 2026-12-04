//! JSON-RPC stdio server and modern MCP handshake.

use std::io::{self, BufRead, Write};
use serde_json::{Value, json};
use ude_core::Result;
use crate::{EngineService, McpCommandHandler, Session, call_tool, read_resource, resources_list, tools_list};

pub fn serve_stdio() -> Result<()> {
    let stdin = io::stdin();
    let mut service = EngineService::with_handler(Box::new(McpCommandHandler));
    let mut stdout = io::stdout().lock();

    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let message: Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("ude-mcp: ignoring malformed JSON: {error}");
                continue;
            }
        };
        if let Some(response) = service.handle_message(message) {
            serde_json::to_writer(&mut stdout, &response)?;
            stdout.write_all(b"\n")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

/// Handle one JSON-RPC message. Public for tests and embedding.
pub(crate) fn handle_message(session: &mut Session, message: Value) -> Option<Value> {
    let id = message.get("id").cloned();
    let method = message.get("method").and_then(Value::as_str)?;
    if method.starts_with("notifications/") {
        return None;
    }
    let params = message
        .get("params")
        .cloned()
        .unwrap_or_else(|| Value::Object(Default::default()));
    session.set_protocol_version(if is_modern_request(&params) {
        MODERN_PROTOCOL_VERSION.to_string()
    } else {
        "legacy".to_string()
    });
    if std::env::var_os("UDE_MCP_TRACE").is_some() {
        eprintln!("ude-mcp method={method} meta={:?}", params.get("_meta"));
    }

    let result: Result<Value> = match method {
        "initialize" => Ok(initialize_result(&params)),
        "server/discover" => Ok(discover_result()),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tools_list(session)),
        "tools/call" => Ok(call_tool(session, &params)),
        "resources/list" => Ok(resources_list()),
        "resources/read" => read_resource(session, &params),
        other => {
            return Some(error_response(
                id,
                -32601,
                format!("method not found: {other}"),
            ));
        }
    };

    let id = id?;
    match result {
        Ok(mut value) => {
            if is_modern_request(&params) || method == "server/discover" {
                decorate_modern_result(method, &mut value);
            }
            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": value,
            }))
        }
        Err(error) => Some(error_response(
            Some(id),
            -32603,
            format!("{}: {}", error.code(), error),
        )),
    }
}

fn is_modern_request(params: &Value) -> bool {
    params
        .get("_meta")
        .and_then(|meta| meta.get("io.modelcontextprotocol/protocolVersion"))
        .and_then(Value::as_str)
        .is_some_and(|version| version >= MODERN_PROTOCOL_VERSION)
}

fn decorate_modern_result(method: &str, value: &mut Value) {
    let Some(object) = value.as_object_mut() else {
        return;
    };
    object.insert("resultType".to_string(), Value::String("complete".to_string()));
    if matches!(
        method,
        "server/discover"
            | "tools/list"
            | "resources/list"
            | "resources/templates/list"
            | "resources/read"
            | "prompts/list"
            | "completion/complete"
    ) {
        object.entry("ttlMs").or_insert(Value::from(0));
        object
            .entry("cacheScope")
            .or_insert(Value::String("private".to_string()));
    }
}

fn error_response(id: Option<Value>, code: i64, message: String) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id.unwrap_or(Value::Null),
        "error": { "code": code, "message": message },
    })
}

pub(crate) const MODERN_PROTOCOL_VERSION: &str = "2026-07-28";

const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &[
    MODERN_PROTOCOL_VERSION,
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];

fn server_info() -> Value {
    json!({
        "name": "ude",
        "title": "UDE Universal Design Engine",
        "version": env!("CARGO_PKG_VERSION"),
    })
}

fn server_capabilities() -> Value {
    json!({ "tools": {}, "resources": {} })
}

fn server_instructions() -> &'static str {
    "UDE Universal Design Engine. Use doc_create, layer_add, render_preview, doc_save."
}

fn discover_result() -> Value {
    // Protocol 2026-07-28: discovery replaces the initialize handshake.
    json!({
        "supportedVersions": SUPPORTED_PROTOCOL_VERSIONS,
        "capabilities": server_capabilities(),
        "serverInfo": server_info(),
        "instructions": server_instructions(),
        "_meta": { "io.modelcontextprotocol/serverInfo": server_info() },
    })
}

fn initialize_result(params: &Value) -> Value {
    let requested = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or("2025-06-18");
    // Legacy initialize remains for 2025-era clients. Modern 2026-07-28
    // clients call server/discover and carry version metadata per request.
    let version = if SUPPORTED_PROTOCOL_VERSIONS.contains(&requested) {
        requested
    } else {
        "2025-06-18"
    };
    json!({
        "protocolVersion": version,
        "capabilities": server_capabilities(),
        "serverInfo": server_info(),
        "instructions": server_instructions(),
    })
}

