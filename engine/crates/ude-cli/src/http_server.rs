//! Loopback HTTP Control Plane server for `ude serve` (tool mode + coordinator + Web Studio).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use ude_service::EngineService;

use crate::coord_state::{CoordState, EventBus};
use crate::settings_store::SettingsStore;

const MAX_BODY: usize = 4 * 1024 * 1024;
const STUDIO_HTML: &str = include_str!("studio/index.html");
const CORS_HEADERS: &str = "Access-Control-Allow-Origin: *\r\n\
Access-Control-Allow-Methods: GET, POST, PATCH, OPTIONS\r\n\
Access-Control-Allow-Headers: Content-Type, X-UDE-Session, X-Agent-Token, X-Studio-Token\r\n";

enum EngineCmd {
    Manifest { reply: mpsc::Sender<Value> },
    Rpc { session_id: String, message: Value, reply: mpsc::Sender<Value> },
}

fn spawn_engine_actor(workspace: PathBuf) -> mpsc::Sender<EngineCmd> {
    let (tx, rx) = mpsc::channel::<EngineCmd>();
    std::thread::spawn(move || {
        let mut sessions: HashMap<String, EngineService> = HashMap::new();
        fn get_session<'a>(
            map: &'a mut HashMap<String, EngineService>,
            workspace: &PathBuf,
            id: &str,
        ) -> &'a mut EngineService {
            map.entry(id.to_string()).or_insert_with(|| {
                let mut service = EngineService::with_workspace(workspace);
                service.set_design_mode("tool".to_string());
                service.set_plan_lock(false);
                service
            })
        }
        while let Ok(cmd) = rx.recv() {
            match cmd {
                EngineCmd::Manifest { reply } => {
                    let svc = get_session(&mut sessions, &workspace, "default");
                    let _ = reply.send(ude_mcp::tool_manifest(svc));
                }
                EngineCmd::Rpc { session_id, message, reply } => {
                    let svc = get_session(&mut sessions, &workspace, &session_id);
                    let _ = reply.send(ude_mcp::handle_jsonrpc(svc, message).unwrap_or(Value::Null));
                }
            }
        }
    });
    tx
}

struct ControlPlane {
    engine_tx: mpsc::Sender<EngineCmd>,
    active_sessions: Mutex<Vec<String>>,
    settings: Mutex<SettingsStore>,
    coord: Mutex<CoordState>,
    event_bus: Arc<EventBus>,
    workspace: PathBuf,
    port: u16,
    studio_token: String,
}

impl ControlPlane {
    fn new(workspace: PathBuf, port: u16, admin_token: Option<String>) -> Result<Self, String> {
        std::fs::create_dir_all(&workspace)
            .map_err(|e| format!("workspace {}: {e}", workspace.display()))?;
        let event_bus = Arc::new(EventBus::new());
        let settings = SettingsStore::load_or_init(&workspace, port)?;
        let coord = CoordState::init(&workspace, Arc::clone(&event_bus), admin_token)?;
        let studio_token = coord.studio_token().to_string();
        let engine_tx = spawn_engine_actor(workspace.clone());
        Ok(Self {
            engine_tx,
            active_sessions: Mutex::new(Vec::new()),
            settings: Mutex::new(settings),
            coord: Mutex::new(coord),
            event_bus,
            workspace,
            port,
            studio_token,
        })
    }

    fn record_session(&self, id: &str) {
        let mut sessions = self.active_sessions.lock().unwrap_or_else(|e| e.into_inner());
        if !sessions.iter().any(|s| s == id) {
            sessions.push(id.to_string());
        }
    }

    fn manifest(&self) -> Value {
        self.record_session("default");
        let (reply, rx) = mpsc::channel();
        if self.engine_tx.send(EngineCmd::Manifest { reply }).is_err() {
            return json!({ "error": "engine actor unavailable" });
        }
        rx.recv().unwrap_or_else(|_| json!({ "error": "engine actor dropped reply" }))
    }

    fn rpc(&self, session_id: &str, message: Value) -> Value {
        self.record_session(session_id);
        let (reply, rx) = mpsc::channel();
        if self.engine_tx.send(EngineCmd::Rpc { session_id: session_id.to_string(), message, reply }).is_err() {
            return json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32603, "message": "engine actor unavailable" } });
        }
        rx.recv().unwrap_or(Value::Null)
    }

    fn doctor_json(&self) -> Value {
        let report = ude_service::doctor::run_doctor(Some(&self.workspace));
        serde_json::to_value(&report).unwrap_or_else(|_| json!({ "ok": false }))
    }

    fn settings_json(&self) -> Value {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).get()
    }
}

