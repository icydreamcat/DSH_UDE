//! Thin MCP tools forwarding coordination calls to the loopback control plane
//! over stdlib `TcpStream` (zero new crates, no unsafe).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::{Map, Value, json};
use ude_core::{Result, UdeError};

use crate::{EngineService, text_result};

const DEFAULT_CONTROL_PLANE_URL: &str = "http://127.0.0.1:43120";

fn resolve_url(session: &EngineService, args: &Value) -> String {
    if let Some(u) = args
        .get("control_plane_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return u.trim_end_matches('/').to_string();
    }
    if let Some(u) = session
        .control_plane_url()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return u.trim_end_matches('/').to_string();
    }
    if let Ok(u) = std::env::var("UDE_CONTROL_PLANE_URL") {
        let trimmed = u.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    DEFAULT_CONTROL_PLANE_URL.to_string()
}

fn resolve_token(session: &EngineService, args: &Value) -> Option<String> {
    if let Some(t) = args
        .get("token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(t.to_string());
    }
    if let Ok(t) = std::env::var("UDE_AGENT_TOKEN") {
        let trimmed = t.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Ok(ws) = session.workspace() {
        let path = ws.join("cache").join("control-plane-admin.token");
        if let Ok(raw) = std::fs::read_to_string(path) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn parse_loopback_addr(url: &str) -> Result<(String, u16)> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| UdeError::InvalidDocument("control_plane_url must start with http://".into()))?;
    let host_port = rest.split('/').next().unwrap_or(rest);
    let (host, port_str) = match host_port.rsplit_once(':') {
        Some((h, p)) => (h, p),
        None => (host_port, "80"),
    };
    if host != "127.0.0.1" && !host.eq_ignore_ascii_case("localhost") {
        return Err(UdeError::Unsupported(format!(
            "coord tools only connect to loopback hosts, got {host:?}"
        )));
    }
    let port = port_str
        .parse::<u16>()
        .map_err(|_| UdeError::InvalidDocument(format!("invalid control_plane_url port: {port_str:?}")))?;
    Ok(("127.0.0.1".to_string(), port))
}

fn http_request(
    base_url: &str,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> Result<(u16, Value)> {
    let (host, port) = parse_loopback_addr(base_url)?;
    let mut stream = TcpStream::connect((host.as_str(), port))
        .map_err(|e| UdeError::Unsupported(format!("connect control plane {base_url}: {e}")))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let body_bytes = match body {
        Some(v) => serde_json::to_vec(v)?,
        None => Vec::new(),
    };
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAccept: application/json\r\n"
    );
    if let Some(tok) = token {
        req.push_str(&format!("X-Agent-Token: {tok}\r\n"));
    }
    if body.is_some() {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", body_bytes.len()));
    }
    req.push_str("\r\n");

    stream
        .write_all(req.as_bytes())
        .and_then(|_| stream.write_all(&body_bytes))
        .and_then(|_| stream.flush())
        .map_err(|e| UdeError::Unsupported(format!("send request to {base_url}{path}: {e}")))?;

    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| UdeError::Unsupported(format!("read response from {base_url}{path}: {e}")))?;

    let split_pos = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| UdeError::Unsupported("malformed HTTP response from control plane".into()))?;
    let head = String::from_utf8_lossy(&raw[..split_pos]);
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    let body_slice = &raw[split_pos + 4..];
    let parsed: Value = serde_json::from_slice(body_slice).unwrap_or_else(|_| {
        json!({ "ok": status < 400, "raw": String::from_utf8_lossy(body_slice).to_string() })
    });
    Ok((status, parsed))
}

fn strip_transport_keys(args: &Value) -> Map<String, Value> {
    let mut map = args.as_object().cloned().unwrap_or_default();
    map.remove("control_plane_url");
    map.remove("token");
    map
}

fn wrap_http_result(status: u16, value: Value) -> Result<Value> {
    if status >= 400 {
        let msg = serde_json::to_string(&value).unwrap_or_else(|_| value.to_string());
        return Err(UdeError::Unsupported(format!("control plane HTTP {status}: {msg}")));
    }
    Ok(text_result(value))
}

fn call_coord_json(
    session: &EngineService,
    args: &Value,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<Value> {
    let url = resolve_url(session, args);
    let tok = resolve_token(session, args);
    let (status, val) = http_request(&url, method, path, tok.as_deref(), body)?;
    wrap_http_result(status, val)
}

pub(crate) fn tool_agent_dispatch(session: &EngineService, args: &Value) -> Result<Value> {
    let payload = Value::Object(strip_transport_keys(args));
    call_coord_json(session, args, "POST", "/api/coord/dispatch", Some(&payload))
}

pub(crate) fn tool_coord_inbox(session: &EngineService, args: &Value) -> Result<Value> {
    let path = match args
        .get("agent_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(aid) => format!("/api/coord/inbox?agent_id={aid}"),
        None => "/api/coord/inbox".to_string(),
    };
    call_coord_json(session, args, "GET", &path, None)
}

pub(crate) fn tool_coord_receipt(session: &EngineService, args: &Value) -> Result<Value> {
    let mut map = strip_transport_keys(args);
    map.entry("schema".to_string())
        .or_insert_with(|| json!("waterlife-receipt/v1"));
    let payload = Value::Object(map);
    call_coord_json(session, args, "POST", "/api/coord/receipt", Some(&payload))
}

pub(crate) fn tool_coord_consult(session: &EngineService, args: &Value) -> Result<Value> {
    let mut map = strip_transport_keys(args);
    let action = map
        .remove("action")
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    let endpoint = match action.trim().to_ascii_lowercase().as_str() {
        "open" => "/api/coord/consult/open",
        "route" => "/api/coord/consult/route",
        "reply" => {
            if let Some(reply_action) = map.remove("reply_action") {
                map.insert("action".to_string(), reply_action);
            }
            "/api/coord/consult/reply"
        }
        "resolve" => "/api/coord/consult/resolve",
        other => {
            return Err(UdeError::InvalidDocument(format!(
                "coord_consult: action must be one of open, route, reply, resolve; got {other:?}"
            )));
        }
    };
    let payload = Value::Object(map);
    call_coord_json(session, args, "POST", endpoint, Some(&payload))
}

pub(crate) fn tool_coord_handoff(session: &EngineService, args: &Value) -> Result<Value> {
    let payload = Value::Object(strip_transport_keys(args));
    call_coord_json(session, args, "POST", "/api/coord/handoff", Some(&payload))
}

pub(crate) fn tool_coord_query(session: &EngineService, args: &Value) -> Result<Value> {
    let payload = Value::Object(strip_transport_keys(args));
    call_coord_json(session, args, "POST", "/api/coord/query", Some(&payload))
}

pub(crate) fn tool_agent_dispatch_batch(session: &EngineService, args: &Value) -> Result<Value> {
    let payload = Value::Object(strip_transport_keys(args));
    call_coord_json(session, args, "POST", "/api/coord/dispatch/batch", Some(&payload))
}
