//! Thread-safe Multi-Agent Coordination state, EventBus (SSE), run controls,
//! and append-only audit log (`<workspace>/cache/coord-audit-events.jsonl`).

use std::collections::{HashMap, VecDeque};
use std::collections::hash_map::RandomState;
use std::fs::OpenOptions;
use std::hash::{BuildHasher, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use crate::coord_protocol::{
    AGENT_ROLES, CONSULT_ACTIONS, CONSULT_SCHEMA, check_relay_integrity, is_promotion_error,
    validate_evidence_statement, validate_handoff, validate_receipt,
};

pub const MAX_CONSULT_ROUNDS_CAP: u64 = 2;
const PM_ROUTING_ROLES: &[&str] = &["pm", "lead", "admin"];
const EVENT_BUS_CAP: usize = 256;
const RUN_ACTIONS: &[&str] = &["pause", "resume", "abort", "approve_gate", "repair_block"];

static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Generate a 32-char hex loopback-only local token using stdlib entropy sources
/// (no external crates, no unsafe FFI).
pub fn mint_local_token() -> String {
    let mut out = String::with_capacity(32);
    for round in 0..2u64 {
        let mut h = RandomState::new().build_hasher();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        h.write_u128(nanos);
        h.write_u32(std::process::id());
        h.write_u64(TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed));
        h.write_u64(round.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// Constant-time string comparison.
pub fn ct_eq(a: &str, b: &str) -> bool {
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    let mut diff = ab.len() ^ bb.len();
    let max_len = ab.len().max(bb.len());
    for i in 0..max_len {
        let x = ab.get(i).copied().unwrap_or(0);
        let y = bb.get(i).copied().unwrap_or(0);
        diff |= (x ^ y) as usize;
    }
    diff == 0
}

fn now_ts() -> f64 {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    (ms as f64) / 1000.0
}

fn err_resp(status: u16, code: &str, message: impl Into<String>) -> (u16, Value) {
    (status, json!({ "ok": false, "error": code, "message": message.into() }))
}

fn relay_err_resp(errs: Vec<String>) -> (u16, Value) {
    let (status, code) = if is_promotion_error(&errs) {
        (403, "ERR_UNAUTHORIZED_PROMOTION")
    } else {
        (400, "ERR_RELAY_INTEGRITY")
    };
    (status, json!({ "ok": false, "error": code, "errors": errs }))
}

struct EventBusInner {
    seq: u64,
    ring: VecDeque<Value>,
}

/// Bounded ring-buffer event bus with Condvar wakeups for SSE streaming.
pub struct EventBus {
    inner: Mutex<EventBusInner>,
    cv: Condvar,
}

impl EventBus {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(EventBusInner { seq: 0, ring: VecDeque::with_capacity(EVENT_BUS_CAP) }),
            cv: Condvar::new(),
        }
    }

    pub fn publish(&self, event_type: &str, payload: Value) -> Value {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.seq = guard.seq.saturating_add(1);
        let event = json!({
            "seq": guard.seq,
            "event": event_type,
            "ts": now_ts(),
            "data": payload,
        });
        if guard.ring.len() >= EVENT_BUS_CAP {
            guard.ring.pop_front();
        }
        guard.ring.push_back(event.clone());
        self.cv.notify_all();
        event
    }

    pub fn list_events(&self, since_seq: u64) -> Vec<Value> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.ring.iter()
            .filter(|e| e.get("seq").and_then(Value::as_u64).unwrap_or(0) > since_seq)
            .cloned()
            .collect()
    }

    pub fn wait_for_events(&self, since_seq: u64, timeout: Duration) -> Vec<Value> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let has_new = |g: &EventBusInner| g.seq > since_seq;
        if !has_new(&guard) {
            let (g, _) = self.cv.wait_timeout_while(guard, timeout, |st| st.seq <= since_seq)
                .unwrap_or_else(|e| e.into_inner());
            guard = g;
        }
        guard.ring.iter()
            .filter(|e| e.get("seq").and_then(Value::as_u64).unwrap_or(0) > since_seq)
            .cloned()
            .collect()
    }
}

#[derive(Clone)]
pub struct AgentInfo {
    pub agent_id: String,
    pub role: String,
    pub scope_id: String,
}

impl AgentInfo {
    fn to_json(&self) -> Value {
        json!({
            "agent_id": self.agent_id,
            "role": self.role,
            "scope_id": self.scope_id,
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let obj = v.as_object()?;
        Some(Self {
            agent_id: obj.get("agent_id")?.as_str()?.to_string(),
            role: obj.get("role")?.as_str()?.to_string(),
            scope_id: obj.get("scope_id").and_then(Value::as_str).unwrap_or("default").to_string(),
        })
    }
}

fn load_map<T>(root: &Map<String, Value>, key: &str, f: impl Fn(&Value) -> Option<T>) -> HashMap<String, T> {
    root.get(key)
        .and_then(Value::as_object)
        .map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), f(v)?))).collect())
        .unwrap_or_default()
}

fn load_vec(root: &Map<String, Value>, key: &str) -> Vec<Value> {
    root.get(key).and_then(Value::as_array).cloned().unwrap_or_default()
}

fn map_to_value(map: &HashMap<String, Value>) -> Value {
    let mut out = Map::new();
    for (k, v) in map {
        out.insert(k.clone(), v.clone());
    }
    Value::Object(out)
}

fn agent_map_to_value(map: &HashMap<String, AgentInfo>) -> Value {
    let mut out = Map::new();
    for (k, v) in map {
        out.insert(k.clone(), v.to_json());
    }
    Value::Object(out)
}

fn inboxes_to_value(map: &HashMap<String, Vec<Value>>) -> Value {
    let mut out = Map::new();
    for (k, v) in map {
        out.insert(k.clone(), Value::Array(v.clone()));
    }
    Value::Object(out)
}

pub struct CoordState {
    audit_path: PathBuf,
    state_path: PathBuf,
    event_bus: Arc<EventBus>,
    admin_token: String,
    studio_token: String,
    default_pm_id: Option<String>,
    agents: HashMap<String, AgentInfo>,
    tokens: HashMap<String, AgentInfo>,
    inboxes: HashMap<String, Vec<Value>>,
    handoffs: Vec<Value>,
    latest_handoff_by_agent: HashMap<String, Value>,
    claims_registry: HashMap<String, Value>,
    receipts: Vec<Value>,
    receipts_by_agent: HashMap<String, Vec<Value>>,
    consult_threads: HashMap<String, Value>,
    review_queue: Vec<Value>,
    run_controls: HashMap<String, Value>,
    events: Vec<Value>,
    seq: u64,
}

