//! Bounded cross-harness concurrent worker dispatcher.
//! Uses only stdlib (`std::process::Command`, `std::net::TcpStream`, `Condvar`),
//! zero unsafe, zero shell string interpolation, and strictly scoped worker env.

use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::coord_state::{CoordState, EventBus};

const MAX_LOG_TAIL_BYTES: usize = 8192;
static JOB_SEQ: AtomicU64 = AtomicU64::new(1);

fn now_ts() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_millis() as f64) / 1000.0)
        .unwrap_or(0.0)
}

fn find_in_path(names: &[&str]) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn resolve_cmd_override(settings: &Value, key: &str, env_key: &str) -> Option<PathBuf> {
    if let Some(cmd) = settings
        .pointer(&format!("/harnessBinaries/{key}/cmd"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(PathBuf::from(cmd));
    }
    if let Ok(env_val) = std::env::var(env_key) {
        let trimmed = env_val.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn resolve_bin(settings: &Value, key: &str, env_key: &str, names: &[&str]) -> (Option<PathBuf>, &'static str) {
    if let Some(p) = resolve_cmd_override(settings, key, env_key) {
        return (Some(p), "configured");
    }
    if let Some(p) = find_in_path(names) {
        return (Some(p), "path");
    }
    (None, "missing")
}

fn resolve_dsh_bin(settings: &Value) -> (Option<PathBuf>, &'static str) {
    let found = resolve_bin(settings, "dsh", "DSH_CLI_BIN", &["dsh.cmd", "dsh.exe", "dsh"]);
    if found.0.is_some() {
        return found;
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let candidate = PathBuf::from(local)
            .join("Programs")
            .join("DeepSeek Harness")
            .join("resources")
            .join("runtime")
            .join("cli")
            .join("bin")
            .join("dsh.cmd");
        if candidate.is_file() {
            return (Some(candidate), "localappdata");
        }
    }
    (None, "missing")
}

#[cfg(windows)]
fn probe_codex_appx() -> Option<PathBuf> {
    let mut child = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "(Get-AppxPackage -Name 'OpenAI.Codex' -ErrorAction SilentlyContinue | Select-Object -First 1).InstallLocation",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if child.try_wait().ok()?.is_some() {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let out = child.wait_with_output().ok()?;
    let loc = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if loc.is_empty() {
        return None;
    }
    let candidate = PathBuf::from(loc).join("app").join("resources").join("codex.exe");
    candidate.is_file().then_some(candidate)
}

#[cfg(not(windows))]
fn probe_codex_appx() -> Option<PathBuf> {
    None
}

fn resolve_codex_bin(settings: &Value) -> (Option<PathBuf>, &'static str) {
    let found = resolve_bin(settings, "codex", "CODEX_CLI_BIN", &["codex.exe", "codex.cmd", "codex"]);
    if found.0.is_some() {
        return found;
    }
    if let Some(p) = probe_codex_appx() {
        return (Some(p), "appx");
    }
    (None, "missing")
}

fn resolve_agy_bin(settings: &Value) -> (Option<PathBuf>, &'static str) {
    resolve_bin(settings, "agy", "AGY_CLI_BIN", &["agy.exe", "agy.cmd", "agy"])
}

fn resolve_claude_bin(settings: &Value) -> (Option<PathBuf>, &'static str) {
    resolve_bin(settings, "claude", "CLAUDE_CLI_BIN", &["claude.exe", "claude.cmd", "claude"])
}

fn agy_conv_ready() -> bool {
    let addr = std::env::var("ANTIGRAVITY_LS_ADDRESS").unwrap_or_default();
    let csrf = std::env::var("ANTIGRAVITY_CSRF_TOKEN").unwrap_or_default();
    !addr.trim().is_empty() && !csrf.trim().is_empty()
}

fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}

fn is_sensitive_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("key")
        || lower.contains("token")
        || lower.contains("secret")
        || lower.contains("password")
        || lower.contains("cookie")
        || lower.contains("sk-")
}

fn clean_yaml_scalar(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some((head, _)) = s.split_once('#') {
        s = head.trim();
    }
    let s = s.trim_matches('"').trim_matches('\'').trim();
    if s.is_empty() || s.starts_with('@') || s.contains(' ') {
        return None;
    }
    Some(s.to_string())
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if !list.iter().any(|existing| existing == &item) {
        list.push(item);
    }
}

fn finalize_models(default_model: Option<String>, raw_models: Vec<String>) -> (Vec<String>, Option<String>) {
    let mut out = Vec::new();
    if let Some(ref def) = default_model {
        push_unique(&mut out, def.clone());
    }
    for m in raw_models {
        push_unique(&mut out, m);
    }
    (out, default_model)
}

fn dsh_home_dir() -> Option<PathBuf> {
    std::env::var_os("DSH_HOME")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .or_else(|| user_home_dir().map(|h| h.join(".dsh")))
}

fn parse_dsh_yaml(
    content: &str,
    default_model: &mut Option<String>,
    found_models: &mut Vec<String>,
    providers: &mut HashMap<String, String>,
) {
    let mut in_default_model = false;
    let mut default_indent: usize = 0;
    let mut in_providers = false;
    let mut providers_indent: usize = 0;
    let mut current_provider: Option<String> = None;
    let mut provider_indent: usize = 0;
    let mut in_models_list = false;
    let mut models_indent: usize = 0;

    for line in content.lines() {
        if is_sensitive_line(line) {
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();

        if in_default_model && indent <= default_indent && !trimmed.contains("agent-default-model") {
            in_default_model = false;
        }
        if in_providers && indent <= providers_indent {
            in_providers = false;
            current_provider = None;
            in_models_list = false;
        }
        if in_models_list && indent <= models_indent && !trimmed.starts_with('-') {
            in_models_list = false;
        }
        if in_providers && current_provider.is_some() && indent <= provider_indent {
            current_provider = None;
            in_models_list = false;
        }

        if trimmed.contains("agent-default-model") || trimmed.contains("dsh-agent-default-model") {
            if !in_default_model {
                in_default_model = true;
                default_indent = indent;
            }
            continue;
        }
        if in_default_model && default_model.is_none() {
            if let Some(rest) = trimmed.strip_prefix("model:") {
                if let Some(val) = clean_yaml_scalar(rest) {
                    *default_model = Some(val);
                }
            }
        }

        if trimmed == "providers:" {
            in_providers = true;
            providers_indent = indent;
            current_provider = None;
            in_models_list = false;
            continue;
        }
        if in_providers && current_provider.is_none() && indent > providers_indent {
            if let Some(name) = trimmed.strip_suffix(':').filter(|_| !trimmed.starts_with('-')) {
                if let Some(prov) = clean_yaml_scalar(name) {
                    current_provider = Some(prov);
                    provider_indent = indent;
                }
            }
            continue;
        }

        if let Some(after) = trimmed.strip_prefix("models:") {
            if after.trim().is_empty() {
                in_models_list = true;
                models_indent = indent;
            }
            continue;
        }
        if in_models_list && indent > models_indent {
            if let Some(rest) = trimmed.strip_prefix("- id:") {
                if let Some(val) = clean_yaml_scalar(rest) {
                    if let Some(ref prov) = current_provider {
                        providers.entry(val.clone()).or_insert_with(|| prov.clone());
                    }
                    push_unique(found_models, val);
                }
            }
        }
    }
}

fn resolve_dsh_provider(model: &str) -> String {
    if model == "deepseek-flash" {
        return "deepseek-account".to_string();
    }
    if let Some(home) = dsh_home_dir() {
        let patch_path = home.join("profiles").join("desktop").join("cordis.patch.yml");
        if let Ok(content) = std::fs::read_to_string(&patch_path) {
            let mut def = None;
            let mut models = Vec::new();
            let mut providers = HashMap::new();
            parse_dsh_yaml(&content, &mut def, &mut models, &mut providers);
            if let Some(prov) = providers.get(model) {
                return prov.clone();
            }
        }
    }
    "deepseek-account".to_string()
}

fn discover_dsh_models() -> (Vec<String>, Option<String>, &'static str) {
    let Some(home) = dsh_home_dir() else {
        return (Vec::new(), None, "none");
    };
    let candidates = [
        home.join("profiles").join("desktop").join("cordis.patch.yml"),
        home.join("profiles").join("headless").join("cordis.patch.yml"),
        home.join("profiles").join("desktop").join("cordis.yml"),
    ];

    let mut default_model: Option<String> = None;
    let mut found_models: Vec<String> = Vec::new();
    let mut providers: HashMap<String, String> = HashMap::new();
    for path in candidates {
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        parse_dsh_yaml(&content, &mut default_model, &mut found_models, &mut providers);
    }

    let (models, def) = finalize_models(default_model, found_models);
    let src = if models.is_empty() && def.is_none() { "none" } else { "~/.dsh/profiles" };
    (models, def, src)
}

fn discover_codex_models() -> (Vec<String>, Option<String>, &'static str) {
    let codex_home = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .or_else(|| user_home_dir().map(|h| h.join(".codex")));
    let Some(home) = codex_home else {
        return (Vec::new(), None, "none");
    };

    let mut default_model: Option<String> = None;
    let mut cache_models: Vec<String> = Vec::new();
    let mut from_cache = false;

    let cache_path = home.join("models_cache.json");
    if let Ok(raw) = std::fs::read(&cache_path) {
        if let Ok(parsed) = serde_json::from_slice::<Value>(&raw) {
            if let Some(arr) = parsed.get("models").and_then(Value::as_array) {
                for item in arr {
                    let m = item
                        .get("slug")
                        .or_else(|| item.get("id"))
                        .or_else(|| item.get("name"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    if let Some(val) = m {
                        push_unique(&mut cache_models, val.to_string());
                    }
                }
                from_cache = !cache_models.is_empty();
            }
        }
    }

    let config_path = home.join("config.toml");
    if let Ok(content) = std::fs::read_to_string(&config_path) {
        for line in content.lines() {
            if is_sensitive_line(line) {
                continue;
            }
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                // Only inspect top-level keys before the first TOML section header.
                break;
            }
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                if k.trim() == "model" {
                    if let Some(val) = clean_yaml_scalar(v) {
                        default_model = Some(val);
                    }
                }
            }
        }
    }

    let has_config_default = default_model.is_some();
    let (models, def) = finalize_models(default_model, cache_models);
    let src = if from_cache {
        "~/.codex/models_cache.json"
    } else if has_config_default {
        "~/.codex/config.toml"
    } else {
        "none"
    };
    (models, def, src)
}

fn discover_claude_models() -> (Vec<String>, Option<String>, &'static str) {
    let Some(home) = user_home_dir() else {
        return (Vec::new(), None, "none");
    };
    let settings_path = home.join(".claude").join("settings.json");
    let Ok(raw) = std::fs::read(&settings_path) else {
        return (Vec::new(), None, "none");
    };
    let Ok(parsed) = serde_json::from_slice::<Value>(&raw) else {
        return (Vec::new(), None, "none");
    };
    if let Some(model) = parsed
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return (vec![model.to_string()], Some(model.to_string()), "~/.claude/settings.json");
    }
    (Vec::new(), None, "none")
}

pub fn probe_harnesses(settings: &Value) -> Value {
    let (dsh_path, dsh_src) = resolve_dsh_bin(settings);
    let (codex_path, codex_src) = resolve_codex_bin(settings);
    let (agy_path, agy_src) = resolve_agy_bin(settings);
    let (claude_path, claude_src) = resolve_claude_bin(settings);
    let custom_cmd = settings
        .pointer("/harnessBinaries/custom/cmd")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let agy_conv_ok = agy_conv_ready();

    let (dsh_models, dsh_default, dsh_models_src) = discover_dsh_models();
    let (codex_models, codex_default, codex_models_src) = discover_codex_models();
    let (claude_models, claude_default, claude_models_src) = discover_claude_models();
    let (agy_conv_models, agy_conv_default, agy_conv_models_src) = if agy_conv_ok {
        (vec!["flash", "pro", "flash_lite"], json!("flash"), "antigravity-conversation-service")
    } else {
        (Vec::new(), Value::Null, "unavailable")
    };
    let agy_ready = agy_path.is_some();

    let dsh_bin = dsh_path.map(|p| p.display().to_string());
    let codex_bin = codex_path.map(|p| p.display().to_string());
    let agy_bin = agy_path.map(|p| p.display().to_string());
    let claude_bin = claude_path.map(|p| p.display().to_string());
    let custom_bin = if custom_cmd.is_empty() { Value::Null } else { json!(custom_cmd) };

    json!({
        "host": {
            "ready": true,
            "source": "builtin",
            "path": Value::Null,
            "bin": Value::Null,
            "models": [],
            "defaultModel": Value::Null,
            "modelsSource": "host_session",
            "note": "Runs in the active host agent session."
        },
        "dsh": {
            "ready": dsh_bin.is_some(),
            "source": dsh_src,
            "path": dsh_bin,
            "bin": dsh_bin,
            "models": dsh_models,
            "defaultModel": dsh_default,
            "modelsSource": dsh_models_src,
            "note": if dsh_bin.is_some() { "DeepSeek Harness CLI detected." } else { "DeepSeek Harness CLI not found." }
        },
        "codex": {
            "ready": codex_bin.is_some(),
            "source": codex_src,
            "path": codex_bin,
            "bin": codex_bin,
            "models": codex_models,
            "defaultModel": codex_default,
            "modelsSource": codex_models_src,
            "note": if codex_bin.is_some() { "Codex CLI detected." } else { "Codex CLI not found." }
        },
        "agy": {
            "ready": agy_ready,
            "source": agy_src,
            "path": agy_bin,
            "bin": agy_bin,
            "models": [],
            "defaultModel": Value::Null,
            "modelsSource": if agy_ready { "agy-cli" } else { "not_installed" },
            "note": if agy_ready { "Antigravity CLI detected." } else { "Antigravity CLI not installed." }
        },
        "agy-conv": {
            "ready": agy_conv_ok,
            "source": if agy_conv_ok { "env" } else { "missing" },
            "path": Value::Null,
            "bin": Value::Null,
            "models": agy_conv_models,
            "defaultModel": agy_conv_default,
            "modelsSource": agy_conv_models_src,
            "note": if agy_conv_ok { "Antigravity conversation service available." } else { "Antigravity conversation env vars not set." }
        },
        "claude": {
            "ready": claude_bin.is_some(),
            "source": claude_src,
            "path": claude_bin,
            "bin": claude_bin,
            "models": claude_models,
            "defaultModel": claude_default,
            "modelsSource": claude_models_src,
            "note": if claude_bin.is_some() { "Claude CLI detected." } else { "Claude CLI not found." }
        },
        "custom": {
            "ready": !custom_cmd.is_empty(),
            "source": if !custom_cmd.is_empty() { "configured" } else { "missing" },
            "path": custom_bin,
            "bin": custom_bin,
            "models": [],
            "defaultModel": Value::Null,
            "modelsSource": "custom_manual",
            "note": if !custom_cmd.is_empty() { "Custom harness command configured." } else { "Custom harness command not configured." }
        },
    })
}

fn str_vec(val: Option<&Value>) -> Vec<String> {
    val.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Clone)]
pub struct WorkerLaunchRequest {
    pub harness: String,
    pub model: String,
    pub preset: String,
    pub extra_args: Vec<String>,
    pub agent_id: String,
    pub role: String,
    pub scope_id: String,
    pub dispatch_id: String,
    pub run_id: String,
    pub control_plane_url: String,
    pub agent_token: String,
    pub wakeup_prompt: String,
    pub timeout_sec: u64,
    pub max_parallel: usize,
    pub harness_binaries: Value,
}

impl WorkerLaunchRequest {
    pub fn from_wakeup(wakeup: &Value, settings: &Value, run_id: &str) -> Self {
        let harness = wakeup
            .get("harness")
            .or_else(|| wakeup.get("route"))
            .and_then(Value::as_str)
            .unwrap_or("dsh")
            .trim()
            .to_string();
        let timeout_sec = settings
            .pointer("/concurrency/defaultTimeoutSec")
            .and_then(Value::as_u64)
            .unwrap_or(300)
            .clamp(15, 3600);
        let max_parallel = settings
            .pointer("/concurrency/maxParallelWorkers")
            .and_then(Value::as_u64)
            .unwrap_or(3)
            .clamp(1, 12) as usize;
        Self {
            harness,
            model: wakeup.get("model").and_then(Value::as_str).unwrap_or("").trim().to_string(),
            preset: wakeup.get("preset").and_then(Value::as_str).unwrap_or("").trim().to_string(),
            extra_args: str_vec(wakeup.get("extraArgs")),
            agent_id: wakeup.get("agent_id").and_then(Value::as_str).unwrap_or("").to_string(),
            role: wakeup.get("role").and_then(Value::as_str).unwrap_or("").to_string(),
            scope_id: wakeup.get("scope_id").and_then(Value::as_str).unwrap_or("global").to_string(),
            dispatch_id: wakeup.get("dispatch_id").and_then(Value::as_str).unwrap_or("").to_string(),
            run_id: run_id.to_string(),
            control_plane_url: wakeup.get("control_plane_url").and_then(Value::as_str).unwrap_or("").to_string(),
            agent_token: wakeup.get("token").and_then(Value::as_str).unwrap_or("").to_string(),
            wakeup_prompt: wakeup.get("wakeup_prompt").and_then(Value::as_str).unwrap_or("").to_string(),
            timeout_sec,
            max_parallel,
            harness_binaries: settings.get("harnessBinaries").cloned().unwrap_or_else(|| json!({})),
        }
    }
}

#[derive(Clone)]
struct JobRecord {
    job_id: String,
    harness: String,
    model: String,
    preset: String,
    agent_id: String,
    role: String,
    scope_id: String,
    dispatch_id: String,
    run_id: String,
    status: String,
    pid: Option<u32>,
    exit_code: Option<i32>,
    error: Option<String>,
    log_path: PathBuf,
    queued_at: f64,
    started_at: Option<f64>,
    finished_at: Option<f64>,
    kill_flag: Arc<AtomicBool>,
}

impl JobRecord {
    /// Strictly redacted: NEVER includes agent_token or wakeup_prompt.
    fn to_summary(&self) -> Value {
        json!({
            "job_id": self.job_id,
            "harness": self.harness,
            "model": self.model,
            "preset": self.preset,
            "agent_id": self.agent_id,
            "role": self.role,
            "scope_id": self.scope_id,
            "dispatch_id": self.dispatch_id,
            "run_id": self.run_id,
            "status": self.status,
            "pid": self.pid,
            "exit_code": self.exit_code,
            "error": self.error,
            "queued_at": self.queued_at,
            "started_at": self.started_at,
            "finished_at": self.finished_at,
        })
    }
}

struct DispatcherInner {
    running: usize,
    jobs: HashMap<String, JobRecord>,
    order: VecDeque<String>,
}

pub struct Dispatcher {
    workspace: PathBuf,
    event_bus: Arc<EventBus>,
    coord: Arc<Mutex<CoordState>>,
    inner: Mutex<DispatcherInner>,
    cv: Condvar,
}

impl Dispatcher {
    pub fn new(workspace: PathBuf, event_bus: Arc<EventBus>, coord: Arc<Mutex<CoordState>>) -> Arc<Self> {
        Arc::new(Self {
            workspace,
            event_bus,
            coord,
            inner: Mutex::new(DispatcherInner {
                running: 0,
                jobs: HashMap::new(),
                order: VecDeque::new(),
            }),
            cv: Condvar::new(),
        })
    }

    pub fn enqueue(self: &Arc<Self>, req: WorkerLaunchRequest) -> Value {
        let seq = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
        let job_id = format!("job_{}_{}", sanitize_part(&req.agent_id), seq);
        let log_dir = self.workspace.join("cache").join("workers");
        let _ = std::fs::create_dir_all(&log_dir);
        let log_path = log_dir.join(format!("{job_id}.log"));
        let kill_flag = Arc::new(AtomicBool::new(false));
        let now = now_ts();

        let record = JobRecord {
            job_id: job_id.clone(),
            harness: req.harness.clone(),
            model: req.model.clone(),
            preset: req.preset.clone(),
            agent_id: req.agent_id.clone(),
            role: req.role.clone(),
            scope_id: req.scope_id.clone(),
            dispatch_id: req.dispatch_id.clone(),
            run_id: req.run_id.clone(),
            status: "queued".to_string(),
            pid: None,
            exit_code: None,
            error: None,
            log_path: log_path.clone(),
            queued_at: now,
            started_at: None,
            finished_at: None,
            kill_flag: Arc::clone(&kill_flag),
        };
        let summary = record.to_summary();

        if req.harness == "host" {
            let mut rec = record;
            rec.status = "awaiting_host_wakeup".to_string();
            rec.finished_at = Some(now_ts());
            let out = rec.to_summary();
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.jobs.insert(job_id.clone(), rec);
            guard.order.push_back(job_id);
            self.event_bus.publish("worker_queued", out.clone());
            return out;
        }

        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.jobs.insert(job_id.clone(), record);
            guard.order.push_back(job_id.clone());
        }
        self.event_bus.publish("worker_queued", summary.clone());

        let me = Arc::clone(self);
        std::thread::spawn(move || {
            me.run_worker_job(job_id, req, log_path, kill_flag);
        });
        summary
    }

    fn acquire_slot(&self, job_id: &str, max_parallel: usize, run_id: &str, kill_flag: &AtomicBool) -> Result<(), &'static str> {
        let cap = max_parallel.max(1);
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if kill_flag.load(Ordering::SeqCst) {
                return Err("killed");
            }
            if !run_id.is_empty() {
                let (paused, aborted) = self
                    .coord
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_run_paused_or_aborted(run_id);
                if aborted {
                    return Err("aborted");
                }
                if paused {
                    let (g, _) = self
                        .cv
                        .wait_timeout(guard, Duration::from_millis(150))
                        .unwrap_or_else(|e| e.into_inner());
                    guard = g;
                    continue;
                }
            }
            if guard.running < cap {
                guard.running += 1;
                if let Some(rec) = guard.jobs.get_mut(job_id) {
                    rec.status = "running".to_string();
                    rec.started_at = Some(now_ts());
                    self.event_bus.publish("worker_started", rec.to_summary());
                }
                return Ok(());
            }
            let (g, _) = self
                .cv
                .wait_timeout(guard, Duration::from_millis(150))
                .unwrap_or_else(|e| e.into_inner());
            guard = g;
        }
    }

    fn release_slot(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.running = guard.running.saturating_sub(1);
        self.cv.notify_all();
    }

    fn set_pid(&self, job_id: &str, pid: Option<u32>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(rec) = guard.jobs.get_mut(job_id) {
            rec.pid = pid;
        }
    }

    fn finish_job(&self, job_id: &str, status: &str, exit_code: Option<i32>, error: Option<String>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let event_name = match status {
            "finished" => "worker_finished",
            "killed" => "worker_killed",
            _ => "worker_failed",
        };
        if let Some(rec) = guard.jobs.get_mut(job_id) {
            rec.status = status.to_string();
            rec.exit_code = exit_code;
            rec.error = error;
            rec.pid = None;
            rec.finished_at = Some(now_ts());
            let payload = rec.to_summary();
            self.event_bus.publish(event_name, payload);
        }
    }

    fn run_worker_job(
        &self,
        job_id: String,
        req: WorkerLaunchRequest,
        log_path: PathBuf,
        kill_flag: Arc<AtomicBool>,
    ) {
        if let Err(reason) = self.acquire_slot(&job_id, req.max_parallel, &req.run_id, &kill_flag) {
            self.finish_job(&job_id, if reason == "killed" { "killed" } else { "failed" }, None, Some(reason.to_string()));
            return;
        }

        let result = if req.harness == "agy-conv" {
            run_agy_conv(&req, &log_path, &kill_flag)
        } else {
            run_subprocess(self, &job_id, &req, &log_path, &kill_flag)
        };

        self.release_slot();

        match result {
            Ok(code) => {
                if kill_flag.load(Ordering::SeqCst) {
                    self.finish_job(&job_id, "killed", Some(code), Some("killed by request".to_string()));
                } else if code == 0 {
                    self.finish_job(&job_id, "finished", Some(code), None);
                } else {
                    self.finish_job(&job_id, "failed", Some(code), Some(format!("exited with status {code}")));
                }
            }
            Err(err) => {
                let status = if kill_flag.load(Ordering::SeqCst) { "killed" } else { "failed" };
                self.finish_job(&job_id, status, None, Some(err));
            }
        }
    }

    pub fn has_active_job_for_agent(&self, agent_id: &str) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.jobs.values().any(|rec| {
            rec.agent_id == agent_id && (rec.status == "queued" || rec.status == "running")
        })
    }

    pub fn list_jobs(&self) -> Vec<Value> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .order
            .iter()
            .rev()
            .filter_map(|id| guard.jobs.get(id).map(JobRecord::to_summary))
            .collect()
    }

    pub fn job_detail(&self, job_id: &str) -> Option<Value> {
        let (mut detail, log_path) = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let rec = guard.jobs.get(job_id)?;
            (rec.to_summary(), rec.log_path.clone())
        };
        let tail = read_log_tail(&log_path, MAX_LOG_TAIL_BYTES);
        if let Some(obj) = detail.as_object_mut() {
            obj.insert("log_tail".to_string(), Value::String(tail));
        }
        Some(detail)
    }

    pub fn kill_job(&self, job_id: &str) -> (u16, Value) {
        let (kill_flag, pid, status) = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(rec) = guard.jobs.get(job_id) else {
                return (404, json!({ "ok": false, "error": "ERR_JOB_NOT_FOUND", "message": format!("job {job_id:?} not found") }));
            };
            (Arc::clone(&rec.kill_flag), rec.pid, rec.status.clone())
        };
        kill_flag.store(true, Ordering::SeqCst);
        self.cv.notify_all();
        if let Some(pid) = pid {
            kill_pid(pid);
        }
        if status == "queued" {
            self.finish_job(job_id, "killed", None, Some("killed while queued".to_string()));
        }
        (200, json!({ "ok": true, "job_id": job_id, "killed": true }))
    }
}