#[allow(dead_code)]
pub fn serve(port: u16, workspace: PathBuf) -> Result<(), String> {
    serve_with_options(port, workspace, None)
}

pub fn serve_with_options(port: u16, workspace: PathBuf, admin_token: Option<String>) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|error| format!("bind 127.0.0.1:{port}: {error}"))?;
    let actual_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
    eprintln!("ude serve listening on http://127.0.0.1:{actual_port}");
    eprintln!("ude studio available at http://127.0.0.1:{actual_port}/studio");
    serve_listener_with_options(listener, workspace, admin_token)
}

#[allow(dead_code)]
pub fn serve_listener(listener: TcpListener, workspace: PathBuf) -> Result<(), String> {
    serve_listener_with_options(listener, workspace, None)
}

pub fn serve_listener_with_options(
    listener: TcpListener,
    workspace: PathBuf,
    admin_token: Option<String>,
) -> Result<(), String> {
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let plane = Arc::new(ControlPlane::new(workspace, port, admin_token)?);
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue; };
        let cp = Arc::clone(&plane);
        std::thread::spawn(move || {
            let _ = handle_connection(stream, cp);
        });
    }
    Ok(())
}

struct Request {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn parse_query(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in raw.split('&') {
        if pair.is_empty() { continue; }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode(k), percent_decode(v));
    }
    map
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn read_request(stream: &TcpStream) -> Result<Option<Request>, (u16, Value)> {
    let clone = stream.try_clone().map_err(|_| (500, json!({"error": "clone failed"})))?;
    let mut reader = BufReader::new(clone);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).map_err(|_| (400, json!({"error": "read error"})))? == 0 {
        return Ok(None);
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("");
    let (path, query_str) = target.split_once('?').unwrap_or((target, ""));
    let query = parse_query(query_str);

    let mut headers = HashMap::new();
    let mut content_length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
            break;
        }
        if let Some((name, val)) = line.split_once(':') {
            let key = name.trim().to_ascii_lowercase();
            let v = val.trim().to_string();
            if key == "content-length" {
                content_length = v.parse().unwrap_or(0);
            }
            headers.insert(key, v);
        }
    }
    if content_length > MAX_BODY {
        return Err((413, json!({ "error": "request body exceeds 4 MiB" })));
    }
    let mut body = vec![0u8; content_length];
    if content_length > 0 && reader.read_exact(&mut body).is_err() {
        return Ok(None);
    }
    Ok(Some(Request { method, path: path.to_string(), query, headers, body }))
}

fn header<'a>(req: &'a Request, name: &str) -> &'a str {
    req.headers.get(name).map(String::as_str).unwrap_or("")
}

fn parse_json_body(body: &[u8]) -> Result<Value, (u16, Value)> {
    if body.is_empty() {
        return Ok(json!({}));
    }
    let val: Value = serde_json::from_slice(body)
        .map_err(|_| (400, json!({ "ok": false, "error": "ERR_INVALID_JSON", "message": "invalid JSON body" })))?;
    if !val.is_object() {
        return Err((400, json!({ "ok": false, "error": "ERR_INVALID_JSON", "message": "body must be JSON object" })));
    }
    Ok(val)
}

fn now_ts() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_millis() as f64) / 1000.0)
        .unwrap_or(0.0)
}

fn forbidden(msg: &str) -> (u16, Value) {
    (403, json!({ "ok": false, "error": "ERR_FORBIDDEN", "message": msg }))
}