impl CoordState {
    pub fn init(workspace: &Path, event_bus: Arc<EventBus>, admin_token_override: Option<String>) -> Result<Self, String> {
        let cache = workspace.join("cache");
        std::fs::create_dir_all(&cache)
            .map_err(|e| format!("create cache dir {}: {e}", cache.display()))?;
        let audit_path = cache.join("coord-audit-events.jsonl");
        let state_path = cache.join("coord-state.json");

        let admin_token = admin_token_override
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(mint_local_token);
        let token_path = cache.join("control-plane-admin.token");
        std::fs::write(&token_path, format!("{admin_token}\n"))
            .map_err(|e| format!("write {}: {e}", token_path.display()))?;

        // Per-process studio token: never persisted to disk, never logged.
        let studio_token = mint_local_token();

        let mut state = Self {
            audit_path,
            state_path,
            event_bus,
            admin_token: admin_token.clone(),
            studio_token,
            default_pm_id: None,
            agents: HashMap::new(),
            tokens: HashMap::new(),
            inboxes: HashMap::new(),
            handoffs: Vec::new(),
            latest_handoff_by_agent: HashMap::new(),
            claims_registry: HashMap::new(),
            receipts: Vec::new(),
            receipts_by_agent: HashMap::new(),
            consult_threads: HashMap::new(),
            review_queue: Vec::new(),
            run_controls: HashMap::new(),
            events: Vec::new(),
            seq: 0,
        };
        state.restore_snapshot();
        // Re-register __admin__ with the active admin token (never persisted).
        state.tokens.retain(|_, info| info.agent_id != "__admin__");
        let admin_info = AgentInfo {
            agent_id: "__admin__".to_string(),
            role: "admin".to_string(),
            scope_id: "control-plane".to_string(),
        };
        state.agents.insert("__admin__".to_string(), admin_info.clone());
        state.tokens.insert(admin_token, admin_info);
        state.inboxes.entry("__admin__".to_string()).or_default();
        state.receipts_by_agent.entry("__admin__".to_string()).or_default();
        Ok(state)
    }

    fn restore_snapshot(&mut self) {
        let Ok(raw) = std::fs::read(&self.state_path) else {
            return;
        };
        let Ok(Value::Object(root)) = serde_json::from_slice::<Value>(&raw) else {
            return;
        };
        self.default_pm_id = root.get("default_pm_id").and_then(Value::as_str).map(str::to_string);
        self.agents = load_map(&root, "agents", AgentInfo::from_json);
        self.tokens = load_map(&root, "tokens", AgentInfo::from_json);
        self.inboxes = load_map(&root, "inboxes", |v| v.as_array().cloned());
        self.handoffs = load_vec(&root, "handoffs");
        self.latest_handoff_by_agent = load_map(&root, "latest_handoff_by_agent", |v| Some(v.clone()));
        self.claims_registry = load_map(&root, "claims_registry", |v| Some(v.clone()));
        self.receipts = load_vec(&root, "receipts");
        self.receipts_by_agent = load_map(&root, "receipts_by_agent", |v| v.as_array().cloned());
        self.consult_threads = load_map(&root, "consult_threads", |v| Some(v.clone()));
        self.review_queue = load_vec(&root, "review_queue");
        self.run_controls = load_map(&root, "run_controls", |v| Some(v.clone()));
        self.seq = root.get("seq").and_then(Value::as_u64).unwrap_or(0);
    }

    fn persist_snapshot(&self) {
        let mut tokens_filtered = Map::new();
        for (tok, info) in &self.tokens {
            if info.agent_id != "__admin__" && !ct_eq(tok, &self.admin_token) {
                tokens_filtered.insert(tok.clone(), info.to_json());
            }
        }
        let snap = json!({
            "default_pm_id": self.default_pm_id,
            "agents": agent_map_to_value(&self.agents),
            "tokens": Value::Object(tokens_filtered),
            "inboxes": inboxes_to_value(&self.inboxes),
            "handoffs": self.handoffs,
            "latest_handoff_by_agent": map_to_value(&self.latest_handoff_by_agent),
            "claims_registry": map_to_value(&self.claims_registry),
            "receipts": self.receipts,
            "receipts_by_agent": inboxes_to_value(&self.receipts_by_agent),
            "consult_threads": map_to_value(&self.consult_threads),
            "review_queue": self.review_queue,
            "run_controls": map_to_value(&self.run_controls),
            "seq": self.seq,
        });
        let Ok(bytes) = serde_json::to_vec_pretty(&snap) else {
            return;
        };
        if let Some(parent) = self.state_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp_path = self.state_path.with_extension("json.tmp");
        if std::fs::write(&tmp_path, &bytes).is_ok() {
            if std::fs::rename(&tmp_path, &self.state_path).is_err() {
                let _ = std::fs::write(&self.state_path, &bytes);
                let _ = std::fs::remove_file(&tmp_path);
            }
        } else {
            let _ = std::fs::write(&self.state_path, &bytes);
        }
    }

    pub fn is_run_paused_or_aborted(&self, run_id: &str) -> (bool, bool) {
        if run_id.trim().is_empty() {
            return (false, false);
        }
        let state = self
            .run_controls
            .get(run_id)
            .and_then(|v| v.get("state"))
            .and_then(Value::as_str)
            .unwrap_or("running");
        (state == "paused", state == "aborted")
    }

    pub fn studio_token(&self) -> &str {
        &self.studio_token
    }

    pub fn agent_count(&self) -> usize {
        self.agents.len()
    }

    pub fn is_admin_token(&self, token: &str) -> bool {
        !token.is_empty() && ct_eq(&self.admin_token, token)
    }

    pub fn is_studio_token(&self, token: &str) -> bool {
        !token.is_empty() && ct_eq(&self.studio_token, token)
    }

    pub fn is_studio_or_admin(&self, studio_tok: &str, agent_tok: &str) -> bool {
        self.is_studio_token(studio_tok) || self.is_admin_token(agent_tok)
    }

    pub fn authenticate(&self, token: &str) -> Option<AgentInfo> {
        if token.is_empty() {
            return None;
        }
        for (stored, info) in &self.tokens {
            if ct_eq(stored, token) {
                return Some(info.clone());
            }
        }
        None
    }

    fn next_id(&mut self, prefix: &str) -> String {
        self.seq = self.seq.saturating_add(1);
        format!("{prefix}_{:04}", self.seq)
    }