fn sanitize_part(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('-');
        }
    }
    let t = out.trim_matches('-');
    if t.is_empty() { "worker".to_string() } else { t.to_string() }
}

fn read_log_tail(path: &Path, max_bytes: usize) -> String {
    let Ok(bytes) = std::fs::read(path) else {
        return String::new();
    };
    let start = bytes.len().saturating_sub(max_bytes);
    String::from_utf8_lossy(&bytes[start..]).into_owned()
}

fn kill_pid(pid: u32) {
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn append_common_args(cmd: &mut Command, req: &WorkerLaunchRequest, include_model: bool, trailing_dash: bool) {
    if include_model && !req.model.is_empty() {
        cmd.args(["--model", &req.model]);
    }
    for a in &req.extra_args {
        cmd.arg(a);
    }
    if trailing_dash {
        cmd.arg("-");
    }
}

fn write_dsh_job_patch(workspace: &Path, job_id: &str, model: &str) -> Result<PathBuf, String> {
    let dir = workspace.join("cache").join("workers");
    std::fs::create_dir_all(&dir).map_err(|e| format!("create worker patch dir: {e}"))?;
    let patch_path = dir.join(format!("{job_id}.patch.yml"));
    let resolved_model = if model.trim().is_empty() { "deepseek-flash" } else { model.trim() };
    let resolved_provider = resolve_dsh_provider(resolved_model);
    let content = format!(
        "- id: authorization\n  name: \"@deepseek-ai/dsh-authorization\"\n  disabled: false\n- id: deepseek-account\n  name: \"@deepseek-ai/dsh-deepseek-account\"\n  disabled: false\n- id: credentials\n  name: \"@deepseek-ai/dsh-credentials-local\"\n  disabled: false\n- id: agent-default-model\n  name: \"@deepseek-ai/dsh-agent-default-model\"\n  config:\n    provider: {resolved_provider}\n    model: {resolved_model}\n    reasoningEffort: low\n"
    );
    std::fs::write(&patch_path, content).map_err(|e| format!("write dsh job patch: {e}"))?;
    Ok(patch_path)
}

fn build_command(workspace: &Path, job_id: &str, req: &WorkerLaunchRequest, log_path: &Path) -> Result<Command, String> {
    let settings_view = json!({ "harnessBinaries": req.harness_binaries });
    let mut cmd = match req.harness.as_str() {
        "dsh" => {
            let (Some(bin), _) = resolve_dsh_bin(&settings_view) else {
                return Err("dsh binary not found".to_string());
            };
            let profile = req
                .harness_binaries
                .pointer("/dsh/profile")
                .and_then(Value::as_str)
                .unwrap_or("headless");
            let user_patch_file = req
                .harness_binaries
                .pointer("/dsh/patchFile")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let job_patch_path = write_dsh_job_patch(workspace, job_id, &req.model)?;
            let mut c = Command::new(bin);
            c.args(["--profile", profile]);
            c.args(["--patch", &job_patch_path.display().to_string()]);
            if !user_patch_file.is_empty() && Path::new(user_patch_file).is_file() {
                c.args(["--patch", user_patch_file]);
            }
            c.args(["--json", "--permission-mode", "workspace-write", "--approval-policy", "never"]);
            append_common_args(&mut c, req, false, true);
            c
        }
        "codex" => {
            let (Some(bin), _) = resolve_codex_bin(&settings_view) else {
                return Err("codex binary not found".to_string());
            };
            let sandbox = req
                .harness_binaries
                .pointer("/codex/sandbox")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let msg_file = log_path.with_extension("last.txt");
            let mut c = Command::new(bin);
            c.args([
                "exec",
                "--cd",
                &workspace.display().to_string(),
                "--ephemeral",
                "--no-read-memories",
                "--skip-git-repo-check",
            ]);
            if sandbox.is_empty() || sandbox == "workspace-write" {
                c.arg("--approve-for-me");
            } else {
                c.args(["--sandbox", sandbox]);
            }
            c.args([
                "--json",
                "--output-last-message",
                &msg_file.display().to_string(),
            ]);
            append_common_args(&mut c, req, true, true);
            c
        }
        "agy" => {
            let (Some(bin), _) = resolve_agy_bin(&settings_view) else {
                return Err("agy binary not found".to_string());
            };
            let mut c = Command::new(bin);
            c.args(["-p", "-", "--sandbox", "--dangerously-skip-permissions", "--output-format", "json"]);
            append_common_args(&mut c, req, true, false);
            c
        }
        "claude" => {
            let (Some(bin), _) = resolve_claude_bin(&settings_view) else {
                return Err("claude binary not found".to_string());
            };
            let mut c = Command::new(bin);
            c.args(["-p", "--output-format", "json"]);
            append_common_args(&mut c, req, true, false);
            c
        }
        "custom" => {
            let bin = req
                .harness_binaries
                .pointer("/custom/cmd")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if bin.is_empty() {
                return Err("custom harness cmd is empty".to_string());
            }
            let template = str_vec(req.harness_binaries.pointer("/custom/argsTemplate"));
            let mut c = Command::new(bin);
            for arg in template {
                let substituted = arg
                    .replace("{model}", &req.model)
                    .replace("{preset}", &req.preset)
                    .replace("{agent_id}", &req.agent_id)
                    .replace("{role}", &req.role)
                    .replace("{scope_id}", &req.scope_id)
                    .replace("{dispatch_id}", &req.dispatch_id)
                    .replace("{control_plane_url}", &req.control_plane_url);
                c.arg(substituted);
            }
            append_common_args(&mut c, req, false, false);
            c
        }
        other => return Err(format!("unsupported harness {other:?}")),
    };

    cmd.current_dir(workspace);
    // Strictly scoped worker environment (NEVER admin token).
    cmd.env("UDE_CONTROL_PLANE_URL", &req.control_plane_url);
    cmd.env("UDE_AGENT_ID", &req.agent_id);
    cmd.env("UDE_ROLE", &req.role);
    cmd.env("UDE_BLOCK_ID", &req.scope_id);
    cmd.env("UDE_AGENT_TOKEN", &req.agent_token);
    cmd.env("UDE_DISPATCH_ID", &req.dispatch_id);
    cmd.env("UDE_WORKSPACE", workspace);
    cmd.env_remove("UDE_ADMIN_TOKEN");
    Ok(cmd)
}

fn spawn_with_log(cmd: &mut Command, log_path: &Path) -> Result<Child, String> {
    let stdout_file = std::fs::File::create(log_path).map_err(|e| format!("create log: {e}"))?;
    let stderr_file = stdout_file.try_clone().map_err(|e| format!("clone log: {e}"))?;
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file))
        .spawn()
        .map_err(|e| format!("spawn worker: {e}"))
}