fn handle_connection(mut stream: TcpStream, cp: Arc<ControlPlane>) -> std::io::Result<()> {
    let req = match read_request(&stream) {
        Ok(Some(r)) => r,
        Ok(None) => return Ok(()),
        Err((status, val)) => return write_json(&mut stream, status, &val),
    };

    if req.method == "OPTIONS" {
        let head = format!("HTTP/1.1 204 No Content\r\n{CORS_HEADERS}Content-Length: 0\r\nConnection: close\r\n\r\n");
        return stream.write_all(head.as_bytes());
    }

    // Studio HTML page (token injected in-memory only)
    if req.method == "GET" && (req.path == "/studio" || req.path == "/studio/") {
        let html = STUDIO_HTML.replace("__UDE_STUDIO_TOKEN__", &cp.studio_token);
        return write_raw(&mut stream, 200, "text/html; charset=utf-8", html.as_bytes(), "Cache-Control: no-store\r\n");
    }

    // SSE or JSON event feed
    if req.method == "GET" && req.path == "/api/events" {
        let studio_tok = header(&req, "x-studio-token");
        let agent_tok = header(&req, "x-agent-token");
        let q_tok = req.query.get("token").map(String::as_str).unwrap_or("");
        let authorized = {
            let coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
            coord.is_studio_or_admin(studio_tok, agent_tok)
                || coord.is_studio_token(q_tok)
                || coord.is_admin_token(q_tok)
        };
        if !authorized {
            let (s, v) = forbidden("valid studio or admin token required");
            return write_json(&mut stream, s, &v);
        }
        let since = req.query.get("since").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let wants_sse = req.query.get("stream").map(String::as_str) == Some("1")
            || header(&req, "accept").contains("text/event-stream");
        if wants_sse {
            return stream_sse(&mut stream, &cp.event_bus, since);
        }
        let events = cp.event_bus.list_events(since);
        return write_json(&mut stream, 200, &json!({ "ok": true, "events": events }));
    }

    let (status, payload) = dispatch(&req, &cp);
    write_json(&mut stream, status, &payload)
}

fn stream_sse(stream: &mut TcpStream, bus: &Arc<EventBus>, since: u64) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\n\
Cache-Control: no-cache\r\nConnection: keep-alive\r\nX-Accel-Buffering: no\r\n{CORS_HEADERS}\r\n"
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(b"retry: 2000\n\n")?;
    stream.flush()?;

    let mut last_seq = since;
    for ev in bus.list_events(last_seq) {
        if let Some(s) = write_sse_event(stream, &ev)? {
            last_seq = last_seq.max(s);
        }
    }
    loop {
        let batch = bus.wait_for_events(last_seq, Duration::from_secs(15));
        if batch.is_empty() {
            stream.write_all(b": keepalive\n\n")?;
            stream.flush()?;
            continue;
        }
        for ev in batch {
            if let Some(s) = write_sse_event(stream, &ev)? {
                last_seq = last_seq.max(s);
            }
        }
    }
}

fn write_sse_event(stream: &mut TcpStream, ev: &Value) -> std::io::Result<Option<u64>> {
    let seq = ev.get("seq").and_then(Value::as_u64);
    let ev_name = ev.get("event").and_then(Value::as_str).unwrap_or("message");
    let data = serde_json::to_string(ev).unwrap_or_else(|_| "{}".to_string());
    let frame = format!("id: {}\nevent: {ev_name}\ndata: {data}\n\n", seq.unwrap_or(0));
    stream.write_all(frame.as_bytes())?;
    stream.flush()?;
    Ok(seq)
}

