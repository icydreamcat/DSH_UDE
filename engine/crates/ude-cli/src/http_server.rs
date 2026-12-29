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
use crate::dispatcher::{Dispatcher, WorkerLaunchRequest, probe_harnesses};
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

fn spawn_engine_actor(workspace: PathBuf, port: u16) -> mpsc::Sender<EngineCmd> {
    let (tx, rx) = mpsc::channel::<EngineCmd>();
    std::thread::spawn(move || {
        let mut sessions: HashMap<String, EngineService> = HashMap::new();
        fn get_session<'a>(
            map: &'a mut HashMap<String, EngineService>,
            workspace: &PathBuf,
            port: u16,
            id: &str,
        ) -> &'a mut EngineService {
            map.entry(id.to_string()).or_insert_with(|| {
                let mut service = EngineService::with_workspace(workspace);
                service.set_design_mode("pro".to_string());
                service.set_plan_lock(false);
                service.set_control_plane_url(format!("http://127.0.0.1:{port}"));
                service
            })
        }
        while let Ok(cmd) = rx.recv() {
            match cmd {
                EngineCmd::Manifest { reply } => {
                    let svc = get_session(&mut sessions, &workspace, port, "default");
                    let _ = reply.send(ude_mcp::tool_manifest(svc));
                }
                EngineCmd::Rpc { session_id, message, reply } => {
                    let svc = get_session(&mut sessions, &workspace, port, &session_id);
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
    coord: Arc<Mutex<CoordState>>,
    dispatcher: Arc<Dispatcher>,
    event_bus: Arc<EventBus>,
    recorder: Mutex<ude_service::recorder::RecorderService>,
    font_job: Arc<Mutex<Value>>,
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
        let coord_raw = CoordState::init(&workspace, Arc::clone(&event_bus), admin_token)?;
        let studio_token = coord_raw.studio_token().to_string();
        let coord = Arc::new(Mutex::new(coord_raw));
        let dispatcher = Dispatcher::new(workspace.clone(), Arc::clone(&event_bus), Arc::clone(&coord));
        let engine_tx = spawn_engine_actor(workspace.clone(), port);
        Ok(Self {
            engine_tx,
            active_sessions: Mutex::new(Vec::new()),
            settings: Mutex::new(settings),
            coord,
            dispatcher,
            event_bus,
            recorder: Mutex::new(ude_service::recorder::RecorderService::new()),
            font_job: Arc::new(Mutex::new(json!({
                "status": "idle",
                "startedAt": 0,
                "finishedAt": 0,
                "error": ""
            }))),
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

    fn maybe_wake_pm(&self, trigger: Value) {
        let settings = self.settings_json();
        let auto_wake = settings
            .pointer("/concurrency/autoWakePm")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let pm_enabled = settings
            .pointer("/agentProfiles/pm/enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        if !pm_enabled {
            return;
        }
        let harness = settings
            .pointer("/agentProfiles/pm/harness")
            .and_then(Value::as_str)
            .or_else(|| settings.pointer("/roleRoutes/pm").and_then(Value::as_str))
            .unwrap_or("host")
            .to_string();
        let model = settings
            .pointer("/agentProfiles/pm/model")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let preset = settings
            .pointer("/agentProfiles/pm/preset")
            .and_then(Value::as_str)
            .unwrap_or("ude-pm")
            .to_string();
        let extra_args = settings
            .pointer("/agentProfiles/pm/extraArgs")
            .cloned()
            .unwrap_or_else(|| json!([]));

        self.event_bus.publish("pm_wakeup_needed", trigger.clone());
        if !auto_wake || harness == "host" {
            return;
        }
        if self.dispatcher.has_active_job_for_agent("pm") {
            self.event_bus.publish("pm_wakeup_coalesced", trigger);
            return;
        }
        let pm_tok = {
            let mut coord = self.coord.lock().unwrap_or_else(|e| e.into_inner());
            match coord.ensure_agent_token("pm", "pm", "global") {
                Ok(t) => t,
                Err(_) => return,
            }
        };
        let run_id = trigger.get("run_id").and_then(Value::as_str).unwrap_or("");
        let reason = trigger.get("reason").and_then(Value::as_str).unwrap_or("event");
        let control_plane_url = format!("http://127.0.0.1:{}", self.port);
        let wakeup_prompt = format!(
            "control_plane_url={control_plane_url} agent_id=pm role=pm scope_id=global token={pm_tok} run_id={run_id} reason={reason}. \
Call coord_inbox (or GET {control_plane_url}/api/coord/inbox with X-Agent-Token) to inspect pending wave_completed / consult_opened / gate_approved items, \
decide the next action, and dispatch the next wave via agent_dispatch / agent_dispatch_batch or finish."
        );
        let wakeup = json!({
            "control_plane_url": control_plane_url,
            "agent_id": "pm",
            "role": "pm",
            "scope_id": "global",
            "token": pm_tok,
            "harness": harness,
            "model": model,
            "preset": preset,
            "extraArgs": extra_args,
            "dispatch_id": format!("pm_wake_{reason}"),
            "wakeup_prompt": wakeup_prompt,
        });
        let req = WorkerLaunchRequest::from_wakeup(&wakeup, &settings, run_id);
        let _ = self.dispatcher.enqueue(req);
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

    fn fonts_status_json(&self) -> Value {
        let dir = self.workspace.join("cache").join("fonts");
        let inv = std::fs::read(dir.join("inventory.json"))
            .ok()
            .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok());
        let pipe = std::fs::read(dir.join("pipeline.json"))
            .ok()
            .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok());
        let job = self.font_job.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let family_count = inv.as_ref().and_then(|v| v.get("families")).and_then(Value::as_u64).unwrap_or(0);
        let page_count = inv.as_ref().and_then(|v| v.get("pages")).and_then(Value::as_u64).unwrap_or(0);
        let phase = pipe.as_ref().and_then(|v| v.get("phase")).and_then(Value::as_str).unwrap_or("missing");
        let reviewed = pipe.as_ref().and_then(|v| v.get("reviewed")).and_then(Value::as_u64).unwrap_or(0);
        let total = pipe.as_ref().and_then(|v| v.get("total")).and_then(Value::as_u64).unwrap_or(family_count);
        let failure = pipe.as_ref().and_then(|v| v.get("failure")).cloned().unwrap_or(Value::Null);
        json!({
            "ok": true,
            "job": job,
            "directory": dir.display().to_string(),
            "familyCount": family_count,
            "pageCount": page_count,
            "phase": phase,
            "reviewed": reviewed,
            "total": total,
            "failure": failure,
        })
    }

    fn start_fonts_build(&self) -> Value {
        let should_spawn = {
            let mut job = self.font_job.lock().unwrap_or_else(|e| e.into_inner());
            if job.get("status").and_then(Value::as_str) == Some("running") {
                false
            } else {
                *job = json!({
                    "status": "running",
                    "startedAt": now_ms(),
                    "finishedAt": 0,
                    "error": ""
                });
                true
            }
        };
        if should_spawn {
            let out_dir = self.workspace.join("cache").join("fonts");
            let job_arc = Arc::clone(&self.font_job);
            let bus = Arc::clone(&self.event_bus);
            std::thread::spawn(move || {
                let res = ude_service::font_catalog::build(
                    ude_service::font_catalog::FontCatalogOptions { output: out_dir, limit: None },
                );
                let finished = now_ms();
                let mut job = job_arc.lock().unwrap_or_else(|e| e.into_inner());
                let started = job.get("startedAt").and_then(Value::as_u64).unwrap_or(0);
                match res {
                    Ok(build) => {
                        *job = json!({
                            "status": "done",
                            "startedAt": started,
                            "finishedAt": finished,
                            "error": ""
                        });
                        bus.publish("fonts_updated", json!({
                            "status": "done",
                            "familyCount": build.families,
                            "pageCount": build.pages,
                        }));
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        *job = json!({
                            "status": "failed",
                            "startedAt": started,
                            "finishedAt": finished,
                            "error": msg,
                        });
                        bus.publish("fonts_updated", json!({
                            "status": "failed",
                            "error": msg,
                        }));
                    }
                }
            });
        }
        self.fonts_status_json()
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

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn forbidden(msg: &str) -> (u16, Value) {
    (403, json!({ "ok": false, "error": "ERR_FORBIDDEN", "message": msg }))
}

fn require_pm_or_studio(cp: &ControlPlane, studio_tok: &str, agent_tok: &str) -> Result<(), (u16, Value)> {
    let coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
    if coord.is_studio_or_admin(studio_tok, agent_tok)
        || coord.authenticate(agent_tok).is_some_and(|a| a.role == "pm")
    {
        Ok(())
    } else {
        Err(forbidden("admin X-Agent-Token, pm X-Agent-Token, or X-Studio-Token required"))
    }
}

fn require_studio_or_admin(cp: &ControlPlane, studio_tok: &str, agent_tok: &str) -> Result<(), (u16, Value)> {
    if cp.coord.lock().unwrap_or_else(|e| e.into_inner()).is_studio_or_admin(studio_tok, agent_tok) {
        Ok(())
    } else {
        Err(forbidden("admin X-Agent-Token or X-Studio-Token required"))
    }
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
                "mode": "pro",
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
        ("GET", "/api/recording/sources") => {
            let mut rec = cp.recorder.lock().unwrap_or_else(|e| e.into_inner());
            (200, crate::recorder_server::handle_recorder_request(&mut rec, &cp.workspace, "GET", "/sources", &[]))
        }
        ("GET", "/api/recording/status") => {
            let mut rec = cp.recorder.lock().unwrap_or_else(|e| e.into_inner());
            (200, crate::recorder_server::handle_recorder_request(&mut rec, &cp.workspace, "GET", "/status", &[]))
        }
        ("POST", "/api/recording/start") => {
            if let Err(e) = require_studio_or_admin(cp, studio_tok, agent_tok) { return e; }
            let mut rec = cp.recorder.lock().unwrap_or_else(|e| e.into_inner());
            (200, crate::recorder_server::handle_recorder_request(&mut rec, &cp.workspace, "POST", "/start", &req.body))
        }
        ("POST", "/api/recording/stop") => {
            if let Err(e) = require_studio_or_admin(cp, studio_tok, agent_tok) { return e; }
            let mut rec = cp.recorder.lock().unwrap_or_else(|e| e.into_inner());
            (200, crate::recorder_server::handle_recorder_request(&mut rec, &cp.workspace, "POST", "/stop", &[]))
        }
        ("GET", "/api/fonts/status") => (200, cp.fonts_status_json()),
        ("POST", "/api/fonts/build") => {
            if let Err(e) = require_studio_or_admin(cp, studio_tok, agent_tok) { return e; }
            (200, cp.start_fonts_build())
        }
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
            let body = match parse_json_body(&req.body) { Ok(v) => v, Err(e) => return e };
            if let Err(e) = require_studio_or_admin(cp, studio_tok, agent_tok) { return e; }
            let mut coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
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
            let settings_snap = cp.settings_json();
            let doctor_snap = cp.doctor_json();
            let mut overview = {
                let coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
                if !coord.is_studio_or_admin(studio_tok, agent_tok) {
                    return forbidden("valid X-Studio-Token or admin X-Agent-Token required");
                }
                coord.studio_overview(settings_snap.clone(), doctor_snap)
            };
            let dispatcher_info = json!({
                "harnesses": probe_harnesses(&settings_snap),
                "jobs": cp.dispatcher.list_jobs(),
                "concurrency": settings_snap.get("concurrency").cloned().unwrap_or_else(|| json!({})),
            });
            if let Some(obj) = overview.as_object_mut() {
                obj.insert("dispatcher".to_string(), dispatcher_info);
            }
            (200, overview)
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
        ("POST", "/api/studio/project/start") | ("POST", "/api/studio/project/reply") => {
            let body = match parse_json_body(&req.body) { Ok(v) => v, Err(e) => return e };
            if let Err(e) = require_studio_or_admin(cp, studio_tok, agent_tok) { return e; }
            if path == "/api/studio/project/start" {
                handle_studio_project_start(cp, &body)
            } else {
                handle_studio_project_reply(cp, &body)
            }
        }
        ("POST", "/api/coord/dispatch") => {
            let body = match parse_json_body(&req.body) {
                Ok(v) => v,
                Err(e) => return e,
            };
            let settings_snapshot = cp.settings_json();
            let (st, mut resp) = {
                let mut coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
                let authorized = coord.is_studio_or_admin(studio_tok, agent_tok)
                    || coord.authenticate(agent_tok).is_some_and(|a| a.role == "pm");
                if !authorized {
                    return forbidden("admin X-Agent-Token, pm X-Agent-Token, or X-Studio-Token required");
                }
                crate::dispatch::handle_dispatch(&cp.workspace, cp.port, &settings_snapshot, &mut coord, &body)
            };
            if st == 200
                && resp.get("confirmed").and_then(Value::as_bool) == Some(true)
                && crate::dispatch::should_auto_spawn(&body, &settings_snapshot)
            {
                let run_id = body.get("run_id").and_then(Value::as_str).unwrap_or("");
                attach_worker_job(cp, &mut resp, &settings_snapshot, run_id);
            }
            (st, resp)
        }
        ("POST", "/api/coord/dispatch/batch") => {
            let body = match parse_json_body(&req.body) { Ok(v) => v, Err(e) => return e };
            if let Err(e) = require_pm_or_studio(cp, studio_tok, agent_tok) { return e; }
            let settings_snapshot = cp.settings_json();
            let (st, resp) = crate::dispatch::handle_dispatch_batch(
                &cp.workspace, cp.port, &settings_snapshot, &cp.coord, &cp.dispatcher, &body,
            );
            if st == 200 && body.get("confirm").and_then(Value::as_bool) == Some(true) {
                if let Some(run_id) = body.get("run_id").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                    let wave = body.get("wave").and_then(Value::as_u64).unwrap_or(1);
                    let agent_ids: Vec<String> = resp
                        .get("results")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter(|r| r.get("confirmed").and_then(Value::as_bool) == Some(true))
                                .filter_map(|r| r.pointer("/target/agent_id").and_then(Value::as_str))
                                .map(str::to_string)
                                .collect()
                        })
                        .unwrap_or_default();
                    if !agent_ids.is_empty() {
                        cp.coord.lock().unwrap_or_else(|e| e.into_inner()).record_wave_dispatch(run_id, wave, &agent_ids);
                    }
                }
            }
            (st, resp)
        }
        ("GET", "/api/dispatcher/harnesses") => {
            let settings_snapshot = cp.settings_json();
            (200, json!({ "ok": true, "harnesses": probe_harnesses(&settings_snapshot) }))
        }
        ("GET", "/api/dispatcher/jobs") => {
            if let Err(e) = require_studio_or_admin(cp, studio_tok, agent_tok) { return e; }
            (200, json!({ "ok": true, "jobs": cp.dispatcher.list_jobs() }))
        }
        ("GET", p) if p.starts_with("/api/dispatcher/jobs/") => {
            if let Err(e) = require_studio_or_admin(cp, studio_tok, agent_tok) { return e; }
            let job_id = &p["/api/dispatcher/jobs/".len()..];
            match cp.dispatcher.job_detail(job_id) {
                Some(job) => (200, json!({ "ok": true, "job": job })),
                None => (404, json!({ "ok": false, "error": "ERR_JOB_NOT_FOUND", "message": format!("job {job_id:?} not found") })),
            }
        }
        ("POST", "/api/dispatcher/launch") => {
            let body = match parse_json_body(&req.body) { Ok(v) => v, Err(e) => return e };
            if let Err(e) = require_pm_or_studio(cp, studio_tok, agent_tok) { return e; }
            let settings_snapshot = cp.settings_json();
            let wakeup = body.get("wakeup").unwrap_or(&body);
            let run_id = body.get("run_id").and_then(Value::as_str).unwrap_or("");
            let job = cp.dispatcher.enqueue(WorkerLaunchRequest::from_wakeup(wakeup, &settings_snapshot, run_id));
            (200, json!({ "ok": true, "job": job }))
        }
        ("POST", p) if p.starts_with("/api/dispatcher/jobs/") && p.ends_with("/kill") => {
            if let Err(e) = require_studio_or_admin(cp, studio_tok, agent_tok) { return e; }
            let job_id = &p["/api/dispatcher/jobs/".len()..p.len() - "/kill".len()];
            cp.dispatcher.kill_job(job_id)
        }
        ("POST", "/api/coord/query") => handle_coord_query(cp, agent_tok, &req.body),
        ("POST", p) if p.starts_with("/api/coord/runs/") && p.ends_with("/action") => {
            let run_id = &p["/api/coord/runs/".len()..p.len() - "/action".len()];
            let body = match parse_json_body(&req.body) { Ok(v) => v, Err(e) => return e };
            if let Err(e) = require_studio_or_admin(cp, studio_tok, agent_tok) { return e; }
            let (st, resp) = cp.coord.lock().unwrap_or_else(|e| e.into_inner()).handle_post_run_action(run_id, &body);
            if st == 200 && body.get("action").and_then(Value::as_str) == Some("approve_gate") {
                cp.maybe_wake_pm(json!({
                    "reason": "gate_approved",
                    "run_id": run_id,
                    "gate": resp.pointer("/control/gate").cloned().unwrap_or(Value::Null),
                }));
            }
            (st, resp)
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
            let supervision_mode = if path == "/api/coord/receipt" {
                cp.settings_json()
                    .get("supervisionMode")
                    .and_then(Value::as_str)
                    .unwrap_or("auto")
                    .to_string()
            } else {
                String::new()
            };
            let (st, resp, wake_trigger) = {
                let mut coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
                let Some(agent) = coord.authenticate(agent_tok) else {
                    return forbidden("valid X-Agent-Token required");
                };
                match path {
                    "/api/coord/handoff" => {
                        let (s, r) = coord.handle_post_handoff(&agent, &body);
                        (s, r, None)
                    }
                    "/api/coord/receipt" => {
                        let (s, r) = coord.handle_post_receipt(&agent, &body);
                        let trigger = if s == 200 {
                            let status = r.get("status").and_then(Value::as_str).unwrap_or("");
                            let rid = r.get("receipt_id").and_then(Value::as_str).unwrap_or("");
                            let tid = r.get("thread_id").and_then(Value::as_str);
                            coord.on_worker_receipt(
                                &agent.agent_id,
                                &agent.role,
                                status,
                                rid,
                                tid,
                                &supervision_mode,
                            )
                        } else {
                            None
                        };
                        (s, r, trigger)
                    }
                    "/api/coord/consult/open" => {
                        let (s, r) = coord.handle_post_consult_open(&agent, &body);
                        (s, r, None)
                    }
                    "/api/coord/consult/route" => {
                        let (s, r) = coord.handle_post_consult_route(&agent, &body);
                        (s, r, None)
                    }
                    "/api/coord/consult/reply" => {
                        let (s, r) = coord.handle_post_consult_reply(&agent, &body);
                        (s, r, None)
                    }
                    "/api/coord/consult/resolve" => {
                        let (s, r) = coord.handle_post_consult_resolve(&agent, &body);
                        (s, r, None)
                    }
                    _ => (404, json!({ "error": "not found" }), None),
                }
            };
            if let Some(trigger) = wake_trigger {
                cp.maybe_wake_pm(trigger);
            }
            (st, resp)
        }
        _ => (404, json!({ "error": "not found" })),
    }
}

fn enqueue_from_dispatch_resp(
    cp: &ControlPlane,
    resp: &Value,
    settings_snapshot: &Value,
    run_id: &str,
) -> Option<Value> {
    let wakeup = resp.get("wakeup")?;
    Some(cp.dispatcher.enqueue(WorkerLaunchRequest::from_wakeup(wakeup, settings_snapshot, run_id)))
}

fn attach_worker_job(cp: &ControlPlane, resp: &mut Value, settings_snapshot: &Value, run_id: &str) {
    if let Some(job) = enqueue_from_dispatch_resp(cp, resp, settings_snapshot, run_id)
        && let Some(obj) = resp.as_object_mut()
    {
        obj.insert("worker_job".to_string(), job);
    }
}

fn invalid_args(msg: &str) -> (u16, Value) {
    (400, json!({ "ok": false, "error": "ERR_INVALID_ARGS", "message": msg }))
}

fn non_empty_str<'a>(obj: &'a Value, key: &str) -> Option<&'a str> {
    obj.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn handle_studio_project_start(cp: &ControlPlane, body: &Value) -> (u16, Value) {
    let Some(brief) = non_empty_str(body, "brief") else { return invalid_args("brief is required"); };
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let run_id = non_empty_str(body, "project_id")
        .map(str::to_string)
        .unwrap_or_else(|| format!("proj_{ms}"));
    let canvas = body.get("canvas").cloned().unwrap_or(Value::Null);
    let specialty = non_empty_str(body, "specialty").map(str::to_string);
    let spawn = body.get("spawn").and_then(Value::as_bool).unwrap_or(true);

    let mut roles: Vec<String> = body
        .get("start_roles")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if roles.is_empty() {
        roles.push("lead".to_string());
    }
    if specialty.is_some() && !roles.iter().any(|r| r == "specialist") {
        roles.push("specialist".to_string());
    }

    let settings_snapshot = cp.settings_json();
    let mut dispatches = Vec::new();
    let mut worker_jobs = Vec::new();
    {
        let mut coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
        coord.record_run_start(&run_id, "pro", brief, &canvas);
        for role in &roles {
            let mut disp_body = json!({
                "role": role,
                "run_id": run_id,
                "message": brief,
                "confirm": true,
                "spawn": spawn,
            });
            if let Some(ref spec) = specialty {
                if role == "specialist" {
                    disp_body["specialty"] = Value::String(spec.clone());
                }
            }
            let (st, resp) = crate::dispatch::handle_dispatch(
                &cp.workspace, cp.port, &settings_snapshot, &mut coord, &disp_body,
            );
            if st != 200 {
                return (st, resp);
            }
            if spawn {
                if let Some(job) = enqueue_from_dispatch_resp(cp, &resp, &settings_snapshot, &run_id) {
                    worker_jobs.push(job);
                }
            }
            dispatches.push(resp);
        }
        let dispatched_agents: Vec<String> = dispatches
            .iter()
            .filter_map(|d| d.pointer("/target/agent_id").and_then(Value::as_str))
            .map(str::to_string)
            .collect();
        if !dispatched_agents.is_empty() {
            coord.record_wave_dispatch(&run_id, 1, &dispatched_agents);
        }
    }
    (200, json!({
        "ok": true,
        "run_id": run_id,
        "dispatches": dispatches,
        "worker_jobs": worker_jobs,
    }))
}

fn handle_studio_project_reply(cp: &ControlPlane, body: &Value) -> (u16, Value) {
    let Some(message) = non_empty_str(body, "message") else { return invalid_args("message is required"); };
    if let Some(thread_id) = non_empty_str(body, "thread_id") {
        let mut coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
        return coord.studio_resolve_consult(&json!({
            "thread_id": thread_id,
            "decision": message,
        }));
    }
    let Some(to) = non_empty_str(body, "to") else { return invalid_args("thread_id or to is required"); };
    let spawn = body.get("spawn").and_then(Value::as_bool).unwrap_or(false);
    let settings_snapshot = cp.settings_json();
    let (st, mut resp) = {
        let mut coord = cp.coord.lock().unwrap_or_else(|e| e.into_inner());
        let (role, scope_id) = coord
            .agent_info(to)
            .map(|a| (a.role, a.scope_id))
            .unwrap_or_else(|| ("lead".to_string(), "global".to_string()));
        let disp_body = json!({
            "role": role,
            "agent_id": to,
            "scope_id": scope_id,
            "message": message,
            "confirm": true,
            "spawn": spawn,
        });
        crate::dispatch::handle_dispatch(
            &cp.workspace, cp.port, &settings_snapshot, &mut coord, &disp_body,
        )
    };
    if st == 200 && spawn {
        attach_worker_job(cp, &mut resp, &settings_snapshot, "");
    }
    (st, resp)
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
        assert_eq!(health["mode"], "pro");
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
        assert_eq!(initial["designMode"], "pro");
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

    fn rpc_tool(port: u16, name: &str, arguments: Value) -> (bool, Value) {
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": name,
                "arguments": arguments,
            }
        });
        let (st, resp) = req_json(port, "POST", "/rpc", &[], &req.to_string());
        assert_eq!(st, 200, "rpc {name} http status");
        let is_err = resp["result"]["isError"].as_bool().unwrap_or(false);
        let text = resp["result"]["content"][0]["text"].as_str().unwrap_or("{}");
        let parsed: Value = serde_json::from_str(text).unwrap_or_else(|_| json!({ "raw": text }));
        (is_err, parsed)
    }

    #[test]
    fn agent_dispatch_and_coord_mcp_tools_end_to_end() {
        let (port, ws) = start_server("dispatch");
        let secret_brief = "SECRET_PM_BRIEF_XYZ_98765_DO_NOT_LEAK_INTO_WAKEUP";

        // 1. Preview mode (confirm: false)
        let (is_err, preview) = rpc_tool(
            port,
            "agent_dispatch",
            json!({
                "role": "design-lead",
                "scope_id": "hero",
                "message": secret_brief,
                "confirm": false,
            }),
        );
        assert!(!is_err, "preview failed: {preview}");
        assert_eq!(preview["ok"], true);
        assert_eq!(preview["mode"], "preview");
        assert_eq!(preview["confirmed"], false);
        assert_eq!(preview["role_doc"]["canonical_role"], "design-lead");
        assert!(preview["skills"].is_object());
        assert!(!ws.join("cache").join("dispatches").exists(), "preview must not write dispatches");

        // 2. Confirmed dispatch mode (confirm: true)
        let (is_err, dispatched) = rpc_tool(
            port,
            "agent_dispatch",
            json!({
                "role": "design-lead",
                "agent_id": "lead-hero",
                "scope_id": "hero",
                "message": secret_brief,
                "confirm": true,
            }),
        );
        assert!(!is_err, "dispatch failed: {dispatched}");
        assert_eq!(dispatched["ok"], true);
        assert_eq!(dispatched["mode"], "dispatched");
        assert_eq!(dispatched["confirmed"], true);
        let dispatch_id = dispatched["dispatch_id"].as_str().expect("dispatch_id").to_string();
        let target_tok = dispatched["wakeup"]["token"].as_str().expect("target token").to_string();
        let wakeup_prompt = dispatched["wakeup"]["wakeup_prompt"].as_str().expect("wakeup_prompt");

        // Zero-content wakeup assertion
        assert!(
            !wakeup_prompt.contains(secret_brief),
            "wakeup_prompt leaked PM brief: {wakeup_prompt}"
        );
        assert!(wakeup_prompt.contains(&dispatch_id));
        assert!(wakeup_prompt.contains(&target_tok));

        // Dispatch bundle persisted on disk
        let bundle_path = ws.join("cache").join("dispatches").join(format!("{dispatch_id}.json"));
        assert!(bundle_path.exists(), "missing dispatch bundle at {bundle_path:?}");

        // 3. coord_inbox as dispatched target agent
        let (is_err, inbox) = rpc_tool(
            port,
            "coord_inbox",
            json!({
                "token": target_tok,
            }),
        );
        assert!(!is_err, "coord_inbox failed: {inbox}");
        assert_eq!(inbox["ok"], true);
        let items = inbox["items"].as_array().expect("items");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["dispatch_id"], dispatch_id);
        assert_eq!(items[0]["letter"], secret_brief);

        // 4. coord_receipt (done_my_part)
        let (is_err, rcpt) = rpc_tool(
            port,
            "coord_receipt",
            json!({
                "token": target_tok,
                "status": "done_my_part",
                "summary": "Hero architecture complete",
                "artifact_ref": "artifact://hero-arch-v1",
            }),
        );
        assert!(!is_err, "coord_receipt failed: {rcpt}");
        assert_eq!(rcpt["ok"], true);
        assert_eq!(rcpt["status"], "done_my_part");

        // 5. coord_consult (open -> reply -> resolve)
        let (is_err, opened) = rpc_tool(
            port,
            "coord_consult",
            json!({
                "token": target_tok,
                "action": "open",
                "project_rev": 1,
                "draft_ref": "draft://hero-1",
                "question": {
                    "text": "Should hero use warm tint?",
                    "target_hint": "hero.bg",
                    "conflict_ref": "brief://tint"
                },
            }),
        );
        assert!(!is_err, "coord_consult open failed: {opened}");
        assert_eq!(opened["ok"], true);
        let tid = opened["thread_id"].as_str().expect("thread_id").to_string();

        let (is_err, replied) = rpc_tool(
            port,
            "coord_consult",
            json!({
                "token": target_tok,
                "action": "reply",
                "thread_id": tid,
                "reply_action": "say",
                "text": "Warm tint fits sunset theme",
                "evidence": "derived",
            }),
        );
        assert!(!is_err, "coord_consult reply failed: {replied}");
        assert_eq!(replied["ok"], true);

        let (is_err, resolved) = rpc_tool(
            port,
            "coord_consult",
            json!({
                "token": target_tok,
                "action": "resolve",
                "thread_id": tid,
                "decision": "use warm tint",
            }),
        );
        assert!(!is_err, "coord_consult resolve failed: {resolved}");
        assert_eq!(resolved["ok"], true);

        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn coord_state_persists_across_restart() {
        let ws = std::env::temp_dir().join(format!("ude-coord-persist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ws);
        let bus1 = Arc::new(EventBus::new());
        let (pm_tok, worker_tok, tid) = {
            let mut st = CoordState::init(&ws, bus1, Some("adm-one".to_string())).expect("init1");
            let pm = st.register_agent("pm1", "pm", "proj", None).expect("reg pm");
            let w = st.register_agent("ex1", "executor", "blk1", None).expect("reg ex");
            let pm_info = st.authenticate(&pm).expect("auth pm");
            let w_info = st.authenticate(&w).expect("auth w");
            let ho = json!({
                "to": "ex1",
                "handoff": {
                    "schema": "waterlife-handoff/v1",
                    "letter": "persist me",
                    "card": { "project_rev": 1, "scope_id": "blk1", "artifact_refs": [], "claims": [], "hard_bounds": [] }
                }
            });
            assert_eq!(st.handle_post_handoff(&pm_info, &ho).0, 200);
            let (code, opened) = st.handle_post_consult_open(&w_info, &json!({
                "question": { "text": "persist consult?", "target_hint": "pm1", "conflict_ref": "c1" }
            }));
            assert_eq!(code, 200);
            (pm, w, opened["thread_id"].as_str().unwrap().to_string())
        };
        assert!(ws.join("cache").join("coord-state.json").is_file());

        let bus2 = Arc::new(EventBus::new());
        let mut st2 = CoordState::init(&ws, bus2, Some("adm-two".to_string())).expect("init2");
        assert!(st2.is_admin_token("adm-two"));
        assert!(!st2.is_admin_token("adm-one"));
        assert!(st2.authenticate(&pm_tok).is_some(), "pm token lost across restart");
        assert!(st2.authenticate(&worker_tok).is_some(), "worker token lost across restart");

        let (code, inbox) = st2.handle_get_inbox(&worker_tok, None);
        assert_eq!(code, 200);
        assert_eq!(inbox["items"].as_array().unwrap().len(), 1);
        assert_eq!(inbox["items"][0]["letter"], "persist me");

        let (code, state_json) = st2.handle_get_state("adm-two");
        assert_eq!(code, 200);
        assert!(state_json["consult_threads"].get(&tid).is_some(), "consult thread lost");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn settings_agent_profiles_concurrency_and_sync() {
        let (port, ws) = start_server("profiles");
        let (st, initial) = req_json(port, "GET", "/api/settings", &[], "");
        assert_eq!(st, 200);
        assert_eq!(initial["concurrency"]["maxParallelWorkers"], 3);
        assert_eq!(initial["agentProfiles"]["pm"]["harness"], "host");
        assert_eq!(initial["agentProfiles"]["lead"]["preset"], "ude-lead");
        assert_eq!(initial["agentProfiles"]["specialistCopy"]["preset"], "ude-specialist");

        assert_eq!(req_json(port, "PATCH", "/api/settings", &[], r#"{"concurrency":{"maxParallelWorkers":99}}"#).0, 400);
        assert_eq!(req_json(port, "PATCH", "/api/settings", &[], r#"{"concurrency":{"defaultTimeoutSec":5}}"#).0, 400);
        assert_eq!(req_json(port, "PATCH", "/api/settings", &[], r#"{"agentProfiles":{"lead":{"harness":"bogus"}}}"#).0, 400);

        let (st, p1) = req_json(
            port, "PATCH", "/api/settings", &[],
            r#"{"concurrency":{"maxParallelWorkers":2,"defaultTimeoutSec":60,"autoSpawnOnDispatch":true},"agentProfiles":{"lead":{"harness":"codex","model":"o4-mini"}}}"#,
        );
        assert_eq!(st, 200);
        assert_eq!(p1["roleRoutes"]["lead"], "codex");
        assert_eq!(p1["agentProfiles"]["lead"]["harness"], "codex");
        assert_eq!(p1["agentProfiles"]["lead"]["model"], "o4-mini");
        assert_eq!(p1["agentProfiles"]["lead"]["preset"], "ude-lead");
        assert_eq!(p1["concurrency"]["maxParallelWorkers"], 2);
        assert_eq!(p1["concurrency"]["autoSpawnOnDispatch"], true);

        let (st, p2) = req_json(port, "PATCH", "/api/settings", &[], r#"{"roleRoutes":{"reviewer":"claude"}}"#);
        assert_eq!(st, 200);
        assert_eq!(p2["agentProfiles"]["reviewer"]["harness"], "claude");
        assert_eq!(p2["agentProfiles"]["reviewer"]["preset"], "ude-reviewer");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn dispatcher_harnesses_host_custom_concurrent_and_batch_rpc() {
        let (port, ws) = start_server("dispatcher");
        let admin = read_admin_token(&ws);
        let admin_h = [("X-Agent-Token", admin.as_str())];

        let (st, harnesses) = req_json(port, "GET", "/api/dispatcher/harnesses", &[], "");
        assert_eq!(st, 200);
        assert_eq!(harnesses["harnesses"]["host"]["ready"], true);

        // Configure custom harness via PowerShell on Windows or sh on Unix
        #[cfg(windows)]
        let (custom_cmd, custom_args) = (
            "powershell".to_string(),
            json!([
                "-NoProfile",
                "-Command",
                "$b='{\"schema\":\"waterlife-receipt/v1\",\"status\":\"done_my_part\",\"summary\":\"ok\",\"artifact_ref\":\"art://worker\"}'; Start-Sleep -Milliseconds 120; Write-Output ('W_OK ' + $env:UDE_AGENT_ID); Invoke-RestMethod -Method Post -Uri ($env:UDE_CONTROL_PLANE_URL + '/api/coord/receipt') -Headers @{'X-Agent-Token'=$env:UDE_AGENT_TOKEN} -ContentType 'application/json' -Body $b | Out-Null"
            ]),
        );
        #[cfg(not(windows))]
        let (custom_cmd, custom_args) = (
            "sh".to_string(),
            json!([
                "-c",
                "sleep 0.12; echo \"W_OK $UDE_AGENT_ID\"; curl -sS -X POST \"$UDE_CONTROL_PLANE_URL/api/coord/receipt\" -H \"X-Agent-Token: $UDE_AGENT_TOKEN\" -H 'Content-Type: application/json' -d '{\"schema\":\"waterlife-receipt/v1\",\"status\":\"done_my_part\",\"summary\":\"ok\",\"artifact_ref\":\"art://worker\"}'"
            ]),
        );

        let patch = json!({
            "concurrency": { "maxParallelWorkers": 2, "defaultTimeoutSec": 60 },
            "harnessBinaries": {
                "custom": { "cmd": custom_cmd, "argsTemplate": custom_args }
            }
        });
        assert_eq!(req_json(port, "PATCH", "/api/settings", &[], &patch.to_string()).0, 200);

        // Host job marks awaiting_host_wakeup immediately
        let (st, host_disp) = req_json(
            port, "POST", "/api/coord/dispatch", &admin_h,
            &json!({
                "role": "design-lead",
                "agent_id": "lead-host",
                "scope_id": "global",
                "harness": "host",
                "message": "host task",
                "confirm": true,
                "spawn": true
            }).to_string(),
        );
        assert_eq!(st, 200);
        assert_eq!(host_disp["worker_job"]["status"], "awaiting_host_wakeup");

        // Dispatch 3 concurrent custom jobs via MCP agent_dispatch_batch over /rpc
        let (is_err, batch) = rpc_tool(
            port,
            "agent_dispatch_batch",
            json!({
                "run_id": "run-1",
                "wave": 1,
                "confirm": true,
                "spawn": true,
                "items": [
                    { "role": "block-executor", "agent_id": "w1", "scope_id": "b1", "harness": "custom", "message": "task 1" },
                    { "role": "block-executor", "agent_id": "w2", "scope_id": "b2", "harness": "custom", "message": "task 2" },
                    { "role": "block-executor", "agent_id": "w3", "scope_id": "b3", "harness": "custom", "message": "task 3" }
                ]
            }),
        );
        assert!(!is_err, "batch failed: {batch}");
        assert_eq!(batch["ok"], true);
        assert_eq!(batch["spawned"], 3);
        let first_job_id = batch["jobs"][0]["job_id"].as_str().unwrap().to_string();
        let worker_tok_1 = batch["results"][0]["wakeup"]["token"].as_str().unwrap().to_string();

        // Wait for all 3 custom jobs to finish
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        loop {
            let (st, jobs_resp) = req_json(port, "GET", "/api/dispatcher/jobs", &admin_h, "");
            assert_eq!(st, 200);
            let done_count = jobs_resp["jobs"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|j| j["harness"] == "custom" && j["status"] == "finished")
                .count();
            if done_count == 3 {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "jobs did not finish in time: {jobs_resp}");
            std::thread::sleep(Duration::from_millis(100));
        }

        // Verify log_tail and redaction
        let (st, detail) = req_json(port, "GET", &format!("/api/dispatcher/jobs/{first_job_id}"), &admin_h, "");
        assert_eq!(st, 200);
        assert!(detail["job"]["log_tail"].as_str().unwrap_or("").contains("W_OK"), "detail: {detail}");
        let (st, ov_body) = req_hdrs(port, "GET", "/api/studio/overview", &admin_h, "");
        assert_eq!(st, 200);
        assert!(!ov_body.contains(&worker_tok_1));
        assert!(!ov_body.contains(&admin));
        assert!(ov_body.contains("\"dispatcher\""));

        // Verify all 3 workers posted receipts using only their scoped UDE_AGENT_TOKEN
        let (st, state_resp) = req_json(port, "GET", "/api/coord/state", &admin_h, "");
        assert_eq!(st, 200);
        assert_eq!(state_resp["receipts"].as_array().unwrap().len(), 3);

        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn settings_migrates_legacy_modes_and_rejects_them_on_patch() {
        let ws = std::env::temp_dir().join(format!("ude-settings-mig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(ws.join("cache")).expect("cache dir");

        for (legacy, expected) in [("rules", "simple"), ("tool", "pro")] {
            std::fs::write(
                ws.join("cache/ude-settings.json"),
                json!({ "designMode": legacy }).to_string(),
            )
            .expect("seed legacy");
            let store = SettingsStore::load_or_init(&ws, 0).expect("load_or_init");
            assert_eq!(store.get()["designMode"], expected, "expected {legacy} -> {expected}");
            let disk: Value = serde_json::from_slice(
                &std::fs::read(ws.join("cache/ude-settings.json")).expect("disk"),
            )
            .expect("json");
            assert_eq!(disk["designMode"], expected, "normalized value must be persisted");
        }
        let _ = std::fs::remove_dir_all(&ws);

        let (port, ws2) = start_server("reject-legacy");
        for legacy in ["rules", "tool"] {
            let (st, err) = req_json(
                port,
                "PATCH",
                "/api/settings",
                &[],
                &json!({ "designMode": legacy }).to_string(),
            );
            assert_eq!(st, 400, "PATCH designMode={legacy} must be 400");
            assert_eq!(err["error"], "ERR_INVALID_SETTINGS");
        }
        let _ = std::fs::remove_dir_all(&ws2);
    }

    #[test]
    fn studio_project_start_and_reply_endpoints() {
        let (port, ws) = start_server("studio-proj");
        let admin = read_admin_token(&ws);
        let admin_h = [("X-Agent-Token", admin.as_str())];

        // Configure host harness so zero external CLI dependency
        let patch = json!({
            "roleRoutes": { "lead": "host", "specialist": "host" }
        });
        assert_eq!(req_json(port, "PATCH", "/api/settings", &[], &patch.to_string()).0, 200);

        // Unauthorized rejected
        assert_eq!(
            req_json(port, "POST", "/api/studio/project/start", &[], r#"{"brief":"hi"}"#).0,
            403
        );
        // Empty brief rejected
        assert_eq!(
            req_json(port, "POST", "/api/studio/project/start", &admin_h, r#"{"brief":"   "}"#).0,
            400
        );

        // Start project with specialty (auto-adds specialist)
        let (st, started) = req_json(
            port,
            "POST",
            "/api/studio/project/start",
            &admin_h,
            &json!({
                "project_id": "demo-proj",
                "brief": "design a poster",
                "canvas": { "width": 1080, "height": 1920 },
                "specialty": "typography",
                "spawn": true
            })
            .to_string(),
        );
        assert_eq!(st, 200, "start failed: {started}");
        assert_eq!(started["ok"], true);
        assert_eq!(started["run_id"], "demo-proj");
        assert_eq!(started["dispatches"].as_array().unwrap().len(), 2);
        assert_eq!(started["worker_jobs"].as_array().unwrap().len(), 2);

        let lead_id = started["dispatches"][0]["wakeup"]["agent_id"]
            .as_str()
            .expect("lead id")
            .to_string();

        // Direct follow-up reply to lead
        let (st, followup) = req_json(
            port,
            "POST",
            "/api/studio/project/reply",
            &admin_h,
            &json!({ "to": lead_id, "message": "use warm palette", "spawn": false }).to_string(),
        );
        assert_eq!(st, 200, "direct reply failed: {followup}");
        assert_eq!(followup["confirmed"], true);

        // Open a consult thread and resolve via /api/studio/project/reply
        let lead_tok = started["dispatches"][0]["wakeup"]["token"]
            .as_str()
            .expect("lead tok");
        let (st, opened) = req_json(
            port,
            "POST",
            "/api/coord/consult/open",
            &[("X-Agent-Token", lead_tok)],
            &json!({ "question": { "text": "keep serif?", "target_hint": "pm", "conflict_ref": "c1" } }).to_string(),
        );
        assert_eq!(st, 200, "open consult failed: {opened}");
        let tid = opened["thread_id"].as_str().expect("thread_id");

        let (st, resolved) = req_json(
            port,
            "POST",
            "/api/studio/project/reply",
            &admin_h,
            &json!({ "thread_id": tid, "message": "yes keep serif" }).to_string(),
        );
        assert_eq!(st, 200, "consult reply failed: {resolved}");
        assert_eq!(resolved["ok"], true);

        // Missing thread_id and to -> 400
        assert_eq!(
            req_json(
                port,
                "POST",
                "/api/studio/project/reply",
                &admin_h,
                r#"{"message":"hi"}"#,
            )
            .0,
            400
        );

        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn canonical_11_agents_disabled_gate_and_model_probe() {
        let (port, ws) = start_server("canonical11");
        let admin = read_admin_token(&ws);
        let admin_h = [("X-Agent-Token", admin.as_str())];

        let (st, settings) = req_json(port, "GET", "/api/settings", &[], "");
        assert_eq!(st, 200);
        let profiles = settings["agentProfiles"].as_object().expect("agentProfiles object");
        assert_eq!(profiles.len(), 11, "expected 11 canonical agents, got {:?}", profiles.keys().collect::<Vec<_>>());
        let expected_enabled = [
            ("facet", false),
            ("pm", true),
            ("specialistCopy", true),
            ("specialistVideo", false),
            ("specialistAudio", false),
            ("specialistWeb", false),
            ("lead", true),
            ("blockDesigner", true),
            ("blockExecutor", true),
            ("reviewer", true),
            ("fontReview", false),
        ];
        for (key, want) in expected_enabled {
            assert_eq!(profiles[key]["enabled"], want, "agentProfiles.{key}.enabled");
        }

        // Disabled role preview succeeds with target.enabled == false
        let (st, preview) = req_json(
            port,
            "POST",
            "/api/coord/dispatch",
            &admin_h,
            &json!({ "role": "specialist-video", "message": "preview video", "confirm": false }).to_string(),
        );
        assert_eq!(st, 200, "preview failed: {preview}");
        assert_eq!(preview["target"]["enabled"], false);
        assert_eq!(preview["target"]["specialty"], "video");

        // Disabled role confirmed dispatch returns 400 ERR_ROLE_DISABLED
        for role in ["facet", "specialist-video"] {
            let (st, blocked) = req_json(
                port,
                "POST",
                "/api/coord/dispatch",
                &admin_h,
                &json!({ "role": role, "message": "blocked dispatch", "confirm": true }).to_string(),
            );
            assert_eq!(st, 400, "expected 400 for disabled role {role}: {blocked}");
            assert_eq!(blocked["error"], "ERR_ROLE_DISABLED");
        }

        // Enable specialistVideo via PATCH /api/settings and verify confirmed dispatch succeeds
        let (st, _) = req_json(
            port,
            "PATCH",
            "/api/settings",
            &[],
            &json!({ "agentProfiles": { "specialistVideo": { "enabled": true, "harness": "host" } } }).to_string(),
        );
        assert_eq!(st, 200);
        let (st, ok_disp) = req_json(
            port,
            "POST",
            "/api/coord/dispatch",
            &admin_h,
            &json!({ "role": "specialist-video", "message": "now enabled", "confirm": true }).to_string(),
        );
        assert_eq!(st, 200, "dispatch after enable failed: {ok_disp}");
        assert_eq!(ok_disp["confirmed"], true);
        assert_eq!(ok_disp["target"]["enabled"], true);

        // Model probe metadata present on every harness
        let (st, probe) = req_json(port, "GET", "/api/dispatcher/harnesses", &[], "");
        assert_eq!(st, 200);
        let harnesses = probe["harnesses"].as_object().expect("harnesses object");
        for (name, info) in harnesses {
            assert!(info["models"].is_array(), "{name}.models must be an array");
            assert!(info["modelsSource"].is_string(), "{name}.modelsSource must be a string");
        }

        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn settings_general_recording_and_fonts_parity() {
        let (port, ws) = start_server("parity");

        // General fields + assetRoots + AI providers persist on PATCH /api/settings
        let (st, updated) = req_json(
            port,
            "PATCH",
            "/api/settings",
            &[],
            &json!({
                "workspace": "work",
                "output": "out",
                "cache": "tmp-cache",
                "ffmpeg": "ffmpeg",
                "vulkanDll": "vulkan-1.dll",
                "assetRoots": ["assets/a", "assets/b"],
                "imageProvider": "openai",
                "videoProvider": "runway",
                "recording": { "codec": "vp9" }
            })
            .to_string(),
        );
        assert_eq!(st, 200, "patch failed: {updated}");
        assert_eq!(updated["workspace"], "work");
        assert_eq!(updated["output"], "out");
        assert_eq!(updated["cache"], "tmp-cache");
        assert_eq!(updated["ffmpeg"], "ffmpeg");
        assert_eq!(updated["vulkanDll"], "vulkan-1.dll");
        assert_eq!(updated["assetRoots"], json!(["assets/a", "assets/b"]));
        assert_eq!(updated["imageProvider"], "openai");
        assert_eq!(updated["videoProvider"], "runway");
        assert_eq!(updated["recording"]["codec"], "vp9");

        // Invalid recording.codec returns 400
        let (st, bad) = req_json(
            port,
            "PATCH",
            "/api/settings",
            &[],
            r#"{"recording":{"codec":"divx"}}"#,
        );
        assert_eq!(st, 400, "expected 400 for invalid codec: {bad}");

        // Invalid assetRoots (non-string entry) returns 400
        let (st, bad_roots) = req_json(
            port,
            "PATCH",
            "/api/settings",
            &[],
            r#"{"assetRoots":["ok",123]}"#,
        );
        assert_eq!(st, 400, "expected 400 for invalid assetRoots: {bad_roots}");

        // GET /api/recording/status returns 200 OK JSON
        let (st, rec_status) = req_json(port, "GET", "/api/recording/status", &[], "");
        assert_eq!(st, 200, "recording status failed: {rec_status}");
        assert!(rec_status.is_object());

        // GET /api/fonts/status returns 200 OK JSON with required keys
        let (st, fonts_status) = req_json(port, "GET", "/api/fonts/status", &[], "");
        assert_eq!(st, 200, "fonts status failed: {fonts_status}");
        assert_eq!(fonts_status["ok"], true);
        assert!(fonts_status["job"].is_object());
        assert!(fonts_status["directory"].is_string());
        assert!(fonts_status["familyCount"].is_number());
        assert!(fonts_status["pageCount"].is_number());

        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn pro_wave_barrier_gate_and_pm_auto_wakeup() {
        let (port, ws) = start_server("pm-autowake");
        let admin = read_admin_token(&ws);
        let admin_h = [("X-Agent-Token", admin.as_str())];

        #[cfg(windows)]
        let (custom_cmd, custom_args) = ("powershell", json!(["-NoProfile", "-Command", "Write-Output ('PM_WAKE ' + $env:UDE_AGENT_ID)"]));
        #[cfg(not(windows))]
        let (custom_cmd, custom_args) = ("sh", json!(["-c", "echo \"PM_WAKE $UDE_AGENT_ID\""]));

        let pm_jobs_count = |port: u16, admin_h: &[(&str, &str)]| -> Vec<Value> {
            let (st, jr) = req_json(port, "GET", "/api/dispatcher/jobs", admin_h, "");
            assert_eq!(st, 200);
            jr["jobs"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|j| j["agent_id"] == "pm")
                .collect()
        };

        // 1. supervisionMode = "auto": 2-worker wave barrier wakes PM only after BOTH finish.
        let patch = json!({
            "supervisionMode": "auto",
            "concurrency": { "maxParallelWorkers": 2, "defaultTimeoutSec": 60, "autoWakePm": true },
            "agentProfiles": { "pm": { "harness": "custom", "enabled": true } },
            "harnessBinaries": {
                "custom": { "cmd": custom_cmd, "argsTemplate": custom_args }
            }
        });
        assert_eq!(req_json(port, "PATCH", "/api/settings", &[], &patch.to_string()).0, 200);

        let batch = json!({
            "confirm": true,
            "spawn": false,
            "run_id": "run_wave_1",
            "wave": 1,
            "items": [
                { "role": "block-designer", "agent_id": "w1", "scope_id": "b1", "message": "work 1" },
                { "role": "block-designer", "agent_id": "w2", "scope_id": "b2", "message": "work 2" }
            ]
        });
        let (st, br) = req_json(port, "POST", "/api/coord/dispatch/batch", &admin_h, &batch.to_string());
        assert_eq!(st, 200, "batch dispatch failed: {br}");
        let w1_tok = br["results"][0]["wakeup"]["token"].as_str().expect("w1 tok").to_string();
        let w2_tok = br["results"][1]["wakeup"]["token"].as_str().expect("w2 tok").to_string();

        // First worker receipt must NOT wake PM yet.
        let done_rcpt = json!({
            "schema": "waterlife-receipt/v1",
            "status": "done_my_part",
            "summary": "done",
            "artifact_ref": "art://ok"
        });
        assert_eq!(
            req_json(port, "POST", "/api/coord/receipt", &[("X-Agent-Token", &w1_tok)], &done_rcpt.to_string()).0,
            200
        );
        assert_eq!(pm_jobs_count(port, &admin_h).len(), 0, "PM must not wake after 1/2 workers");

        // Second worker receipt completes wave -> wave_completed in pm inbox & PM job spawned & finished.
        assert_eq!(
            req_json(port, "POST", "/api/coord/receipt", &[("X-Agent-Token", &w2_tok)], &done_rcpt.to_string()).0,
            200
        );

        let mut finished = false;
        for _ in 0..80 {
            let pms = pm_jobs_count(port, &admin_h);
            if pms.iter().any(|j| j["status"] == "finished") {
                finished = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(finished, "expected auto-woken PM job to finish after wave_completed");
        assert_eq!(pm_jobs_count(port, &admin_h).len(), 1, "expected exactly 1 PM job after wave 1");

        let (st, pm_inbox) = req_json(port, "GET", "/api/coord/inbox?agent_id=pm", &admin_h, "");
        assert_eq!(st, 200);
        assert!(
            pm_inbox["items"].as_array().unwrap().iter().any(|i| i["kind"] == "wave_completed" && i["run_id"] == "run_wave_1"),
            "expected wave_completed in pm inbox: {pm_inbox}"
        );

        // 2. supervisionMode = "confirm_lead": lead wave pauses at awaiting_gate, approve_gate wakes PM.
        assert_eq!(
            req_json(port, "PATCH", "/api/settings", &[], r#"{"supervisionMode":"confirm_lead"}"#).0,
            200
        );
        let lead_batch = json!({
            "confirm": true,
            "spawn": false,
            "run_id": "run_gate_1",
            "wave": 1,
            "items": [
                { "role": "design-lead", "agent_id": "lead_g1", "scope_id": "global", "message": "lead plan" }
            ]
        });
        let (st, lbr) = req_json(port, "POST", "/api/coord/dispatch/batch", &admin_h, &lead_batch.to_string());
        assert_eq!(st, 200, "lead batch failed: {lbr}");
        let lead_tok = lbr["results"][0]["wakeup"]["token"].as_str().expect("lead tok").to_string();

        assert_eq!(
            req_json(port, "POST", "/api/coord/receipt", &[("X-Agent-Token", &lead_tok)], &done_rcpt.to_string()).0,
            200
        );
        let (_, state_after_lead) = req_json(port, "GET", "/api/coord/state", &admin_h, "");
        assert_eq!(state_after_lead["run_controls"]["run_gate_1"]["state"], "awaiting_gate");
        assert_eq!(state_after_lead["run_controls"]["run_gate_1"]["gate"], "confirm_lead");
        assert_eq!(pm_jobs_count(port, &admin_h).len(), 1, "PM must NOT wake while awaiting confirm_lead gate");

        let (st, appr) = req_json(
            port,
            "POST",
            "/api/coord/runs/run_gate_1/action",
            &admin_h,
            r#"{"action":"approve_gate","reason":"looks good"}"#,
        );
        assert_eq!(st, 200, "approve_gate failed: {appr}");

        let mut gate_woken = false;
        for _ in 0..80 {
            let pms = pm_jobs_count(port, &admin_h);
            if pms.len() == 2 && pms.iter().all(|j| j["status"] == "finished") {
                gate_woken = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(gate_woken, "expected PM job #2 to finish after approve_gate");

        let (st, pm_inbox2) = req_json(port, "GET", "/api/coord/inbox?agent_id=pm", &admin_h, "");
        assert_eq!(st, 200);
        assert!(
            pm_inbox2["items"].as_array().unwrap().iter().any(|i| i["kind"] == "gate_approved" && i["run_id"] == "run_gate_1"),
            "expected gate_approved in pm inbox: {pm_inbox2}"
        );

        // 3. Anti-storm guard: PM submitting its own receipt NEVER triggers another PM job.
        let (st, pm_agent) = req_json(
            port,
            "POST",
            "/api/coord/agents",
            &admin_h,
            r#"{"agent_id":"pm","role":"pm","scope_id":"global"}"#,
        );
        assert_eq!(st, 200);
        let pm_tok = pm_agent["token"].as_str().expect("pm tok").to_string();
        assert_eq!(
            req_json(port, "POST", "/api/coord/receipt", &[("X-Agent-Token", &pm_tok)], &done_rcpt.to_string()).0,
            200
        );
        std::thread::sleep(Duration::from_millis(120));
        assert_eq!(pm_jobs_count(port, &admin_h).len(), 2, "PM receipt must never trigger another PM job");

        let _ = std::fs::remove_dir_all(&ws);
    }
}