fn run_subprocess(
    dispatcher: &Dispatcher,
    job_id: &str,
    req: &WorkerLaunchRequest,
    log_path: &Path,
    kill_flag: &AtomicBool,
) -> Result<i32, String> {
    let mut cmd = build_command(&dispatcher.workspace, job_id, req, log_path)?;
    let mut child = spawn_with_log(&mut cmd, log_path)?;
    dispatcher.set_pid(job_id, Some(child.id()));

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(req.wakeup_prompt.as_bytes());
        let _ = stdin.flush();
    }

    let deadline = Instant::now() + Duration::from_secs(req.timeout_sec);
    loop {
        if let Some(status) = child.try_wait().map_err(|e| format!("wait worker: {e}"))? {
            return Ok(status.code().unwrap_or(-1));
        }
        if kill_flag.load(Ordering::SeqCst) {
            kill_pid(child.id());
            let _ = child.kill();
            let status = child.wait().map_err(|e| format!("wait killed: {e}"))?;
            return Ok(status.code().unwrap_or(-1));
        }
        if Instant::now() >= deadline {
            kill_pid(child.id());
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("timed out after {}s", req.timeout_sec));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn ls_http_post(addr: &str, csrf: &str, path: &str, body: &Value) -> Result<Value, String> {
    let host_port = addr
        .strip_prefix("http://")
        .unwrap_or(addr)
        .split('/')
        .next()
        .unwrap_or(addr);
    let mut stream = TcpStream::connect(host_port).map_err(|e| format!("connect agy-conv {host_port}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let bytes = serde_json::to_vec(body).map_err(|e| format!("encode body: {e}"))?;
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_port}\r\nContent-Type: application/json\r\nConnect-Protocol-Version: 1\r\nx-codeium-csrf-token: {csrf}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    stream
        .write_all(req.as_bytes())
        .and_then(|_| stream.write_all(&bytes))
        .and_then(|_| stream.flush())
        .map_err(|e| format!("write agy-conv: {e}"))?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| format!("read agy-conv: {e}"))?;
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "malformed agy-conv HTTP response".to_string())?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let parsed: Value = serde_json::from_slice(&raw[split + 4..]).unwrap_or_else(|_| json!({}));
    if status >= 400 {
        return Err(format!("agy-conv HTTP {status}: {parsed}"));
    }
    Ok(parsed)
}