fn dispatch(req: &Request, cp: &ControlPlane) -> (u16, Value) {
    let method = req.method.as_str();
    let path = req.path.as_str();
    let agent_tok = header(req, "x-agent-token");
    let studio_tok = header(req, "x-studio-token");

    match (method, path) {
        ("GET", "/health") => {
            let sessions: Vec<String> = cp.active_sessions.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let rev = cp.settings.lock().unwrap_or_else(|e| e.into_inner()).revision();
            let agents = cp.coord.lock().unwrap_or_else(|e| e.into_inner()).agent_count();
            (200, json!({
                "ok": true,
                "mode": "tool",
                "version": env!("CARGO_PKG_VERSION"),
                "sessions": sessions,
                "controlPlane": {
                    "settingsRevision": rev,
                    "coordAgents": agents,
                    "studioUrl": format!("http://127.0.0.1:{}/studio", cp.port),
                }
            }))
        }
        ("GET", "/manifest") => (200, cp.manifest()),
        ("POST", "/rpc") => {
            let Ok(message) = serde_json::from_slice::<Value>(&req.body) else {
                return (400, json!({
                    "jsonrpc": "2.0", "id": null,
                    "error": { "code": -32700, "message": "parse error" }
                }));
            };
            let header_sess = header(req, "x-ude-session");
            let mut session_id = if header_sess.is_empty() { "default" } else { header_sess }.to_string();
            if let Some(id) = message.get("params").and_then(Value::as_object)
                .and_then(|p| p.get("_session")).and_then(Value::as_str)
            {
                session_id = id.to_string();
            }
            (200, cp.rpc(&session_id, message))
        }
        ("GET", "/api/doctor") => (200, cp.doctor_json()),
        ("GET", "/api/settings") => (200, cp.settings_json()),
        ("PATCH", "/api/settings") => {
            let body = match parse_json_body(&req.body) {
                Ok(v) => v,
                Err(e) => return e,
            };
            let res = cp.settings.lock().unwrap_or_else(|e| e.into_inner()).patch(&body);
            match res {
                Ok(updated) => {
                    cp.event_bus.publish("settings_updated", json!({
                        "revision": updated["revision"],
                        "updatedAt": updated["updatedAt"],
                    }));
                    (200, updated)
                }
                Err(e) => e,
            }
        }
        ("GET", "/api/coord/health") => (200, json!({ "ok": true, "service": "ude-coordinator", "ts": now_ts() })),
        ("POST", "/api/coord/agents") => {
            let body = match parse_json_body(&req.body) {
                Ok(v) => v,
                Err(e) => return e,
            };
            let mut coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
            if !coord.is_studio_or_admin(studio_tok, agent_tok) {
                return forbidden("admin X-Agent-Token or X-Studio-Token required");
            }
            let aid = body.get("agent_id").and_then(Value::as_str).unwrap_or("");
            let role = body.get("role").and_then(Value::as_str).unwrap_or("");
            let scope = body.get("scope_id").and_then(Value::as_str).unwrap_or("default");
            let tok_opt = body.get("token").and_then(Value::as_str).map(str::to_string);
            match coord.register_agent(aid, role, scope, tok_opt) {
                Ok(token) => (200, json!({ "ok": true, "agent_id": aid, "role": role, "scope_id": scope, "token": token })),
                Err(e) => e,
            }
        }
        ("GET", "/api/coord/state") => cp.coord.lock().unwrap_or_else(|e| e.into_inner()).handle_get_state(agent_tok),
        ("GET", "/api/coord/events") => cp.coord.lock().unwrap_or_else(|e| e.into_inner()).handle_get_events(agent_tok),
        ("GET", "/api/coord/inbox") => {
            let req_id = req.query.get("agent_id").map(String::as_str);
            cp.coord.lock().unwrap_or_else(|e| e.into_inner()).handle_get_inbox(agent_tok, req_id)
        }
        ("GET", "/api/studio/overview") => {
            let coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
            if !coord.is_studio_or_admin(studio_tok, agent_tok) {
                return forbidden("valid X-Studio-Token or admin X-Agent-Token required");
            }
            (200, coord.studio_overview(cp.settings_json(), cp.doctor_json()))
        }
        ("POST", "/api/studio/consult/resolve") => {
            let body = match parse_json_body(&req.body) {
                Ok(v) => v,
                Err(e) => return e,
            };
            let mut coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
            if !coord.is_studio_or_admin(studio_tok, agent_tok) {
                return forbidden("valid X-Studio-Token or admin X-Agent-Token required");
            }
            coord.studio_resolve_consult(&body)
        }
        ("POST", "/api/coord/query") => handle_coord_query(cp, agent_tok, &req.body),
        ("POST", p) if p.starts_with("/api/coord/runs/") && p.ends_with("/action") => {
            let run_id = &p["/api/coord/runs/".len()..p.len() - "/action".len()];
            let body = match parse_json_body(&req.body) {
                Ok(v) => v,
                Err(e) => return e,
            };
            let mut coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
            if !coord.is_studio_or_admin(studio_tok, agent_tok) {
                return forbidden("admin X-Agent-Token or X-Studio-Token required");
            }
            coord.handle_post_run_action(run_id, &body)
        }
        ("POST", "/api/coord/handoff")
        | ("POST", "/api/coord/receipt")
        | ("POST", "/api/coord/consult/open")
        | ("POST", "/api/coord/consult/route")
        | ("POST", "/api/coord/consult/reply")
        | ("POST", "/api/coord/consult/resolve") => {
            let body = match parse_json_body(&req.body) {
                Ok(v) => v,
                Err(e) => return e,
            };
            let mut coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
            let Some(agent) = coord.authenticate(agent_tok) else {
                return forbidden("valid X-Agent-Token required");
            };
            match path {
                "/api/coord/handoff" => coord.handle_post_handoff(&agent, &body),
                "/api/coord/receipt" => coord.handle_post_receipt(&agent, &body),
                "/api/coord/consult/open" => coord.handle_post_consult_open(&agent, &body),
                "/api/coord/consult/route" => coord.handle_post_consult_route(&agent, &body),
                "/api/coord/consult/reply" => coord.handle_post_consult_reply(&agent, &body),
                "/api/coord/consult/resolve" => coord.handle_post_consult_resolve(&agent, &body),
                _ => (404, json!({ "error": "not found" })),
            }
        }
        _ => (404, json!({ "error": "not found" })),
    }
}