    fn record_event(&mut self, event_type: &str, mut fields: Map<String, Value>) -> Value {
        fields.insert("ts".to_string(), json!(now_ts()));
        fields.insert("event".to_string(), json!(event_type));
        let entry = Value::Object(fields);
        self.events.push(entry.clone());
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&self.audit_path) {
            if let Ok(line) = serde_json::to_string(&entry) {
                let _ = writeln!(file, "{line}");
            }
        }
        self.event_bus.publish(event_type, entry.clone());
        entry
    }

    fn record_simple(&mut self, event_type: &str, fields: Value) {
        if let Value::Object(map) = fields {
            let _ = self.record_event(event_type, map);
        }
    }

    fn pm_recipients(&self) -> Vec<String> {
        if let Some(ref pm) = self.default_pm_id {
            if self.agents.contains_key(pm) {
                return vec![pm.clone()];
            }
        }
        let pms: Vec<String> = self.agents.values()
            .filter(|a| a.role == "pm")
            .map(|a| a.agent_id.clone())
            .collect();
        if !pms.is_empty() {
            return pms;
        }
        self.agents.values()
            .filter(|a| a.role == "lead")
            .map(|a| a.agent_id.clone())
            .collect()
    }

    fn deliver(&mut self, recipient: &str, item: Value) {
        self.inboxes.entry(recipient.to_string()).or_default().push(item);
    }

    pub fn register_agent(
        &mut self,
        agent_id: &str,
        role: &str,
        scope_id: &str,
        token_opt: Option<String>,
    ) -> Result<String, (u16, Value)> {
        if agent_id.trim().is_empty() {
            return Err(err_resp(400, "ERR_INVALID_ARGS", "agent_id is required"));
        }
        if !AGENT_ROLES.contains(&role) {
            return Err(err_resp(400, "ERR_INVALID_ROLE", format!("role must be one of {AGENT_ROLES:?}, got {role:?}")));
        }
        let tok = token_opt.filter(|t| !t.trim().is_empty()).unwrap_or_else(mint_local_token);
        let info = AgentInfo {
            agent_id: agent_id.to_string(),
            role: role.to_string(),
            scope_id: scope_id.to_string(),
        };
        self.agents.insert(agent_id.to_string(), info.clone());
        self.tokens.insert(tok.clone(), info);
        self.inboxes.entry(agent_id.to_string()).or_default();
        self.receipts_by_agent.entry(agent_id.to_string()).or_default();
        if role == "pm" && self.default_pm_id.is_none() {
            self.default_pm_id = Some(agent_id.to_string());
        }
        self.record_simple("agent_registered", json!({
            "actor": agent_id,
            "role": role,
            "scope_id": scope_id,
        }));
        self.persist_snapshot();
        Ok(tok)
    }

    /// Idempotently ensure `agent_id` is registered and return its token.
    /// Never returns the admin token.
    pub fn ensure_agent_token(
        &mut self,
        agent_id: &str,
        role: &str,
        scope_id: &str,
    ) -> Result<String, (u16, Value)> {
        if agent_id.trim().is_empty() || agent_id == "__admin__" {
            return Err(err_resp(400, "ERR_INVALID_ARGS", "invalid agent_id for dispatch"));
        }
        if let Some((existing_tok, _)) = self
            .tokens
            .iter()
            .find(|(tok, info)| info.agent_id == agent_id && !ct_eq(tok, &self.admin_token))
        {
            return Ok(existing_tok.clone());
        }
        self.register_agent(agent_id, role, scope_id, None)
    }

    /// Validate and deliver a mechanical PM handoff into `target_id`'s inbox
    /// and publish `agent_dispatched` on the EventBus/audit log.
    pub fn dispatch_handoff_from_pm(
        &mut self,
        pm_id: &str,
        target_id: &str,
        handoff: &Value,
        dispatch_id: &str,
        route: &str,
    ) -> Result<String, (u16, Value)> {
        if let Err(errs) = validate_handoff(handoff) {
            return Err((400, json!({ "ok": false, "error": "ERR_INVALID_HANDOFF", "errors": errs })));
        }
        let hid = self.next_id("handoff");
        let ts = now_ts();
        let record = json!({
            "handoff_id": hid,
            "from": pm_id,
            "to": target_id,
            "dispatch_id": dispatch_id,
            "handoff": handoff,
            "ts": ts,
        });
        self.handoffs.push(record.clone());
        self.latest_handoff_by_agent.insert(pm_id.to_string(), record.clone());
        self.latest_handoff_by_agent.insert(target_id.to_string(), record);
        let item_id = self.next_id("msg");
        self.deliver(target_id, json!({
            "item_id": item_id,
            "kind": "handoff",
            "handoff_id": hid,
            "dispatch_id": dispatch_id,
            "from": pm_id,
            "to": target_id,
            "letter": handoff["letter"],
            "card": handoff["card"],
            "ts": ts,
        }));
        let claims = handoff["card"]["claims"].as_array().cloned().unwrap_or_default();
        for claim in &claims {
            if let Some(cid) = claim.get("claim_id").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                self.claims_registry.insert(cid.to_string(), claim.clone());
            }
        }
        self.record_simple("agent_dispatched", json!({
            "actor": pm_id,
            "dispatch_id": dispatch_id,
            "handoff_id": hid,
            "target": target_id,
            "scope_id": handoff["card"]["scope_id"],
            "route": route,
        }));
        self.persist_snapshot();
        Ok(hid)
    }

    #[allow(clippy::too_many_arguments)]
    fn open_consult(
        &mut self,
        requester: &str,
        question: Value,
        project_rev: Value,
        draft_ref: Value,
        card: Value,
        source_claim: Option<Value>,
        max_rounds: u64,
        notify_agent: Option<String>,
    ) -> Value {
        let capped = max_rounds.clamp(1, MAX_CONSULT_ROUNDS_CAP);
        let tid = self.next_id("consult");
        let verbatim_q = question.get("text").and_then(Value::as_str).unwrap_or("").to_string();
        let src_claim = source_claim.filter(Value::is_object).unwrap_or_else(|| json!({
            "text": verbatim_q,
            "authority": "open_question",
            "evidence": "unverified",
            "source": requester,
        }));
        let card_obj = if card.is_object() { card } else { json!({}) };
        let ts = now_ts();
        let thread = json!({
            "schema": CONSULT_SCHEMA,
            "thread_id": tid,
            "status": "open",
            "requester": requester,
            "project_rev": project_rev,
            "draft_ref": draft_ref,
            "card": card_obj,
            "question": question,
            "verbatim_question": verbatim_q,
            "source_claim": src_claim,
            "max_rounds": capped,
            "rounds_used": 0,
            "routed_to": [],
            "messages": [{
                "kind": "question",
                "speaker": requester,
                "action": "ask",
                "text": verbatim_q,
                "target_hint": question.get("target_hint").cloned().unwrap_or(Value::Null),
                "conflict_ref": question.get("conflict_ref").cloned().unwrap_or(Value::Null),
                "ts": ts,
            }],
            "resolution": Value::Null,
            "created_at": ts,
        });
        self.consult_threads.insert(tid.clone(), thread.clone());

        let recipients = match notify_agent {
            Some(a) if !a.is_empty() => vec![a],
            _ => self.pm_recipients(),
        };
        for rec in recipients {
            let item_id = self.next_id("msg");
            self.deliver(&rec, json!({
                "item_id": item_id,
                "kind": "consult_opened",
                "thread_id": tid,
                "from": requester,
                "to": rec,
                "project_rev": project_rev,
                "draft_ref": draft_ref,
                "verbatim_quote": verbatim_q,
                "source": requester,
                "question": question,
                "card": thread["card"],
                "max_rounds": capped,
                "ts": now_ts(),
            }));
        }
        thread
    }

    pub fn handle_get_state(&mut self, token: &str) -> (u16, Value) {
        let Some(agent) = self.authenticate(token) else {
            return err_resp(403, "ERR_FORBIDDEN", "valid X-Agent-Token required");
        };
        if agent.role != "admin" {
            self.record_simple("forbidden", json!({ "actor": agent.agent_id, "endpoint": "GET /state" }));
            return err_resp(403, "ERR_FORBIDDEN", "admin token required");
        }
        let agents_map: Map<String, Value> = self.agents.iter().map(|(k, v)| (k.clone(), v.to_json())).collect();
        (200, json!({
            "ok": true,
            "agents": agents_map,
            "handoffs": self.handoffs,
            "receipts": self.receipts,
            "consult_threads": self.consult_threads,
            "review_queue": self.review_queue,
            "inboxes": self.inboxes,
            "run_controls": self.run_controls,
            "event_count": self.events.len(),
        }))
    }

    pub fn handle_get_events(&mut self, token: &str) -> (u16, Value) {
        let Some(agent) = self.authenticate(token) else {
            return err_resp(403, "ERR_FORBIDDEN", "valid X-Agent-Token required");
        };
        if agent.role != "admin" {
            self.record_simple("forbidden", json!({ "actor": agent.agent_id, "endpoint": "GET /events" }));
            return err_resp(403, "ERR_FORBIDDEN", "admin token required");
        }
        (200, json!({ "ok": true, "events": self.events }))
    }

    pub fn handle_get_inbox(&mut self, token: &str, requested_id: Option<&str>) -> (u16, Value) {
        let Some(agent) = self.authenticate(token) else {
            return err_resp(403, "ERR_FORBIDDEN", "valid X-Agent-Token required");
        };
        let target_id = if let Some(req_id) = requested_id.filter(|s| !s.is_empty()) {
            if req_id != agent.agent_id && agent.role != "admin" {
                self.record_simple("forbidden_cross_inbox", json!({
                    "actor": agent.agent_id,
                    "target": req_id,
                }));
                return err_resp(
                    403,
                    "ERR_CROSS_AGENT_INBOX",
                    format!("agent {:?} cannot read inbox of {req_id:?}", agent.agent_id),
                );
            }
            req_id.to_string()
        } else {
            agent.agent_id.clone()
        };
        let items = self.inboxes.get(&target_id).cloned().unwrap_or_default();
        (200, json!({ "ok": true, "agent_id": target_id, "items": items }))
    }

    pub fn handle_post_handoff(&mut self, agent: &AgentInfo, body: &Value) -> (u16, Value) {
        let handoff = body.get("handoff").filter(|v| v.is_object()).unwrap_or(body);
        if let Err(errs) = validate_handoff(handoff) {
            self.record_simple("handoff_rejected", json!({ "actor": agent.agent_id, "errors": errs }));
            return (400, json!({ "ok": false, "error": "ERR_INVALID_HANDOFF", "errors": errs }));
        }

        let orig_inline = body.get("orig_claims").and_then(Value::as_array);
        let claims = handoff["card"]["claims"].as_array().cloned().unwrap_or_default();
        for (idx, claim) in claims.iter().enumerate() {
            let orig_id = claim.get("orig_claim_id")
                .or_else(|| claim.get("relayed_from_claim_id"))
                .and_then(Value::as_str);
            let orig = orig_id
                .and_then(|id| self.claims_registry.get(id))
                .or_else(|| orig_inline.and_then(|arr| arr.get(idx)).filter(|v| v.is_object()));
            if let Some(orig_claim) = orig {
                if let Err(errs) = check_relay_integrity(orig_claim, claim, &agent.role) {
                    let (status, resp) = relay_err_resp(errs.clone());
                    let code = resp.get("error").and_then(Value::as_str).unwrap_or("");
                    self.record_simple("relay_rejected", json!({
                        "actor": agent.agent_id,
                        "role": agent.role,
                        "code": code,
                        "errors": errs,
                    }));
                    return (status, resp);
                }
            }
        }

        let hid = self.next_id("handoff");
        let to_val = body.get("to").or_else(|| body.get("recipient")).and_then(Value::as_str).map(str::to_string);
        let ts = now_ts();
        let record = json!({
            "handoff_id": hid,
            "from": agent.agent_id,
            "to": to_val,
            "handoff": handoff,
            "ts": ts,
        });
        self.handoffs.push(record.clone());
        self.latest_handoff_by_agent.insert(agent.agent_id.clone(), record.clone());
        if let Some(ref to) = to_val {
            self.latest_handoff_by_agent.insert(to.clone(), record);
            let item_id = self.next_id("msg");
            self.deliver(to, json!({
                "item_id": item_id,
                "kind": "handoff",
                "handoff_id": hid,
                "from": agent.agent_id,
                "to": to,
                "letter": handoff["letter"],
                "card": handoff["card"],
                "ts": ts,
            }));
        }
        for claim in &claims {
            if let Some(cid) = claim.get("claim_id").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                self.claims_registry.insert(cid.to_string(), claim.clone());
            }
        }
        self.record_simple("handoff_accepted", json!({
            "actor": agent.agent_id,
            "handoff_id": hid,
            "to": to_val,
            "project_rev": handoff["card"]["project_rev"],
            "claim_count": claims.len(),
        }));
        self.persist_snapshot();
        (200, json!({ "ok": true, "handoff_id": hid }))
    }

    pub fn handle_post_receipt(&mut self, agent: &AgentInfo, body: &Value) -> (u16, Value) {
        let receipt = body.get("receipt").filter(|v| v.is_object()).unwrap_or(body);
        if let Err(errs) = validate_receipt(receipt) {
            self.record_simple("receipt_rejected", json!({ "actor": agent.agent_id, "errors": errs }));
            return (400, json!({ "ok": false, "error": "ERR_INVALID_RECEIPT", "errors": errs }));
        }
        let status = receipt["status"].as_str().unwrap_or("").to_string();
        let rid = self.next_id("rcpt");
        let ts = now_ts();
        let mut rec = json!({
            "receipt_id": rid,
            "agent_id": agent.agent_id,
            "role": agent.role,
            "scope_id": agent.scope_id,
            "receipt": receipt,
            "ts": ts,
        });
        let mut resp = json!({ "ok": true, "status": status, "receipt_id": rid });
        let mut opened_tid: Option<String> = None;

        if status == "needs_decision" {
            let card = receipt.get("card").filter(|v| v.is_object()).cloned()
                .or_else(|| self.latest_handoff_by_agent.get(&agent.agent_id).map(|h| h["handoff"]["card"].clone()))
                .unwrap_or_else(|| json!({}));
            let proj_rev = receipt.get("project_rev")
                .filter(|v| !v.is_null())
                .cloned()
                .or_else(|| card.get("project_rev").cloned())
                .unwrap_or_else(|| json!(1));
            let draft_ref = receipt.get("draft_ref").cloned().unwrap_or(Value::Null);
            let thread = self.open_consult(
                &agent.agent_id,
                receipt["question"].clone(),
                proj_rev,
                draft_ref,
                card,
                None,
                MAX_CONSULT_ROUNDS_CAP,
                None,
            );
            let tid = thread["thread_id"].as_str().unwrap_or("").to_string();
            opened_tid = Some(tid.clone());
            rec["thread_id"] = json!(tid);
            resp["thread_id"] = json!(tid);
            resp["thread"] = thread;
        } else if status == "unverified_handoff" {
            let qid = self.next_id("review");
            self.review_queue.push(json!({
                "queue_id": qid,
                "receipt_id": rid,
                "agent_id": agent.agent_id,
                "scope_id": agent.scope_id,
                "artifact_ref": receipt["artifact_ref"],
                "summary": receipt["summary"],
                "unverified_items": receipt["unverified_items"],
                "ts": ts,
            }));
            resp["review_queue_id"] = json!(qid);
            resp["review_queue_size"] = json!(self.review_queue.len());
        }

        self.receipts.push(rec.clone());
        self.receipts_by_agent.entry(agent.agent_id.clone()).or_default().push(rec);
        self.record_simple("receipt_submitted", json!({
            "actor": agent.agent_id,
            "receipt_id": rid,
            "status": status,
            "thread_id": opened_tid,
        }));
        self.persist_snapshot();
        (200, resp)
    }

    pub fn handle_post_consult_open(&mut self, agent: &AgentInfo, body: &Value) -> (u16, Value) {
        let Some(q) = body.get("question").and_then(Value::as_object) else {
            return err_resp(400, "ERR_INVALID_QUESTION", "question.text is required");
        };
        let q_text = q.get("text").and_then(Value::as_str).unwrap_or("").trim();
        if q_text.is_empty() {
            return err_resp(400, "ERR_INVALID_QUESTION", "question.text is required");
        }
        let q_norm = json!({
            "text": q_text,
            "target_hint": q.get("target_hint").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("pm"),
            "conflict_ref": q.get("conflict_ref").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("unspecified"),
        });
        let card = body.get("card").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));
        let project_rev = body.get("project_rev").cloned()
            .or_else(|| card.get("project_rev").cloned())
            .unwrap_or_else(|| json!(1));
        let max_rounds = body.get("max_rounds").and_then(Value::as_u64).unwrap_or(MAX_CONSULT_ROUNDS_CAP);
        let notify = body.get("notify_agent").and_then(Value::as_str).map(str::to_string);
        let thread = self.open_consult(
            &agent.agent_id,
            q_norm,
            project_rev.clone(),
            body.get("draft_ref").cloned().unwrap_or(Value::Null),
            card,
            body.get("source_claim").cloned(),
            max_rounds,
            notify,
        );
        let tid = thread["thread_id"].as_str().unwrap_or("").to_string();
        self.record_simple("consult_opened", json!({
            "actor": agent.agent_id,
            "thread_id": tid,
            "project_rev": project_rev,
            "max_rounds": thread["max_rounds"],
        }));
        self.persist_snapshot();
        (200, json!({ "ok": true, "thread_id": tid, "thread": thread }))
    }

    pub fn handle_post_consult_route(&mut self, agent: &AgentInfo, body: &Value) -> (u16, Value) {
        if !PM_ROUTING_ROLES.contains(&agent.role.as_str()) {
            self.record_simple("forbidden_consult_route", json!({ "actor": agent.agent_id, "role": agent.role }));
            return err_resp(403, "ERR_FORBIDDEN", format!("role {:?} cannot route consult threads", agent.role));
        }
        let tid = body.get("thread_id").and_then(Value::as_str).unwrap_or("");
        let target = body.get("to").and_then(Value::as_str).unwrap_or("");
        let note = body.get("note").and_then(Value::as_str).unwrap_or("").to_string();
        if tid.is_empty() || target.is_empty() {
            return err_resp(400, "ERR_INVALID_ARGS", "thread_id and to are required");
        }
        if !self.consult_threads.contains_key(tid) {
            return err_resp(404, "ERR_THREAD_NOT_FOUND", format!("thread {tid:?} not found"));
        }
        if !self.agents.contains_key(target) {
            return err_resp(404, "ERR_AGENT_NOT_FOUND", format!("target agent {target:?} not registered"));
        }
        let source_claim = self.consult_threads[tid]["source_claim"].clone();
        let relayed_claim = match body.get("relayed_claim").filter(|v| !v.is_null()) {
            Some(rc) => {
                if let Err(errs) = check_relay_integrity(&source_claim, rc, &agent.role) {
                    let (status, resp) = relay_err_resp(errs.clone());
                    let code = resp.get("error").and_then(Value::as_str).unwrap_or("");
                    self.record_simple("consult_route_rejected", json!({
                        "actor": agent.agent_id,
                        "thread_id": tid,
                        "code": code,
                        "errors": errs,
                    }));
                    return (status, resp);
                }
                rc.clone()
            }
            None => source_claim,
        };

        let ts = now_ts();
        let item_id = self.next_id("msg");
        let (verbatim_quote, source, delivery) = {
            let thread = self.consult_threads.get_mut(tid).unwrap();
            if let Some(arr) = thread["routed_to"].as_array_mut() {
                if !arr.iter().any(|v| v.as_str() == Some(target)) {
                    arr.push(json!(target));
                }
            }
            thread["status"] = json!("routed");
            let vq = thread["verbatim_question"].as_str().unwrap_or("").to_string();
            let src = thread["requester"].as_str().unwrap_or("").to_string();
            if let Some(msgs) = thread["messages"].as_array_mut() {
                msgs.push(json!({
                    "kind": "route",
                    "speaker": agent.agent_id,
                    "to": target,
                    "note": note,
                    "verbatim_quote": vq,
                    "source": src,
                    "relayed_claim": relayed_claim,
                    "ts": ts,
                }));
            }
            let del = json!({
                "item_id": item_id,
                "kind": "consult_routed",
                "thread_id": tid,
                "from": agent.agent_id,
                "to": target,
                "source": src,
                "verbatim_quote": vq,
                "note": note,
                "project_rev": thread["project_rev"],
                "card": thread["card"],
                "draft_ref": thread["draft_ref"],
                "relayed_claim": relayed_claim,
                "max_rounds": thread["max_rounds"],
                "rounds_used": thread["rounds_used"],
                "ts": ts,
            });
            (vq, src, del)
        };
        self.deliver(target, delivery);
        self.record_simple("consult_routed", json!({
            "actor": agent.agent_id,
            "thread_id": tid,
            "to": target,
            "source": source,
            "verbatim_preserved": true,
        }));
        self.persist_snapshot();
        (200, json!({
            "ok": true,
            "thread_id": tid,
            "to": target,
            "verbatim_quote": verbatim_quote,
            "source": source,
        }))
    }

    pub fn handle_post_consult_reply(&mut self, agent: &AgentInfo, body: &Value) -> (u16, Value) {
        let tid = body.get("thread_id").and_then(Value::as_str).unwrap_or("");
        let action = body.get("action").and_then(Value::as_str).unwrap_or("");
        if tid.is_empty() || !CONSULT_ACTIONS.contains(&action) {
            return err_resp(400, "ERR_INVALID_ARGS", format!("thread_id and action in {CONSULT_ACTIONS:?} are required"));
        }
        let text = body.get("text").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let evidence = body.get("evidence").and_then(Value::as_str).unwrap_or("unverified").to_string();
        let evidence_ref = body.get("evidence_ref").cloned();
        if action == "say" {
            if text.is_empty() {
                return err_resp(400, "ERR_EMPTY_REPLY", "action='say' requires non-empty text");
            }
            if let Err(errs) = validate_evidence_statement(&evidence, evidence_ref.as_ref()) {
                return (400, json!({ "ok": false, "error": "ERR_INVALID_EVIDENCE", "errors": errs }));
            }
        }
        if !self.consult_threads.contains_key(tid) {
            return err_resp(404, "ERR_THREAD_NOT_FOUND", format!("thread {tid:?} not found"));
        }
        if self.consult_threads[tid]["status"].as_str() == Some("resolved") {
            return err_resp(409, "ERR_THREAD_RESOLVED", "thread already resolved");
        }
        let (rounds_used, max_rounds, reply_msg) = {
            let thread = self.consult_threads.get_mut(tid).unwrap();
            let mut used = thread["rounds_used"].as_u64().unwrap_or(0);
            let max_r = thread["max_rounds"].as_u64().unwrap_or(MAX_CONSULT_ROUNDS_CAP);
            if action == "say" {
                if used >= max_r {
                    self.record_simple("consult_max_rounds_blocked", json!({
                        "actor": agent.agent_id,
                        "thread_id": tid,
                        "rounds_used": used,
                        "max_rounds": max_r,
                    }));
                    return err_resp(400, "ERR_MAX_ROUNDS_EXCEEDED", format!("consult thread {tid:?} reached max_rounds={max_r}"));
                }
                used += 1;
                thread["rounds_used"] = json!(used);
            }
            let msg = json!({
                "kind": "reply",
                "speaker": agent.agent_id,
                "role": agent.role,
                "action": action,
                "text": if action == "say" { text.as_str() } else { "" },
                "evidence": if action == "say" { Value::String(evidence.clone()) } else { Value::Null },
                "evidence_ref": if action == "say" { evidence_ref.clone().unwrap_or(Value::Null) } else { Value::Null },
                "round": used,
                "ts": now_ts(),
            });
            if let Some(msgs) = thread["messages"].as_array_mut() {
                msgs.push(msg.clone());
            }
            (used, max_r, msg)
        };

        for pm_id in self.pm_recipients() {
            let item_id = self.next_id("msg");
            self.deliver(&pm_id, json!({
                "item_id": item_id,
                "kind": "consult_replied",
                "thread_id": tid,
                "from": agent.agent_id,
                "to": pm_id,
                "action": action,
                "verbatim_quote": reply_msg["text"],
                "evidence": reply_msg["evidence"],
                "evidence_ref": reply_msg["evidence_ref"],
                "rounds_used": rounds_used,
                "max_rounds": max_rounds,
                "ts": reply_msg["ts"],
            }));
        }
        self.record_simple("consult_replied", json!({
            "actor": agent.agent_id,
            "thread_id": tid,
            "action": action,
            "rounds_used": rounds_used,
            "max_rounds": max_rounds,
            "evidence": if action == "say" { Value::String(evidence) } else { Value::Null },
            "evidence_ref": if action == "say" { evidence_ref.unwrap_or(Value::Null) } else { Value::Null },
        }));
        self.persist_snapshot();
        (200, json!({
            "ok": true,
            "thread_id": tid,
            "action": action,
            "rounds_used": rounds_used,
            "max_rounds": max_rounds,
        }))
    }

    pub fn handle_post_consult_resolve(&mut self, agent: &AgentInfo, body: &Value) -> (u16, Value) {
        if !PM_ROUTING_ROLES.contains(&agent.role.as_str()) && agent.role != "human" {
            self.record_simple("forbidden_consult_resolve", json!({ "actor": agent.agent_id, "role": agent.role }));
            return err_resp(403, "ERR_FORBIDDEN", format!("role {:?} cannot resolve consult threads", agent.role));
        }
        let tid = body.get("thread_id").and_then(Value::as_str).unwrap_or("");
        let decision = body.get("decision").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if tid.is_empty() || decision.is_empty() {
            return err_resp(400, "ERR_INVALID_ARGS", "thread_id and decision are required");
        }
        if !self.consult_threads.contains_key(tid) {
            return err_resp(404, "ERR_THREAD_NOT_FOUND", format!("thread {tid:?} not found"));
        }
        let source_claim = self.consult_threads[tid]["source_claim"].clone();
        let resolved_claim = body.get("resolved_claim").filter(|v| !v.is_null()).cloned();
        if let Some(ref rc) = resolved_claim {
            if let Err(errs) = check_relay_integrity(&source_claim, rc, &agent.role) {
                return relay_err_resp(errs);
            }
        }
        let ts = now_ts();
        let item_id = self.next_id("msg");
        let (requester, resolution, quote_count, delivery) = {
            let thread = self.consult_threads.get_mut(tid).unwrap();
            let verbatim_quotes: Vec<Value> = match body.get("verbatim_quotes").and_then(Value::as_array) {
                Some(arr) => arr.clone(),
                None => thread["messages"].as_array().map(|msgs| {
                    msgs.iter()
                        .filter(|m| m["kind"] == "reply" && m["action"] == "say"
                            && m["text"].as_str().is_some_and(|s| !s.is_empty()))
                        .map(|m| json!({
                            "speaker": m["speaker"],
                            "text": m["text"],
                            "evidence": m["evidence"],
                            "evidence_ref": m["evidence_ref"],
                        }))
                        .collect()
                }).unwrap_or_default(),
            };
            let res = json!({
                "resolved_by": agent.agent_id,
                "role": agent.role,
                "decision": decision,
                "verbatim_quotes": verbatim_quotes,
                "resolved_claim": resolved_claim,
                "ts": ts,
            });
            thread["status"] = json!("resolved");
            thread["resolution"] = res.clone();
            if let Some(msgs) = thread["messages"].as_array_mut() {
                msgs.push(json!({
                    "kind": "resolve",
                    "speaker": agent.agent_id,
                    "decision": decision,
                    "verbatim_quotes": verbatim_quotes,
                    "ts": ts,
                }));
            }
            let req = thread["requester"].as_str().unwrap_or("").to_string();
            let del = json!({
                "item_id": item_id,
                "kind": "consult_resolved",
                "thread_id": tid,
                "from": agent.agent_id,
                "to": req,
                "project_rev": thread["project_rev"],
                "draft_ref": thread["draft_ref"],
                "decision": decision,
                "verbatim_quotes": verbatim_quotes,
                "card": thread["card"],
                "ts": ts,
            });
            (req, res, verbatim_quotes.len(), del)
        };
        self.deliver(&requester, delivery);
        self.record_simple("consult_resolved", json!({
            "actor": agent.agent_id,
            "thread_id": tid,
            "requester": requester,
            "quote_count": quote_count,
        }));
        self.persist_snapshot();
        (200, json!({
            "ok": true,
            "thread_id": tid,
            "requester": requester,
            "status": "resolved",
            "resolution": resolution,
        }))
    }

    pub fn studio_resolve_consult(&mut self, body: &Value) -> (u16, Value) {
        let human = AgentInfo {
            agent_id: "human".to_string(),
            role: "human".to_string(),
            scope_id: "studio".to_string(),
        };
        self.handle_post_consult_resolve(&human, body)
    }

    pub fn agent_info(&self, agent_id: &str) -> Option<AgentInfo> {
        self.agents.get(agent_id).cloned()
    }

    pub fn record_run_start(&mut self, run_id: &str, mode: &str, brief: &str, canvas: &Value) {
        let ts = now_ts();
        self.run_controls.insert(run_id.to_string(), json!({
            "run_id": run_id,
            "state": "running",
            "mode": mode,
            "brief": brief,
            "canvas": canvas,
            "gate": Value::Null,
            "repairs": [],
            "updated_at": ts,
        }));
        self.record_simple("project_started", json!({
            "run_id": run_id,
            "mode": mode,
        }));
        self.persist_snapshot();
    }

    fn ensure_run_control(&mut self, run_id: &str, ts: f64) -> &mut Value {
        self.run_controls.entry(run_id.to_string()).or_insert_with(|| json!({
            "run_id": run_id,
            "state": "running",
            "gate": Value::Null,
            "repairs": [],
            "updated_at": ts,
        }))
    }

    pub fn record_wave_dispatch(&mut self, run_id: &str, wave: u64, agent_ids: &[String]) {
        if run_id.trim().is_empty() || agent_ids.is_empty() {
            return;
        }
        let mut expected: Vec<Value> = Vec::new();
        for id in agent_ids {
            let trimmed = id.trim();
            if !trimmed.is_empty() && !expected.iter().any(|v| v.as_str() == Some(trimmed)) {
                expected.push(json!(trimmed));
            }
        }
        if expected.is_empty() {
            return;
        }
        let ts = now_ts();
        let entry = self.ensure_run_control(run_id, ts);
        let current_state = entry.get("state").and_then(Value::as_str).unwrap_or("running");
        if current_state != "paused" && current_state != "aborted" {
            entry["state"] = json!("running");
        }
        entry["wave"] = json!(wave);
        entry["expected_agents"] = Value::Array(expected);
        entry["completed_agents"] = json!([]);
        entry["wave_dispatched_at"] = json!(ts);
        entry["wave_completed"] = json!(false);
        entry["updated_at"] = json!(ts);
        self.persist_snapshot();
    }

    pub fn on_worker_receipt(
        &mut self,
        agent_id: &str,
        role: &str,
        status: &str,
        receipt_id: &str,
        thread_id: Option<&str>,
        supervision_mode: &str,
    ) -> Option<Value> {
        // Anti-storm guard: PM's own receipts never wake PM.
        if role == "pm" || agent_id == "pm" {
            return None;
        }
        if status == "needs_decision" {
            let mut preferred: Option<String> = None;
            let mut fallback: Option<String> = None;
            for (rid, ctrl) in &self.run_controls {
                let st = ctrl.get("state").and_then(Value::as_str).unwrap_or("");
                if st == "paused" || st == "aborted" {
                    continue;
                }
                let contains = ctrl
                    .get("expected_agents")
                    .and_then(Value::as_array)
                    .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some(agent_id)));
                if contains {
                    preferred = Some(rid.clone());
                    break;
                }
                if fallback.is_none() {
                    fallback = Some(rid.clone());
                }
            }
            let run_id = preferred.or(fallback)?;
            return Some(json!({
                "reason": "consult_opened",
                "run_id": run_id,
                "thread_id": thread_id,
                "actor": agent_id,
                "receipt_id": receipt_id,
            }));
        }
        if status != "done_my_part" && status != "unverified_handoff" {
            return None;
        }

        let matched_run_id = self
            .run_controls
            .iter()
            .find(|(_, ctrl)| {
                ctrl.get("state").and_then(Value::as_str) == Some("running")
                    && ctrl.get("wave_completed").and_then(Value::as_bool) != Some(true)
                    && ctrl
                        .get("expected_agents")
                        .and_then(Value::as_array)
                        .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some(agent_id)))
            })
            .map(|(rid, _)| rid.clone())?;

        let ts = now_ts();
        let (all_done, wave, completed_ids) = {
            let ctrl = self.run_controls.get_mut(&matched_run_id)?;
            let str_list = |v: &Value, key: &str| -> Vec<String> {
                v.get(key)
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_string).collect())
                    .unwrap_or_default()
            };
            let expected = str_list(ctrl, "expected_agents");
            let mut completed = str_list(ctrl, "completed_agents");
            if !completed.iter().any(|id| id == agent_id) {
                completed.push(agent_id.to_string());
            }
            let done = !expected.is_empty() && expected.iter().all(|id| completed.iter().any(|c| c == id));
            ctrl["completed_agents"] = Value::Array(completed.iter().map(|s| json!(s)).collect());
            ctrl["updated_at"] = json!(ts);
            if done {
                ctrl["wave_completed"] = json!(true);
            }
            let w = ctrl.get("wave").and_then(Value::as_u64).unwrap_or(1);
            (done, w, completed)
        };

        if !all_done {
            self.persist_snapshot();
            return None;
        }

        let gate = if supervision_mode == "confirm_lead"
            && completed_ids.iter().any(|id| {
                self.agents.get(id).is_some_and(|a| a.role == "lead")
            })
        {
            Some("confirm_lead")
        } else if supervision_mode == "confirm_final"
            && completed_ids.iter().any(|id| {
                self.agents
                    .get(id)
                    .is_some_and(|a| a.role == "reviewer" || a.role == "executor")
            })
        {
            Some("confirm_final")
        } else {
            None
        };

        if let Some(gate_name) = gate {
            if let Some(ctrl) = self.run_controls.get_mut(&matched_run_id) {
                ctrl["state"] = json!("awaiting_gate");
                ctrl["gate"] = json!(gate_name);
                ctrl["updated_at"] = json!(ts);
            }
            self.record_simple("gate_pending", json!({
                "run_id": matched_run_id,
                "wave": wave,
                "gate": gate_name,
                "completed_agents": completed_ids,
            }));
            self.persist_snapshot();
            return None;
        }

        let item_id = self.next_id("msg");
        let review_queue_size = self.review_queue.len();
        self.deliver("pm", json!({
            "item_id": item_id,
            "kind": "wave_completed",
            "run_id": matched_run_id,
            "wave": wave,
            "completed_agents": completed_ids,
            "review_queue_size": review_queue_size,
            "ts": ts,
        }));
        self.record_simple("wave_completed", json!({
            "run_id": matched_run_id,
            "wave": wave,
            "completed_agents": completed_ids,
            "review_queue_size": review_queue_size,
        }));
        self.persist_snapshot();
        Some(json!({
            "reason": "wave_completed",
            "run_id": matched_run_id,
            "wave": wave,
            "completed_agents": completed_ids,
        }))
    }

    pub fn handle_post_run_action(&mut self, run_id: &str, body: &Value) -> (u16, Value) {
        let action = body.get("action").and_then(Value::as_str).unwrap_or("").trim();
        if run_id.trim().is_empty() || !RUN_ACTIONS.contains(&action) {
            return err_resp(400, "ERR_INVALID_ARGS", format!("action must be one of {RUN_ACTIONS:?}"));
        }
        let ts = now_ts();
        let entry = self.ensure_run_control(run_id, ts);
        let new_state = match action {
            "pause" => "paused",
            "resume" => "running",
            "abort" => "aborted",
            "approve_gate" => "running",
            "repair_block" => "repair_queued",
            _ => "running",
        };
        entry["state"] = json!(new_state);
        entry["last_action"] = json!(action);
        entry["updated_at"] = json!(ts);
        if let Some(gate) = body.get("gate").filter(|v| !v.is_null()) {
            entry["gate"] = gate.clone();
        }
        if let Some(reason) = body.get("reason").filter(|v| !v.is_null()) {
            entry["reason"] = reason.clone();
        }
        if action == "repair_block" {
            let repair = json!({
                "block_id": body.get("block_id").or_else(|| body.get("blockId")).cloned().unwrap_or(Value::Null),
                "reason": body.get("reason").cloned().unwrap_or(Value::Null),
                "ts": ts,
            });
            if let Some(arr) = entry["repairs"].as_array_mut() {
                arr.push(repair);
            }
        }
        let snapshot = entry.clone();
        let approved_gate = if action == "approve_gate" {
            Some((
                snapshot.get("gate").cloned().unwrap_or(Value::Null),
                snapshot.get("reason").cloned().unwrap_or(Value::Null),
            ))
        } else {
            None
        };
        if let Some((gate_val, reason_val)) = approved_gate {
            let item_id = self.next_id("msg");
            self.deliver("pm", json!({
                "item_id": item_id,
                "kind": "gate_approved",
                "run_id": run_id,
                "gate": gate_val,
                "reason": reason_val,
                "ts": ts,
            }));
        }
        self.record_simple("run_control_action", json!({
            "run_id": run_id,
            "action": action,
            "state": new_state,
        }));
        self.persist_snapshot();
        (200, json!({ "ok": true, "run_id": run_id, "action": action, "control": snapshot }))
    }

    pub fn run_status_summary(&self) -> Value {
        json!({
            "handoffCount": self.handoffs.len(),
            "receiptCount": self.receipts.len(),
            "consultCount": self.consult_threads.len(),
            "reviewQueueSize": self.review_queue.len(),
            "runControls": self.run_controls,
        })
    }

    pub fn studio_overview(&self, settings: Value, doctor: Value) -> Value {
        // Strictly redacted: NEVER include agent tokens, admin token, or studio token.
        let agents: Vec<Value> = self.agents.values()
            .filter(|a| a.agent_id != "__admin__")
            .map(AgentInfo::to_json)
            .collect();
        let mut threads: Vec<Value> = self.consult_threads.values().cloned().collect();
        threads.sort_by(|a, b| {
            a.get("thread_id").and_then(Value::as_str).unwrap_or("")
                .cmp(b.get("thread_id").and_then(Value::as_str).unwrap_or(""))
        });
        json!({
            "ok": true,
            "settings": settings,
            "doctor": doctor,
            "agents": agents,
            "handoffs": self.handoffs,
            "receipts": self.receipts,
            "consult_threads": threads,
            "review_queue": self.review_queue,
            "run_controls": self.run_controls,
            "event_count": self.events.len(),
        })
    }
}