fn run_agy_conv(req: &WorkerLaunchRequest, log_path: &Path, kill_flag: &AtomicBool) -> Result<i32, String> {
    let addr = std::env::var("ANTIGRAVITY_LS_ADDRESS").unwrap_or_default();
    let csrf = std::env::var("ANTIGRAVITY_CSRF_TOKEN").unwrap_or_default();
    if addr.trim().is_empty() || csrf.trim().is_empty() {
        return Err("ANTIGRAVITY_LS_ADDRESS or ANTIGRAVITY_CSRF_TOKEN not set".to_string());
    }
    let create_body = json!({
        "metadata": { "agentId": req.agent_id, "dispatchId": req.dispatch_id },
        "prompt": req.wakeup_prompt,
    });
    let created = ls_http_post(
        addr.trim(),
        csrf.trim(),
        "/product.v1.ConversationService/CreateConversation",
        &create_body,
    )?;
    let _ = std::fs::write(log_path, serde_json::to_string_pretty(&created).unwrap_or_default());
    let conv_id = created
        .get("conversationId")
        .or_else(|| created.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if conv_id.is_empty() {
        return Ok(0);
    }
    let deadline = Instant::now() + Duration::from_secs(req.timeout_sec);
    loop {
        if kill_flag.load(Ordering::SeqCst) {
            return Err("killed".to_string());
        }
        if Instant::now() >= deadline {
            return Err(format!("agy-conv timed out after {}s", req.timeout_sec));
        }
        let st = ls_http_post(
            addr.trim(),
            csrf.trim(),
            "/product.v1.ConversationService/GetConversation",
            &json!({ "conversationId": conv_id }),
        )?;
        let run_state = st
            .get("runState")
            .or_else(|| st.get("status"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if run_state == "RUN_STATE_IDLE" {
            let _ = std::fs::write(log_path, serde_json::to_string_pretty(&st).unwrap_or_default());
            return Ok(0);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_workspace(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ude_dispatcher_test_{label}_{}",
            JOB_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp workspace");
        dir
    }

    fn base_req(harness: &str, model: &str, preset: &str, harness_binaries: Value) -> WorkerLaunchRequest {
        WorkerLaunchRequest {
            harness: harness.to_string(),
            model: model.to_string(),
            preset: preset.to_string(),
            extra_args: Vec::new(),
            agent_id: "w1".to_string(),
            role: "worker".to_string(),
            scope_id: "global".to_string(),
            dispatch_id: "d1".to_string(),
            run_id: "r1".to_string(),
            control_plane_url: "http://127.0.0.1:12345".to_string(),
            agent_token: "tok".to_string(),
            wakeup_prompt: "hi".to_string(),
            timeout_sec: 60,
            max_parallel: 2,
            harness_binaries,
        }
    }

    #[test]
    fn dsh_command_uses_job_patch_without_model_or_preset_flags() {
        let ws = temp_workspace("dsh");
        let log_path = ws.join("cache").join("workers").join("job_test_1.log");
        let req = base_req(
            "dsh",
            "deepseek-flash",
            "coder",
            json!({ "dsh": { "cmd": "dsh-stub", "profile": "headless" } }),
        );
        let cmd = build_command(&ws, "job_test_1", &req, &log_path).expect("build dsh cmd");
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert!(!args.iter().any(|a| a == "--model"), "unexpected --model in {args:?}");
        assert!(!args.iter().any(|a| a == "--preset"), "unexpected --preset in {args:?}");
        let patch_idx = args.iter().position(|a| a == "--patch").expect("missing --patch flag");
        let patch_path = PathBuf::from(&args[patch_idx + 1]);
        assert!(patch_path.ends_with(Path::new("cache").join("workers").join("job_test_1.patch.yml")));
        let patch_text = std::fs::read_to_string(&patch_path).expect("read generated patch");
        assert!(patch_text.contains("id: authorization"));
        assert!(patch_text.contains("id: deepseek-account"));
        assert!(patch_text.contains("id: credentials"));
        assert!(patch_text.contains("id: agent-default-model"));
        assert!(patch_text.contains("provider: deepseek-account"));
        assert!(patch_text.contains("model: deepseek-flash"));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn codex_command_never_combines_sandbox_and_approve_for_me() {
        let ws = temp_workspace("codex");
        let log_path = ws.join("cache").join("workers").join("job_test_2.log");

        let default_req = base_req(
            "codex",
            "gpt-5",
            "",
            json!({ "codex": { "cmd": "codex-stub" } }),
        );
        let default_cmd = build_command(&ws, "job_test_2", &default_req, &log_path).expect("build default codex cmd");
        let default_args: Vec<String> = default_cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert!(default_args.iter().any(|a| a == "--approve-for-me"), "expected --approve-for-me in {default_args:?}");
        assert!(!default_args.iter().any(|a| a == "--sandbox"), "must not combine --sandbox in {default_args:?}");

        let ro_req = base_req(
            "codex",
            "gpt-5",
            "",
            json!({ "codex": { "cmd": "codex-stub", "sandbox": "read-only" } }),
        );
        let ro_cmd = build_command(&ws, "job_test_3", &ro_req, &log_path).expect("build read-only codex cmd");
        let ro_args: Vec<String> = ro_cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert!(ro_args.iter().any(|a| a == "--sandbox"), "expected --sandbox in {ro_args:?}");
        assert!(!ro_args.iter().any(|a| a == "--approve-for-me"), "must not combine --approve-for-me in {ro_args:?}");

        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn dsh_yaml_parsers_extract_default_model_and_provider_mapping_safely() {
        let sample = r#"
- id: agent-default-model
  name: "@deepseek-ai/dsh-agent-default-model"
  config:
    provider: deepseek-account
    model: deepseek-flash
- id: llm-pi-ai
  name: "@deepseek-ai/dsh-llm-pi-ai"
  config:
    providers:
      scnet:
        baseUrl: https://example.invalid/v1
        apiKey: sk-must-be-ignored
        models:
          - id: DeepSeek-V4.1-Flash
            name: V4.1 Flash
"#;
        let mut default_model = None;
        let mut found_models = Vec::new();
        let mut providers = HashMap::new();
        parse_dsh_yaml(sample, &mut default_model, &mut found_models, &mut providers);
        let (models, def) = finalize_models(default_model, found_models);
        assert_eq!(def.as_deref(), Some("deepseek-flash"));
        assert_eq!(models.first().map(String::as_str), Some("deepseek-flash"));
        assert!(models.iter().any(|m| m == "DeepSeek-V4.1-Flash"));

        assert_eq!(providers.get("DeepSeek-V4.1-Flash").map(String::as_str), Some("scnet"));
        assert!(!providers.values().any(|v| v.contains("sk-")));
    }
}