fn handle_coord_query(cp: &ControlPlane, agent_tok: &str, raw_body: &[u8]) -> (u16, Value) {
    let body = match parse_json_body(raw_body) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let agent = {
        let coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
        let Some(a) = coord.authenticate(agent_tok) else {
            return forbidden("valid X-Agent-Token required");
        };
        a
    };
    let kind = body.get("kind").and_then(Value::as_str).unwrap_or("").trim();
    let args = body.get("args").and_then(Value::as_object);
    let result = match kind {
        "" => return (400, json!({ "ok": false, "error": "ERR_INVALID_ARGS", "message": "query kind is required" })),
        "settings_summary" => cp.settings_json(),
        "doctor" => cp.doctor_json(),
        "run_status" => cp.coord.lock().unwrap_or_else(|e| e.into_inner()).run_status_summary(),
        "doc_summary" => {
            let sess = args.and_then(|a| a.get("session")).and_then(Value::as_str).unwrap_or("default");
            let msg = json!({
                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": { "name": "doc_get", "arguments": { "mode": "summary" } }
            });
            let resp = cp.rpc(sess, msg);
            let text = resp.pointer("/result/content/0/text").and_then(Value::as_str).unwrap_or("{}");
            serde_json::from_str(text).unwrap_or_else(|_| json!({ "raw": text }))
        }
        other => {
            return (400, json!({ "ok": false, "error": "ERR_QUERY_UNSUPPORTED", "message": format!("unsupported query kind {other:?}") }));
        }
    };
    (200, json!({ "ok": true, "kind": kind, "scope_id": agent.scope_id, "result": result }))
}

fn write_json(stream: &mut TcpStream, status: u16, value: &Value) -> std::io::Result<()> {
    let payload = serde_json::to_vec(value).unwrap_or_else(|_| b"null".to_vec());
    write_raw(stream, status, "application/json; charset=utf-8", &payload, "")
}

fn write_raw(stream: &mut TcpStream, status: u16, content_type: &str, payload: &[u8], extra: &str) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Payload Too Large",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{CORS_HEADERS}{extra}Connection: close\r\n\r\n",
        payload.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::path::Path;

    fn start_server(tag: &str) -> (u16, PathBuf) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let workspace = std::env::temp_dir().join(format!("ude-http-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&workspace);
        let ws = workspace.clone();
        std::thread::spawn(move || { let _ = serve_listener(listener, ws); });
        std::thread::sleep(Duration::from_millis(120));
        (port, workspace)
    }

    fn req_hdrs(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let mut head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
        for (k, v) in headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).expect("head");
        stream.write_all(body.as_bytes()).expect("body");
        let mut response = String::new();
        stream.read_to_string(&mut response).expect("response");
        let (hdr, resp_body) = response.split_once("\r\n\r\n").expect("headers");
        let status = hdr.lines().next().and_then(|l| l.split_whitespace().nth(1)).and_then(|s| s.parse().ok()).unwrap_or(0);
        (status, resp_body.to_string())
    }

    fn request(port: u16, method: &str, path: &str, session: Option<&str>, body: &str) -> String {
        let mut hdrs = Vec::new();
        if let Some(s) = session { hdrs.push(("X-UDE-Session", s)); }
        req_hdrs(port, method, path, &hdrs, body).1
    }

    fn json_body(body: &str) -> Value {
        serde_json::from_str(body).expect("json")
    }

    fn req_json(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, Value) {
        let (s, b) = req_hdrs(port, method, path, headers, body);
        (s, json_body(&b))
    }

    fn read_admin_token(workspace: &Path) -> String {
        std::fs::read_to_string(workspace.join("cache").join("control-plane-admin.token"))
            .expect("admin token")
            .trim()
            .to_string()
    }

    #[test]
    fn health_manifest_and_stateful_sessions() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let workspace = std::env::temp_dir().join(format!("ude-http-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&workspace);
        std::thread::spawn(move || { let _ = serve_listener(listener, workspace); });
        std::thread::sleep(Duration::from_millis(150));

        let health = json_body(&request(port, "GET", "/health", None, ""));
        assert_eq!(health["ok"], true);
        assert_eq!(health["mode"], "tool");
        let manifest = json_body(&request(port, "GET", "/manifest", None, ""));
        assert!(manifest["toolCount"].as_u64().unwrap_or(0) > 0);

        let create = json_body(&request(port, "POST", "/rpc", Some("a"), r##"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"doc_create","arguments":{"width":32,"height":24,"background":"#000000"}}}"##));
        assert_eq!(create["result"]["isError"], false);
        let rpc = |id: u64, name: &str, args: Value| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}}).to_string();
        let add = json_body(&request(port, "POST", "/rpc", Some("a"), &rpc(2, "layer_add", json!({"x":1,"y":1,"w":10,"h":10,"fill":"#F00"}))));
        assert_eq!(add["result"]["isError"], false);
        let state = json_body(&request(port, "POST", "/rpc", Some("a"), &rpc(3, "doc_get", json!({"mode":"summary"}))));
        let state_text = state["result"]["content"][0]["text"].as_str().unwrap_or("");
        let state_json: Value = serde_json::from_str(state_text).expect("summary");
        assert_eq!(state_json["summary"]["layerCount"], 1);

        let _b = json_body(&request(port, "POST", "/rpc", Some("b"), &rpc(4, "doc_create", json!({"width":8,"height":8,"background":"#000"}))));
        let b_state = json_body(&request(port, "POST", "/rpc", Some("b"), &rpc(5, "doc_get", json!({"mode":"summary"}))));
        let text = b_state["result"]["content"][0]["text"].as_str().unwrap_or("");
        let parsed: Value = serde_json::from_str(text).expect("summary");
        assert_eq!(parsed["summary"]["layerCount"], 0);
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("ude-http-{}", std::process::id())));
    }

    #[test]
    fn settings_ssot_patch_validate_and_persist() {
        let (port, ws) = start_server("settings");
        let (st, initial) = req_json(port, "GET", "/api/settings", &[], "");
        assert_eq!(st, 200);
        assert_eq!(initial["schemaVersion"], 2);
        assert_eq!(initial["revision"], 1);
        assert_eq!(initial["designMode"], "rules");
        assert_eq!(initial["recording"]["aiAllowed"], false);

        let (st, bad) = req_json(port, "PATCH", "/api/settings", &[], r#"{"blockWorkers":99}"#);
        assert_eq!(st, 400);
        assert_eq!(bad["error"], "ERR_INVALID_SETTINGS");

        let (st, patched) = req_json(
            port, "PATCH", "/api/settings", &[],
            r#"{"designMode":"free","blockWorkers":4,"roleRoutes":{"pm":"claude"},"recording":{"aiAllowed":true,"bitrateKbps":16000}}"#,
        );
        assert_eq!(st, 200);
        assert_eq!(patched["revision"], 2);
        assert_eq!(patched["designMode"], "free");
        assert_eq!(patched["blockWorkers"], 4);
        assert_eq!(patched["roleRoutes"]["pm"], "claude");
        assert_eq!(patched["roleRoutes"]["lead"], "dsh");
        assert_eq!(patched["recording"]["aiAllowed"], true);
        assert_eq!(patched["recording"]["codec"], "h264");

        let disk_settings: Value = serde_json::from_slice(&std::fs::read(ws.join("cache/ude-settings.json")).expect("disk")).expect("json");
        assert_eq!(disk_settings["revision"], 2);
        assert_eq!(disk_settings["designMode"], "free");
        let rec_policy: Value = serde_json::from_slice(&std::fs::read(ws.join("cache/recording-policy.json")).expect("policy")).expect("json");
        assert_eq!(rec_policy["aiAllowed"], true);

        let reloaded = SettingsStore::load_or_init(&ws, port).expect("reload");
        assert_eq!(reloaded.get()["revision"], 2);
        assert_eq!(reloaded.get()["designMode"], "free");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn coord_invariants_query_and_run_controls() {
        let (port, ws) = start_server("coord");
        let admin = read_admin_token(&ws);
        let admin_h = [("X-Agent-Token", admin.as_str())];

        let reg = |id: &str, role: &str, scope: &str| {
            let (st, v) = req_json(port, "POST", "/api/coord/agents", &admin_h, &json!({"agent_id":id,"role":role,"scope_id":scope}).to_string());
            assert_eq!(st, 200);
            v["token"].as_str().unwrap().to_string()
        };
        let pm = reg("pm1", "pm", "proj");
        let ex = reg("ex1", "executor", "blk1");
        let sp = reg("sp1", "specialist", "geo");

        // Auth & isolation
        assert_eq!(req_json(port, "GET", "/api/coord/state", &[], "").0, 403);
        assert_eq!(req_json(port, "GET", "/api/coord/state", &[("X-Agent-Token", &ex)], "").0, 403);
        assert_eq!(req_json(port, "GET", "/api/coord/inbox?agent_id=pm1", &[("X-Agent-Token", &ex)], "").0, 403);
        assert_eq!(req_json(port, "GET", "/api/coord/state", &admin_h, "").0, 200);

        // Anti-upgrade & relay integrity
        let orig = json!({"claim_id":"c1","text":"bg may drift","authority":"open_question","evidence":"unverified"});
        let ho = json!({"to":"ex1","handoff":{"schema":"waterlife-handoff/v1","letter":"hi","card":{"project_rev":1,"scope_id":"blk1","artifact_refs":[],"claims":[orig],"hard_bounds":[]}}});
        assert_eq!(req_json(port, "POST", "/api/coord/handoff", &[("X-Agent-Token", &pm)], &ho.to_string()).0, 200);

        let bad_promo = json!({"handoff":{"schema":"waterlife-handoff/v1","letter":"up","card":{"project_rev":1,"scope_id":"blk1","artifact_refs":[],"claims":[{"orig_claim_id":"c1","text":"bg","authority":"hard_bound","evidence":"unverified"}],"hard_bounds":[]}}});
        let (st, v) = req_json(port, "POST", "/api/coord/handoff", &[("X-Agent-Token", &ex)], &bad_promo.to_string());
        assert_eq!(st, 403);
        assert_eq!(v["error"], "ERR_UNAUTHORIZED_PROMOTION");

        let bad_ev = json!({"handoff":{"schema":"waterlife-handoff/v1","letter":"ev","card":{"project_rev":1,"scope_id":"blk1","artifact_refs":[],"claims":[{"orig_claim_id":"c1","text":"bg","authority":"open_question","evidence":"observed"}],"hard_bounds":[]}}});
        assert_eq!(req_json(port, "POST", "/api/coord/handoff", &[("X-Agent-Token", &ex)], &bad_ev.to_string()).0, 400);

        let good_promo = json!({"handoff":{"schema":"waterlife-handoff/v1","letter":"ok","card":{"project_rev":1,"scope_id":"blk1","artifact_refs":[],"claims":[{"orig_claim_id":"c1","text":"bg","authority":"hard_bound","evidence":"observed","evidence_ref":"log:1","promoted_by":"pm1","promotion_reason":"spec"}],"hard_bounds":[]}}});
        assert_eq!(req_json(port, "POST", "/api/coord/handoff", &[("X-Agent-Token", &pm)], &good_promo.to_string()).0, 200);

        // 3-state receipts & consult round cap
        let done_r = json!({"schema":"waterlife-receipt/v1","status":"done_my_part","summary":"ok","artifact_ref":"art://1"});
        assert_eq!(req_json(port, "POST", "/api/coord/receipt", &[("X-Agent-Token", &ex)], &done_r.to_string()).0, 200);

        let needs_r = json!({"schema":"waterlife-receipt/v1","status":"needs_decision","summary":"clash","question":{"text":"keep blue?","target_hint":"sp1","conflict_ref":"c1"}});
        let (st, nr) = req_json(port, "POST", "/api/coord/receipt", &[("X-Agent-Token", &ex)], &needs_r.to_string());
        assert_eq!(st, 200);
        let tid = nr["thread_id"].as_str().unwrap().to_string();

        assert_eq!(req_json(port, "POST", "/api/coord/consult/route", &[("X-Agent-Token", &ex)], &json!({"thread_id":tid,"to":"sp1"}).to_string()).0, 403);
        assert_eq!(req_json(port, "POST", "/api/coord/consult/route", &[("X-Agent-Token", &pm)], &json!({"thread_id":tid,"to":"sp1"}).to_string()).0, 200);
        // pass doesn't consume round
        let (_, r0) = req_json(port, "POST", "/api/coord/consult/reply", &[("X-Agent-Token", &sp)], &json!({"thread_id":tid,"action":"pass"}).to_string());
        assert_eq!(r0["rounds_used"], 0);
        assert_eq!(req_json(port, "POST", "/api/coord/consult/reply", &[("X-Agent-Token", &sp)], &json!({"thread_id":tid,"action":"say","text":"r1","evidence":"derived"}).to_string()).0, 200);
        assert_eq!(req_json(port, "POST", "/api/coord/consult/reply", &[("X-Agent-Token", &sp)], &json!({"thread_id":tid,"action":"say","text":"r2","evidence":"measured","evidence_ref":"meas://2"}).to_string()).0, 200);
        let (st, r3) = req_json(port, "POST", "/api/coord/consult/reply", &[("X-Agent-Token", &sp)], &json!({"thread_id":tid,"action":"say","text":"r3","evidence":"derived"}).to_string());
        assert_eq!(st, 400);
        assert_eq!(r3["error"], "ERR_MAX_ROUNDS_EXCEEDED");

        let (st, res) = req_json(port, "POST", "/api/coord/consult/resolve", &[("X-Agent-Token", &pm)], &json!({"thread_id":tid,"decision":"keep"}).to_string());
        assert_eq!(st, 200);
        assert_eq!(res["resolution"]["verbatim_quotes"].as_array().unwrap().len(), 2);

        let unv_r = json!({"schema":"waterlife-receipt/v1","status":"unverified_handoff","summary":"partial","artifact_ref":"art://2","unverified_items":["edge alpha"]});
        let (st, ur) = req_json(port, "POST", "/api/coord/receipt", &[("X-Agent-Token", &ex)], &unv_r.to_string());
        assert_eq!(st, 200);
        assert_eq!(ur["review_queue_size"], 1);

        // Built-in safe queries
        for k in ["settings_summary", "run_status", "doctor", "doc_summary"] {
            let (st, q) = req_json(port, "POST", "/api/coord/query", &[("X-Agent-Token", &ex)], &json!({"kind":k}).to_string());
            assert_eq!(st, 200, "query {k}");
            assert_eq!(q["ok"], true);
        }

        // Run controls
        let (st, rc) = req_json(port, "POST", "/api/coord/runs/r1/action", &admin_h, &json!({"action":"repair_block","block_id":"b1","reason":"fix"}).to_string());
        assert_eq!(st, 200);
        assert_eq!(rc["control"]["state"], "repair_queued");
        assert_eq!(rc["control"]["repairs"].as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn studio_redaction_and_sse_stream() {
        let (port, ws) = start_server("studio");
        let admin = read_admin_token(&ws);
        let admin_h = [("X-Agent-Token", admin.as_str())];

        let (st, html) = req_hdrs(port, "GET", "/studio", &[], "");
        assert_eq!(st, 200);
        assert!(!html.contains("__UDE_STUDIO_TOKEN__"));
        let marker = "const STUDIO_TOKEN = \"";
        let start = html.find(marker).expect("token marker") + marker.len();
        let studio_tok = html[start..].split('"').next().expect("tok").to_string();
        assert!(!studio_tok.is_empty());

        let (_, reg) = req_json(port, "POST", "/api/coord/agents", &[("X-Studio-Token", studio_tok.as_str())], &json!({"agent_id":"a1","role":"executor","scope_id":"s1"}).to_string());
        let agent_secret = reg["token"].as_str().unwrap().to_string();

        assert_eq!(req_json(port, "GET", "/api/studio/overview", &[], "").0, 403);
        let (st, ov_body) = req_hdrs(port, "GET", "/api/studio/overview", &[("X-Studio-Token", studio_tok.as_str())], "");
        assert_eq!(st, 200);
        assert!(!ov_body.contains(&agent_secret));
        assert!(!ov_body.contains(&admin));

        // SSE streaming receives real data frame when PATCH /api/settings fires
        let mut sse = TcpStream::connect(("127.0.0.1", port)).expect("sse connect");
        sse.set_read_timeout(Some(Duration::from_secs(3))).expect("timeout");
        let sse_req = format!("GET /api/events?stream=1&token={studio_tok} HTTP/1.1\r\nHost: 127.0.0.1\r\nAccept: text/event-stream\r\nConnection: keep-alive\r\n\r\n");
        sse.write_all(sse_req.as_bytes()).expect("sse head");

        std::thread::sleep(Duration::from_millis(80));
        let (st, _) = req_json(port, "PATCH", "/api/settings", &admin_h, r#"{"spp":32}"#);
        assert_eq!(st, 200);

        let mut buf = [0u8; 4096];
        let mut collected = String::new();
        for _ in 0..8 {
            match sse.read(&mut buf) {
                Ok(n) if n > 0 => {
                    collected.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if collected.contains("settings_updated") {
                        break;
                    }
                }
                _ => break,
            }
        }
        assert!(collected.contains("data:") && collected.contains("settings_updated"), "SSE got: {collected}");
        let _ = std::fs::remove_dir_all(&ws);
    }
}
