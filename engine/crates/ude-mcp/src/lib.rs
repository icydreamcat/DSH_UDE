//! M1 MCP server over stdio.
//!
//! Protocol: newline-delimited JSON-RPC 2.0. stdout carries protocol messages
//! only; diagnostics go to stderr. The engine owns the document in memory and
//! writes previews/saves into `UDE_WORKSPACE`.

#![recursion_limit = "512"]

mod trace;
mod lineart;
mod pool;
mod color_seed;
mod region_fill;
mod soft_edges;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, BufRead, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use ude_core::{
    AudioTrack, BlendMode, CanvasFilter, Document, Easing, EffectEntry, FilterEntry, ImageFit,
    ImageSpec, Keyframe, Layer, LayerEffect, LayerKind, LayerSpec, LayerTiming, MAX_CANVAS,
    MAX_LAYERS, MaskSpec, ParticleSpec, PathSpec, Result, SCHEMA_VERSION, TextAlign, TextRun,
    TextSpec, Transform, UdeError, VideoSpec,
};
use ude_encode::psd::{PsdLayerInput, write_psd};
use ude_encode::{ImageFormat, encode_image};
use ude_project::{
    PreviewInfo, Project, auto_relink_assets, bind_plan_assets, ensure_asset_layout,
    missing_assets, relink_asset, replace_shot_src, scan_assets, upgrade_asset_hashes,
    verify_assets,
};
use ude_scene3d::{MaterialGraph, MaterialSpec, Scene3d};
use ude_service::{RenderKind, RenderRequest as ServiceRenderRequest, RenderService, RenderStage};

#[derive(Debug, Clone)]
struct CommandRecord {
    label: String,
    doc: Document,
    revision: u64,
}

#[derive(Debug, Clone)]
struct JobView {
    id: String,
    state: String,
    format: String,
    path: String,
    progress: f32,
    bytes: usize,
    error: Option<String>,
}

impl JobView {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "state": self.state,
            "format": self.format,
            "path": self.path,
            "progress": self.progress,
            "bytes": self.bytes,
            "error": self.error
        })
    }
}

struct JobState {
    view: JobView,
    cancelled: Arc<AtomicBool>,
    children: Arc<Mutex<Vec<Child>>>,
}

#[derive(Clone)]
struct JobQueue {
    inner: Arc<Mutex<JobInner>>,
    budget: usize,
}

#[derive(Default)]
struct JobInner {
    next: u64,
    jobs: HashMap<String, JobState>,
}

impl Default for JobQueue {
    fn default() -> Self { Self { inner: Arc::new(Mutex::new(JobInner::default())), budget: 16 } }
}

impl JobQueue {
    fn create(
        &self,
        format: &str,
        path: &str,
    ) -> Result<(String, Arc<AtomicBool>, Arc<Mutex<Vec<Child>>>)> {
        let mut inner = self.inner.lock().expect("job queue lock");
        if inner.jobs.len() >= self.budget {
            return Err(UdeError::Unsupported(format!(
                "job budget exceeded: {} active of {}", inner.jobs.len(), self.budget
            )));
        }
        inner.next += 1;
        let id = format!("job-{}", inner.next);
        let cancelled = Arc::new(AtomicBool::new(false));
        let children = Arc::new(Mutex::new(Vec::new()));
        inner.jobs.insert(
            id.clone(),
            JobState {
                view: JobView {
                    id: id.clone(),
                    state: "queued".to_string(),
                    format: format.to_string(),
                    path: path.to_string(),
                    progress: 0.0,
                    bytes: 0,
                    error: None,
                },
                cancelled: cancelled.clone(),
                children: children.clone(),
            },
        );
        Ok((id, cancelled, children))
    }

    fn update(&self, id: &str, state: &str, progress: f32, bytes: usize, error: Option<String>) {
        if let Ok(mut inner) = self.inner.lock()
            && let Some(job) = inner.jobs.get_mut(id)
        {
            job.view.state = state.to_string();
            job.view.progress = progress;
            job.view.bytes = bytes;
            job.view.error = error;
        }
    }

    fn snapshot(&self) -> Vec<Value> {
        self.list()
    }

    fn restore(&self, values: &[Value]) {
        let mut inner = self.inner.lock().expect("job queue lock");
        for value in values {
            let Some(id) = value.get("id").and_then(Value::as_str) else { continue; };
            if inner.jobs.contains_key(id) { continue; }
            let view = JobView {
                id: id.to_string(),
                state: "interrupted".to_string(),
                format: value.get("format").and_then(Value::as_str).unwrap_or("png").to_string(),
                path: value.get("path").and_then(Value::as_str).unwrap_or("").to_string(),
                progress: value.get("progress").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                bytes: value.get("bytes").and_then(Value::as_u64).unwrap_or(0) as usize,
                error: Some("session restored; job was interrupted".to_string()),
            };
            if let Some(number) = id.strip_prefix("job-").and_then(|n| n.parse::<u64>().ok()) {
                inner.next = inner.next.max(number);
            }
            inner.jobs.insert(id.to_string(), JobState {
                view,
                cancelled: Arc::new(AtomicBool::new(false)),
                children: Arc::new(Mutex::new(Vec::new())),
            });
        }
    }

    fn get(&self, id: &str) -> Option<Value> {
        self.inner
            .lock()
            .ok()
            .and_then(|inner| inner.jobs.get(id).map(|job| job.view.to_json()))
    }

    fn list(&self) -> Vec<Value> {
        self.inner
            .lock()
            .map(|inner| {
                let mut jobs: Vec<Value> =
                    inner.jobs.values().map(|job| job.view.to_json()).collect();
                jobs.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
                jobs
            })
            .unwrap_or_default()
    }

    fn cancel(&self, id: &str) -> Option<Value> {
        let mut inner = self.inner.lock().ok()?;
        let job = inner.jobs.get_mut(id)?;
        job.cancelled.store(true, Ordering::SeqCst);
        if let Ok(mut children) = job.children.lock() {
            for child in children.iter_mut() {
                let _ = child.kill();
            }
        }
        if matches!(job.view.state.as_str(), "queued" | "running") {
            job.view.state = "cancelled".to_string();
        }
        Some(job.view.to_json())
    }
}

/// One engine session: one document, a lazy GPU renderer, and a workspace root.
#[derive(Clone)]
struct CachedFrame {
    bytes: Vec<u8>,
    mime_type: String,
    report: Value,
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

pub struct Session {
    doc: Option<Document>,
    renderer: Option<RenderService>,
    workspace: Option<PathBuf>,
    revision: u64,
    undo: Vec<CommandRecord>,
    redo: Vec<CommandRecord>,
    jobs: JobQueue,
    /// Last successfully applied design plan; used by shot_compose for
    /// plan-level incremental edits without transferring the full document.
    design_plan: Option<Value>,
    design_concept: Option<Value>,
    vulkan: Option<ude_service::vulkan_bridge::VulkanBridge>,
    selection: Value,
    frames: HashMap<String, CachedFrame>,
    last_render_revision: u64,
    recorder: Option<ude_service::recorder::RecorderService>,
    design_mode: String,
    plan_lock: bool,
    architecture_required: bool,
    manifest_global: Option<Value>,
    manifest_regions: HashMap<String, Value>,
    manifest: Option<Value>,
    manifest_hash: String,
    manifest_accepted: bool,
    manifest_accepted_revision: u64,
    actor_role: String,
    canvas_preset: String,
    settings_source: Option<String>,
    workspace_settings: Option<Value>,
    execution_recipe: Option<Value>,
    recipe_active: bool,
    block_scope: Option<String>,
    protocol_version: String,
}

const HISTORY_LIMIT: usize = 50;

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        let mut session = Self {
            doc: None,
            renderer: None,
            workspace: None,
            revision: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            jobs: JobQueue::default(),
            design_plan: None,
            design_concept: None,
            vulkan: None,
            selection: json!({ "kind": "none", "ids": [] }),
            frames: HashMap::new(),
            last_render_revision: 0,
            recorder: None,
            design_mode: "free".to_string(),
            plan_lock: false,
            architecture_required: false,
            manifest_global: None,
            manifest_regions: HashMap::new(),
            manifest: None,
            manifest_hash: String::new(),
            manifest_accepted: false,
            manifest_accepted_revision: 0,
            actor_role: std::env::var("UDE_AGENT_ROLE").unwrap_or_else(|_| "main".to_string()),
            canvas_preset: "1080p".to_string(),
            settings_source: None,
            workspace_settings: None,
            execution_recipe: None,
            recipe_active: false,
            block_scope: std::env::var("UDE_BLOCK_ID").ok(),
            protocol_version: "legacy".to_string(),
        };
        session.load_workspace_settings();
        session
    }

    /// Test/embedding hook: use an explicit workspace instead of the env var.
    pub fn with_workspace(path: impl Into<PathBuf>) -> Self {
        let mut session = Self {
            doc: None,
            renderer: None,
            workspace: Some(path.into()),
            revision: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            jobs: JobQueue::default(),
            design_plan: None,
            design_concept: None,
            vulkan: None,
            selection: json!({ "kind": "none", "ids": [] }),
            frames: HashMap::new(),
            last_render_revision: 0,
            recorder: None,
            design_mode: "free".to_string(),
            plan_lock: false,
            architecture_required: false,
            manifest_global: None,
            manifest_regions: HashMap::new(),
            manifest: None,
            manifest_hash: String::new(),
            manifest_accepted: false,
            manifest_accepted_revision: 0,
            actor_role: std::env::var("UDE_AGENT_ROLE").unwrap_or_else(|_| "main".to_string()),
            canvas_preset: "1080p".to_string(),
            settings_source: None,
            workspace_settings: None,
            execution_recipe: None,
            recipe_active: false,
            block_scope: std::env::var("UDE_BLOCK_ID").ok(),
            protocol_version: "legacy".to_string(),
        };
        session.load_workspace_settings();
        session
    }

    fn load_workspace_settings(&mut self) {
        let Ok(workspace) = self.workspace() else {
            return;
        };
        let mut candidates = vec![workspace.join("cache").join("ude-settings.json")];
        if let Some(parent) = workspace.parent() {
            candidates.push(parent.join("cache").join("ude-settings.json"));
        }
        let Some(path) = candidates.into_iter().find(|path| path.is_file()) else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            return;
        };
        self.workspace_settings = Some(value.clone());
        if let Some(mode) = value.get("designMode").and_then(Value::as_str) {
            if matches!(mode, "rules" | "free" | "tool") {
                self.design_mode = mode.to_string();
                if mode == "tool" {
                    self.plan_lock = false;
                    self.architecture_required = false;
                }
            }
        }
        if let Some(lock) = value.get("planLock").and_then(Value::as_bool) {
            self.plan_lock = lock;
        }
        if self.design_mode == "tool" {
            self.plan_lock = false;
        }
        self.architecture_required = self.plan_lock;
        if let Some(preset) = value.get("canvasPreset").and_then(Value::as_str) {
            self.canvas_preset = preset.to_string();
        }
        if let Some(cores) = value.get("cpuCores").and_then(Value::as_u64) {
            if (1..=256).contains(&cores) {
                // Set before the first Rayon pool is initialized.
                unsafe {
                    std::env::set_var("RAYON_NUM_THREADS", cores.to_string());
                }
            }
        }
        if let Some(gpu) = value.get("gpuMode").and_then(Value::as_str) {
            unsafe {
                std::env::set_var("UDE_GPU_MODE", gpu);
            }
        }
        if let Some(mb) = value.get("gpuMemoryMb").and_then(Value::as_u64) {
            if (64..=65536).contains(&mb) {
                unsafe {
                    std::env::set_var("UDE_GPU_TEXTURE_BUDGET_MB", mb.to_string());
                }
            }
        }
        self.settings_source = Some(path.display().to_string());
    }

    fn canvas_dimensions(&self) -> (u32, u32) {
        match self.canvas_preset.as_str() {
            "4k" | "4K" => (3840, 2160),
            _ => (1920, 1080),
        }
    }

    fn snapshot(&self) -> Option<Document> {
        self.doc.clone()
    }

    fn commit(&mut self, label: &str, before: Option<Document>) {
        let Some(before) = before else {
            return;
        };
        self.undo.push(CommandRecord {
            label: label.to_string(),
            doc: before,
            revision: self.revision,
        });
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.revision += 1;
        self.autosave();
    }

    fn reset_history(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.revision = 0;
        self.design_plan = None;
    }

    fn undo(&mut self) -> Result<()> {
        let entry = self
            .undo
            .pop()
            .ok_or_else(|| UdeError::InvalidDocument("undo stack is empty".to_string()))?;
        let current = self
            .doc
            .take()
            .ok_or_else(|| UdeError::InvalidDocument("no document".to_string()))?;
        self.redo.push(CommandRecord {
            label: entry.label.clone(),
            doc: current,
            revision: self.revision,
        });
        self.doc = Some(entry.doc);
        self.revision = entry.revision;
        self.design_plan = None;
        self.autosave();
        Ok(())
    }

    fn redo(&mut self) -> Result<()> {
        let entry = self
            .redo
            .pop()
            .ok_or_else(|| UdeError::InvalidDocument("redo stack is empty".to_string()))?;
        let current = self
            .doc
            .take()
            .ok_or_else(|| UdeError::InvalidDocument("no document".to_string()))?;
        self.undo.push(CommandRecord {
            label: entry.label.clone(),
            doc: current,
            revision: self.revision,
        });
        self.doc = Some(entry.doc);
        self.revision = entry.revision;
        self.design_plan = None;
        self.autosave();
        Ok(())
    }

    fn autosave(&self) {
        let (Some(doc), Ok(root)) = (self.doc.as_ref(), self.workspace()) else {
            return;
        };
        let path = root.join("cache").join("autosave.json");
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(doc) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                if path.exists() {
                    let backup = path.with_extension("json.bak");
                    let _ = std::fs::copy(&path, backup);
                    let _ = std::fs::remove_file(&path);
                }
                let _ = std::fs::rename(tmp, path);
            }
        }
    }

    fn workspace(&self) -> Result<PathBuf> {
        if let Some(path) = &self.workspace {
            return Ok(path.clone());
        }
        match std::env::var("UDE_WORKSPACE") {
            Ok(value) if !value.trim().is_empty() => Ok(PathBuf::from(value)),
            _ => {
                // Portable fallback: walk up to the repository root, then
                // place output beside it. This keeps generated files outside
                // engine/ and never writes into the checkout.
                let cwd = std::env::current_dir().map_err(|_| UdeError::WorkspaceNotSet)?;
                for ancestor in cwd.ancestors() {
                    if ancestor.join("engine").join("Cargo.toml").is_file() {
                        let workspace = ancestor.parent().unwrap_or(ancestor);
                        let output = workspace.join("output");
                        let _ = std::fs::create_dir_all(output.join("cache"));
                        return Ok(output);
                    }
                }
                Err(UdeError::WorkspaceNotSet)
            }
        }
    }

    fn require_doc(&self) -> Result<&Document> {
        self.doc.as_ref().ok_or_else(|| {
            UdeError::InvalidDocument("no document; call doc_create first".to_string())
        })
    }

    fn require_doc_mut(&mut self) -> Result<&mut Document> {
        self.doc.as_mut().ok_or_else(|| {
            UdeError::InvalidDocument("no document; call doc_create first".to_string())
        })
    }

    fn resolve_workspace_path(&self, requested: Option<&str>, default: &str) -> Result<PathBuf> {
        let root = self.workspace()?;
        let relative = requested.unwrap_or(default);
        let path = Path::new(relative);
        if path.is_absolute() {
            return Err(UdeError::PathEscape(relative.to_string()));
        }
        if path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            return Err(UdeError::PathEscape(relative.to_string()));
        }
        Ok(root.join(path))
    }
}

/// Render one frame from a document snapshot to a PNG file.
/// Used by the isolated worker process for hard cancellation.
pub fn render_frame_file(
    doc_path: &Path,
    output_path: &Path,
    frame: u32,
    scale: f32,
    base_dir: &Path,
) -> Result<()> {
    let text = std::fs::read_to_string(doc_path)?;
    let mut document: Document = serde_json::from_str(&text)?;
    document.ensure_ids();
    let evaluated = document.evaluate(frame)?;
    let renderer = RenderService::new()?;
    let output = renderer.render_document(
        &evaluated,
        &ServiceRenderRequest {
            kind: RenderKind::Preview,
            scale,
            stage: ude_service::RenderStage::Final,
        },
        base_dir,
    )?;
    let bytes = encode_image(
        ImageFormat::Png,
        output.width,
        output.height,
        &output.rgba,
        None,
    )?;
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(output_path, bytes)?;
    Ok(())
}

/// Run the stdio MCP server until EOF.
pub fn serve_stdio() -> Result<()> {
    let stdin = io::stdin();
    let mut service = EngineService::new();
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
    session.protocol_version = if is_modern_request(&params) {
        MODERN_PROTOCOL_VERSION.to_string()
    } else {
        "legacy".to_string()
    };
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

const MODERN_PROTOCOL_VERSION: &str = "2026-07-28";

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

fn active_toolset() -> String {
    std::env::var("UDE_TOOLSET")
        .unwrap_or_else(|_| "all".to_string())
        .to_ascii_lowercase()
}

fn toolset_names() -> &'static [&'static str] {
    &[
        "all", "design", "session", "project", "audio", "output", "scene3d",
    ]
}

fn tool_in_toolset(name: &str, toolset: &str) -> bool {
    if toolset == "all" {
        return true;
    }
    if toolset == "scene3d" {
        return matches!(
            name,
            "scene3d_preview" | "scene3d_vulkan_preview" | "scene3d_vulkan_add"
        );
    }
    let project = name.starts_with("project_");
    let design_verbs = matches!(
        name,
        "capabilities"
            | "doc_create"
            | "doc_get"
            | "doc_save"
            | "doc_load"
            | "doc_recover"
            | "undo"
            | "redo"
            | "design_plan"
            | "design_apply"
            | "shot_compose"
            | "design_qa"
            | "design_summary"
            | "selection_set"
            | "design_mode"
            | "design_manifest"
            | "design_block"
            | "reference_trace"
            | "trace_task"
            | "trace_brush"
            | "trace_anchor"
            | "trace_refine"
            | "trace_pool"
            | "trace_region_fill"
            | "trace_line_from_regions"
            | "trace_component"
            | "execution_recipe"
            | "skill_approval"
    );
    let content = matches!(
        name,
        "layer_add"
            | "layer_update"
            | "layer_delete"
            | "layer_reorder"
            | "layer_duplicate"
            | "ellipse_add"
            | "particle_add"
            | "path_add"
            | "scene3d_add"
            | "scene3d_layer_add"
            | "image_add"
            | "video_add"
            | "text_add"
            | "text_split"
            | "text_reflow"
            | "text_on_path"
            | "group_add"
            | "group_ungroup"
            | "precomp_add"
            | "precomp_list"
            | "precomp_ungroup"
    );
    let composition = matches!(name, "mask_set" | "transform_set" | "layer_timing_set");
    let effects = name.starts_with("effect_");
    let filters = name.starts_with("filter_");
    let animation = matches!(
        name,
        "timeline_set_duration" | "keyframe_set" | "keyframe_remove" | "keyframe_list"
    );
    let output = matches!(
        name,
        "render_preview" | "render_export" | "video_export" | "proxy_export"
    ) || name.starts_with("job_");
    let audio = name.starts_with("audio_");
    match toolset {
        "design" => {
            design_verbs || content || composition || effects || filters || animation || output
        }
        "session" => design_verbs && !project,
        "project" => project,
        "audio" => audio,
        "output" => output,
        _ => true,
    }
}

fn role_tool_visible(role: &str, name: &str) -> bool {
    if role == "executor" {
        return !matches!(name, "design_mode" | "design_manifest" | "skill_approval" | "trace_task")
            && !name.starts_with("project_");
    }
    if matches!(role, "design-lead" | "block-designer") {
        return !is_actor_mutation(name) && !name.starts_with("project_");
    }
    true
}

fn tools_list(session: &Session) -> Value {
    let active = active_toolset();
    let mut value = all_tools();
    if let Some(tools) = value.get_mut("tools").and_then(Value::as_array_mut) {
        tools.retain(|tool| {
            tool.get("name")
                .and_then(Value::as_str)
                .is_some_and(|name| {
                    tool_in_toolset(name, &active) && role_tool_visible(&session.actor_role, name)
                })
        });
    }
    value
}

fn all_tools() -> Value {
    json!({
        "tools": [
            tool(
                "capabilities",
                "Report engine capabilities and limits.",
                json!({}),
                vec![]
            ),
            tool(
                "doc_create",
                "Create an empty RGB document in memory.",
                json!({
                    "width": { "type": "integer", "minimum": 1, "maximum": MAX_CANVAS, "description": "Omit to use the Settings canvas preset" },
                    "height": { "type": "integer", "minimum": 1, "maximum": MAX_CANVAS, "description": "Omit to use the Settings canvas preset" },
                    "background": { "type": "string", "description": "#RRGGBB or #RRGGBBAA", "default": "#FFFFFF" }
                }),
                vec![]
            ),
            tool(
                "doc_get",
                "Return the current document as JSON.",
                json!({}),
                vec![]
            ),
            tool(
                "doc_save",
                "Save the current document under UDE_WORKSPACE (default projects/default/design.json).",
                json!({
                    "path": { "type": "string", "description": "Relative path inside UDE_WORKSPACE" }
                }),
                vec![]
            ),
            tool(
                "doc_load",
                "Load a document JSON from UDE_WORKSPACE and reset undo history.",
                json!({
                    "path": { "type": "string", "description": "Relative path inside UDE_WORKSPACE" }
                }),
                vec!["path"]
            ),
            tool(
                "doc_recover",
                "Load cache/autosave.json from UDE_WORKSPACE.",
                json!({}),
                vec![]
            ),
            tool(
                "undo",
                "Undo the last document edit.",
                json!({}),
                vec![]
            ),
            tool(
                "redo",
                "Redo the last undone edit.",
                json!({}),
                vec![]
            ),
            tool(
                "design_plan",
                "Compile a compact scene/shot plan without mutating the document. Returns a compact summary and warnings; rejects duplicate asset bindings unless reuse:true is explicit.",
                json!({
                    "plan": { "type": "object", "additionalProperties": true, "description": "Canvas + shots + elements; see docs/architecture.md §3.7" }
                }),
                vec!["plan"]
            ),
            tool(
                "design_apply",
                "Atomically replace the current document from a validated scene/shot plan. Returns a compact summary, warnings and revision, not the full document JSON.",
                json!({
                    "plan": { "type": "object", "additionalProperties": true, "description": "Same plan shape as design_plan" }
                }),
                vec!["plan"]
            ),
            tool(
                "shot_compose",
                "Replace or append one shot in the last applied design plan and recompile atomically. Use this for plan-level incremental edits instead of resubmitting a whole document.",
                json!({
                    "shot": { "type": "object", "additionalProperties": true, "description": "One shot object with id/start_frame/end_frame/elements" }
                }),
                vec!["shot"]
            ),
            tool(
                "design_qa",
                "Preflight the current document: validate, list unique asset bindings, flag reuse/out-of-canvas layers. Read-only.",
                json!({}),
                vec![]
            ),
            tool(
                "design_summary",
                "Return a compact document summary (canvas, duration, layer count, asset bindings) instead of doc_get's full JSON.",
                json!({}),
                vec![]
            ),
            tool(
                "project_create",
                "Create a .udep project from a shot plan. Assets stay external under the project's assets/ directory.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path; default projects/default/design.udep" },
                    "plan": { "type": "object", "additionalProperties": true, "description": "Shot plan; same shape as design_plan" }
                }),
                vec!["plan"]
            ),
            tool(
                "project_open",
                "Open a .udep header/TOC/index and return a compact summary; shots stay on disk until project_shot.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" }
                }),
                vec!["path"]
            ),
            tool(
                "project_index",
                "Return the .udep shot and asset index without decoding shot payloads.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" }
                }),
                vec!["path"]
            ),
            tool(
                "project_shot",
                "Read one shot section from a .udep project. Only that section is decoded.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" },
                    "shot_id": { "type": "string" }
                }),
                vec!["path", "shot_id"]
            ),
            tool(
                "project_shot_patch",
                "Replace one shot payload in a .udep project and commit a new generation. Other shot sections are not rewritten.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" },
                    "shot_id": { "type": "string" },
                    "shot": { "type": "object", "additionalProperties": true }
                }),
                vec!["path", "shot_id", "shot"]
            ),
            tool(
                "project_preview",
                "Render a low-res preview from a .udep project without loading it into the current Session document.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" },
                    "output_path": { "type": "string", "description": "Relative output path under project root" },
                    "frame": { "type": "integer", "minimum": 0 },
                    "scale": { "type": "number", "minimum": 0.05, "maximum": 2 },
                    "format": { "type": "string", "enum": ["png", "jpeg", "webp"] },
                    "quality": { "type": "integer", "minimum": 1, "maximum": 100 }
                }),
                vec!["path"]
            ),
            tool(
                "project_commit",
                "Compact a .udep project: keep live sections, drop dead sections and the command journal, and commit a new generation.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" }
                }),
                vec!["path"]
            ),
            tool(
                "project_export_json",
                "Export a .udep project back to shot-plan JSON for debugging/interchange.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" },
                    "json_path": { "type": "string", "description": "Relative output JSON path" }
                }),
                vec!["path"]
            ),
            tool(
                "project_import_json",
                "Import a shot-plan JSON file into a new .udep project. Assets stay external.",
                json!({
                    "path": { "type": "string", "description": "Relative output .udep path" },
                    "json_path": { "type": "string", "description": "Relative input plan JSON path" }
                }),
                vec!["path", "json_path"]
            ),
            tool(
                "project_shot_add",
                "Add a shot to a .udep project by rewriting the project plan (structural edit).",
                json!({
                    "path": { "type": "string" },
                    "shot": { "type": "object", "additionalProperties": true }
                }),
                vec!["path", "shot"]
            ),
            tool(
                "project_shot_remove",
                "Remove a shot from a .udep project by rewriting the project plan.",
                json!({
                    "path": { "type": "string" },
                    "shot_id": { "type": "string" }
                }),
                vec!["path", "shot_id"]
            ),
            tool(
                "project_shot_reorder",
                "Reorder shots in a .udep project. shot_ids must contain every shot exactly once.",
                json!({
                    "path": { "type": "string" },
                    "shot_ids": { "type": "array", "items": { "type": "string" } }
                }),
                vec!["path", "shot_ids"]
            ),
            tool(
                "project_meta_patch",
                "Patch project-level meta (name/canvas/frames/fps/background/asset_root) and rewrite the project.",
                json!({
                    "path": { "type": "string" },
                    "meta": { "type": "object", "additionalProperties": true }
                }),
                vec!["path", "meta"]
            ),
            tool(
                "project_undo",
                "Restore the before-state of the latest journal entry (one-step v1 undo).",
                json!({
                    "path": { "type": "string" }
                }),
                vec!["path"]
            ),
            tool(
                "project_assets_verify",
                "Verify existing asset files by size and SHA-256 content hash.",
                json!({
                    "path": { "type": "string" }
                }),
                vec!["path"]
            ),
            tool(
                "project_save",
                "Save the current Session Document into a .udep project (stores an exact Document snapshot plus a plan preview).",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path; default projects/default/design.udep" }
                }),
                vec![]
            ),
            tool(
                "project_checkout",
                "Compile a .udep project into the current editable Session Document.",
                json!({
                    "path": { "type": "string" }
                }),
                vec!["path"]
            ),
            tool(
                "project_assets_relink",
                "Relink one external asset to a project-relative path and commit the new asset index.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" },
                    "asset_id": { "type": "string" },
                    "new_path": { "type": "string", "description": "Project-relative path" }
                }),
                vec!["path", "asset_id", "new_path"]
            ),
            tool(
                "project_assets_scan",
                "Create/scan the project's external assets/ directory and return asset records plus missing files.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" }
                }),
                vec!["path"]
            ),
            tool(
                "layer_add",
                "Add a visible rectangle layer.",
                json!({
                    "id": { "type": "string", "description": "Optional unique layer id" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "corner_radius": { "type": "number", "minimum": 0, "description": "Rounded rectangle radius in pixels" },
                    "fill": { "type": "string", "description": "#RRGGBB or #RRGGBBAA" },
                    "material": { "type": "object", "description": "MaterialSpec P0: base_color/roughness/metalness/emissive/opacity", "additionalProperties": true },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h", "fill"]
            ),
            tool(
                "layer_update",
                "Update an existing layer in place: geometry, fill, text/image content, particle/path parameters, opacity, blend, transform or mask.",
                json!({
                    "layer_id": { "type": "string" },
                    "name": { "type": "string" },
                    "visible": { "type": "boolean" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "blend": { "type": "string", "enum": blend_enum() },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "corner_radius": { "type": "number", "minimum": 0 },
                    "fill": { "type": "string" },
                    "text": { "type": "string" },
                    "size": { "type": "number", "exclusiveMinimum": 0 },
                    "font": { "type": "string" },
                    "weight": { "type": "integer", "minimum": 100, "maximum": 900 },
                    "color": { "type": "string" },
                    "align": { "type": "string", "enum": ["left", "center", "right"] },
                    "line_height": { "type": "number", "exclusiveMinimum": 0 },
                    "italic": { "type": "boolean" },
                    "vertical": { "type": "boolean" },
                    "runs": { "type": "array", "items": { "type": "object", "additionalProperties": true } },
                    "src": { "type": "string" },
                    "fit": { "type": "string", "enum": ["cover", "contain", "stretch"] },
                    "video_start_frame": { "type": "integer", "minimum": 0 },
                    "video_fps": { "type": "string" },
                    "transform": {
                        "type": "object",
                        "properties": {
                            "scale_x": { "type": "number", "exclusiveMinimum": 0 },
                            "scale_y": { "type": "number", "exclusiveMinimum": 0 },
                            "rotation": { "type": "number" },
                            "skew_x": { "type": "number", "minimum": -85, "maximum": 85 },
                            "skew_y": { "type": "number", "minimum": -85, "maximum": 85 },
                            "perspective_x": { "type": "number", "minimum": -1, "maximum": 1 },
                            "perspective_y": { "type": "number", "minimum": -1, "maximum": 1 },
                            "anchor_x": { "type": "number", "minimum": 0, "maximum": 1 },
                            "anchor_y": { "type": "number", "minimum": 0, "maximum": 1 }
                        }
                    },
                    "particle": {
                        "type": "object",
                        "properties": {
                            "count": { "type": "integer", "minimum": 1, "maximum": 200000 },
                            "seed": { "type": "integer", "minimum": 0 },
                            "colors": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 8 },
                            "size_min": { "type": "number", "exclusiveMinimum": 0 },
                            "size_max": { "type": "number", "exclusiveMinimum": 0 },
                            "speed_x": { "type": "number" },
                            "speed_y": { "type": "number" },
                            "speed_jitter": { "type": "number", "minimum": 0, "maximum": 4 },
                            "alpha_min": { "type": "number", "minimum": 0, "maximum": 1 },
                            "alpha_max": { "type": "number", "minimum": 0, "maximum": 1 },
                            "wrap": { "type": "boolean" }
                        }
                    },
                    "path": {
                        "type": "object",
                        "properties": {
                            "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "minItems": 1, "maxItems": 4096 },
                            "curves": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 6, "maxItems": 6 }, "maxItems": 1024 },
                            "stroke": { "type": "string" },
                            "width": { "type": "number", "exclusiveMinimum": 0 },
                            "width_profile": { "type": "array", "items": { "type": "number", "exclusiveMinimum": 0 }, "minItems": 2, "maxItems": 64 },
                            "dash": { "type": "array", "items": { "type": "number", "exclusiveMinimum": 0 }, "minItems": 2, "maxItems": 32 },
                            "closed": { "type": "boolean" },
                            "progress": { "type": "number", "minimum": 0, "maximum": 1 }
                        }
                    },
                    "path_progress": { "type": "number", "minimum": 0, "maximum": 1 },
                    "mask": mask_schema()
                }),
                vec!["layer_id"]
            ),
            tool(
                "layer_delete",
                "Delete one layer by id.",
                json!({ "layer_id": { "type": "string" } }),
                vec!["layer_id"]
            ),
            tool(
                "layer_reorder",
                "Move one layer to a z-order index (0 = bottom).",
                json!({
                    "layer_id": { "type": "string" },
                    "index": { "type": "integer", "minimum": 0 }
                }),
                vec!["layer_id", "index"]
            ),
            tool(
                "layer_duplicate",
                "Duplicate one layer, optionally with an explicit new id.",
                json!({
                    "layer_id": { "type": "string" },
                    "new_id": { "type": "string" }
                }),
                vec!["layer_id"]
            ),
            tool(
                "group_add",
                "Group top-level layers into one group layer.",
                json!({
                    "layer_ids": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                    "id": { "type": "string" },
                    "name": { "type": "string" }
                }),
                vec!["layer_ids"]
            ),
            tool(
                "group_ungroup",
                "Flatten one group's children back into the top level.",
                json!({ "group_id": { "type": "string" } }),
                vec!["group_id"]
            ),
            tool(
                "precomp_add",
                "Convert a top-level group into a precomp composition + precomp layer.",
                json!({ "group_id": { "type": "string" } }),
                vec!["group_id"]
            ),
            tool(
                "precomp_list",
                "List precomp compositions.",
                json!({}),
                vec![]
            ),
            tool(
                "precomp_ungroup",
                "Convert a precomp layer back to an editable group.",
                json!({ "layer_id": { "type": "string" } }),
                vec!["layer_id"]
            ),
            tool(
                "ellipse_add",
                "Add a visible ellipse layer.",
                json!({
                    "id": { "type": "string", "description": "Optional unique layer id" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "fill": { "type": "string", "description": "#RRGGBB or #RRGGBBAA" },
                    "material": { "type": "object", "description": "MaterialSpec P0: base_color/roughness/metalness/emissive/opacity", "additionalProperties": true },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h", "fill"]
            ),
            tool(
                "particle_add",
                "Add a deterministic shader-batched particle field. One layer, one draw call; no per-particle layers.",
                json!({
                    "id": { "type": "string", "description": "Optional unique layer id" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "count": { "type": "integer", "minimum": 1, "maximum": 200000, "default": 1000 },
                    "seed": { "type": "integer", "minimum": 0, "default": 7 },
                    "colors": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 8 },
                    "size_min": { "type": "number", "exclusiveMinimum": 0, "default": 1 },
                    "size_max": { "type": "number", "exclusiveMinimum": 0, "default": 4 },
                    "speed_x": { "type": "number", "default": 0 },
                    "speed_y": { "type": "number", "default": 0 },
                    "speed_jitter": { "type": "number", "minimum": 0, "maximum": 4, "default": 0.25 },
                    "alpha_min": { "type": "number", "minimum": 0, "maximum": 1, "default": 0.25 },
                    "alpha_max": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "wrap": { "type": "boolean", "default": true },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h"]
            ),
            tool(
                "path_add",
                "Add a vector path: stroke and/or closed fill, normalized points, progress reveal.",
                json!({
                    "id": { "type": "string", "description": "Optional unique layer id" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "minItems": 1, "maxItems": 4096 },
                    "curves": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 6, "maxItems": 6 }, "maxItems": 1024, "description": "[c1x,c1y,c2x,c2y,x,y] cubic curves from points[0]" },
                    "stroke": { "type": "string", "description": "#RRGGBB or #RRGGBBAA; omit for fill-only" },
                    "fill": { "type": "string", "description": "#RRGGBB or #RRGGBBAA; closed fill" },
                    "holes": { "type": "array", "items": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "minItems": 3 }, "description": "Normalized hole contours" },
                    "fill_rule": { "type": "string", "enum": ["evenodd", "nonzero"], "default": "evenodd" },
                    "width": { "type": "number", "exclusiveMinimum": 0, "default": 2 },
                    "width_profile": { "type": "array", "items": { "type": "number", "exclusiveMinimum": 0 }, "minItems": 2, "maxItems": 64 },
                    "dash": { "type": "array", "items": { "type": "number", "exclusiveMinimum": 0 }, "minItems": 2, "maxItems": 32 },
                    "closed": { "type": "boolean", "default": false },
                    "progress": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h", "points"]
            ),
            tool(
                "image_add",
                "Add an image layer. `src` is relative to UDE_WORKSPACE.",
                json!({
                    "id": { "type": "string", "description": "Optional unique layer id" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "src": { "type": "string", "description": "Relative asset path inside UDE_WORKSPACE" },
                    "fit": { "type": "string", "enum": ["cover", "contain", "stretch"], "default": "cover" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h", "src"]
            ),
            tool(
                "video_add",
                "Add a video layer; frames are decoded by ffmpeg on demand.",
                json!({
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "src": { "type": "string", "description": "Relative video path inside UDE_WORKSPACE" },
                    "fit": { "type": "string", "enum": ["cover", "contain", "stretch"], "default": "cover" },
                    "start_frame": { "type": "integer", "minimum": 0, "default": 0 },
                    "fps": { "type": "string", "description": "optional rational source fps" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h", "src"]
            ),
            tool(
                "text_add",
                "Add a text layer. Font names are resolved from the system font database.",
                json!({
                    "id": { "type": "string", "description": "Optional unique layer id" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "text": { "type": "string" },
                    "size": { "type": "number", "exclusiveMinimum": 0 },
                    "font": { "type": "string", "default": "sans-serif" },
                    "weight": { "type": "integer", "minimum": 100, "maximum": 900, "default": 400 },
                    "color": { "type": "string", "description": "#RRGGBB or #RRGGBBAA" },
                    "align": { "type": "string", "enum": ["left", "center", "right"], "default": "left" },
                    "line_height": { "type": "number", "exclusiveMinimum": 0, "default": 1.2 },
                    "italic": { "type": "boolean", "default": false },
                    "vertical": { "type": "boolean", "default": false },
                    "runs": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "start": { "type": "integer", "minimum": 0 },
                                "end": { "type": "integer", "minimum": 1 },
                                "font": { "type": "string" },
                                "size": { "type": "number", "exclusiveMinimum": 0 },
                                "weight": { "type": "integer", "minimum": 100, "maximum": 900 },
                                "color": { "type": "string" },
                                "italic": { "type": "boolean" }
                            },
                            "required": ["start", "end"]
                        }
                    },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h", "text", "size", "color"]
            ),
            tool(
                "text_split",
                "Split one text layer into glyph or line text layers; optional group. This is a layout tool, not a new layer kind.",
                json!({
                    "layer_id": { "type": "string", "description": "Existing text layer id" },
                    "mode": { "type": "string", "enum": ["chars", "lines"], "default": "chars" },
                    "advance": { "type": "number", "exclusiveMinimum": 0, "description": "Optional advance per character; defaults to a size-relative estimate" },
                    "group": { "type": "boolean", "default": true },
                    "id_prefix": { "type": "string", "description": "Optional child id prefix" }
                }),
                vec!["layer_id"]
            ),
            tool(
                "text_reflow",
                "Reflow a text-split group with a new character advance, without re-splitting the source.",
                json!({
                    "group_id": { "type": "string", "description": "Group created by text_split" },
                    "advance": { "type": "number", "exclusiveMinimum": 0 }
                }),
                vec!["group_id", "advance"]
            ),
            tool(
                "text_on_path",
                "Macro: split a text layer into glyphs and place them along a path layer. Expands to text_split plus per-glyph transforms; it is not a new layer kind.",
                json!({
                    "layer_id": { "type": "string", "description": "Existing text layer id" },
                    "path_id": { "type": "string", "description": "Existing path layer id" },
                    "advance": { "type": "number", "exclusiveMinimum": 0, "description": "Optional glyph advance" },
                    "offset": { "type": "number", "minimum": 0, "maximum": 1, "default": 0, "description": "Offset as a fraction of path length" },
                    "align": { "type": "string", "enum": ["start", "center", "end"], "default": "start" },
                    "group": { "type": "boolean", "default": false },
                    "id_prefix": { "type": "string" }
                }),
                vec!["layer_id", "path_id"]
            ),
            tool(
                "scene3d_preview",
                "Render an isolated minimal 3D scene (plane/box, perspective camera, directional light). Experimental scene3d toolset; not yet a Document layer.",
                json!({
                    "width": { "type": "integer", "minimum": 1, "maximum": 4096, "default": 960 },
                    "height": { "type": "integer", "minimum": 1, "maximum": 4096, "default": 540 },
                    "path": { "type": "string", "description": "Relative output PNG path" },
                    "frame": { "type": "integer", "minimum": 0, "default": 0, "description": "Evaluate camera keyframes at this frame" },
                    "scene": {
                        "type": "object",
                        "description": "Scene3d JSON: camera, light, objects",
                        "additionalProperties": true
                    }
                }),
                vec!["scene"]
            ),
            tool(
                "scene3d_vulkan_preview",
                "Render a Scene3d through the lazily loaded Vulkan 3D backend and return a PNG preview. The DLL is loaded on first use and its Vulkan context is kept for the session.",
                json!({
                    "width": { "type": "integer", "minimum": 1, "maximum": 4096, "default": 960 },
                    "height": { "type": "integer", "minimum": 1, "maximum": 4096, "default": 540 },
                    "path": { "type": "string", "description": "Relative output PNG path" },
                    "frame": { "type": "integer", "minimum": 0, "default": 0, "description": "Evaluate camera keyframes at this frame" },
                    "scene": {
                        "type": "object",
                        "description": "Scene3d JSON: camera, light, objects",
                        "additionalProperties": true
                    }
                }),
                vec!["scene"]
            ),
            tool(
                "scene3d_vulkan_add",
                "Render a Scene3d through the lazily loaded Vulkan backend and insert the result as a static image layer in the current document.",
                json!({
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "scene": { "type": "object", "description": "Scene3d JSON", "additionalProperties": true },
                    "frame": { "type": "integer", "minimum": 0, "default": 0, "description": "Evaluate camera keyframes at this frame" },
                    "path": { "type": "string", "description": "Relative PNG path; default cache/scene3d-vulkan-<id>.png" },
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "blend": { "type": "string" }
                }),
                vec!["x", "y", "w", "h", "scene"]
            ),
            tool(
                "material_preview",
                "Evaluate a MaterialGraph on a CPU material ball and return a PNG. Functional test for texture, UV, mix, normal map and output channels.",
                json!({
                    "width": { "type": "integer", "minimum": 1, "maximum": 2048, "default": 720 },
                    "height": { "type": "integer", "minimum": 1, "maximum": 2048, "default": 720 },
                    "path": { "type": "string", "description": "Relative output PNG path" },
                    "graph": { "type": "object", "description": "MaterialGraph: nodes[], output", "additionalProperties": true }
                }),
                vec!["graph"]
            ),
            tool(
                "material_layer_add",
                "Bake a MaterialGraph into a flat RGBA image and insert it as an ImageLayer. P1 2D material binding; graph changes require a re-bake.",
                json!({
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "graph": { "type": "object", "description": "MaterialGraph: nodes[], output", "additionalProperties": true },
                    "path": { "type": "string", "description": "Relative PNG path" },
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "blend": { "type": "string" }
                }),
                vec!["x", "y", "w", "h", "graph"]
            ),
            tool(
                "material_compare",
                "Render the same Scene3d/MaterialGraph through CPU, wgpu native and Vulkan, then return three PNG paths and a pixel diff.",
                json!({
                    "width": { "type": "integer", "minimum": 1, "maximum": 2048, "default": 640 },
                    "height": { "type": "integer", "minimum": 1, "maximum": 2048, "default": 360 },
                    "path": { "type": "string", "description": "Relative output prefix; default cache/material-compare" },
                    "scene": { "type": "object", "description": "Scene3d JSON", "additionalProperties": true }
                }),
                vec!["scene"]
            ),
            tool(
                "skill_approval",
                "List, approve, revoke or check local skill approvals bound to id + version + hash.",
                json!({
                    "action": { "type": "string", "enum": ["list", "approve", "revoke", "check"], "default": "list" },
                    "id": { "type": "string" },
                    "version": { "type": "string" },
                    "hash": { "type": "string" },
                    "approvedBy": { "type": "string" },
                    "scope": { "type": "string", "enum": ["local", "official"], "default": "local" }
                }),
                vec!["action"]
            ),
            tool(
                "design_mode",
                "Get or set the hard design orchestration mode and write policy.",
                json!({
                    "mode": { "type": "string", "enum": ["rules", "free", "tool"] },
                    "planLock": { "type": "boolean" }
                }),
                vec![]
            ),
            tool(
                "design_manifest",
                "Hard rules-mode manifest pipeline: set global/regions, merge, accept, inspect.",
                json!({
                    "action": { "type": "string", "enum": ["status", "get", "load", "set_global", "set_region", "revise_region", "merge", "accept", "reset"] },
                    "project": { "type": "string", "description": "Project id; artifacts live under projects/<id>/artifacts/design" },
                    "global": { "type": "object", "additionalProperties": true },
                    "region": { "type": "object", "additionalProperties": true }
                }),
                vec!["action"]
            ),
            tool(
                "trace_task",
                "PM/Lead trace workflow: write TraceBrief, TracePlan, approve, and review the TraceReport.",
                json!({
                    "action": { "type": "string", "enum": ["brief", "plan", "concepts", "components", "approve", "review", "status", "get"] },
                    "project": { "type": "string", "description": "Project id; artifacts live under projects/<id>/artifacts/trace" },
                    "traceId": { "type": "string" },
                    "brief": { "type": "object", "additionalProperties": true },
                    "plan": { "type": "object", "additionalProperties": true },
                    "concepts": { "type": "array", "items": { "type": "object", "additionalProperties": true } },
                    "components": { "type": "array", "items": { "type": "object", "additionalProperties": true } },
                    "decision": { "type": "string", "enum": ["accepted", "rejected"] },
                    "notes": { "type": "string" }
                }),
                vec!["action"]
            ),
            tool(
                "trace_brush",
                "Draw continuous brush strokes for one VisualConcept from an approved TracePlan.",
                json!({
                    "action": { "type": "string", "enum": ["run"] },
                    "planId": { "type": "string" },
                    "conceptId": { "type": "string" },
                    "project": { "type": "string" },
                    "strokes": {
                        "type": "array", "minItems": 1,
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "points": { "type": "array", "minItems": 2, "items": { "type": "array", "minItems": 2, "maxItems": 2, "items": { "type": "number" } } },
                                "width": { "type": "number", "exclusiveMinimum": 0 },
                                "color": { "type": "string" },
                                "opacity": { "type": "number", "minimum": 0, "maximum": 1 }
                            },
                            "required": ["points"]
                        }
                    }
                }),
                vec!["action", "planId", "conceptId", "strokes"]
            ),
            tool(
                "trace_anchor",
                "Stage 1: mechanical line anchor, one layer per stroke plus anchor metadata. Noisy is allowed.",
                json!({
                    "action": { "type": "string", "enum": ["run"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" }
                }),
                vec!["action", "planId"]
            ),
            tool(
                "trace_refine",
                "Stage 2: refine anchor strokes by strokeId: delete, replace, merge, keep.",
                json!({
                    "action": { "type": "string", "enum": ["run"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" },
                    "operations": {
                        "type": "array", "minItems": 1,
                        "items": {
                            "type": "object",
                            "properties": {
                                "op": { "type": "string", "enum": ["delete", "replace", "merge", "keep"] },
                                "strokeIds": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                                "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 } },
                                "width": { "type": "number", "exclusiveMinimum": 0 },
                                "color": { "type": "string" }
                            },
                            "required": ["op", "strokeIds"]
                        }
                    }
                }),
                vec!["action", "planId", "operations"]
            ),
            tool(
                "trace_pool",
                "Paged anchor observation: open/next/apply/status. The model sees one small page, not all strokes.",
                json!({
                    "action": { "type": "string", "enum": ["open", "next", "apply", "status"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" },
                    "pageSize": { "type": "integer", "minimum": 1, "maximum": 8 },
                    "tileSize": { "type": "integer", "minimum": 128, "maximum": 1024 },
                    "operations": { "type": "array", "items": { "type": "object", "additionalProperties": true } }
                }),
                vec!["action", "planId"]
            ),
            tool(
                "trace_region_fill",
                "Line-first colour: rasterise line art into a barrier, flood-fill regions, fill each from reference, place under lines.",
                json!({
                    "action": { "type": "string", "enum": ["run"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" },
                    "lineGroup": { "type": "string", "description": "anchor or refined" },
                    "maxRegions": { "type": "integer", "minimum": 1, "maximum": 500 },
                    "minArea": { "type": "integer", "minimum": 1 },
                    "simplify": { "type": "number", "minimum": 0.1 }
                }),
                vec!["action", "planId"]
            ),
            tool(
                "trace_line_from_regions",
                "Colour-seeded line art: quantise regions, take shared boundaries, emit closed seed strokes into anchor.",
                json!({
                    "action": { "type": "string", "enum": ["run"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" },
                    "tolerance": { "type": "number", "minimum": 1, "maximum": 80 },
                    "minArea": { "type": "integer", "minimum": 1 },
                    "maxRegions": { "type": "integer", "minimum": 1 },
                    "maxStrokes": { "type": "integer", "minimum": 0, "maximum": 4000, "description": "0 = all region boundaries" },
                    "simplify": { "type": "number", "minimum": 0.1 }
                }),
                vec!["action", "planId"]
            ),
            tool(
                "trace_component",
                "PM ComponentMap → executor scope: assign seed strokes to a semantic component, then refine that component.",
                json!({
                    "action": { "type": "string", "enum": ["scope", "data", "refine"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" },
                    "componentId": { "type": "string" },
                    "page": { "type": "integer", "minimum": 0 },
                    "pageSize": { "type": "integer", "minimum": 1, "maximum": 100 },
                    "operations": { "type": "array", "items": { "type": "object", "additionalProperties": true } }
                }),
                vec!["action", "planId"]
            ),
            tool(
                "trace_soft_edges",
                "Biomimetic soft edge field from the original image: luminance + chroma gradients, no hard threshold.",
                json!({
                    "action": { "type": "string", "enum": ["run"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" }
                }),
                vec!["action", "planId"]
            ),
            tool(
                "reference_trace",
                "Vectorize a workspace reference image into native UDE path layers through the unified document pipeline.",
                json!({
                    "action": { "type": "string", "enum": ["run", "status"] },
                    "planId": { "type": "string", "description": "Approved TracePlan id; required for run" },
                    "mode": { "type": "string", "enum": ["fast", "line", "handdrawn", "full"], "description": "fast=base only; line=anchor scaffold; handdrawn/full=hand-drawn pipeline" },
                    "project": { "type": "string" },
                    "reference": { "type": "string", "description": "Workspace-relative PNG/JPEG/WebP path" },
                    "x": { "type": "integer", "minimum": 0 },
                    "y": { "type": "integer", "minimum": 0 },
                    "w": { "type": "integer", "minimum": 1 },
                    "h": { "type": "integer", "minimum": 1 },
                    "colors": { "type": "integer", "minimum": 2, "maximum": 24, "default": 12 },
                    "grid": { "type": "integer", "minimum": 64, "maximum": 1024, "default": 499 },
                    "epsilon": { "type": "number", "minimum": 0.25, "maximum": 8, "default": 2.0 },
                    "minArea": { "type": "integer", "minimum": 1, "maximum": 500, "default": 10 },
                    "removeBg": { "type": "boolean", "default": true },
                    "maxPaths": { "type": "integer", "minimum": 1, "maximum": 400, "default": 320 },
                    "detail": { "type": "boolean", "default": false },
                    "detailMaxRegions": { "type": "integer", "minimum": 1, "maximum": 8, "default": 3 },
                    "detailTile": { "type": "integer", "minimum": 16, "maximum": 128, "default": 32 },
                    "detailColors": { "type": "integer", "minimum": 4, "maximum": 24, "default": 16 },
                    "detailEpsilon": { "type": "number", "minimum": 0.25, "maximum": 4, "default": 1.0 },
                    "lineArt": { "type": "boolean", "default": false },
                    "lineScale": { "type": "integer", "minimum": 1, "maximum": 4, "default": 2 },
                    "lineThreshold": { "type": "integer", "minimum": 4, "maximum": 80, "default": 18 },
                    "lineMaxStrokes": { "type": "integer", "minimum": 1, "maximum": 400, "default": 120 },
                    "lineWidth": { "type": "number", "minimum": 0.2, "maximum": 8, "default": 1.15 }
                }),
                vec!["action", "reference"]
            ),
            tool(
                "design_block",
                "Write or inspect BlockBrief/BlockDesign artifacts; does not mutate the live document.",
                json!({
                    "action": { "type": "string", "enum": ["brief", "design", "summary", "review", "get", "list", "status"] },
                    "project": { "type": "string", "description": "Project id; blocks live under projects/<id>/artifacts/design/blocks" },
                    "blockId": { "type": "string" },
                    "brief": { "type": "object", "additionalProperties": true },
                    "design": { "type": "object", "additionalProperties": true },
                    "briefHash": { "type": "string" },
                    "kind": { "type": "string", "enum": ["brief", "design", "summary", "review", "both", "all"] }
                }),
                vec!["action"]
            ),
            tool(
                "execution_recipe",
                "Compile a design into an executable tool recipe, load it, or run its steps.",
                json!({
                    "action": { "type": "string", "enum": ["compile", "load", "run", "status"] },
                    "project": { "type": "string", "description": "Project id; recipes live under projects/<id>/artifacts/design/recipes" },
                    "recipeId": { "type": "string", "description": "Recipe id; defaults to blockId" },
                    "blockId": { "type": "string" },
                    "manifestHash": { "type": "string" },
                    "steps": {
                        "type": "array",
                        "minItems": 1,
                        "items": {
                            "type": "object",
                            "properties": {
                                "tool": { "type": "string" },
                                "name": { "type": "string" },
                                "arguments": { "type": "object", "additionalProperties": true },
                                "args": { "type": "object", "additionalProperties": true }
                            }
                        }
                    },
                    "checks": { "type": "array", "items": { "type": "string" } },
                    "expectedLayerIds": { "type": "array", "items": { "type": "string" } }
                }),
                vec!["action"]
            ),
            tool(
                "engine_apply",
                "Apply a batch of engine operations atomically and return a compact receipt.",
                json!({
                    "atomic": { "type": "boolean", "default": true },
                    "skill": { "type": "object", "description": "Optional approved skill identity", "additionalProperties": true },
                    "render": { "type": "object", "additionalProperties": true },
                    "operations": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 64,
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string" },
                                "arguments": { "type": "object", "additionalProperties": true }
                            },
                            "required": ["name"]
                        }
                    }
                }),
                vec!["operations"]
            ),
            tool(
                "engine_batch",
                "Run multiple UDE tool calls in one request. The middle-layer entry point for AI-driven multi-step work.",
                json!({
                    "atomic": { "type": "boolean", "default": true },
                    "skill": { "type": "object", "description": "Optional approved skill identity", "additionalProperties": true },
                    "render": {
                        "type": "object",
                        "description": "Optional single render after all operations; same arguments as render_preview.",
                        "additionalProperties": true
                    },
                    "operations": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 64,
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string" },
                                "arguments": { "type": "object", "additionalProperties": true }
                            },
                            "required": ["name"]
                        }
                    }
                }),
                vec!["operations"]
            ),
            tool(
                "effect_template",
                "Save, apply, list or remove a named reusable effect stack. Templates are stored in the document and follow the project.",
                json!({
                    "action": { "type": "string", "enum": ["save", "apply", "list", "remove"] },
                    "name": { "type": "string" },
                    "from_layer": { "type": "string", "description": "save: source layer id" },
                    "to_layers": { "type": "array", "items": { "type": "string" }, "description": "apply: target layer ids" },
                    "effect_ids": { "type": "array", "items": { "type": "string" }, "description": "save: optional subset" },
                    "copy_scope": { "type": "boolean", "default": true }
                }),
                vec!["action"]
            ),
            tool(
                "effect_copy",
                "Copy an effect stack (or selected effects) from one layer to multiple target layers.",
                json!({
                    "from_layer": { "type": "string" },
                    "to_layers": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                    "effect_ids": { "type": "array", "items": { "type": "string" } },
                    "copy_scope": { "type": "boolean", "default": true }
                }),
                vec!["from_layer", "to_layers"]
            ),
            tool(
                "scene3d_add",
                "Render a static 3D scene into an image layer in the current document. This is a precomp-style snapshot, not a native 3D layer.",
                json!({
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "scene": { "type": "object", "description": "Scene3d JSON", "additionalProperties": true },
                    "path": { "type": "string", "description": "Relative PNG path; default cache/scene3d-<id>.png" },
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "blend": { "type": "string" }
                }),
                vec!["x", "y", "w", "h", "scene"]
            ),
            tool(
                "scene3d_layer_add",
                "Add a native 3D scene layer. The renderer evaluates camera keyframes at the current frame and composites it in the document.",
                json!({
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "scene": { "type": "object", "description": "Scene3d JSON; camera.keyframes supported", "additionalProperties": true },
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "blend": { "type": "string" }
                }),
                vec!["x", "y", "w", "h", "scene"]
            ),
            tool(
                "effect_add",
                "Add an Adobe-style layer effect: dropShadow, outerGlow, innerShadow, innerGlow, colorOverlay, stroke, gradientOverlay, patternOverlay, bevel, or satin.",
                json!({
                    "layer_id": { "type": "string", "description": "Target layer id" },
                    "type": { "type": "string", "enum": ["dropShadow", "outerGlow", "innerShadow", "innerGlow", "colorOverlay", "stroke", "gradientOverlay", "patternOverlay", "bevel", "satin"] },
                    "color": { "type": "string", "description": "#RRGGBB or #RRGGBBAA" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "angle": { "type": "number", "description": "Light/gradient angle in degrees" },
                    "distance": { "type": "number", "minimum": 0 },
                    "spread": { "type": "number", "minimum": 0 },
                    "choke": { "type": "number", "minimum": 0 },
                    "size": { "type": "number", "minimum": 0, "description": "Blur radius / stroke / pattern / bevel size" },
                    "scale": { "type": "number", "exclusiveMinimum": 0, "description": "Pattern scale" },
                    "position": { "type": "string", "enum": ["outside", "inside", "center"], "default": "outside" },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" },
                    "gradient": {
                        "type": "object",
                        "description": "Linear gradient for gradientOverlay",
                        "properties": {
                            "angle": { "type": "number", "default": 90 },
                            "stops": { "type": "array", "items": { "type": "string" }, "minItems": 2 },
                            "scale": { "type": "number", "exclusiveMinimum": 0, "default": 1 },
                            "reverse": { "type": "boolean", "default": false }
                        },
                        "additionalProperties": false
                    },
                    "pattern": { "type": "string", "enum": ["grid", "dots", "hatch", "crosshatch", "checker", "lines"] },
                    "ink": { "type": "string", "description": "Pattern ink colour" },
                    "ground": { "type": "string", "description": "Pattern ground colour; default transparent" },
                    "depth": { "type": "number", "minimum": 0 },
                    "soften": { "type": "number", "minimum": 0 },
                    "altitude": { "type": "number" },
                    "highlight": { "type": "string" },
                    "highlight_opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "shadow": { "type": "string" },
                    "shadow_opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "style": { "type": "string", "enum": ["innerBevel", "outerBevel", "emboss", "pillow", "stroke"], "default": "innerBevel" },
                    "invert": { "type": "boolean", "default": false },
                    "scope": mask_schema()
                }),
                vec!["layer_id", "type"]
            ),
            tool(
                "effect_update",
                "Patch an existing effect by id; only supplied parameters change. Cannot change effect type.",
                json!({
                    "layer_id": { "type": "string" },
                    "effect_id": { "type": "string" },
                    "patch": { "type": "object", "additionalProperties": true },
                    "scope": mask_schema()
                }),
                vec!["layer_id", "effect_id", "patch"]
            ),
            tool(
                "effect_remove",
                "Remove one effect by id.",
                json!({
                    "layer_id": { "type": "string" },
                    "effect_id": { "type": "string" }
                }),
                vec!["layer_id", "effect_id"]
            ),
            tool(
                "effect_reorder",
                "Move one effect to an index in the layer effect stack.",
                json!({
                    "layer_id": { "type": "string" },
                    "effect_id": { "type": "string" },
                    "index": { "type": "integer", "minimum": 0 }
                }),
                vec!["layer_id", "effect_id", "index"]
            ),
            tool(
                "filter_add",
                "Add a post-composite Adobe-style filter: blur, posterize, duotone, levels, hueSaturation, filmGrain, sharpen, motionBlur, unsharp, highPass, curves, vignette, glass.",
                json!({
                    "type": { "type": "string", "enum": ["blur", "posterize", "duotone", "levels", "hueSaturation", "filmGrain", "sharpen", "motionBlur", "unsharp", "highPass", "curves", "vignette", "glass"] },
                    "radius": { "type": "number", "minimum": 0 },
                    "angle": { "type": "number", "description": "Motion blur angle in degrees" },
                    "levels": { "type": "integer", "minimum": 2, "maximum": 255 },
                    "shadows": { "type": "string" },
                    "midtones": { "type": "string" },
                    "highlights": { "type": "string" },
                    "strength": { "type": "number", "minimum": 0, "maximum": 1 },
                    "black": { "type": "number", "minimum": 0, "maximum": 1 },
                    "white": { "type": "number", "minimum": 0, "maximum": 1 },
                    "gamma": { "type": "number", "exclusiveMinimum": 0 },
                    "hue": { "type": "number", "description": "Degrees; 0 = unchanged" },
                    "saturation": { "type": "number", "description": "-1..1; 0 = unchanged" },
                    "lightness": { "type": "number", "description": "-1..1; 0 = unchanged" },
                    "intensity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "amount": { "type": "number", "minimum": 0 },
                    "blur": { "type": "number", "minimum": 0, "description": "Backdrop blur radius in pixels (glass)" },
                    "fill": { "type": "number", "minimum": 0, "maximum": 1, "description": "Glass tint fill amount" },
                    "reflection": { "type": "number", "minimum": 0, "maximum": 1, "description": "Glass edge/sheen reflection" },
                    "tint": { "type": "string", "description": "Glass tint #RRGGBB or #RRGGBBAA" },
                    "threshold": { "type": "number", "minimum": 0, "maximum": 1 },
                    "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "minItems": 2, "description": "Curve points [x, y], both 0..1" },
                    "seed": { "type": "integer", "minimum": 0 },
                    "scope": mask_schema()
                }),
                vec!["type"]
            ),
            tool(
                "filter_update",
                "Patch an existing canvas filter by id; only supplied parameters change. Cannot change filter type.",
                json!({
                    "filter_id": { "type": "string" },
                    "patch": { "type": "object", "additionalProperties": true },
                    "scope": mask_schema()
                }),
                vec!["filter_id", "patch"]
            ),
            tool(
                "filter_remove",
                "Remove one canvas filter by id.",
                json!({
                    "filter_id": { "type": "string" }
                }),
                vec!["filter_id"]
            ),
            tool(
                "filter_reorder",
                "Move one canvas filter to an index.",
                json!({
                    "filter_id": { "type": "string" },
                    "index": { "type": "integer", "minimum": 0 }
                }),
                vec!["filter_id", "index"]
            ),
            tool(
                "mask_set",
                "Set or clear a rect/ellipse/path mask on one layer; optional `frame` stores a keyed mask snapshot.",
                json!({
                    "layer_id": { "type": "string" },
                    "mask": mask_schema(),
                    "frame": { "type": "integer", "minimum": 0, "description": "Optional keyframe; omit for a static mask" }
                }),
                vec!["layer_id"]
            ),
            tool(
                "transform_set",
                "Set a layer transform: scale, rotation, skew, perspective and normalized anchor.",
                json!({
                    "layer_id": { "type": "string" },
                    "scale_x": { "type": "number", "exclusiveMinimum": 0, "default": 1.0 },
                    "scale_y": { "type": "number", "exclusiveMinimum": 0, "default": 1.0 },
                    "rotation": { "type": "number", "default": 0.0 },
                    "skew_x": { "type": "number", "minimum": -85, "maximum": 85, "default": 0.0 },
                    "skew_y": { "type": "number", "minimum": -85, "maximum": 85, "default": 0.0 },
                    "perspective_x": { "type": "number", "minimum": -1, "maximum": 1, "default": 0.0 },
                    "perspective_y": { "type": "number", "minimum": -1, "maximum": 1, "default": 0.0 },
                    "anchor_x": { "type": "number", "minimum": 0, "maximum": 1, "default": 0.5 },
                    "anchor_y": { "type": "number", "minimum": 0, "maximum": 1, "default": 0.5 }
                }),
                vec!["layer_id"]
            ),
            tool(
                "layer_timing_set",
                "Set a layer's in/out window. end_frame is exclusive; omit for composition end.",
                json!({
                    "layer_id": { "type": "string" },
                    "start_frame": { "type": "integer", "minimum": 0, "default": 0 },
                    "end_frame": { "type": "integer", "minimum": 1 }
                }),
                vec!["layer_id"]
            ),
            tool(
                "audio_set",
                "Attach one audio track for video muxing (path relative to UDE_WORKSPACE).",
                json!({
                    "src": { "type": "string" },
                    "offset_frames": { "type": "integer", "default": 0 },
                    "volume": { "type": "number", "minimum": 0, "maximum": 2, "default": 1.0 }
                }),
                vec!["src"]
            ),
            tool(
                "audio_clear",
                "Remove all audio tracks.",
                json!({}),
                vec![]
            ),
            tool(
                "audio_add",
                "Add one audio track (ordinary multi-track mix).",
                json!({
                    "id": { "type": "string" },
                    "src": { "type": "string" },
                    "offset_frames": { "type": "integer", "default": 0 },
                    "volume": { "type": "number", "minimum": 0, "maximum": 2, "default": 1.0 }
                }),
                vec!["src"]
            ),
            tool(
                "audio_update",
                "Patch one audio track by id.",
                json!({
                    "id": { "type": "string" },
                    "src": { "type": "string" },
                    "offset_frames": { "type": "integer" },
                    "volume": { "type": "number", "minimum": 0, "maximum": 2 }
                }),
                vec!["id"]
            ),
            tool(
                "audio_remove",
                "Remove one audio track by id.",
                json!({ "id": { "type": "string" } }),
                vec!["id"]
            ),
            tool(
                "audio_list",
                "List audio tracks.",
                json!({}),
                vec![]
            ),
            tool(
                "timeline_set_duration",
                "Set composition duration in frames and optional rational fps.",
                json!({
                    "frames": { "type": "integer", "minimum": 1 },
                    "fps": { "type": "string", "default": "30/1", "description": "rational, e.g. 30/1" }
                }),
                vec!["frames"]
            ),
            tool(
                "keyframe_set",
                "Insert or replace one numeric keyframe. Layer props or effects.<id>.<field> / filters.<id>.<field>.",
                json!({
                    "layer_id": { "type": "string", "description": "Omit for filters.* targets" },
                    "property": { "type": "string", "description": "x/y/w/h/opacity/rotation/scale_x/scale_y, effects.<id>.<field>, filters.<id>.<field>" },
                    "frame": { "type": "integer", "minimum": 0 },
                    "value": { "type": "number" },
                    "easing": { "description": "linear|hold|easeIn|easeOut|easeInOut or {bezier:[x1,y1,x2,y2]}" }
                }),
                vec!["property", "frame", "value"]
            ),
            tool(
                "keyframe_remove",
                "Remove one keyframe by layer/property/frame (omit layer_id for filters).",
                json!({
                    "layer_id": { "type": "string" },
                    "property": { "type": "string" },
                    "frame": { "type": "integer", "minimum": 0 }
                }),
                vec!["property", "frame"]
            ),
            tool(
                "keyframe_list",
                "List keyframes and duration.",
                json!({ "layer_id": { "type": "string" } }),
                vec![]
            ),
            tool(
                "selection_set",
                "Set the current native selection used by the observation channel.",
                json!({
                    "kind": { "type": "string", "enum": ["none", "layer", "object", "material", "camera", "mask"] },
                    "ids": { "type": "array", "items": { "type": "string" }, "maxItems": 64 },
                    "bounds": { "type": "object", "additionalProperties": true }
                }),
                vec!["kind"]
            ),
            tool(
                "recording_sources",
                "List displays, windows and audio devices for the standalone recorder.",
                json!({}),
                vec![]
            ),
            tool(
                "recording_start",
                "Start the standalone screen/window recorder. User-visible while active.",
                json!({
                    "source": { "type": "string", "description": "desktop or window:<exact title>; omitted uses Settings default" },
                    "audio": { "type": "string", "description": "dshow audio device name; omitted uses Settings default" },
                    "fps": { "type": "integer", "minimum": 1, "maximum": 120, "default": 30 },
                    "codec": { "type": "string", "enum": ["h264", "h265", "vp9", "prores"], "description": "omitted uses Settings default" },
                    "bitrateKbps": { "type": "integer", "minimum": 100, "maximum": 100000, "description": "omitted uses Settings default" },
                    "outputDir": { "type": "string", "description": "omitted uses Settings default" }
                }),
                vec![]
            ),
            tool(
                "recording_status",
                "Status of the active recording (elapsed, bytes, path).",
                json!({}),
                vec![]
            ),
            tool(
                "recording_stop",
                "Stop and finalize the active recording.",
                json!({}),
                vec![]
            ),
            tool(
                "render_preview",
                "Render the current document to PNG/JPEG/WebP under UDE_WORKSPACE and return the image plus report.",
                json!({
                    "scale": { "type": "number", "minimum": 0.05, "maximum": 2.0, "default": 1.0 },
                    "format": { "type": "string", "enum": ["png", "jpeg", "webp"], "default": "png" },
                    "quality": { "type": "integer", "minimum": 1, "maximum": 100, "description": "JPEG quality; ignored for PNG/WebP" },
                    "path": { "type": "string", "description": "Relative output path inside UDE_WORKSPACE" },
                    "frame": { "type": "integer", "minimum": 0, "description": "Evaluate keyframes at this frame" }
                }),
                vec![]
            ),
            tool(
                "render_export",
                "Export the document as PNG/JPEG/WebP/PSD under UDE_WORKSPACE. PSD keeps visible top-level layers with baked effects/text.",
                json!({
                    "format": { "type": "string", "enum": ["png", "jpeg", "webp", "psd"], "default": "png" },
                    "scale": { "type": "number", "minimum": 0.05, "maximum": 4.0, "default": 1.0, "description": "PSD requires scale 1" },
                    "quality": { "type": "integer", "minimum": 1, "maximum": 100 },
                    "path": { "type": "string", "description": "Relative output path inside UDE_WORKSPACE" },
                    "include_hidden": { "type": "boolean", "default": false, "description": "PSD only: include hidden layers" },
                    "async": { "type": "boolean", "default": false, "description": "Return a job id and run export in a worker thread" },
                    "frame": { "type": "integer", "minimum": 0, "description": "Evaluate keyframes at this frame" }
                }),
                vec!["format"]
            ),
            tool(
                "video_export",
                "Render all composition frames and encode MP4/WebM/GIF via ffmpeg. Returns a job id.",
                json!({
                    "format": { "type": "string", "enum": ["mp4", "webm", "gif"], "default": "mp4" },
                    "path": { "type": "string", "description": "Relative output path inside UDE_WORKSPACE" },
                    "scale": { "type": "number", "minimum": 0.05, "maximum": 2.0, "default": 1.0 },
                    "fps": { "type": "string", "description": "rational fps override, e.g. 30/1" },
                    "workers": { "type": "integer", "minimum": 1, "maximum": 8, "default": 2 },
                    "cache": { "type": "boolean", "default": true, "description": "reuse rendered frames by content hash" },
                    "hardCancel": { "type": "boolean", "default": false, "description": "render each frame in a killable worker process" }
                }),
                vec!["format"]
            ),
            tool(
                "proxy_export",
                "Render a low-resolution proxy video plus a .proxy.json manifest.",
                json!({
                    "format": { "type": "string", "enum": ["mp4", "webm", "gif"], "default": "mp4" },
                    "path": { "type": "string" },
                    "scale": { "type": "number", "minimum": 0.05, "maximum": 1.0, "default": 0.5 },
                    "workers": { "type": "integer", "minimum": 1, "maximum": 8, "default": 2 }
                }),
                vec!["format"]
            ),
            tool(
                "job_status",
                "Read one export job.",
                json!({
                    "id": { "type": "string" }
                }),
                vec!["id"]
            ),
            tool(
                "job_cancel",
                "Request cancellation of one export job.",
                json!({
                    "id": { "type": "string" }
                }),
                vec!["id"]
            ),
            tool(
                "job_list",
                "List export jobs.",
                json!({}),
                vec![]
            ),
            tool(
                "job_resume",
                "Resume a persisted video job by id, reusing its rendered frame cache.",
                json!({ "id": { "type": "string" } }),
                vec!["id"]
            )
        ]
    })
}

fn blend_enum() -> Value {
    serde_json::to_value(BlendMode::ALL).unwrap_or_else(|_| json!([]))
}

fn mask_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "shape": { "type": "string", "enum": ["rect", "ellipse", "path"] },
            "x": { "type": "number" },
            "y": { "type": "number" },
            "w": { "type": "number", "exclusiveMinimum": 0 },
            "h": { "type": "number", "exclusiveMinimum": 0 },
            "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "minItems": 3, "maxItems": 4096 },
            "feather": { "type": "number", "minimum": 0, "default": 0 },
            "invert": { "type": "boolean", "default": false },
            "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 }
        },
        "required": ["shape"]
    })
}

fn tool(name: &str, description: &str, properties: Value, required: Vec<&str>) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        }
    })
}

fn result_receipt(value: &Value) -> Option<Value> {
    let text = value
        .get("content")?
        .as_array()?
        .first()?
        .get("text")?
        .as_str()?;
    let parsed: Value = serde_json::from_str(text).ok()?;
    Some(json!({
        "frameId": parsed.get("frameId").cloned().unwrap_or(Value::Null),
        "cached": parsed.get("cached").cloned().unwrap_or(Value::Bool(false)),
        "bytes": parsed.get("bytes").cloned().unwrap_or(Value::Null)
    }))
}

fn skill_approval_path(session: &Session) -> Result<PathBuf> {
    Ok(session
        .workspace()?
        .join("cache")
        .join("skill-approvals.json"))
}

fn load_skill_approvals(session: &Session) -> Result<Vec<Value>> {
    let path = skill_approval_path(session)?;
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(Vec::new());
    };
    let value: Value = serde_json::from_str(&text)?;
    Ok(value
        .get("approvals")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default())
}

fn save_skill_approvals(session: &Session, approvals: &[Value]) -> Result<()> {
    let path = skill_approval_path(session)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(
        path,
        serde_json::to_string_pretty(&json!({ "approvals": approvals }))?,
    )?;
    Ok(())
}

fn skill_is_approved(session: &Session, id: &str, version: &str, hash: &str) -> Result<bool> {
    Ok(load_skill_approvals(session)?.iter().any(|entry| {
        entry.get("id").and_then(Value::as_str) == Some(id)
            && entry.get("version").and_then(Value::as_str) == Some(version)
            && entry.get("hash").and_then(Value::as_str) == Some(hash)
    }))
}

fn tool_engine_batch(session: &mut Session, args: &Value) -> Result<Value> {
    if let Some(skill) = args.get("skill") {
        let id = skill
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| UdeError::InvalidDocument("skill.id required".to_string()))?;
        let version = skill
            .get("version")
            .and_then(Value::as_str)
            .ok_or_else(|| UdeError::InvalidDocument("skill.version required".to_string()))?;
        let hash = skill
            .get("hash")
            .and_then(Value::as_str)
            .ok_or_else(|| UdeError::InvalidDocument("skill.hash required".to_string()))?;
        if !skill_is_approved(session, id, version, hash)? {
            return Err(UdeError::Unsupported(format!(
                "skill_not_approved: {id}@{version} hash {hash}"
            )));
        }
    }
    let operations = args
        .get("operations")
        .and_then(Value::as_array)
        .ok_or_else(|| UdeError::InvalidDocument("engine_batch needs operations[]".to_string()))?;
    if operations.is_empty() || operations.len() > 64 {
        return Err(UdeError::InvalidDocument(
            "engine_batch needs 1..=64 operations".to_string(),
        ));
    }
    let atomic = args.get("atomic").and_then(Value::as_bool).unwrap_or(true);
    let before = session.snapshot();
    let before_for_commit = before.clone();
    let before_plan = session.design_plan.clone();
    let before_concept = session.design_concept.clone();
    let before_revision = session.revision;
    let mut results = Vec::new();
    let mut changed: Vec<String> = Vec::new();
    let mut render_receipt: Option<Value> = None;
    let mut has_edit = false;
    let mut failed = false;
    for operation in operations {
        let name = operation.get("name").and_then(Value::as_str).unwrap_or("");
        let op_args = operation
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        has_edit |= is_edit_tool(name);
        if let Some(id) = op_args
            .get("id")
            .or_else(|| op_args.get("layer_id"))
            .and_then(Value::as_str)
        {
            if !changed.iter().any(|existing| existing == id) {
                changed.push(id.to_string());
            }
        }
        match dispatch_tool(session, name, &op_args) {
            Ok(value) => results.push(json!({ "name": name, "ok": true, "result": value })),
            Err(error) => {
                results.push(json!({ "name": name, "ok": false, "error": error.to_string() }));
                failed = true;
                break;
            }
        }
    }
    if failed && atomic {
        session.doc = before;
        session.design_plan = before_plan;
        session.design_concept = before_concept;
        session.revision = before_revision;
    }
    if !failed {
        if has_edit && session.revision == before_revision {
            session.commit("engine_apply", before_for_commit);
        }
        if let Some(render) = args.get("render") {
            match dispatch_tool(session, "render_preview", render) {
                Ok(value) => {
                    render_receipt = result_receipt(&value);
                    results.push(json!({
                        "name": "render_preview(auto)",
                        "ok": true,
                        "receipt": render_receipt
                    }));
                }
                Err(error) => {
                    results.push(json!({ "name": "render_preview(auto)", "ok": false, "error": error.to_string() }));
                    failed = true;
                }
            }
        }
    }
    Ok(text_result(json!({
        "ok": !failed,
        "ok": !failed,
        "atomic": atomic,
        "operations": results.len(),
        "revision": session.revision,
        "dirty": session.revision != session.last_render_revision,
        "changed": changed,
        "frame": render_receipt,
        "results": results
    })))
}

fn effect_template_map(document: &Document) -> serde_json::Map<String, Value> {
    document
        .extensions
        .get("ude.effect_templates")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn tool_effect_template(session: &mut Session, args: &Value) -> Result<Value> {
    const KEY: &str = "ude.effect_templates";
    let action = args.get("action").and_then(Value::as_str).unwrap_or("");
    match action {
        "list" => {
            let document = session.require_doc()?;
            let map = effect_template_map(document);
            let templates = map.iter().map(|(name, value)| {
                json!({ "name": name, "effects": value.as_array().map_or(0, Vec::len) })
            }).collect::<Vec<_>>();
            Ok(text_result(json!({ "ok": true, "templates": templates })))
        }
        "remove" => {
            let name = string_arg(args, "name", "effect_template")?;
            let document = session.require_doc_mut()?;
            let mut map = effect_template_map(document);
            if map.remove(name.as_str()).is_none() {
                return Err(UdeError::InvalidDocument(format!(
                    "unknown effect template \"{name}\""
                )));
            }
            document
                .extensions
                .insert(KEY.to_string(), Value::Object(map));
            Ok(text_result(json!({ "ok": true, "removed": name })))
        }
        "save" => {
            let name = string_arg(args, "name", "effect_template")?;
            let from = string_arg(args, "from_layer", "effect_template")?;
            let selected: Option<Vec<String>> = args
                .get("effect_ids")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                });
            let document = session.require_doc_mut()?;
            let layer = document
                .layers()
                .iter()
                .find(|layer| layer.id == from)
                .ok_or_else(|| {
                    UdeError::InvalidDocument(format!("unknown source layer \"{from}\""))
                })?;
            let entries = layer
                .effects
                .iter()
                .filter(|entry| {
                    selected.as_ref().is_none_or(|ids| {
                        entry
                            .id()
                            .is_some_and(|id| ids.iter().any(|item| item == id))
                    })
                })
                .cloned()
                .collect::<Vec<_>>();
            if entries.is_empty() {
                return Err(UdeError::InvalidDocument(
                    "effect_template: no matching effects".to_string(),
                ));
            }
            let count = entries.len();
            let value = serde_json::to_value(entries)
                .map_err(|error| UdeError::InvalidDocument(error.to_string()))?;
            let mut map = effect_template_map(document);
            map.insert(name.to_string(), value);
            document
                .extensions
                .insert(KEY.to_string(), Value::Object(map));
            Ok(text_result(
                json!({ "ok": true, "name": name, "effects": count }),
            ))
        }
        "apply" => {
            let name = string_arg(args, "name", "effect_template")?;
            let targets = args
                .get("to_layers")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    UdeError::InvalidDocument("effect_template apply needs to_layers[]".to_string())
                })?;
            let copy_scope = args
                .get("copy_scope")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let document = session.require_doc_mut()?;
            let templates = effect_template_map(document);
            let value = templates
                .get(name.as_str())
                .ok_or_else(|| {
                    UdeError::InvalidDocument(format!("unknown effect template \"{name}\""))
                })?
                .clone();
            let entries: Vec<ude_core::EffectEntry> =
                serde_json::from_value(value).map_err(|error| {
                    UdeError::InvalidDocument(format!("invalid effect template: {error}"))
                })?;
            let mut copied = 0usize;
            for target in targets.iter().filter_map(Value::as_str) {
                for entry in &entries {
                    let fresh = match entry {
                        ude_core::EffectEntry::Scoped { effect, scope, .. } => {
                            ude_core::EffectEntry::Scoped {
                                id: None,
                                effect: effect.clone(),
                                scope: if copy_scope { scope.clone() } else { None },
                            }
                        }
                        ude_core::EffectEntry::Plain(effect) => {
                            ude_core::EffectEntry::Plain(effect.clone())
                        }
                    };
                    document.add_effect(target, fresh)?;
                    copied += 1;
                }
            }
            Ok(text_result(
                json!({ "ok": true, "name": name, "copied": copied, "targets": targets.len() }),
            ))
        }
        other => Err(UdeError::InvalidDocument(format!(
            "effect_template unknown action \"{other}\""
        ))),
    }
}

fn tool_effect_copy(session: &mut Session, args: &Value) -> Result<Value> {
    let from = string_arg(args, "from_layer", "effect_copy")?;
    let targets = args
        .get("to_layers")
        .and_then(Value::as_array)
        .ok_or_else(|| UdeError::InvalidDocument("effect_copy needs to_layers[]".to_string()))?;
    let selected: Option<Vec<String>> =
        args.get("effect_ids")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            });
    let copy_scope = args
        .get("copy_scope")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let effects = {
        let document = session.require_doc()?;
        let layer = document
            .layers()
            .iter()
            .find(|layer| layer.id == from)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown source layer \"{from}\"")))?;
        layer
            .effects
            .iter()
            .filter(|entry| {
                selected.as_ref().is_none_or(|ids| {
                    entry
                        .id()
                        .is_some_and(|id| ids.iter().any(|item| item == id))
                })
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    if effects.is_empty() {
        return Err(UdeError::InvalidDocument(
            "effect_copy: source has no matching effects".to_string(),
        ));
    }
    let mut copied = 0usize;
    let document = session.require_doc_mut()?;
    for target in targets.iter().filter_map(Value::as_str) {
        for entry in &effects {
            let fresh = match entry {
                ude_core::EffectEntry::Scoped { effect, scope, .. } => {
                    ude_core::EffectEntry::Scoped {
                        id: None,
                        effect: effect.clone(),
                        scope: if copy_scope { scope.clone() } else { None },
                    }
                }
                ude_core::EffectEntry::Plain(effect) => {
                    ude_core::EffectEntry::Plain(effect.clone())
                }
            };
            document.add_effect(target, fresh)?;
            copied += 1;
        }
    }
    Ok(text_result(
        json!({ "ok": true, "copied": copied, "targets": targets.len() }),
    ))
}

fn is_edit_tool(name: &str) -> bool {
    matches!(
        name,
        "layer_add"
            | "layer_update"
            | "layer_delete"
            | "layer_reorder"
            | "layer_duplicate"
            | "group_add"
            | "group_ungroup"
            | "precomp_add"
            | "precomp_ungroup"
            | "ellipse_add"
            | "particle_add"
            | "path_add"
            | "image_add"
            | "video_add"
            | "text_add"
            | "text_split"
            | "text_reflow"
            | "effect_add"
            | "effect_update"
            | "effect_remove"
            | "effect_reorder"
            | "effect_copy"
            | "effect_template"
            | "filter_add"
            | "filter_update"
            | "filter_remove"
            | "filter_reorder"
            | "mask_set"
            | "transform_set"
            | "layer_timing_set"
            | "audio_set"
            | "audio_clear"
            | "audio_add"
            | "audio_update"
            | "audio_remove"
            | "timeline_set_duration"
            | "keyframe_set"
            | "keyframe_remove"
            | "design_apply"
            | "shot_compose"
            | "project_checkout"
            | "reference_trace"
            | "trace_brush"
            | "trace_anchor"
            | "trace_refine"
            | "trace_region_fill"
            | "trace_line_from_regions"
            | "trace_component"
            | "trace_soft_edges"
            | "engine_batch"
            | "engine_apply"
    )
}

/// Stable facade between adapters (MCP / CLI / future DSH panel) and the engine.
/// It owns the session state; adapters only translate JSON.
pub struct EngineService {
    session: Session,
}

impl EngineService {
    pub fn new() -> Self {
        Self {
            session: Session::new(),
        }
    }

    pub fn with_workspace(path: impl Into<PathBuf>) -> Self {
        Self {
            session: Session::with_workspace(path),
        }
    }

    pub(crate) fn session(&self) -> &Session {
        &self.session
    }

    pub(crate) fn session_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    /// Execute one operation with the standard edit/commit boundary.
    pub fn execute(&mut self, name: &str, args: &Value) -> Result<Value> {
        execute_on_session(&mut self.session, name, args)
    }

    /// Persist the session state (document + selection + workspace + design
    /// metadata).  Assets stay external; this is the durable session boundary.
    pub fn save_session(&self, path: &std::path::Path) -> Result<()> {
        let state = json!({
            "version": 1,
            "document": self.session.doc.as_ref().map(serde_json::to_value).transpose()?,
            "revision": self.session.revision,
            "workspace": self.session.workspace,
            "selection": self.session.selection,
            "design_mode": self.session.design_mode,
            "plan_lock": self.session.plan_lock,
            "design_plan": self.session.design_plan,
            "design_concept": self.session.design_concept,
            "canvas_preset": self.session.canvas_preset,
            "jobs": self.session.jobs.snapshot(),
        });
        if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
        std::fs::write(path, serde_json::to_vec_pretty(&state)?)?;
        Ok(())
    }

    /// Restore a session previously written by `save_session`.
    pub fn load_session(&mut self, path: &std::path::Path) -> Result<()> {
        let value: Value = serde_json::from_slice(&std::fs::read(path)?)?;
        if let Some(doc) = value.get("document") {
            self.session.doc = if doc.is_null() { None } else { Some(serde_json::from_value(doc.clone())?) };
        }
        self.session.revision = value.get("revision").and_then(Value::as_u64).unwrap_or(0);
        self.session.workspace = value.get("workspace").and_then(Value::as_str).map(std::path::PathBuf::from);
        if let Some(sel) = value.get("selection") { self.session.selection = sel.clone(); }
        if let Some(mode) = value.get("design_mode").and_then(Value::as_str) { self.session.design_mode = mode.to_string(); }
        self.session.plan_lock = value.get("plan_lock").and_then(Value::as_bool).unwrap_or(false);
        if let Some(plan) = value.get("design_plan") { self.session.design_plan = (!plan.is_null()).then(|| plan.clone()); }
        if let Some(concept) = value.get("design_concept") { self.session.design_concept = (!concept.is_null()).then(|| concept.clone()); }
        if let Some(preset) = value.get("canvas_preset").and_then(Value::as_str) { self.session.canvas_preset = preset.to_string(); }
        if let Some(jobs) = value.get("jobs").and_then(Value::as_array) { self.session.jobs.restore(jobs); }
        Ok(())
    }
}

impl Default for EngineService {
    fn default() -> Self {
        Self::new()
    }
}

/// One render request is the only public render entry. Adapters must not call
/// renderer functions directly.
#[derive(Debug, Clone)]
pub struct RenderToolRequest {
    pub kind: String,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub path: Option<String>,
}

impl RenderToolRequest {
    pub fn from_value(value: &Value) -> Result<Self> {
        let kind = value
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("preview")
            .to_string();
        let width = value.get("width").and_then(Value::as_u64).unwrap_or(1280) as u32;
        let height = value.get("height").and_then(Value::as_u64).unwrap_or(720) as u32;
        let scale = value.get("scale").and_then(Value::as_f64).unwrap_or(1.0) as f32;
        let path = value
            .get("path")
            .and_then(Value::as_str)
            .map(str::to_string);
        Ok(Self {
            kind,
            width,
            height,
            scale,
            path,
        })
    }
}

impl EngineService {
    /// Adapter entry: MCP/CLI/panel hand a raw JSON-RPC message to the facade.
    pub fn handle_message(&mut self, message: Value) -> Option<Value> {
        handle_message(&mut self.session, message)
    }

    /// Unified render entry; preview and export share this boundary.
    pub fn render(&mut self, request: &Value) -> Result<Value> {
        let request = RenderToolRequest::from_value(request)?;
        let mut args = json!({
            "width": request.width,
            "height": request.height,
            "scale": request.scale
        });
        if let Some(path) = &request.path {
            args["path"] = json!(path);
        }
        match request.kind.as_str() {
            "preview" => self.execute("render_preview", &args),
            "export" => self.execute("render_export", &args),
            other => Err(UdeError::InvalidDocument(format!(
                "render kind must be preview/export, got \"{other}\""
            ))),
        }
    }
}

fn execute_on_session(session: &mut Session, name: &str, args: &Value) -> Result<Value> {
    let edit = is_edit_tool(name)
        && !matches!(name, "engine_batch" | "engine_apply" | "reference_trace" | "trace_brush" | "trace_anchor" | "trace_refine" | "trace_region_fill" | "trace_line_from_regions" | "trace_component" | "trace_draw" | "trace_curve_fit");
    let before = if edit { session.snapshot() } else { None };
    let result = dispatch_tool(session, name, args);
    if edit && result.is_ok() {
        session.commit(name, before);
    }
    result
}

fn call_tool(session: &mut Session, params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let result = execute_on_session(session, name, &args);
    match result {
        Ok(value) => value,
        Err(error) => tool_error(&error),
    }
}

fn is_protected_mutation(name: &str) -> bool {
    is_edit_tool(name) || matches!(name, "undo" | "redo" | "doc_load" | "doc_recover")
}

fn is_actor_mutation(name: &str) -> bool {
    is_protected_mutation(name) || name == "doc_create"
}

fn is_executor_mutation(name: &str) -> bool {
    is_actor_mutation(name)
}

fn dispatch_tool(session: &mut Session, name: &str, args: &Value) -> Result<Value> {
    if session.actor_role == "executor" {
        let approved_trace = name == "reference_trace"
            && args.get("planId").and_then(Value::as_str).is_some();
        if is_executor_mutation(name) && !session.recipe_active && !approved_trace {
            return Err(UdeError::Unsupported(
                "execution_recipe: executor mutations must run inside execution_recipe.run"
                    .to_string(),
            ));
        }
    } else if session.actor_role != "main" && is_actor_mutation(name) {
        return Err(UdeError::Unsupported(format!(
            "hard_workflow: actor role \"{}\" is read-only for document mutations",
            session.actor_role
        )));
    }
    if session.actor_role != "main"
        && name == "design_manifest"
        && args.get("action").and_then(Value::as_str) == Some("accept")
    {
        return Err(UdeError::Unsupported(
            "hard_workflow: only the main producing agent can accept a manifest".to_string(),
        ));
    }
    if session.actor_role != "executor"
        && session.architecture_required
        && session.manifest_global.is_none()
        && is_protected_mutation(name)
    {
        return Err(UdeError::Unsupported(
            "hard_workflow: architecture is required; set design_manifest global before mutating"
                .to_string(),
        ));
    }
    if session.actor_role != "executor"
        && session.plan_lock
        && !session.manifest_accepted
        && is_protected_mutation(name)
    {
        return Err(UdeError::Unsupported(
            "hard_workflow: planLock is on; merge and accept design_manifest before mutating"
                .to_string(),
        ));
    }
    let result: Result<Value> = match name {
        "capabilities" => Ok(capabilities_result(session)),
        "doc_create" => tool_doc_create(session, &args),
        "doc_get" => tool_doc_get(session),
        "doc_save" => tool_doc_save(session, &args),
        "doc_load" => tool_doc_load(session, &args),
        "doc_recover" => tool_doc_recover(session),
        "undo" => tool_undo(session),
        "redo" => tool_redo(session),
        "design_plan" => tool_design_plan(session, &args),
        "design_apply" => tool_design_apply(session, &args),
        "shot_compose" => tool_shot_compose(session, &args),
        "design_qa" => tool_design_qa(session),
        "design_summary" => tool_design_summary(session),
        "skill_approval" => tool_skill_approval(session, &args),
        "design_mode" => tool_design_mode(session, &args),
        "design_manifest" => tool_design_manifest(session, &args),
        "design_block" => tool_design_block(session, &args),
        "reference_trace" => tool_reference_trace(session, &args),
        "trace_task" => tool_trace_task(session, &args),
        "trace_brush" => tool_trace_brush(session, &args),
        "trace_anchor" => tool_trace_anchor(session, &args),
        "trace_refine" => tool_trace_refine(session, &args),
        "trace_pool" => tool_trace_pool(session, &args),
        "trace_region_fill" => tool_trace_region_fill(session, &args),
        "trace_line_from_regions" => tool_trace_line_from_regions(session, &args),
        "trace_component" => tool_trace_component(session, &args),
        "trace_soft_edges" => tool_trace_soft_edges(session, &args),
        "execution_recipe" => tool_execution_recipe(session, &args),
        "project_create" => tool_project_create(session, &args),
        "project_open" => tool_project_open(session, &args),
        "project_index" => tool_project_index(session, &args),
        "project_shot" => tool_project_shot(session, &args),
        "project_shot_patch" => tool_project_shot_patch(session, &args),
        "project_preview" => tool_project_preview(session, &args),
        "project_commit" => tool_project_commit(session, &args),
        "project_export_json" => tool_project_export_json(session, &args),
        "project_import_json" => tool_project_import_json(session, &args),
        "project_assets_relink" => tool_project_assets_relink(session, &args),
        "project_assets_scan" => tool_project_assets_scan(session, &args),
        "project_assets_verify" => tool_project_assets_verify(session, &args),
        "project_undo" => tool_project_undo(session, &args),
        "project_shot_add" => tool_project_shot_add(session, &args),
        "project_shot_remove" => tool_project_shot_remove(session, &args),
        "project_shot_reorder" => tool_project_shot_reorder(session, &args),
        "project_meta_patch" => tool_project_meta_patch(session, &args),
        "project_checkout" => tool_project_checkout(session, &args),
        "project_save" => tool_project_save(session, &args),
        "layer_add" => tool_layer_add(session, &args),
        "layer_update" => tool_layer_update(session, &args),
        "layer_delete" => tool_layer_delete(session, &args),
        "layer_reorder" => tool_layer_reorder(session, &args),
        "layer_duplicate" => tool_layer_duplicate(session, &args),
        "group_add" => tool_group_add(session, &args),
        "group_ungroup" => tool_group_ungroup(session, &args),
        "precomp_add" => tool_precomp_add(session, &args),
        "precomp_list" => tool_precomp_list(session),
        "precomp_ungroup" => tool_precomp_ungroup(session, &args),
        "ellipse_add" => tool_ellipse_add(session, &args),
        "particle_add" => tool_particle_add(session, &args),
        "path_add" => tool_path_add(session, &args),
        "image_add" => tool_image_add(session, &args),
        "video_add" => tool_video_add(session, &args),
        "text_add" => tool_text_add(session, &args),
        "text_split" => tool_text_split(session, &args),
        "text_reflow" => tool_text_reflow(session, &args),
        "text_on_path" => tool_text_on_path(session, &args),
        "scene3d_add" => tool_scene3d_add(session, &args),
        "scene3d_layer_add" => tool_scene3d_layer_add(session, &args),
        "scene3d_preview" => tool_scene3d_preview(session, &args),
        "scene3d_vulkan_preview" => tool_scene3d_vulkan_preview(session, &args),
        "scene3d_vulkan_add" => tool_scene3d_vulkan_add(session, &args),
        "material_preview" => tool_material_preview(session, &args),
        "material_layer_add" => tool_material_layer_add(session, &args),
        "material_compare" => tool_material_compare(session, &args),
        "engine_batch" | "engine_apply" => tool_engine_batch(session, &args),
        "effect_copy" => tool_effect_copy(session, &args),
        "effect_template" => tool_effect_template(session, &args),
        "effect_add" => tool_effect_add(session, &args),
        "effect_update" => tool_effect_update(session, &args),
        "effect_remove" => tool_effect_remove(session, &args),
        "effect_reorder" => tool_effect_reorder(session, &args),
        "filter_add" => tool_filter_add(session, &args),
        "filter_update" => tool_filter_update(session, &args),
        "filter_remove" => tool_filter_remove(session, &args),
        "filter_reorder" => tool_filter_reorder(session, &args),
        "mask_set" => tool_mask_set(session, &args),
        "transform_set" => tool_transform_set(session, &args),
        "layer_timing_set" => tool_layer_timing_set(session, &args),
        "audio_set" => tool_audio_set(session, &args),
        "audio_clear" => tool_audio_clear(session),
        "audio_add" => tool_audio_add(session, &args),
        "audio_update" => tool_audio_update(session, &args),
        "audio_remove" => tool_audio_remove(session, &args),
        "audio_list" => tool_audio_list(session),
        "timeline_set_duration" => tool_timeline_set_duration(session, &args),
        "keyframe_set" => tool_keyframe_set(session, &args),
        "keyframe_remove" => tool_keyframe_remove(session, &args),
        "keyframe_list" => tool_keyframe_list(session, &args),
        "selection_set" => tool_selection_set(session, &args),
        "recording_sources" => tool_recording_sources(session, &args),
        "recording_start" => tool_recording_start(session, &args),
        "recording_status" => tool_recording_status(session, &args),
        "recording_stop" => tool_recording_stop(session, &args),
        "render_preview" => tool_render_preview(session, &args),
        "render_export" => tool_render_export(session, &args),
        "video_export" => tool_video_export(session, &args),
        "proxy_export" => tool_proxy_export(session, &args),
        "job_status" => tool_job_status(session, &args),
        "job_cancel" => tool_job_cancel(session, &args),
        "job_list" => tool_job_list(session),
        "job_resume" => tool_job_resume(session, &args),
        other => Err(UdeError::Unsupported(format!("unknown tool \"{other}\""))),
    };
    result
}

fn text_result(value: Value) -> Value {
    let text =
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{\"ok\":false}".to_string());
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": false
    })
}

fn tool_error(error: &UdeError) -> Value {
    json!({
        "content": [{ "type": "text", "text": format!("{}: {}", error.code(), error) }],
        "isError": true
    })
}

fn capabilities_result(session: &Session) -> Value {
    text_result(json!({
        "name": "ude",
        "version": env!("CARGO_PKG_VERSION"),
        "schemaVersion": SCHEMA_VERSION,
        "mcpProtocol": session.protocol_version,
        "toolset": active_toolset(),
        "toolsets": toolset_names(),
        "modes": ["rules", "free", "tool"],
        "canvas": { "max": MAX_CANVAS },
        "layers": { "types": ["rect", "ellipse", "image", "text", "video", "particle", "path", "group", "precomp"], "max": MAX_LAYERS, "masks": ["rect", "ellipse", "path"] },
        "formats": { "image": ["png", "jpeg", "webp"], "video": ["mp4", "webm", "gif"], "psd": true },
        "blendModes": blend_enum(),
        "effects": ["dropShadow", "outerGlow", "innerShadow", "innerGlow", "colorOverlay", "stroke", "gradientOverlay", "patternOverlay", "bevel", "satin"],
        "filters": ["blur", "posterize", "duotone", "levels", "hueSaturation", "filmGrain", "sharpen", "motionBlur", "unsharp", "highPass", "curves", "vignette", "glass"],
        "history": { "undoLimit": 50, "autosave": true, "recovery": true },
        "timeline": { "keyframes": ["x", "y", "w", "h", "opacity", "rotation", "scale_x", "scale_y", "effects.<id>.<field>", "filters.<id>.<field>"], "audio": true },
        "fonts": ude_gpu::system_font_summary(),
        "jobs": { "async": true, "formats": ["png", "jpeg", "webp", "psd", "mp4", "webm", "gif"] },
        "renderer": {
            "backend": "wgpu",
            "initialized": session.renderer.is_some()
        },
        "scene3d": {
            "backends": ude_scene3d::backend_status(),
            "software": true,
            "hardwareRayQuery": false
        }
    }))
}

fn tool_doc_create(session: &mut Session, args: &Value) -> Result<Value> {
    let requested_width = args.get("width").and_then(Value::as_u64);
    let requested_height = args.get("height").and_then(Value::as_u64);
    let (width, height) = match (requested_width, requested_height) {
        (Some(width), Some(height)) => (width, height),
        (None, None) => {
            let (width, height) = session.canvas_dimensions();
            (u64::from(width), u64::from(height))
        }
        _ => {
            return Err(UdeError::InvalidDocument(
                "doc_create needs both width and height, or neither".to_string(),
            ));
        }
    };
    let background = args
        .get("background")
        .and_then(Value::as_str)
        .unwrap_or("#FFFFFF");

    let width = u32::try_from(width)
        .map_err(|_| UdeError::InvalidDocument("width is too large".to_string()))?;
    let height = u32::try_from(height)
        .map_err(|_| UdeError::InvalidDocument("height is too large".to_string()))?;
    let document = Document::new(width, height, background)?;
    session.doc = Some(document);
    session.reset_history();
    session.autosave();
    Ok(text_result(json!({
        "ok": true,
        "canvas": { "width": width, "height": height, "background": background },
        "layerCount": 0,
        "revision": session.revision
    })))
}

fn tool_doc_get(session: &Session) -> Result<Value> {
    let document = session.require_doc()?;
    Ok(text_result(json!({
        "document": serde_json::to_value(document)?,
        "revision": session.revision,
        "canUndo": !session.undo.is_empty(),
        "canRedo": !session.redo.is_empty(),
        "undoDepth": session.undo.len(),
        "redoDepth": session.redo.len()
    })))
}

fn tool_doc_save(session: &Session, args: &Value) -> Result<Value> {
    let document = session.require_doc()?;
    let requested = args.get("path").and_then(Value::as_str);
    let path = session.resolve_workspace_path(requested, "projects/default/design.json")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = document.to_json()?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text.as_bytes())?;
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    std::fs::rename(&tmp, &path)?;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "bytes": text.len()
    })))
}

fn tool_doc_load(session: &mut Session, args: &Value) -> Result<Value> {
    let requested = string_arg(args, "path", "doc_load")?;
    let path = session.resolve_workspace_path(Some(&requested), "projects/default/design.json")?;
    let text = std::fs::read_to_string(&path)?;
    let mut document: Document = serde_json::from_str(&text)?;
    document.ensure_ids();
    document.validate()?;
    session.doc = Some(document);
    session.reset_history();
    session.autosave();
    let doc = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "schemaVersion": doc.schema_version,
        "layerCount": doc.layers().len(),
        "revision": session.revision
    })))
}

fn tool_doc_recover(session: &mut Session) -> Result<Value> {
    let root = session.workspace()?;
    let mut path = root.join("cache").join("autosave.json");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(primary_error) => {
            let backup = path.with_extension("json.bak");
            match std::fs::read_to_string(&backup) {
                Ok(text) => {
                    path = backup;
                    text
                }
                Err(_) => return Err(primary_error.into()),
            }
        }
    };
    let mut document: Document = serde_json::from_str(&text)?;
    document.ensure_ids();
    document.validate()?;
    session.doc = Some(document);
    session.reset_history();
    let doc = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "schemaVersion": doc.schema_version,
        "layerCount": doc.layers().len(),
        "revision": session.revision
    })))
}

fn tool_undo(session: &mut Session) -> Result<Value> {
    session.undo()?;
    let doc = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "revision": session.revision,
        "layerCount": doc.layers().len(),
        "canUndo": !session.undo.is_empty(),
        "canRedo": !session.redo.is_empty()
    })))
}

fn tool_redo(session: &mut Session) -> Result<Value> {
    session.redo()?;
    let doc = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "revision": session.revision,
        "layerCount": doc.layers().len(),
        "canUndo": !session.undo.is_empty(),
        "canRedo": !session.redo.is_empty()
    })))
}

// ---------------------------------------------------------------------------
// Design-verb facade
//
// The primitives above are the renderer's internal vocabulary. These tools are
// the first slice of the design-verb layer: a compact shot plan is validated
// and compiled as one transaction, so callers do not need to hand-write a
// document JSON or replay dozens of layer/keyframe calls.
// ---------------------------------------------------------------------------

fn plan_arg<'a>(args: &'a Value, tool: &str) -> Result<&'a Value> {
    args.get("plan")
        .filter(|value| value.is_object())
        .ok_or_else(|| UdeError::InvalidDocument(format!("{tool}: missing object `plan`")))
}

fn plan_f64(value: &Value, key: &str, context: &str) -> Result<f64> {
    value
        .get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| UdeError::InvalidDocument(format!("{context}: `{key}` must be a number")))
}

fn plan_opt_f64(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(Value::as_f64)
}

fn plan_u32(value: &Value, key: &str, context: &str) -> Result<u32> {
    let number = plan_f64(value, key, context)?;
    if !number.is_finite() || number < 0.0 || number.fract() != 0.0 || number > u32::MAX as f64 {
        return Err(UdeError::InvalidDocument(format!(
            "{context}: `{key}` must be a non-negative integer"
        )));
    }
    Ok(number as u32)
}

fn plan_opt_str(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

fn parse_layer_kind(kind: &str, context: &str) -> Result<LayerKind> {
    match kind {
        "rect" => Ok(LayerKind::Rect),
        "ellipse" => Ok(LayerKind::Ellipse),
        "text" => Ok(LayerKind::Text),
        "image" => Ok(LayerKind::Image),
        "video" => Ok(LayerKind::Video),
        other => Err(UdeError::InvalidDocument(format!(
            "{context}: unsupported element kind `{other}` (rect/ellipse/text/image/video)"
        ))),
    }
}

fn parse_text_align(value: &Value) -> TextAlign {
    match value.get("align").and_then(Value::as_str).unwrap_or("left") {
        "center" => TextAlign::Center,
        "right" => TextAlign::Right,
        _ => TextAlign::Left,
    }
}

fn parse_image_fit(value: &Value) -> ImageFit {
    match value.get("fit").and_then(Value::as_str).unwrap_or("cover") {
        "contain" => ImageFit::Contain,
        "stretch" => ImageFit::Stretch,
        _ => ImageFit::Cover,
    }
}

fn parse_easing(value: Option<&Value>) -> Easing {
    match value.and_then(Value::as_str).unwrap_or("linear") {
        "hold" => Easing::Hold,
        "easeIn" => Easing::EaseIn,
        "easeOut" => Easing::EaseOut,
        "easeInOut" => Easing::EaseInOut,
        _ => Easing::Linear,
    }
}

fn compile_design_plan(plan: &Value) -> Result<(Document, Vec<Value>)> {
    let width = plan.get("width").and_then(Value::as_u64).unwrap_or(1920);
    let height = plan.get("height").and_then(Value::as_u64).unwrap_or(1080);
    if width == 0 || height == 0 || width > MAX_CANVAS as u64 || height > MAX_CANVAS as u64 {
        return Err(UdeError::InvalidDocument(format!(
            "design plan: canvas {width}x{height} is outside 1..={MAX_CANVAS}"
        )));
    }
    let frames = plan
        .get("frames")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .max(1) as u32;
    let fps = plan
        .get("fps")
        .and_then(Value::as_str)
        .unwrap_or("30/1")
        .to_string();
    let background = plan
        .get("background")
        .and_then(Value::as_str)
        .unwrap_or("#080A0D");

    let shots = plan.get("shots").and_then(Value::as_array).ok_or_else(|| {
        UdeError::InvalidDocument("design plan: `shots` must be an array".to_string())
    })?;
    if shots.is_empty() {
        return Err(UdeError::InvalidDocument(
            "design plan: at least one shot is required".to_string(),
        ));
    }

    let mut doc = Document::new(width as u32, height as u32, background)?;
    doc.set_duration(frames, Some(fps.clone()))?;
    if let Some(name) = plan.get("name").and_then(Value::as_str) {
        doc.composition.name = name.to_string();
    }

    let mut warnings: Vec<Value> = Vec::new();
    let mut used_ids: HashSet<String> = HashSet::new();
    let mut asset_slots: HashMap<String, Vec<String>> = HashMap::new();
    let mut previous_end: Option<u32> = None;

    for (shot_index, shot) in shots.iter().enumerate() {
        let context = format!("design plan shot[{shot_index}]");
        let shot_id = shot
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("shot-{}", shot_index + 1));
        let start = shot.get("start_frame").and_then(Value::as_u64).unwrap_or(0) as u32;
        let end = shot
            .get("end_frame")
            .and_then(Value::as_u64)
            .unwrap_or(frames as u64) as u32;
        if start >= end || end > frames {
            return Err(UdeError::InvalidDocument(format!(
                "{context}: invalid timing {start}..{end} (frames={frames})"
            )));
        }
        if let Some(previous) = previous_end
            && start < previous
        {
            warnings.push(json!({
                "code": "shot_overlap",
                "shot": shot_id,
                "message": "shot starts before the previous shot ends"
            }));
        }
        previous_end = Some(end);

        if let Some(bg) = shot.get("background").and_then(Value::as_str) {
            let id = format!("{shot_id}-background");
            if !used_ids.insert(id.clone()) {
                return Err(UdeError::InvalidDocument(format!(
                    "{context}: duplicate layer id `{id}`"
                )));
            }
            let mut spec = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, width as f32, height as f32);
            spec.id = Some(id);
            spec.name = Some(format!("{shot_id} background"));
            spec.fill = Some(bg.to_string());
            spec.timing = LayerTiming {
                start_frame: start,
                end_frame: Some(end),
            };
            doc.add_layer(spec)?;
        }

        let elements = shot
            .get("elements")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for (element_index, element) in elements.iter().enumerate() {
            let element_context = format!("{context}.elements[{element_index}]");
            let kind_name = element
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("rect");
            let kind = parse_layer_kind(kind_name, &element_context)?;
            let id = element
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("{shot_id}-el-{}", element_index + 1));
            if !used_ids.insert(id.clone()) {
                return Err(UdeError::InvalidDocument(format!(
                    "{element_context}: duplicate layer id `{id}`"
                )));
            }

            let x = plan_f64(element, "x", &element_context)? as f32;
            let y = plan_f64(element, "y", &element_context)? as f32;
            let w = plan_f64(element, "w", &element_context)? as f32;
            let h = plan_f64(element, "h", &element_context)? as f32;
            if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
                return Err(UdeError::InvalidDocument(format!(
                    "{element_context}: width and height must be positive"
                )));
            }
            let mut spec = LayerSpec::new(kind, x, y, w, h);
            spec.id = Some(id.clone());
            spec.name = plan_opt_str(element, "name").or_else(|| Some(id.clone()));
            spec.opacity = plan_opt_f64(element, "opacity").unwrap_or(1.0) as f32;
            spec.blend = blend_arg(element)?;

            let element_start = element
                .get("start_frame")
                .and_then(Value::as_u64)
                .map(|value| value as u32)
                .unwrap_or(start);
            let element_end = element
                .get("end_frame")
                .and_then(Value::as_u64)
                .map(|value| value as u32)
                .unwrap_or(end);
            if element_start >= element_end || element_end > frames {
                return Err(UdeError::InvalidDocument(format!(
                    "{element_context}: invalid timing {element_start}..{element_end}"
                )));
            }
            spec.timing = LayerTiming {
                start_frame: element_start,
                end_frame: Some(element_end),
            };

            if x < 0.0 || y < 0.0 || x + w > width as f32 || y + h > height as f32 {
                warnings.push(json!({
                    "code": "out_of_canvas",
                    "layer": id,
                    "message": "layer extends outside the canvas"
                }));
            }

            match kind {
                LayerKind::Text => {
                    let text = element
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let size = plan_opt_f64(element, "size").unwrap_or(48.0) as f32;
                    let color = element
                        .get("color")
                        .and_then(Value::as_str)
                        .unwrap_or("#F2EFE6")
                        .to_string();
                    let font = element
                        .get("font")
                        .and_then(Value::as_str)
                        .unwrap_or("sans-serif")
                        .to_string();
                    let weight = element
                        .get("weight")
                        .and_then(Value::as_u64)
                        .unwrap_or(400)
                        .clamp(100, 900) as u16;
                    let line_height = plan_opt_f64(element, "line_height").unwrap_or(1.2) as f32;
                    spec.text = Some(TextSpec {
                        text,
                        size,
                        font,
                        weight,
                        color,
                        italic: element
                            .get("italic")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        vertical: element
                            .get("vertical")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        align: parse_text_align(element),
                        line_height,
                        runs: Vec::new(),
                    });
                }
                LayerKind::Image | LayerKind::Video => {
                    let src = element
                        .get("src")
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            UdeError::InvalidDocument(format!(
                                "{element_context}: `{kind_name}` requires `src`"
                            ))
                        })?
                        .to_string();
                    let reuse = element
                        .get("reuse")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if let Some(previous) = asset_slots.get(&src)
                        && !reuse
                    {
                        return Err(UdeError::InvalidDocument(format!(
                            "asset_reuse: `{src}` is already bound to {previous:?}; set `reuse: true` only if intentional"
                        )));
                    }
                    asset_slots.entry(src.clone()).or_default().push(id.clone());
                    if kind == LayerKind::Image {
                        spec.image = Some(ImageSpec {
                            src,
                            fit: parse_image_fit(element),
                        });
                    } else {
                        let start_frame = element
                            .get("video_start_frame")
                            .and_then(Value::as_u64)
                            .unwrap_or(0) as u32;
                        spec.video = Some(VideoSpec {
                            src,
                            fit: parse_image_fit(element),
                            start_frame,
                            fps: plan_opt_str(element, "fps"),
                        });
                    }
                }
                _ => {
                    spec.fill = Some(
                        element
                            .get("fill")
                            .and_then(Value::as_str)
                            .unwrap_or("#F2EFE6")
                            .to_string(),
                    );
                }
            }

            if let Some(keyframes) = element.get("keyframes").and_then(Value::as_object) {
                for (property, values) in keyframes {
                    let values = values.as_array().ok_or_else(|| {
                        UdeError::InvalidDocument(format!(
                            "{element_context}: keyframes.{property} must be an array"
                        ))
                    })?;
                    let mut track = Vec::new();
                    for (index, keyframe) in values.iter().enumerate() {
                        let frame = plan_u32(
                            keyframe,
                            "frame",
                            &format!("{element_context}.keyframes.{property}[{index}]"),
                        )?;
                        let value = plan_f64(
                            keyframe,
                            "value",
                            &format!("{element_context}.keyframes.{property}[{index}]"),
                        )? as f32;
                        track.push(Keyframe {
                            frame,
                            value,
                            easing: parse_easing(keyframe.get("easing")),
                        });
                    }
                    spec.keyframes.insert(property.clone(), track);
                }
            }

            doc.add_layer(spec)?;
        }
    }

    Ok((doc, warnings))
}

fn summarize_doc(doc: &Document) -> Value {
    let mut assets: Vec<String> = Vec::new();
    for layer in doc.layers() {
        if let Some(image) = &layer.image
            && !assets.contains(&image.src)
        {
            assets.push(image.src.clone());
        }
        if let Some(video) = &layer.video
            && !assets.contains(&video.src)
        {
            assets.push(video.src.clone());
        }
    }
    json!({
        "width": doc.composition.canvas.width,
        "height": doc.composition.canvas.height,
        "frames": doc.composition.duration.frames,
        "fps": doc.composition.duration.fps,
        "layerCount": doc.layers().len(),
        "assets": assets,
        "name": doc.composition.name
    })
}

fn resolve_project_asset(root: &Path, src: &str) -> Result<PathBuf> {
    let relative = Path::new(src);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(UdeError::InvalidDocument(format!(
            "asset_path_not_relative: `{src}` must stay inside the project root"
        )));
    }
    Ok(root.join(relative))
}

fn validate_design_assets(doc: &Document, workspace: Option<&Path>) -> Result<()> {
    let Some(workspace) = workspace else {
        return Ok(());
    };
    let mut missing: Vec<String> = Vec::new();
    for layer in doc.layers() {
        let src = layer
            .image
            .as_ref()
            .map(|image| image.src.as_str())
            .or_else(|| layer.video.as_ref().map(|video| video.src.as_str()));
        if let Some(src) = src {
            let path = resolve_project_asset(workspace, src)?;
            if !path.is_file() && !missing.iter().any(|item| item == src) {
                missing.push(src.to_string());
            }
        }
    }
    if missing.is_empty() {
        Ok(())
    } else {
        Err(UdeError::InvalidDocument(format!(
            "missing_assets: {}",
            missing.join(", ")
        )))
    }
}

fn tool_design_plan(session: &Session, args: &Value) -> Result<Value> {
    let plan = plan_arg(args, "design_plan")?;
    let (doc, warnings) = compile_design_plan(plan)?;
    validate_design_assets(&doc, session.workspace().ok().as_deref())?;
    Ok(text_result(json!({
        "ok": true,
        "summary": summarize_doc(&doc),
        "warnings": warnings
    })))
}

fn tool_design_apply(session: &mut Session, args: &Value) -> Result<Value> {
    let plan = plan_arg(args, "design_apply")?;
    let (doc, warnings) = compile_design_plan(plan)?;
    validate_design_assets(&doc, session.workspace().ok().as_deref())?;
    let before = session.snapshot();
    session.doc = Some(doc);
    if let Some(before) = before {
        session.commit("design_apply", Some(before));
    } else {
        session.revision += 1;
        session.autosave();
    }
    session.design_plan = Some(plan.clone());
    if let Some(concept) = plan.get("concept") {
        session.design_concept = Some(concept.clone());
    }
    let doc = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "revision": session.revision,
        "summary": summarize_doc(doc),
        "warnings": warnings
    })))
}

fn tool_shot_compose(session: &mut Session, args: &Value) -> Result<Value> {
    let shot = args
        .get("shot")
        .filter(|value| value.is_object())
        .ok_or_else(|| {
            UdeError::InvalidDocument("shot_compose: missing object `shot`".to_string())
        })?;
    let shot_id = shot
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| UdeError::InvalidDocument("shot_compose: shot.id is required".to_string()))?
        .to_string();
    let mut plan = session.design_plan.clone().ok_or_else(|| {
        UdeError::InvalidDocument(
            "shot_compose: no applied design plan; call design_apply first".to_string(),
        )
    })?;
    let shots = plan
        .get_mut("shots")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| {
            UdeError::InvalidDocument("shot_compose: applied plan has no shots array".to_string())
        })?;
    if let Some(index) = shots
        .iter()
        .position(|item| item.get("id") == Some(&json!(shot_id)))
    {
        shots[index] = shot.clone();
    } else {
        shots.push(shot.clone());
    }
    let (doc, warnings) = compile_design_plan(&plan)?;
    validate_design_assets(&doc, session.workspace().ok().as_deref())?;
    let before = session.snapshot();
    session.doc = Some(doc);
    if let Some(before) = before {
        session.commit("shot_compose", Some(before));
    } else {
        session.revision += 1;
        session.autosave();
    }
    session.design_plan = Some(plan);
    let doc = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "revision": session.revision,
        "shot": shot_id,
        "summary": summarize_doc(doc),
        "warnings": warnings
    })))
}

fn collect_doc_qa(doc: &Document, workspace: Option<&Path>) -> Value {
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<Value> = Vec::new();
    if let Err(error) = doc.validate() {
        errors.push(error.to_string());
    }
    let mut sources: HashMap<String, Vec<String>> = HashMap::new();
    for layer in doc.layers() {
        let src = layer
            .image
            .as_ref()
            .map(|image| image.src.clone())
            .or_else(|| layer.video.as_ref().map(|video| video.src.clone()));
        if let Some(src) = src {
            sources
                .entry(src.clone())
                .or_default()
                .push(layer.id.clone());
            if let Some(workspace) = workspace
                && !errors.iter().any(|error| error.contains(&src))
            {
                match resolve_project_asset(workspace, &src) {
                    Ok(path) if !path.is_file() => {
                        errors.push(format!("missing_asset: `{src}`"));
                    }
                    Ok(_) => {}
                    Err(error) => errors.push(error.to_string()),
                }
            }
        }
        if layer.x < 0.0
            || layer.y < 0.0
            || layer.x + layer.w > doc.composition.canvas.width as f32
            || layer.y + layer.h > doc.composition.canvas.height as f32
        {
            warnings.push(json!({
                "code": "out_of_canvas",
                "layer": layer.id,
                "message": "layer extends outside the canvas"
            }));
        }
    }
    for (src, slots) in sources {
        if slots.len() > 1 {
            warnings.push(json!({
                "code": "asset_shared",
                "src": src,
                "slots": slots,
                "message": "same asset is used by more than one layer"
            }));
        }
    }
    json!({
        "ok": errors.is_empty(),
        "errors": errors,
        "warnings": warnings,
        "summary": summarize_doc(doc)
    })
}

fn tool_design_qa(session: &Session) -> Result<Value> {
    let doc = session.require_doc()?;
    Ok(text_result(collect_doc_qa(
        doc,
        session.workspace().ok().as_deref(),
    )))
}

fn manifest_hash(value: &Value) -> String {
    let text = serde_json::to_string(value).unwrap_or_default();
    let mut hash = 1469598103934665603u64;
    for byte in text.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(1099511628211);
    }
    format!("{hash:016x}")
}

fn design_project(session: &Session, args: &Value) -> Result<String> {
    let project = args
        .get("project")
        .and_then(Value::as_str)
        .unwrap_or("default");
    if project.is_empty()
        || project.contains(['/', '\\'])
        || project == ".."
        || project.contains("..")
    {
        return Err(UdeError::InvalidDocument(
            "invalid artifact project id".to_string(),
        ));
    }
    let _ = session;
    Ok(project.to_string())
}

fn design_artifact_path(session: &Session, project: &str) -> Result<PathBuf> {
    Ok(session
        .workspace()?
        .join("projects")
        .join(project)
        .join("artifacts")
        .join("design")
        .join("manifest.json"))
}

fn persist_design_artifacts(session: &Session, project: &str) -> Result<()> {
    let path = design_artifact_path(session, project)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let value = json!({
        "schemaVersion": 1,
        "project": project,
        "global": session.manifest_global,
        "regions": session.manifest_regions,
        "manifest": session.manifest,
        "manifestHash": session.manifest_hash,
        "accepted": session.manifest_accepted,
        "acceptedRevision": session.manifest_accepted_revision,
        "updatedAt": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
    });
    let text = serde_json::to_string_pretty(&value)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn load_design_artifacts(session: &mut Session, project: &str) -> Result<Value> {
    let path = design_artifact_path(session, project)?;
    let text = std::fs::read_to_string(&path).map_err(|error| {
        UdeError::InvalidDocument(format!(
            "cannot load manifest artifacts {}: {error}",
            path.display()
        ))
    })?;
    let value: Value = serde_json::from_str(&text)?;
    session.manifest_global = value
        .get("global")
        .cloned()
        .filter(|value| !value.is_null());
    session.manifest_regions = value
        .get("regions")
        .and_then(Value::as_object)
        .map(|regions| {
            regions
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default();
    session.manifest = value
        .get("manifest")
        .cloned()
        .filter(|value| !value.is_null());
    session.manifest_hash = value
        .get("manifestHash")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    session.manifest_accepted = value
        .get("accepted")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    session.manifest_accepted_revision = value
        .get("acceptedRevision")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Ok(json!({
        "ok": true,
        "action": "load",
        "project": project,
        "path": path.display().to_string(),
        "accepted": session.manifest_accepted,
        "manifestHash": session.manifest_hash,
        "regions": session.manifest_regions.keys().cloned().collect::<Vec<_>>()
    }))
}

fn validate_manifest_node(
    node: &Value,
    seen: &mut HashSet<String>,
    parent: Option<&str>,
) -> Result<()> {
    let object = node
        .as_object()
        .ok_or_else(|| UdeError::InvalidDocument("manifest node must be an object".to_string()))?;
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| UdeError::InvalidDocument("manifest node needs id".to_string()))?;
    if id.is_empty() || !seen.insert(id.to_string()) {
        return Err(UdeError::InvalidDocument(format!(
            "duplicate or empty manifest id \"{id}\""
        )));
    }
    if let Some(declared) = object.get("parent").and_then(Value::as_str) {
        if let Some(parent) = parent {
            if declared != parent {
                return Err(UdeError::InvalidDocument(format!(
                    "node \"{id}\" parent mismatch"
                )));
            }
        }
    }
    if let Some(children) = object.get("children").and_then(Value::as_array) {
        for child in children {
            validate_manifest_node(child, seen, Some(id))?;
        }
    }
    Ok(())
}

fn tool_design_mode(session: &mut Session, args: &Value) -> Result<Value> {
    if let Some(mode) = args.get("mode").and_then(Value::as_str) {
        if !matches!(mode, "rules" | "free" | "tool") {
            return Err(UdeError::InvalidDocument(
                "mode must be rules, free or tool".to_string(),
            ));
        }
        if session.design_mode != mode || mode != "free" {
            session.manifest_accepted = false;
            session.manifest_accepted_revision = 0;
        }
        session.design_mode = mode.to_string();
        session.plan_lock = if mode == "tool" {
            false
        } else {
            args.get("planLock")
                .and_then(Value::as_bool)
                .unwrap_or(true)
        };
    }
    if let Some(lock) = args.get("planLock").and_then(Value::as_bool) {
        if session.design_mode == "tool" && lock {
            return Err(UdeError::InvalidDocument(
                "tool mode is direct-call; planLock must be false".to_string(),
            ));
        }
        if lock {
            session.manifest_accepted = false;
            session.manifest_accepted_revision = 0;
        }
        session.plan_lock = lock;
    }
    session.architecture_required = session.plan_lock;
    Ok(text_result(json!({
        "ok": true,
        "designMode": session.design_mode,
        "planLock": session.plan_lock,
        "architectureRequired": session.architecture_required,
        "manifestAccepted": session.manifest_accepted,
        "manifestHash": session.manifest_hash,
        "revision": session.revision
    })))
}

fn clear_design_manifest_binding(session: &mut Session) {
    if let Some(doc) = session.doc.as_mut() {
        doc.extensions.remove("ude.design_manifest");
    }
}

fn bind_design_manifest_to_document(session: &mut Session) {
    let Some(doc) = session.doc.as_mut() else {
        return;
    };
    let regions: Vec<String> = session.manifest_regions.keys().cloned().collect();
    doc.extensions.insert(
        "ude.design_manifest".to_string(),
        json!({
            "manifestHash": session.manifest_hash,
            "acceptedRevision": session.manifest_accepted_revision,
            "executionRecipe": session.execution_recipe.as_ref().and_then(|recipe| recipe.get("recipeId")).cloned(),
            "recipeActive": session.recipe_active,
            "regions": regions
        }),
    );
}

fn rebuild_manifest(session: &mut Session) -> Result<()> {
    let global = session
        .manifest_global
        .clone()
        .ok_or_else(|| UdeError::InvalidDocument("merge needs global".to_string()))?;
    let declared: Vec<String> = global
        .get("regions")
        .and_then(Value::as_array)
        .map(|regions| {
            regions
                .iter()
                .filter_map(|region| region.get("id").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if declared.is_empty() {
        return Err(UdeError::InvalidDocument(
            "global architecture needs regions[]".to_string(),
        ));
    }
    let mut children = Vec::new();
    for id in &declared {
        let region = session
            .manifest_regions
            .get(id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("missing region design \"{id}\"")))?;
        children.push(region.clone());
    }
    let manifest = json!({
        "id": "root",
        "kind": "frame",
        "tokens": global.get("tokens").cloned().unwrap_or(Value::Null),
        "children": children
    });
    let mut seen = HashSet::new();
    validate_manifest_node(&manifest, &mut seen, Some("root"))?;
    session.manifest_hash = manifest_hash(&manifest);
    session.manifest = Some(manifest);
    session.manifest_accepted = false;
    session.manifest_accepted_revision = 0;
    clear_design_manifest_binding(session);
    Ok(())
}

fn block_dir(session: &Session, project: &str) -> Result<PathBuf> {
    Ok(design_artifact_path(session, project)?
        .parent()
        .ok_or_else(|| UdeError::WorkspaceNotSet)?
        .join("blocks"))
}

fn block_file(session: &Session, project: &str, kind: &str, block_id: &str) -> Result<PathBuf> {
    let safe: String = block_id
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') { ch } else { '-' })
        .collect();
    Ok(block_dir(session, project)?.join(format!("{kind}-{safe}.json")))
}

fn ensure_block_scope(session: &Session, block_id: &str) -> Result<()> {
    if session.actor_role == "block-designer" {
        if let Some(scope) = &session.block_scope {
            if scope != block_id {
                return Err(UdeError::Unsupported(format!(
                    "design_block: block scope is \"{scope}\", not \"{block_id}\""
                )));
            }
        }
    }
    Ok(())
}

fn tool_design_block(session: &mut Session, args: &Value) -> Result<Value> {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("status");
    let project = args
        .get("project")
        .and_then(Value::as_str)
        .unwrap_or("default");
    match action {
        "brief" => {
            if !matches!(session.actor_role.as_str(), "main" | "design-lead") {
                return Err(UdeError::Unsupported(
                    "design_block: only Design Lead/main writes briefs".to_string(),
                ));
            }
            let brief = args
                .get("brief")
                .and_then(Value::as_object)
                .ok_or_else(|| UdeError::InvalidDocument("design_block brief needs brief{}".to_string()))?;
            let block_id = args
                .get("blockId")
                .or_else(|| brief.get("blockId"))
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("design_block brief needs blockId".to_string()))?;
            let intent = brief.get("intent").and_then(Value::as_str).unwrap_or("").trim();
            if intent.is_empty() {
                return Err(UdeError::InvalidDocument("design_block brief needs intent".to_string()));
            }
            let bounds = brief
                .get("bounds")
                .and_then(Value::as_object)
                .ok_or_else(|| UdeError::InvalidDocument("design_block brief needs bounds{}".to_string()))?;
            for key in ["x", "y", "w", "h"] {
                if !bounds.get(key).and_then(Value::as_f64).is_some() {
                    return Err(UdeError::InvalidDocument(format!("design_block brief bounds.{key} required")));
                }
            }
            if bounds.get("w").and_then(Value::as_f64).unwrap_or(0.0) <= 0.0
                || bounds.get("h").and_then(Value::as_f64).unwrap_or(0.0) <= 0.0
            {
                return Err(UdeError::InvalidDocument("design_block brief bounds must be positive".to_string()));
            }
            let brief_value = Value::Object(brief.clone());
            let hash = manifest_hash(&brief_value);
            let file = block_file(session, project, "brief", block_id)?;
            if let Some(parent) = file.parent() { std::fs::create_dir_all(parent)?; }
            let value = json!({
                "schemaVersion": 1,
                "blockId": block_id,
                "briefHash": hash,
                "brief": brief_value
            });
            std::fs::write(&file, serde_json::to_string_pretty(&value)?)?;
            Ok(text_result(json!({
                "ok": true, "action": "brief", "blockId": block_id,
                "briefHash": hash, "path": file.display().to_string()
            })))
        }
        "design" => {
            if !matches!(session.actor_role.as_str(), "main" | "block-designer") {
                return Err(UdeError::Unsupported(
                    "design_block: only Block Designer/main writes designs".to_string(),
                ));
            }
            let design = args
                .get("design")
                .and_then(Value::as_object)
                .ok_or_else(|| UdeError::InvalidDocument("design_block design needs design{}".to_string()))?;
            let block_id = args
                .get("blockId")
                .or_else(|| design.get("blockId"))
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("design_block design needs blockId".to_string()))?;
            ensure_block_scope(session, block_id)?;
            let brief_file = block_file(session, project, "brief", block_id)?;
            let brief_text = std::fs::read_to_string(&brief_file).map_err(|error| {
                UdeError::InvalidDocument(format!("design_block: brief missing for {block_id}: {error}"))
            })?;
            let brief: Value = serde_json::from_str(&brief_text)?;
            let brief_hash = brief.get("briefHash").and_then(Value::as_str).unwrap_or("");
            if let Some(requested) = args.get("briefHash").and_then(Value::as_str) {
                if requested != brief_hash {
                    return Err(UdeError::Unsupported("design_block: briefHash mismatch".to_string()));
                }
            }
            let nodes = design.get("nodes").and_then(Value::as_array);
            if !nodes.is_some_and(|nodes| !nodes.is_empty()) {
                return Err(UdeError::InvalidDocument("design_block design needs nodes[]".to_string()));
            }
            let value = json!({
                "schemaVersion": 1,
                "blockId": block_id,
                "briefHash": brief_hash,
                "design": Value::Object(design.clone())
            });
            let file = block_file(session, project, "design", block_id)?;
            if let Some(parent) = file.parent() { std::fs::create_dir_all(parent)?; }
            std::fs::write(&file, serde_json::to_string_pretty(&value)?)?;
            Ok(text_result(json!({
                "ok": true, "action": "design", "blockId": block_id,
                "briefHash": brief_hash, "path": file.display().to_string()
            })))
        }
        "summary" => {
            if !matches!(session.actor_role.as_str(), "main" | "block-designer") {
                return Err(UdeError::Unsupported(
                    "design_block: only Block Designer/main writes summaries".to_string(),
                ));
            }
            let block_id = args
                .get("blockId")
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("design_block summary needs blockId".to_string()))?;
            ensure_block_scope(session, block_id)?;
            let design_file = block_file(session, project, "design", block_id)?;
            let design_text = std::fs::read_to_string(&design_file).map_err(|error| {
                UdeError::InvalidDocument(format!("design_block: design missing for {block_id}: {error}"))
            })?;
            let design: Value = serde_json::from_str(&design_text)?;
            let design_hash = manifest_hash(&design);
            let summary = args
                .get("summary")
                .and_then(Value::as_object)
                .ok_or_else(|| UdeError::InvalidDocument("design_block summary needs summary{}".to_string()))?;
            let value = json!({
                "schemaVersion": 1,
                "blockId": block_id,
                "briefHash": design.get("briefHash").cloned().unwrap_or(Value::Null),
                "designHash": design_hash,
                "summary": Value::Object(summary.clone())
            });
            let file = block_file(session, project, "summary", block_id)?;
            if let Some(parent) = file.parent() { std::fs::create_dir_all(parent)?; }
            std::fs::write(&file, serde_json::to_string_pretty(&value)?)?;
            Ok(text_result(json!({
                "ok": true, "action": "summary", "blockId": block_id,
                "designHash": design_hash, "path": file.display().to_string()
            })))
        }
        "review" => {
            if !matches!(session.actor_role.as_str(), "main" | "design-lead") {
                return Err(UdeError::Unsupported(
                    "design_block: only Design Lead/main reviews blocks".to_string(),
                ));
            }
            let block_id = args
                .get("blockId")
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("design_block review needs blockId".to_string()))?;
            let summary_file = block_file(session, project, "summary", block_id)?;
            let summary_text = std::fs::read_to_string(&summary_file).map_err(|error| {
                UdeError::InvalidDocument(format!("design_block: summary missing for {block_id}: {error}"))
            })?;
            let summary: Value = serde_json::from_str(&summary_text)?;
            let decision = args
                .get("decision")
                .and_then(Value::as_str)
                .unwrap_or("approved");
            if !matches!(decision, "approved" | "revision") {
                return Err(UdeError::InvalidDocument(
                    "design_block review decision must be approved/revision".to_string(),
                ));
            }
            let notes = args.get("notes").and_then(Value::as_str).unwrap_or("");
            if decision == "revision" && notes.trim().is_empty() {
                return Err(UdeError::InvalidDocument(
                    "design_block review needs notes when decision=revision".to_string(),
                ));
            }
            let request_detail = args
                .get("requestDetail")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let review = json!({
                "schemaVersion": 1,
                "blockId": block_id,
                "decision": decision,
                "notes": notes,
                "requestDetail": request_detail,
                "summaryHash": manifest_hash(&summary),
                "designHash": summary.get("designHash").cloned().unwrap_or(Value::Null)
            });
            let file = block_file(session, project, "review", block_id)?;
            if let Some(parent) = file.parent() { std::fs::create_dir_all(parent)?; }
            std::fs::write(&file, serde_json::to_string_pretty(&review)?)?;
            Ok(text_result(json!({
                "ok": true, "action": "review", "blockId": block_id,
                "decision": decision, "requestDetail": request_detail,
                "path": file.display().to_string()
            })))
        }
        "get" => {
            let block_id = args
                .get("blockId")
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("design_block get needs blockId".to_string()))?;
            ensure_block_scope(session, block_id)?;
            let kind = args.get("kind").and_then(Value::as_str).unwrap_or("both");
            let mut out = serde_json::Map::new();
            out.insert("ok".to_string(), json!(true));
            out.insert("blockId".to_string(), json!(block_id));
            if matches!(kind, "brief" | "both" | "all") {
                let file = block_file(session, project, "brief", block_id)?;
                out.insert("brief".to_string(), serde_json::from_str(&std::fs::read_to_string(&file)?)?);
            }
            if matches!(kind, "design" | "both" | "all") {
                let file = block_file(session, project, "design", block_id)?;
                out.insert("design".to_string(), serde_json::from_str(&std::fs::read_to_string(&file)?)?);
            }
            if matches!(kind, "summary" | "all") {
                let file = block_file(session, project, "summary", block_id)?;
                out.insert("summary".to_string(), serde_json::from_str(&std::fs::read_to_string(&file)?)?);
            }
            if matches!(kind, "review" | "all") {
                let file = block_file(session, project, "review", block_id)?;
                out.insert("review".to_string(), serde_json::from_str(&std::fs::read_to_string(&file)?)?);
            }
            Ok(text_result(Value::Object(out)))
        }
        _ => {
            let dir = block_dir(session, project)?;
            let mut blocks = Vec::new();
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.ends_with(".json") { blocks.push(name); }
                }
            }
            blocks.sort();
            Ok(text_result(json!({
                "ok": true, "action": "status", "dir": dir.display().to_string(), "blocks": blocks
            })))
        }
    }
}

fn recipe_path(session: &Session, project: &str, recipe_id: &str) -> Result<PathBuf> {
    let safe: String = recipe_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
                ch
            } else {
                '-'
            }
        })
        .collect();
    Ok(design_artifact_path(session, project)?
        .parent()
        .ok_or_else(|| UdeError::WorkspaceNotSet)?
        .join("recipes")
        .join(format!("{safe}.json")))
}

fn recipe_tool_known(name: &str) -> bool {
    all_tools()
        .get("tools")
        .and_then(Value::as_array)
        .is_some_and(|tools| tools.iter().any(|tool| tool.get("name").and_then(Value::as_str) == Some(name)))
}

fn normalize_recipe_steps(value: &Value) -> Result<Vec<Value>> {
    let steps = value
        .get("steps")
        .and_then(Value::as_array)
        .ok_or_else(|| UdeError::InvalidDocument("execution_recipe needs steps[]".to_string()))?;
    if steps.is_empty() {
        return Err(UdeError::InvalidDocument(
            "execution_recipe steps[] is empty".to_string(),
        ));
    }
    let mut normalized = Vec::with_capacity(steps.len());
    for step in steps {
        let name = step
            .get("tool")
            .or_else(|| step.get("name"))
            .and_then(Value::as_str)
            .ok_or_else(|| UdeError::InvalidDocument("recipe step needs tool/name".to_string()))?;
        if matches!(
            name,
            "execution_recipe" | "design_manifest" | "design_mode" | "skill_approval"
        ) {
            return Err(UdeError::Unsupported(format!(
                "recipe step \"{name}\" is a control tool"
            )));
        }
        let args = step
            .get("arguments")
            .or_else(|| step.get("args"))
            .cloned()
            .unwrap_or_else(|| json!({}));
        normalized.push(json!({ "name": name, "arguments": args }));
    }
    Ok(normalized)
}

fn tool_execution_recipe(session: &mut Session, args: &Value) -> Result<Value> {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("status");
    let project = args
        .get("project")
        .and_then(Value::as_str)
        .unwrap_or("default");
    match action {
        "compile" => {
            if !matches!(session.actor_role.as_str(), "executor" | "main") {
                return Err(UdeError::Unsupported(
                    "execution_recipe: only executor (or main in a test) compiles recipes"
                        .to_string(),
                ));
            }
            let block_id = args
                .get("blockId")
                .and_then(Value::as_str)
                .unwrap_or("main");
            let recipe_id = args
                .get("recipeId")
                .and_then(Value::as_str)
                .unwrap_or(block_id);
            let steps = normalize_recipe_steps(args)?;
            let manifest_path = design_artifact_path(session, project)?;
            let manifest_text = std::fs::read_to_string(&manifest_path).map_err(|error| {
                UdeError::InvalidDocument(format!("cannot read accepted manifest: {error}"))
            })?;
            let manifest: Value = serde_json::from_str(&manifest_text)?;
            if !manifest.get("accepted").and_then(Value::as_bool).unwrap_or(false) {
                return Err(UdeError::Unsupported(
                    "execution_recipe: manifest is not accepted".to_string(),
                ));
            }
            let accepted_hash = manifest.get("manifestHash").and_then(Value::as_str).unwrap_or("");
            if accepted_hash.is_empty() {
                return Err(UdeError::InvalidDocument(
                    "execution_recipe: accepted manifest has no hash".to_string(),
                ));
            }
            if let Some(requested) = args.get("manifestHash").and_then(Value::as_str) {
                if requested != accepted_hash {
                    return Err(UdeError::Unsupported(
                        "execution_recipe: manifestHash does not match the accepted manifest".to_string(),
                    ));
                }
            }
            let regions = manifest.get("regions").and_then(Value::as_object);
            if block_id != "main"
                && !regions.is_some_and(|regions| regions.contains_key(block_id))
            {
                return Err(UdeError::Unsupported(format!(
                    "execution_recipe: block \"{block_id}\" is not an accepted region"
                )));
            }

            let recipe = json!({
                "schemaVersion": 1,
                "recipeId": recipe_id,
                "blockId": block_id,
                "manifestHash": accepted_hash,
                "baseRevision": args.get("baseRevision").cloned().unwrap_or(Value::Null),
                "steps": steps,
                "checks": args.get("checks").cloned().unwrap_or_else(|| json!([])),
                "expectedLayerIds": args.get("expectedLayerIds").cloned().unwrap_or_else(|| json!([]))
            });
            let path = recipe_path(session, project, recipe_id)?;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, serde_json::to_string_pretty(&recipe)?)?;
            session.execution_recipe = Some(recipe.clone());
            Ok(text_result(json!({
                "ok": true,
                "action": "compile",
                "path": path.display().to_string(),
                "recipe": recipe
            })))
        }
        "load" => {
            let recipe_id = args
                .get("recipeId")
                .or_else(|| args.get("blockId"))
                .and_then(Value::as_str)
                .unwrap_or("main");
            let path = recipe_path(session, project, recipe_id)?;
            let text = std::fs::read_to_string(&path).map_err(|error| {
                UdeError::InvalidDocument(format!("cannot load recipe: {error}"))
            })?;
            let recipe: Value = serde_json::from_str(&text)?;
            session.execution_recipe = Some(recipe.clone());
            Ok(text_result(json!({
                "ok": true,
                "action": "load",
                "path": path.display().to_string(),
                "recipe": recipe
            })))
        }
        "run" => {
            if session.actor_role != "executor" && session.actor_role != "main" {
                return Err(UdeError::Unsupported(
                    "execution_recipe: only the executor runs recipes".to_string(),
                ));
            }
            let recipe = session.execution_recipe.clone().ok_or_else(|| {
                UdeError::Unsupported(
                    "execution_recipe: load or compile a recipe first".to_string(),
                )
            })?;
            let steps = normalize_recipe_steps(&recipe)?;
            let before = session.snapshot();
            let before_plan = session.design_plan.clone();
            let before_concept = session.design_concept.clone();
            let before_revision = session.revision;
            session.recipe_active = true;
            let mut results = Vec::new();
            let mut failed = false;
            for step in &steps {
                let name = step.get("name").and_then(Value::as_str).unwrap_or("");
                let step_args = step.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match dispatch_tool(session, name, &step_args) {
                    Ok(value) => results.push(json!({ "tool": name, "ok": true, "result": value })),
                    Err(error) => {
                        results
                            .push(json!({ "tool": name, "ok": false, "error": error.to_string() }));
                        failed = true;
                        break;
                    }
                }
            }
            session.recipe_active = false;
            if !failed {
                if let Some(expected) = recipe.get("expectedLayerIds").and_then(Value::as_array) {
                    if !expected.is_empty() {
                        let expected: Vec<String> = expected
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect();
                        let actual: Vec<String> = session
                            .doc
                            .as_ref()
                            .map(|doc| {
                                doc.composition
                                    .layers
                                    .iter()
                                    .map(|layer| layer.id.clone())
                                    .collect()
                            })
                            .unwrap_or_default();
                        if expected != actual {
                            failed = true;
                            results.push(json!({
                                "tool": "recipe.structure",
                                "ok": false,
                                "error": "expectedLayerIds do not match the resulting document"
                            }));
                        }
                    }
                }
            }
            if failed {
                session.doc = before;
                session.design_plan = before_plan;
                session.design_concept = before_concept;
                session.revision = before_revision;
            } else if session.revision == before_revision {
                session.commit("execution_recipe", before);
            }
            Ok(text_result(json!({
                "ok": !failed,
                "action": "run",
                "recipeId": recipe.get("recipeId"),
                "failed": failed,
                "revision": session.revision,
                "results": results
            })))
        }
        _ => Ok(text_result(json!({
            "ok": true,
            "action": "status",
            "recipe": session.execution_recipe,
            "active": session.recipe_active
        }))),
    }
}

fn tool_design_manifest(session: &mut Session, args: &Value) -> Result<Value> {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("status");
    let project = design_project(session, args)?;
    match action {
        "load" => Ok(text_result(load_design_artifacts(session, &project)?)),
        "status" | "get" => Ok(text_result(json!({
            "ok": true,
            "actorRole": session.actor_role,
            "designMode": session.design_mode,
            "planLock": session.plan_lock,
            "architectureRequired": session.architecture_required,
            "canvasPreset": session.canvas_preset,
            "settingsSource": session.settings_source,
            "recordingDefaults": session.workspace_settings.as_ref().and_then(|value| value.get("recording")).cloned(),
            "executionRecipe": session.execution_recipe.as_ref().and_then(|recipe| recipe.get("recipeId")).cloned(),
            "recipeActive": session.recipe_active,
            "hasGlobal": session.manifest_global.is_some(),
            "regions": session.manifest_regions.keys().cloned().collect::<Vec<_>>(),
            "merged": session.manifest.is_some(),
            "accepted": session.manifest_accepted,
            "manifestHash": session.manifest_hash,
            "acceptedRevision": session.manifest_accepted_revision,
            "documentBinding": session.doc.as_ref().and_then(|doc| doc.extensions.get("ude.design_manifest").cloned()),
            "global": if action == "get" { session.manifest_global.clone() } else { None },
            "manifest": if action == "get" { session.manifest.clone() } else { None }
        }))),
        "set_global" => {
            let global = args
                .get("global")
                .cloned()
                .ok_or_else(|| UdeError::InvalidDocument("set_global needs global".to_string()))?;
            if !global.is_object() {
                return Err(UdeError::InvalidDocument(
                    "global must be an object".to_string(),
                ));
            }
            session.manifest_global = Some(global);
            session.manifest = None;
            session.manifest_hash.clear();
            session.manifest_accepted = false;
            session.manifest_accepted_revision = 0;
            persist_design_artifacts(session, &project)?;
            Ok(text_result(
                json!({ "ok": true, "action": "set_global", "accepted": false }),
            ))
        }
        "set_region" => {
            let region = args
                .get("region")
                .cloned()
                .ok_or_else(|| UdeError::InvalidDocument("set_region needs region".to_string()))?;
            let id = region
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("region needs id".to_string()))?
                .to_string();
            session.manifest_regions.insert(id.clone(), region);
            session.manifest = None;
            session.manifest_hash.clear();
            session.manifest_accepted = false;
            session.manifest_accepted_revision = 0;
            persist_design_artifacts(session, &project)?;
            Ok(text_result(
                json!({ "ok": true, "action": "set_region", "region": id, "accepted": false }),
            ))
        }
        "merge" => {
            rebuild_manifest(session)?;
            persist_design_artifacts(session, &project)?;
            Ok(text_result(json!({
                "ok": true,
                "action": "merge",
                "manifestHash": session.manifest_hash,
                "manifestPath": design_artifact_path(session, &project)?.display().to_string(),
                "accepted": false
            })))
        }
        "revise_region" => {
            if session.manifest.is_none() {
                return Err(UdeError::InvalidDocument(
                    "revise_region needs a merged manifest".to_string(),
                ));
            }
            let region = args.get("region").cloned().ok_or_else(|| {
                UdeError::InvalidDocument("revise_region needs region".to_string())
            })?;
            let id = region
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("region needs id".to_string()))?
                .to_string();
            if !session.manifest_regions.contains_key(&id) {
                return Err(UdeError::InvalidDocument(format!(
                    "region \"{id}\" is not part of the global architecture"
                )));
            }
            let before = session.manifest_hash.clone();
            session.manifest_regions.insert(id.clone(), region);
            rebuild_manifest(session)?;
            persist_design_artifacts(session, &project)?;
            Ok(text_result(json!({
                "ok": true,
                "action": "revise_region",
                "region": id,
                "previousHash": before,
                "manifestHash": session.manifest_hash,
                "accepted": false
            })))
        }
        "accept" => {
            let manifest = session.manifest.clone().ok_or_else(|| {
                UdeError::InvalidDocument("accept needs a merged manifest".to_string())
            })?;
            let mut seen = HashSet::new();
            validate_manifest_node(&manifest, &mut seen, Some("root"))?;
            session.manifest_hash = manifest_hash(&manifest);
            session.manifest_accepted = true;
            session.manifest_accepted_revision = session.revision;
            bind_design_manifest_to_document(session);
            persist_design_artifacts(session, &project)?;
            Ok(text_result(json!({
                "ok": true,
                "action": "accept",
                "manifestHash": session.manifest_hash,
                "accepted": true,
                "acceptedRevision": session.manifest_accepted_revision,
                "manifestPath": design_artifact_path(session, &project)?.display().to_string(),
                "revision": session.revision
            })))
        }
        "reset" => {
            session.manifest_global = None;
            session.manifest_regions.clear();
            session.manifest = None;
            session.manifest_hash.clear();
            session.manifest_accepted = false;
            session.manifest_accepted_revision = 0;
            persist_design_artifacts(session, &project)?;
            Ok(text_result(
                json!({ "ok": true, "action": "reset", "accepted": false }),
            ))
        }
        other => Err(UdeError::InvalidDocument(format!(
            "unknown design_manifest action \"{other}\""
        ))),
    }
}

fn tool_design_summary(session: &Session) -> Result<Value> {
    let doc = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "summary": summarize_doc(doc),
        "concept": session.design_concept,
        "revision": session.revision
    })))
}

fn project_result<T>(value: ude_project::Result<T>) -> Result<T> {
    value.map_err(|error| UdeError::InvalidDocument(error.to_string()))
}

fn sync_project_asset_paths(
    path: &Path,
    project: &Project,
    assets: &[ude_project::AssetRecord],
    old_paths: &HashMap<String, String>,
) -> Result<usize> {
    let mut patched = 0usize;
    for summary in project.shots.clone() {
        let mut shot = project_result(project.shot(&summary.id))?;
        let mut changed = bind_plan_assets(&mut shot, assets);
        for (old_path, new_path) in old_paths {
            changed += replace_shot_src(&mut shot, old_path, new_path);
        }
        if changed > 0 {
            project_result(Project::patch_shot(path, &summary.id, shot))?;
            patched += 1;
        }
    }
    Ok(patched)
}

fn document_to_plan(document: &Document) -> Result<(Value, Vec<String>)> {
    let mut warnings = Vec::new();
    let mut elements = Vec::new();
    for layer in document.layers() {
        if !layer.visible {
            continue;
        }
        let mut element = json!({
            "id": layer.id,
            "name": layer.name,
            "x": layer.x,
            "y": layer.y,
            "w": layer.w,
            "h": layer.h,
            "opacity": layer.opacity,
            "start_frame": layer.timing.start_frame,
            "end_frame": layer.timing.end_or(document.composition.duration.frames),
        });
        match layer.kind {
            LayerKind::Rect | LayerKind::Ellipse => {
                element["kind"] = json!(if layer.kind == LayerKind::Rect {
                    "rect"
                } else {
                    "ellipse"
                });
                element["fill"] =
                    json!(layer.fill.clone().unwrap_or_else(|| "#FFFFFF".to_string()));
            }
            LayerKind::Text => {
                let Some(text) = &layer.text else {
                    warnings.push(format!(
                        "text layer `{}` has no TextSpec; skipped",
                        layer.id
                    ));
                    continue;
                };
                element["kind"] = json!("text");
                element["text"] = json!(text.text);
                element["size"] = json!(text.size);
                element["color"] = json!(text.color);
                element["font"] = json!(text.font);
                element["weight"] = json!(text.weight);
                element["align"] = serde_json::to_value(text.align)?;
                element["line_height"] = json!(text.line_height);
            }
            LayerKind::Image => {
                let Some(image) = &layer.image else {
                    warnings.push(format!(
                        "image layer `{}` has no ImageSpec; skipped",
                        layer.id
                    ));
                    continue;
                };
                element["kind"] = json!("image");
                element["src"] = json!(image.src);
                element["fit"] = serde_json::to_value(image.fit)?;
            }
            LayerKind::Video => {
                let Some(video) = &layer.video else {
                    warnings.push(format!(
                        "video layer `{}` has no VideoSpec; skipped",
                        layer.id
                    ));
                    continue;
                };
                element["kind"] = json!("video");
                element["src"] = json!(video.src);
                element["fit"] = serde_json::to_value(video.fit)?;
                element["video_start_frame"] = json!(video.start_frame);
                element["fps"] = json!(video.fps);
            }
            LayerKind::Particle => {
                element["kind"] = json!("particle");
                element["particle"] = serde_json::to_value(layer.particle.clone())?;
            }
            LayerKind::Path => {
                element["kind"] = json!("path");
                element["path"] = serde_json::to_value(layer.path.clone())?;
            }
            LayerKind::Scene3d => {
                element["kind"] = json!("scene3d");
                element["scene"] = json!(layer.scene3d);
            }
            LayerKind::Group | LayerKind::Precomp => {
                warnings.push(format!(
                    "layer `{}` is {:?}; plan preview flattens/skips it, Document snapshot still preserves it",
                    layer.id, layer.kind
                ));
                continue;
            }
        }
        if !layer.effects.is_empty() {
            warnings.push(format!(
                "layer `{}` has {} effect(s); plan preview omits them, Document snapshot preserves them",
                layer.id,
                layer.effects.len()
            ));
        }
        if layer.mask.is_some() {
            warnings.push(format!(
                "layer `{}` has a mask; plan preview omits it, Document snapshot preserves it",
                layer.id
            ));
        }
        if !layer.keyframes.is_empty() {
            warnings.push(format!(
                "layer `{}` has keyframes; plan preview omits them, Document snapshot preserves them",
                layer.id
            ));
        }
        if layer.transform.rotation != 0.0
            || layer.transform.scale_x != 1.0
            || layer.transform.scale_y != 1.0
        {
            warnings.push(format!(
                "layer `{}` has transform; plan preview omits it, Document snapshot preserves it",
                layer.id
            ));
        }
        elements.push(element);
    }

    let shot = json!({
        "id": "comp",
        "start_frame": 0,
        "end_frame": document.composition.duration.frames,
        "elements": elements,
        "document": serde_json::to_value(document)?
    });
    let plan = json!({
        "name": document.composition.name,
        "width": document.composition.canvas.width,
        "height": document.composition.canvas.height,
        "frames": document.composition.duration.frames,
        "fps": document.composition.duration.fps,
        "background": document.composition.canvas.background,
        "shots": [shot]
    });
    Ok((plan, warnings))
}

fn project_path(session: &Session, args: &Value) -> Result<PathBuf> {
    session.resolve_workspace_path(
        args.get("path").and_then(Value::as_str),
        "projects/default/design.udep",
    )
}

fn create_project_at(path: &Path, plan: &Value) -> Result<Value> {
    let root = path
        .parent()
        .ok_or_else(|| UdeError::InvalidDocument("project_create: invalid path".to_string()))?;
    let asset_root = plan
        .get("asset_root")
        .and_then(Value::as_str)
        .unwrap_or("assets");
    project_result(ensure_asset_layout(root, asset_root))?;
    let assets = project_result(scan_assets(root, asset_root))?;
    let mut bound_plan = plan.clone();
    let bound_assets = bind_plan_assets(&mut bound_plan, &assets);
    let project = project_result(Project::from_plan(&bound_plan))?.with_assets(assets);
    project_result(project.write_to(path))?;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "generation": project.generation,
        "meta": &project.meta,
        "shots": &project.shots,
        "assets": &project.assets,
        "assetCount": project.assets.len(),
        "boundAssets": bound_assets
    })))
}

fn tool_project_create(session: &Session, args: &Value) -> Result<Value> {
    let plan = args
        .get("plan")
        .filter(|value| value.is_object())
        .ok_or_else(|| UdeError::InvalidDocument("project_create: missing `plan`".to_string()))?;
    let path = project_path(session, args)?;
    create_project_at(&path, plan)
}

fn tool_project_import_json(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let json_path = session.resolve_workspace_path(
        args.get("json_path").and_then(Value::as_str),
        "projects/default/design.plan.json",
    )?;
    let text = std::fs::read_to_string(json_path)?;
    let plan: Value = serde_json::from_str(&text)
        .map_err(|error| UdeError::InvalidDocument(format!("invalid plan JSON: {error}")))?;
    create_project_at(&path, &plan)
}

fn tool_project_export_json(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let project = project_result(Project::open(&path))?;
    let plan = project_result(project.to_plan())?;
    let output = session.resolve_workspace_path(
        args.get("json_path").and_then(Value::as_str),
        &format!("{}.plan.json", path.with_extension("").display()),
    )?;
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&output, serde_json::to_string_pretty(&plan)?)?;
    Ok(text_result(json!({
        "ok": true,
        "path": output.display().to_string(),
        "shots": project.shots.len()
    })))
}

fn tool_project_preview(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let project = project_result(Project::open(&path))?;
    let mut snapshot = None;
    for summary in &project.shots {
        let shot = project_result(project.shot(&summary.id))?;
        if let Some(value) = shot.get("document") {
            let mut document: Document = serde_json::from_value(value.clone())?;
            document.ensure_ids();
            document.validate()?;
            snapshot = Some(document);
            break;
        }
    }
    let document = match snapshot {
        Some(document) => document,
        None => {
            let plan = project_result(project.to_plan())?;
            let (document, _warnings) = compile_design_plan(&plan)?;
            document
        }
    };
    let root = path
        .parent()
        .ok_or_else(|| UdeError::InvalidDocument("project_preview: invalid path".to_string()))?;
    let mut preview_session = Session::with_workspace(root);
    preview_session.doc = Some(document);
    let mut preview_args = json!({});
    for key in ["frame", "scale", "format", "quality"] {
        if let Some(value) = args.get(key) {
            preview_args[key] = value.clone();
        }
    }
    preview_args["path"] = args
        .get("output_path")
        .cloned()
        .unwrap_or_else(|| json!("cache/project-preview.png"));
    let rendered = tool_render_preview(&mut preview_session, &preview_args)?;
    let scale = args.get("scale").and_then(Value::as_f64).unwrap_or(1.0);
    let frame = args.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
    let format = args
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("png")
        .to_string();
    let output_path = preview_args
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("cache/project-preview.png")
        .to_string();
    let info = PreviewInfo {
        width: (project.meta.width as f64 * scale).round() as u32,
        height: (project.meta.height as f64 * scale).round() as u32,
        frame,
        format,
        path: output_path,
        extensions: BTreeMap::new(),
    };
    project_result(Project::patch_preview(&path, info))?;
    Ok(rendered)
}

fn tool_project_commit(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    project_result(Project::compact(&path))?;
    let project = project_result(Project::open(&path))?;
    Ok(text_result(project_summary(&project, &path)))
}

fn tool_project_save(session: &Session, args: &Value) -> Result<Value> {
    let document = session.require_doc()?;
    let path = session.resolve_workspace_path(
        args.get("path").and_then(Value::as_str),
        "projects/default/design.udep",
    )?;
    let (plan, warnings) = document_to_plan(document)?;
    let project = if path.exists() {
        let old = project_result(Project::open(&path))?;
        rewrite_project_from_plan(&path, &plan, &old)?
    } else {
        let root = path
            .parent()
            .ok_or_else(|| UdeError::InvalidDocument("project_save: invalid path".to_string()))?;
        project_result(ensure_asset_layout(root, "assets"))?;
        let assets = project_result(scan_assets(root, "assets"))?;
        let mut bound_plan = plan.clone();
        bind_plan_assets(&mut bound_plan, &assets);
        let project = project_result(Project::from_plan(&bound_plan))?.with_assets(assets);
        project_result(project.write_to(&path))?;
        project
    };
    let mut summary = project_summary(&project, &path);
    summary["warnings"] = json!(warnings);
    Ok(text_result(summary))
}

fn project_summary(project: &Project, path: &Path) -> Value {
    let root = path.parent().unwrap_or_else(|| Path::new("."));
    let missing = missing_assets(root, &project.assets);
    json!({
        "ok": true,
        "path": path.display().to_string(),
        "generation": project.generation,
        "meta": &project.meta,
        "shots": &project.shots,
        "assets": &project.assets,
        "preview": &project.preview,
        "missingAssets": missing
    })
}

fn tool_project_open(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let (project, recovered) = project_result(Project::open_recovering(&path))?;
    let mut summary = project_summary(&project, &path);
    summary["recovered"] = json!(recovered);
    Ok(text_result(summary))
}

fn tool_project_index(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let project = project_result(Project::open(&path))?;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "generation": project.generation,
        "meta": &project.meta,
        "shots": &project.shots,
        "assets": &project.assets
    })))
}

fn tool_project_shot(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let shot_id = string_arg(args, "shot_id", "project_shot")?;
    let project = project_result(Project::open(&path))?;
    let shot = project_result(project.shot(&shot_id))?;
    Ok(text_result(json!({
        "ok": true,
        "shotId": shot_id,
        "shot": shot
    })))
}

fn tool_project_shot_patch(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let shot_id = string_arg(args, "shot_id", "project_shot_patch")?;
    let shot = args
        .get("shot")
        .filter(|value| value.is_object())
        .cloned()
        .ok_or_else(|| {
            UdeError::InvalidDocument("project_shot_patch: missing `shot`".to_string())
        })?;
    let project = project_result(Project::patch_shot(&path, &shot_id, shot))?;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "shotId": shot_id,
        "generation": project.generation
    })))
}

fn tool_project_assets_relink(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let asset_id = string_arg(args, "asset_id", "project_assets_relink")?;
    let new_path = string_arg(args, "new_path", "project_assets_relink")?;
    let root = path.parent().ok_or_else(|| {
        UdeError::InvalidDocument("project_assets_relink: invalid path".to_string())
    })?;
    let project = project_result(Project::open(&path))?;
    let old_path = project
        .assets
        .iter()
        .find(|asset| asset.asset_id == asset_id)
        .map(|asset| asset.stored_path.clone())
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown asset `{asset_id}`")))?;
    let mut old_paths = HashMap::new();
    old_paths.insert(asset_id.clone(), old_path);
    let mut assets = project.assets.clone();
    project_result(relink_asset(root, &mut assets, &asset_id, &new_path))?;
    project_result(Project::patch_assets(&path, assets.clone()))?;
    let patched_shots = sync_project_asset_paths(&path, &project, &assets, &old_paths)?;
    let generation = project_result(Project::open(&path))?.generation;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "assetId": asset_id,
        "generation": generation,
        "patchedShots": patched_shots,
        "asset": assets.into_iter().find(|asset| asset.asset_id == asset_id)
    })))
}

fn tool_project_assets_scan(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let root = path.parent().ok_or_else(|| {
        UdeError::InvalidDocument("project_assets_scan: invalid path".to_string())
    })?;
    project_result(ensure_asset_layout(root, "assets"))?;
    let assets = project_result(scan_assets(root, "assets"))?;
    let mut relinked = 0usize;
    let mut upgraded = 0usize;
    if let Ok(project) = Project::open(&path) {
        let old_paths: HashMap<String, String> = project
            .assets
            .iter()
            .map(|asset| (asset.asset_id.clone(), asset.stored_path.clone()))
            .collect();
        let mut project_assets = project.assets.clone();
        upgraded = project_result(upgrade_asset_hashes(root, &mut project_assets))?;
        relinked = project_result(auto_relink_assets(root, &mut project_assets))?;
        if upgraded > 0 || relinked > 0 {
            project_result(Project::patch_assets(&path, project_assets.clone()))?;
            if relinked > 0 {
                sync_project_asset_paths(&path, &project, &project_assets, &old_paths)?;
            }
        }
    }
    let missing = missing_assets(root, &assets);
    Ok(text_result(json!({
        "ok": true,
        "root": root.display().to_string(),
        "assets": assets,
        "missingAssets": missing,
        "relinked": relinked,
        "upgradedHashes": upgraded
    })))
}

fn rewrite_project_from_plan(path: &Path, plan: &Value, old: &Project) -> Result<Project> {
    let root = path
        .parent()
        .ok_or_else(|| UdeError::InvalidDocument("project rewrite: invalid path".to_string()))?;
    let asset_root = plan
        .get("asset_root")
        .and_then(Value::as_str)
        .unwrap_or("assets");
    project_result(ensure_asset_layout(root, asset_root))?;
    let assets = project_result(scan_assets(root, asset_root))?;
    let mut bound_plan = plan.clone();
    bind_plan_assets(&mut bound_plan, &assets);
    let mut project = project_result(Project::from_plan(&bound_plan))?.with_assets(assets);
    project.generation = old.generation + 1;
    project.preview = old.preview.clone();
    project.meta.extensions = old.meta.extensions.clone();
    project_result(project.write_to(path))?;
    Ok(project)
}

fn tool_project_assets_verify(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let root = path.parent().ok_or_else(|| {
        UdeError::InvalidDocument("project_assets_verify: invalid path".to_string())
    })?;
    let project = project_result(Project::open(&path))?;
    let missing = missing_assets(root, &project.assets);
    let failures = verify_assets(root, &project.assets);
    Ok(text_result(json!({
        "ok": missing.is_empty() && failures.is_empty(),
        "missingAssets": missing,
        "hashFailures": failures
    })))
}

fn tool_project_undo(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let project = project_result(Project::undo_last(&path))?;
    Ok(text_result(project_summary(&project, &path)))
}

fn tool_project_shot_add(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let shot = args
        .get("shot")
        .filter(|value| value.is_object())
        .cloned()
        .ok_or_else(|| UdeError::InvalidDocument("project_shot_add: missing `shot`".to_string()))?;
    let old = project_result(Project::open(&path))?;
    let mut plan = project_result(old.to_plan())?;
    let shots = plan
        .get_mut("shots")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| UdeError::InvalidDocument("plan has no shots".to_string()))?;
    shots.push(shot);
    let project = rewrite_project_from_plan(&path, &plan, &old)?;
    Ok(text_result(project_summary(&project, &path)))
}

fn tool_project_shot_remove(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let shot_id = string_arg(args, "shot_id", "project_shot_remove")?;
    let old = project_result(Project::open(&path))?;
    let mut plan = project_result(old.to_plan())?;
    let shots = plan
        .get_mut("shots")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| UdeError::InvalidDocument("plan has no shots".to_string()))?;
    let before = shots.len();
    shots.retain(|shot| shot.get("id").and_then(Value::as_str) != Some(&shot_id));
    if shots.len() == before {
        return Err(UdeError::InvalidDocument(format!(
            "unknown shot `{shot_id}`"
        )));
    }
    if shots.is_empty() {
        return Err(UdeError::InvalidDocument(
            "cannot remove the last shot".to_string(),
        ));
    }
    let project = rewrite_project_from_plan(&path, &plan, &old)?;
    Ok(text_result(project_summary(&project, &path)))
}

fn tool_project_shot_reorder(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let ids = args
        .get("shot_ids")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            UdeError::InvalidDocument("project_shot_reorder: missing shot_ids".to_string())
        })?;
    let old = project_result(Project::open(&path))?;
    let mut plan = project_result(old.to_plan())?;
    let shots = plan
        .get_mut("shots")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| UdeError::InvalidDocument("plan has no shots".to_string()))?;
    if ids.len() != shots.len() {
        return Err(UdeError::InvalidDocument(
            "shot_ids must contain every shot once".to_string(),
        ));
    }
    let mut by_id: HashMap<String, Value> = HashMap::new();
    for shot in shots.drain(..) {
        let id = shot
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| UdeError::InvalidDocument("shot has no id".to_string()))?
            .to_string();
        by_id.insert(id, shot);
    }
    for id in ids {
        let id = id
            .as_str()
            .ok_or_else(|| UdeError::InvalidDocument("shot_ids must be strings".to_string()))?;
        let shot = by_id
            .remove(id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown shot `{id}`")))?;
        shots.push(shot);
    }
    if !by_id.is_empty() {
        return Err(UdeError::InvalidDocument(
            "shot_ids must contain every shot once".to_string(),
        ));
    }
    let project = rewrite_project_from_plan(&path, &plan, &old)?;
    Ok(text_result(project_summary(&project, &path)))
}

fn tool_project_meta_patch(session: &Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let meta = args
        .get("meta")
        .filter(|value| value.is_object())
        .ok_or_else(|| UdeError::InvalidDocument("project_meta_patch: missing meta".to_string()))?;
    let old = project_result(Project::open(&path))?;
    let mut plan = project_result(old.to_plan())?;
    for key in [
        "name",
        "width",
        "height",
        "frames",
        "fps",
        "background",
        "asset_root",
    ] {
        if let Some(value) = meta.get(key) {
            plan[key] = value.clone();
        }
    }
    let project = rewrite_project_from_plan(&path, &plan, &old)?;
    Ok(text_result(project_summary(&project, &path)))
}

fn tool_project_checkout(session: &mut Session, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let project = project_result(Project::open(&path))?;
    let mut snapshot = None;
    for summary in &project.shots {
        let shot = project_result(project.shot(&summary.id))?;
        if let Some(value) = shot.get("document") {
            let mut document: Document = serde_json::from_value(value.clone())?;
            document.ensure_ids();
            document.validate()?;
            snapshot = Some(document);
            break;
        }
    }
    let (document, warnings, from_snapshot) = match snapshot {
        Some(document) => (document, Vec::new(), true),
        None => {
            let plan = project_result(project.to_plan())?;
            let (document, warnings) = compile_design_plan(&plan)?;
            (document, warnings, false)
        }
    };
    session.doc = Some(document);
    let document = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "layers": document.layers().len(),
        "fromSnapshot": from_snapshot,
        "warnings": warnings
    })))
}

fn trace_dir(session: &Session, project: &str, trace_id: &str) -> Result<PathBuf> {
    let safe: String = trace_id.chars().map(|ch| if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') { ch } else { '-' }).collect();
    Ok(design_artifact_path(session, project)?
        .parent()
        .ok_or_else(|| UdeError::WorkspaceNotSet)?
        .join("trace")
        .join(safe))
}

fn read_trace_file(session: &Session, project: &str, trace_id: &str, name: &str) -> Result<Value> {
    let path = trace_dir(session, project, trace_id)?.join(name);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| UdeError::InvalidDocument(format!("cannot read {}: {error}", path.display())))?;
    Ok(serde_json::from_str(&text)?)
}

fn write_trace_file(session: &Session, project: &str, trace_id: &str, name: &str, value: &Value) -> Result<PathBuf> {
    let dir = trace_dir(session, project, trace_id)?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    std::fs::write(&path, serde_json::to_string_pretty(value)?)?;
    Ok(path)
}

fn tool_trace_task(session: &mut Session, args: &Value) -> Result<Value> {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("status");
    let project = args.get("project").and_then(Value::as_str).unwrap_or("default");
    let trace_id = args.get("traceId").and_then(Value::as_str).unwrap_or("trace");
    match action {
        "brief" => {
            if session.actor_role != "main" {
                return Err(UdeError::Unsupported("trace_task: only PM/main writes a TraceBrief".to_string()));
            }
            let brief = args.get("brief").and_then(Value::as_object)
                .ok_or_else(|| UdeError::InvalidDocument("trace_task brief needs brief{}".to_string()))?;
            let reference = brief.get("reference").and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("TraceBrief needs reference".to_string()))?;
            let value = json!({
                "traceId": trace_id,
                "brief": Value::Object(brief.clone()),
                "reference": reference,
                "briefHash": manifest_hash(&Value::Object(brief.clone())),
                "createdAt": now_millis()
            });
            let path = write_trace_file(session, project, trace_id, "brief.json", &value)?;
            Ok(text_result(json!({"ok": true, "action": "brief", "path": path.display().to_string(), "traceId": trace_id})))
        }
        "plan" => {
            if !matches!(session.actor_role.as_str(), "main" | "design-lead") {
                return Err(UdeError::Unsupported("trace_task: only Design Lead/main writes a TracePlan".to_string()));
            }
            let brief = read_trace_file(session, project, trace_id, "brief.json")?;
            let concepts = read_trace_file(session, project, trace_id, "concepts.json")
                .map_err(|_| UdeError::Unsupported("hard_workflow: PM must write VisualConcepts before TracePlan".to_string()))?;
            let plan = args.get("plan").and_then(Value::as_object)
                .ok_or_else(|| UdeError::InvalidDocument("trace_task plan needs plan{}".to_string()))?;
            if plan.get("reference").and_then(Value::as_str) != brief.get("reference").and_then(Value::as_str) {
                return Err(UdeError::InvalidDocument("TracePlan reference must match TraceBrief".to_string()));
            }
            let value = json!({
                "traceId": trace_id,
                "briefHash": brief.get("briefHash"),
                "conceptHash": manifest_hash(&concepts.get("concepts").cloned().unwrap_or(Value::Null)),
                "approved": false,
                "plan": Value::Object(plan.clone()),
                "createdAt": now_millis()
            });
            let path = write_trace_file(session, project, trace_id, "plan.json", &value)?;
            Ok(text_result(json!({"ok": true, "action": "plan", "path": path.display().to_string(), "approved": false})))
        }
        "concepts" => {
            if session.actor_role != "main" {
                return Err(UdeError::Unsupported("trace_task: only PM/main writes VisualConcepts".to_string()));
            }
            let brief = read_trace_file(session, project, trace_id, "brief.json")?;
            let concepts = args.get("concepts").and_then(Value::as_array)
                .ok_or_else(|| UdeError::InvalidDocument("trace_task concepts needs concepts[]".to_string()))?;
            if concepts.is_empty() {
                return Err(UdeError::InvalidDocument("VisualConcept[] is empty".to_string()));
            }
            for concept in concepts {
                if concept.get("id").and_then(Value::as_str).is_none()
                    || concept.get("semantic").and_then(Value::as_str).is_none()
                    || concept.get("description").and_then(Value::as_str).is_none()
                {
                    return Err(UdeError::InvalidDocument("each VisualConcept needs id/semantic/description".to_string()));
                }
            }
            let value = json!({
                "traceId": trace_id,
                "briefHash": brief.get("briefHash"),
                "concepts": concepts,
                "createdAt": now_millis()
            });
            let path = write_trace_file(session, project, trace_id, "concepts.json", &value)?;
            Ok(text_result(json!({"ok": true, "action": "concepts", "path": path.display().to_string(), "count": concepts.len()})))
        }
        "components" => {
            if session.actor_role != "main" {
                return Err(UdeError::Unsupported("trace_task: only PM/main writes a ComponentMap".to_string()));
            }
            let brief = read_trace_file(session, project, trace_id, "brief.json")?;
            let components = args.get("components").and_then(Value::as_array)
                .ok_or_else(|| UdeError::InvalidDocument("trace_task components needs components[]".to_string()))?;
            if components.is_empty() {
                return Err(UdeError::InvalidDocument("ComponentMap is empty".to_string()));
            }
            for component in components {
                if component.get("componentId").and_then(Value::as_str).is_none()
                    || component.get("semantic").and_then(Value::as_str).is_none()
                    || component.get("bbox").and_then(Value::as_array).is_none()
                {
                    return Err(UdeError::InvalidDocument("each component needs componentId/semantic/bbox".to_string()));
                }
            }
            let value = json!({
                "traceId": trace_id,
                "briefHash": brief.get("briefHash"),
                "components": components,
                "createdAt": now_millis()
            });
            let path = write_trace_file(session, project, trace_id, "components.json", &value)?;
            Ok(text_result(json!({"ok": true, "action": "components", "path": path.display().to_string(), "count": components.len()})))
        }
        "approve" => {
            if session.actor_role != "main" {
                return Err(UdeError::Unsupported("trace_task: only PM/main approves a TracePlan".to_string()));
            }
            let mut value = read_trace_file(session, project, trace_id, "plan.json")?;
            value["approved"] = json!(true);
            value["approvedAt"] = json!(now_millis());
            let path = write_trace_file(session, project, trace_id, "plan.json", &value)?;
            Ok(text_result(json!({"ok": true, "action": "approve", "path": path.display().to_string(), "approved": true})))
        }
        "review" => {
            if session.actor_role != "main" {
                return Err(UdeError::Unsupported("trace_task: only PM/main reviews a TraceReport".to_string()));
            }
            let report = read_trace_file(session, project, trace_id, "report.json")?;
            let decision = args.get("decision").and_then(Value::as_str).unwrap_or("accepted");
            if !matches!(decision, "accepted" | "rejected") {
                return Err(UdeError::InvalidDocument("trace review decision must be accepted/rejected".to_string()));
            }
            let notes = args.get("notes").and_then(Value::as_str).unwrap_or("");
            if decision == "rejected" && notes.trim().is_empty() {
                return Err(UdeError::InvalidDocument("trace review rejected needs notes".to_string()));
            }
            let value = json!({
                "traceId": trace_id, "decision": decision, "notes": notes,
                "reportHash": manifest_hash(&report), "reviewedAt": now_millis()
            });
            let mut accepted_report = report.clone();
            accepted_report["status"] = json!(decision);
            accepted_report["reviewedAt"] = value["reviewedAt"].clone();
            let mut rollback = Value::Null;
            if decision == "rejected" {
                let after = report.get("afterRevision").and_then(Value::as_u64).unwrap_or(0);
                if session.revision != after {
                    return Err(UdeError::Unsupported(format!(
                        "trace rollback refused: document revision {} changed since run {}",
                        session.revision, after
                    )));
                }
                let before_lines = trace_dir(session, project, trace_id)?.join("before_lines.json").exists();
                let snapshot_name = if before_lines { "before_lines.json" } else { "before.json" };
                let snapshot = read_trace_file(session, project, trace_id, snapshot_name)?;
                let document: Document = serde_json::from_value(snapshot.get("document").cloned().unwrap_or(Value::Null))
                    .map_err(|error| UdeError::InvalidDocument(format!("cannot restore trace snapshot: {error}")))?;
                let after_doc = session.snapshot();
                session.doc = Some(document);
                session.commit("trace_rejected_rollback", after_doc);
                accepted_report["rolledBack"] = json!(true);
                accepted_report["rollbackRevision"] = json!(session.revision);
                rollback = json!({
                    "restoredRevision": snapshot.get("revision"),
                    "rollbackRevision": session.revision
                });
            }
            write_trace_file(session, project, trace_id, "report.json", &accepted_report)?;
            let path = write_trace_file(session, project, trace_id, "review.json", &value)?;
            Ok(text_result(json!({"ok": true, "action": "review", "path": path.display().to_string(), "decision": decision, "rollback": rollback})))
        }
        "get" => {
            let brief = std::fs::read_to_string(trace_dir(session, project, trace_id)?.join("brief.json")).ok();
            let plan = std::fs::read_to_string(trace_dir(session, project, trace_id)?.join("plan.json")).ok();
            let concepts = std::fs::read_to_string(trace_dir(session, project, trace_id)?.join("concepts.json")).ok();
            let components = std::fs::read_to_string(trace_dir(session, project, trace_id)?.join("components.json")).ok();
            let report = std::fs::read_to_string(trace_dir(session, project, trace_id)?.join("report.json")).ok();
            let review = std::fs::read_to_string(trace_dir(session, project, trace_id)?.join("review.json")).ok();
            Ok(text_result(json!({
                "ok": true, "traceId": trace_id,
                "brief": brief.and_then(|text| serde_json::from_str::<Value>(&text).ok()),
                "plan": plan.and_then(|text| serde_json::from_str::<Value>(&text).ok()),
                "concepts": concepts.and_then(|text| serde_json::from_str::<Value>(&text).ok()),
                "components": components.and_then(|text| serde_json::from_str::<Value>(&text).ok()),
                "report": report.and_then(|text| serde_json::from_str::<Value>(&text).ok()),
                "review": review.and_then(|text| serde_json::from_str::<Value>(&text).ok())
            })))
        }
        _ => {
            let dir = trace_dir(session, project, trace_id)?.parent().unwrap_or(std::path::Path::new(".")).to_path_buf();
            let mut traces = Vec::new();
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    if entry.path().is_dir() { traces.push(entry.file_name().to_string_lossy().to_string()); }
                }
            }
            traces.sort();
            Ok(text_result(json!({"ok": true, "action": "status", "traces": traces})))
        }
    }
}

fn now_millis() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn tool_trace_brush(session: &mut Session, args: &Value) -> Result<Value> {
    let plan_id = string_arg(args, "planId", "trace_brush")?;
    let concept_id = string_arg(args, "conceptId", "trace_brush")?;
    let project = args.get("project").and_then(Value::as_str).unwrap_or("default");
    let plan_doc = read_trace_file(session, project, &plan_id, "plan.json")?;
    if !plan_doc.get("approved").and_then(Value::as_bool).unwrap_or(false) {
        return Err(UdeError::Unsupported("hard_workflow: TracePlan is not approved".to_string()));
    }
    let concepts = read_trace_file(session, project, &plan_id, "concepts.json")?;
    let mut known = concepts.get("concepts").and_then(Value::as_array).is_some_and(|items| {
        items.iter().any(|item| item.get("id").and_then(Value::as_str) == Some(concept_id.as_str()))
    });
    if !known {
        if let Ok(components) = read_trace_file(session, project, &plan_id, "components.json") {
            known = components.get("components").and_then(Value::as_array).is_some_and(|items| {
                items.iter().any(|item| item.get("componentId").and_then(Value::as_str) == Some(concept_id.as_str()))
            });
        }
    }
    if !known {
        return Err(UdeError::InvalidDocument(format!("unknown concept or component \"{concept_id}\"")));
    }
    let strokes = args.get("strokes").and_then(Value::as_array)
        .ok_or_else(|| UdeError::InvalidDocument("trace_brush needs strokes[]".to_string()))?;
    if strokes.is_empty() {
        return Err(UdeError::InvalidDocument("trace_brush strokes[] is empty".to_string()));
    }
    let before = session.snapshot();
    let brush_revision = session.revision;
    let mut added = Vec::new();
    {
        let document = session.require_doc_mut()?;
        let group_id = format!("concept-{concept_id}");
        let mut group_ids: Vec<String> = Vec::new();
        if let Some(group) = document.layers().iter().find(|layer| layer.id == group_id).cloned() {
            group_ids.extend(group.children.iter().map(|child| child.id.clone()));
            document.ungroup(&group_id)?;
        }
        for (index, stroke) in strokes.iter().enumerate() {
            let points: Vec<(f32, f32)> = stroke.get("points").and_then(Value::as_array)
                .ok_or_else(|| UdeError::InvalidDocument("trace_brush stroke needs points[]".to_string()))?
                .iter()
                .filter_map(|point| {
                    let pair = point.as_array()?;
                    Some((pair.first()?.as_f64()? as f32, pair.get(1)?.as_f64()? as f32))
                })
                .collect();
            if points.len() < 2 {
                return Err(UdeError::InvalidDocument("trace_brush stroke needs 2+ points".to_string()));
            }
            let min_x = points.iter().map(|p| p.0).fold(f32::MAX, f32::min);
            let min_y = points.iter().map(|p| p.1).fold(f32::MAX, f32::min);
            let max_x = points.iter().map(|p| p.0).fold(f32::MIN, f32::max);
            let max_y = points.iter().map(|p| p.1).fold(f32::MIN, f32::max);
            let w = (max_x - min_x).max(1.0);
            let h = (max_y - min_y).max(1.0);
            let normalized: Vec<[f32; 2]> = points.iter().map(|(x, y)| {
                [((x - min_x) / w).clamp(0.0, 1.0), ((y - min_y) / h).clamp(0.0, 1.0)]
            }).collect();
            let width = stroke.get("width").and_then(Value::as_f64).unwrap_or(1.1) as f32;
            let color = stroke.get("color").and_then(Value::as_str).unwrap_or("#17161A").to_string();
            let mut spec = LayerSpec::new(LayerKind::Path, min_x, min_y, w, h);
            spec.id = Some(format!("brush-{}-{}-{:03}", concept_id, brush_revision, index));
            spec.name = Some(format!("concept/{concept_id}"));
            spec.opacity = stroke.get("opacity").and_then(Value::as_f64).unwrap_or(1.0) as f32;
            spec.path = Some(PathSpec {
                points: normalized,
                subpaths: Vec::new(),
                fill: None,
                holes: Vec::new(),
                fill_rule: "nonzero".to_string(),
                stroke: color,
                width,
                closed: false,
                progress: 1.0,
                curves: Vec::new(),
                width_profile: Vec::new(),
                dash: Vec::new(),
            });
            let layer = document.add_layer(spec)?.clone();
            added.push(layer.id);
        }
        group_ids.extend(added.iter().cloned());
        document.group_layers(&group_ids, Some(group_id), Some(format!("concept/{concept_id}")))?;
    }
    if let Some(document) = &before {
        let lines_path = trace_dir(session, project, &plan_id)?.join("before_lines.json");
        if !lines_path.exists() {
            let snapshot = json!({ "revision": session.revision, "document": document });
            let _ = write_trace_file(session, project, &plan_id, "before_lines.json", &snapshot);
        }
    }
    session.commit("trace_brush", before);
    if let Ok(mut report) = read_trace_file(session, project, &plan_id, "report.json") {
        report["afterRevision"] = json!(session.revision);
        report["brushRevision"] = json!(session.revision);
        report["status"] = json!("pending_review");
        let _ = write_trace_file(session, project, &plan_id, "report.json", &report);
    }
    Ok(text_result(json!({
        "ok": true,
        "action": "run",
        "planId": plan_id,
        "conceptId": concept_id,
        "paths": added.len(),
        "layerCount": session.require_doc()?.layers().len(),
        "revision": session.revision
    })))
}

fn trace_line_options(plan: &Value) -> lineart::LineArtOptions {
    lineart::LineArtOptions {
        scale: plan.get("lineScale").and_then(Value::as_u64).unwrap_or(2) as u32,
        threshold: plan.get("lineThreshold").and_then(Value::as_u64).unwrap_or(14) as u8,
        max_strokes: plan.get("lineMaxStrokes").and_then(Value::as_u64).unwrap_or(400) as usize,
        width: plan.get("lineWidth").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        ..Default::default()
    }
}

fn path_spec_from_absolute(points: &[(f32, f32)], color: &str, width: f32) -> Result<LayerSpec> {
    if points.len() < 2 {
        return Err(UdeError::InvalidDocument("path needs at least 2 points".to_string()));
    }
    let min_x = points.iter().map(|p| p.0).fold(f32::MAX, f32::min);
    let min_y = points.iter().map(|p| p.1).fold(f32::MAX, f32::min);
    let max_x = points.iter().map(|p| p.0).fold(f32::MIN, f32::max);
    let max_y = points.iter().map(|p| p.1).fold(f32::MIN, f32::max);
    let w = (max_x - min_x).max(1.0);
    let h = (max_y - min_y).max(1.0);
    let normalized: Vec<[f32; 2]> = points.iter().map(|(x, y)| {
        [((x - min_x) / w).clamp(0.0, 1.0), ((y - min_y) / h).clamp(0.0, 1.0)]
    }).collect();
    let mut spec = LayerSpec::new(LayerKind::Path, min_x, min_y, w, h);
    spec.path = Some(PathSpec {
        points: normalized,
        subpaths: Vec::new(),
        fill: None,
        holes: Vec::new(),
        fill_rule: "nonzero".to_string(),
        stroke: color.to_string(),
        width: width.max(0.3),
        closed: false,
        progress: 1.0,
        curves: Vec::new(),
        width_profile: Vec::new(),
        dash: Vec::new(),
    });
    Ok(spec)
}

fn tool_trace_anchor(session: &mut Session, args: &Value) -> Result<Value> {
    let plan_id = string_arg(args, "planId", "trace_anchor")?;
    let project = args.get("project").and_then(Value::as_str).unwrap_or("default");
    let plan_doc = read_trace_file(session, project, &plan_id, "plan.json")?;
    if !plan_doc.get("approved").and_then(Value::as_bool).unwrap_or(false) {
        return Err(UdeError::Unsupported("hard_workflow: TracePlan is not approved".to_string()));
    }
    let plan = plan_doc.get("plan").cloned().unwrap_or_else(|| json!({}));
    let reference = plan.get("reference").and_then(Value::as_str)
        .ok_or_else(|| UdeError::InvalidDocument("TracePlan needs reference".to_string()))?;
    let path = session.resolve_workspace_path(Some(reference), reference)?;
    let output = lineart::trace(&path, None, &trace_line_options(&plan))?;
    let before = session.snapshot();
    let mut strokes = Vec::new();
    {
        let document = session.require_doc_mut()?;
        let mut ids = Vec::new();
        for mut spec in output.layers {
            let stroke_id = spec.id.clone().unwrap_or_else(|| format!("anchor-{:03}", ids.len()));
            spec.id = Some(stroke_id.clone());
            spec.name = Some("anchor".to_string());
            let layer = document.add_layer(spec)?.clone();
            ids.push(layer.id.clone());
            strokes.push(json!({
                "strokeId": stroke_id,
                "layerId": layer.id,
                "bbox": [layer.x, layer.y, layer.w, layer.h],
                "name": layer.name
            }));
        }
        if !ids.is_empty() {
            document.group_layers(&ids, Some("anchor".to_string()), Some("anchor".to_string()))?;
        }
    }
    if let Some(document) = &before {
        let lines_path = trace_dir(session, project, &plan_id)?.join("before_lines.json");
        if !lines_path.exists() {
            let snapshot = json!({ "revision": session.revision, "document": document });
            let _ = write_trace_file(session, project, &plan_id, "before_lines.json", &snapshot);
        }
    }
    session.commit("trace_anchor", before);
    if let Ok(mut report) = read_trace_file(session, project, &plan_id, "report.json") {
        report["afterRevision"] = json!(session.revision);
        report["anchorRevision"] = json!(session.revision);
        report["status"] = json!("pending_review");
        let _ = write_trace_file(session, project, &plan_id, "report.json", &report);
    }
    let value = json!({
        "traceId": plan_id,
        "planId": plan_id,
        "stage": "anchor",
        "strokes": strokes,
        "createdAt": now_millis()
    });
    let anchor_path = write_trace_file(session, project, &plan_id, "anchor.json", &value)?;
    let sample: Vec<&str> = strokes.iter().filter_map(|stroke| stroke.get("strokeId").and_then(Value::as_str)).take(8).collect();
    Ok(text_result(json!({
        "ok": true, "action": "anchor", "planId": plan_id,
        "strokes": strokes.len(),
        "anchorPath": anchor_path.display().to_string(),
        "sampleStrokeIds": sample,
        "revision": session.revision,
        "note": "noisy anchor is intentional; refine by strokeId"
    })))
}

fn tool_trace_refine(session: &mut Session, args: &Value) -> Result<Value> {
    let plan_id = string_arg(args, "planId", "trace_refine")?;
    let project = args.get("project").and_then(Value::as_str).unwrap_or("default");
    let plan_doc = read_trace_file(session, project, &plan_id, "plan.json")?;
    if !plan_doc.get("approved").and_then(Value::as_bool).unwrap_or(false) {
        return Err(UdeError::Unsupported("hard_workflow: TracePlan is not approved".to_string()));
    }
    let anchor = read_trace_file(session, project, &plan_id, "anchor.json")?;
    let mut layer_of: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for stroke in anchor.get("strokes").and_then(Value::as_array).into_iter().flatten() {
        if let (Some(stroke_id), Some(layer_id)) = (
            stroke.get("strokeId").and_then(Value::as_str),
            stroke.get("layerId").and_then(Value::as_str),
        ) {
            layer_of.insert(stroke_id.to_string(), layer_id.to_string());
        }
    }
    let operations = args.get("operations").and_then(Value::as_array)
        .ok_or_else(|| UdeError::InvalidDocument("trace_refine needs operations[]".to_string()))?;
    let before = session.snapshot();
    let mut added = Vec::new();
    let mut results = Vec::new();
    {
        let document = session.require_doc_mut()?;
        let mut anchor_ids: Vec<String> = Vec::new();
        if let Some(group) = document.layers().iter().find(|layer| layer.id == "anchor").cloned() {
            anchor_ids.extend(group.children.iter().map(|child| child.id.clone()));
            document.ungroup("anchor")?;
        }
        let mut refined_index = 0usize;
        for operation in operations {
            let op = operation.get("op").and_then(Value::as_str).unwrap_or("keep");
            let stroke_ids: Vec<String> = operation.get("strokeIds").and_then(Value::as_array)
                .map(|ids| ids.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            if stroke_ids.is_empty() {
                return Err(UdeError::InvalidDocument("trace_refine operation needs strokeIds[]".to_string()));
            }
            let mut deleted = Vec::new();
            for stroke_id in &stroke_ids {
                let layer_id = layer_of.get(stroke_id)
                    .ok_or_else(|| UdeError::InvalidDocument(format!("unknown anchor stroke \"{stroke_id}\"")))?;
                if op != "keep" {
                    let layer = document.delete_layer(layer_id)?;
                    deleted.push(layer.id);
                }
            }
            let mut new_layer = Value::Null;
            if matches!(op, "replace" | "merge") {
                let points: Vec<(f32, f32)> = operation.get("points").and_then(Value::as_array)
                    .ok_or_else(|| UdeError::InvalidDocument("replace/merge needs points[]".to_string()))?
                    .iter()
                    .filter_map(|point| {
                        let pair = point.as_array()?;
                        Some((pair.first()?.as_f64()? as f32, pair.get(1)?.as_f64()? as f32))
                    })
                    .collect();
                let color = operation.get("color").and_then(Value::as_str).unwrap_or("#17161A");
                let width = operation.get("width").and_then(Value::as_f64).unwrap_or(1.2) as f32;
                let mut spec = path_spec_from_absolute(&points, color, width)?;
                spec.id = Some(format!("refined-{:03}", refined_index));
                spec.name = Some("refined".to_string());
                refined_index += 1;
                let layer = document.add_layer(spec)?.clone();
                new_layer = json!(layer.id);
                added.push(layer.id);
            }
            results.push(json!({ "op": op, "strokeIds": stroke_ids, "deleted": deleted, "newLayerId": new_layer }));
        }
        let mut refined_ids: Vec<String> = anchor_ids;
        refined_ids.extend(added.iter().cloned());
        refined_ids.retain(|id| document.layers().iter().any(|layer| layer.id == *id));
        if !refined_ids.is_empty() {
            document.group_layers(&refined_ids, Some("refined".to_string()), Some("refined".to_string()))?;
        }
    }
    session.commit("trace_refine", before);
    let value = json!({ "planId": plan_id, "stage": "refine", "operations": operations, "results": results, "createdAt": now_millis() });
    let _ = write_trace_file(session, project, &plan_id, "refine.json", &value);
    Ok(text_result(json!({
        "ok": true, "action": "refine", "planId": plan_id,
        "operations": operations.len(),
        "refined": added.len(),
        "revision": session.revision,
        "results": results
    })))
}

fn pool_path(session: &Session, project: &str, plan_id: &str) -> Result<PathBuf> {
    Ok(trace_dir(session, project, plan_id)?.join("pool.json"))
}

fn tool_trace_pool(session: &mut Session, args: &Value) -> Result<Value> {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("status");
    let plan_id = string_arg(args, "planId", "trace_pool")?;
    let project = args.get("project").and_then(Value::as_str).unwrap_or("default");
    let plan_doc = read_trace_file(session, project, &plan_id, "plan.json")?;
    if !plan_doc.get("approved").and_then(Value::as_bool).unwrap_or(false) {
        return Err(UdeError::Unsupported("hard_workflow: TracePlan is not approved".to_string()));
    }
    match action {
        "open" => {
            let anchor = read_trace_file(session, project, &plan_id, "anchor.json")?;
            let plan = plan_doc.get("plan").cloned().unwrap_or_else(|| json!({}));
            let reference = plan.get("reference").and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("TracePlan needs reference".to_string()))?;
            let reference_path = session.resolve_workspace_path(Some(reference), reference)?;
            let document = session.require_doc()?.clone();
            let tile_size = args.get("tileSize").and_then(Value::as_u64).unwrap_or(512) as u32;
            let out_dir = trace_dir(session, project, &plan_id)?.join("pool");
            let tiles = pool::build(&reference_path, &document, &anchor, &out_dir, tile_size)?;
            let page_size = args.get("pageSize").and_then(Value::as_u64).unwrap_or(4).clamp(1, 8) as usize;
            let value = json!({
                "planId": plan_id,
                "pageSize": page_size,
                "tileSize": tile_size,
                "cursor": 0,
                "tiles": tiles.iter().map(|tile| json!({
                    "tileId": tile.id, "x": tile.x, "y": tile.y, "w": tile.w, "h": tile.h,
                    "strokes": tile.stroke_ids.len(), "strokeIds": tile.stroke_ids, "image": tile.image
                })).collect::<Vec<_>>(),
                "createdAt": now_millis()
            });
            write_trace_file(session, project, &plan_id, "pool.json", &value)?;
            Ok(text_result(json!({
                "ok": true, "action": "open", "planId": plan_id,
                "tiles": tiles.len(), "pageSize": page_size,
                "next": "trace_pool action=next"
            })))
        }
        "next" => {
            let mut pool = read_trace_file(session, project, &plan_id, "pool.json")?;
            let cursor = pool.get("cursor").and_then(Value::as_u64).unwrap_or(0) as usize;
            let page_size = pool.get("pageSize").and_then(Value::as_u64).unwrap_or(4) as usize;
            let tiles = pool.get("tiles").and_then(Value::as_array).cloned().unwrap_or_default();
            if cursor >= tiles.len() {
                pool["status"] = json!("done");
                write_trace_file(session, project, &plan_id, "pool.json", &pool)?;
                return Ok(text_result(json!({"ok": true, "action": "next", "done": true, "page": []})));
            }
            let end = (cursor + page_size).min(tiles.len());
            let page: Vec<Value> = tiles[cursor..end].to_vec();
            pool["cursor"] = json!(end);
            pool["lastPage"] = json!(page.iter().filter_map(|tile| tile.get("tileId").and_then(Value::as_str)).collect::<Vec<_>>());
            pool["status"] = json!(if end >= tiles.len() { "done" } else { "open" });
            write_trace_file(session, project, &plan_id, "pool.json", &pool)?;
            Ok(text_result(json!({
                "ok": true, "action": "next", "cursor": end, "total": tiles.len(),
                "page": page, "note": "read each image; apply operations for these strokeIds only"
            })))
        }
        "apply" => {
            let mut pool = read_trace_file(session, project, &plan_id, "pool.json")?;
            let operations = args.get("operations").and_then(Value::as_array).cloned().unwrap_or_default();
            if !operations.is_empty() {
                tool_trace_refine(session, &json!({
                    "action": "run", "planId": plan_id, "project": project, "operations": operations
                }))?;
            }
            pool["applied"] = json!((pool.get("applied").and_then(Value::as_u64).unwrap_or(0)) + 1);
            pool["lastApply"] = json!({ "operations": operations.len(), "revision": session.revision });
            write_trace_file(session, project, &plan_id, "pool.json", &pool)?;
            Ok(text_result(json!({
                "ok": true, "action": "apply", "operations": operations.len(),
                "revision": session.revision
            })))
        }
        _ => {
            let pool = read_trace_file(session, project, &plan_id, "pool.json")?;
            Ok(text_result(json!({
                "ok": true, "action": "status",
                "cursor": pool.get("cursor"), "total": pool.get("tiles").and_then(Value::as_array).map(|tiles| tiles.len()),
                "status": pool.get("status"), "lastPage": pool.get("lastPage"), "applied": pool.get("applied")
            })))
        }
    }
}

fn tool_trace_region_fill(session: &mut Session, args: &Value) -> Result<Value> {
    let plan_id = string_arg(args, "planId", "trace_region_fill")?;
    let project = args.get("project").and_then(Value::as_str).unwrap_or("default");
    let plan_doc = read_trace_file(session, project, &plan_id, "plan.json")?;
    if !plan_doc.get("approved").and_then(Value::as_bool).unwrap_or(false) {
        return Err(UdeError::Unsupported("hard_workflow: TracePlan is not approved".to_string()));
    }
    let plan = plan_doc.get("plan").cloned().unwrap_or_else(|| json!({}));
    let reference = plan.get("reference").and_then(Value::as_str)
        .ok_or_else(|| UdeError::InvalidDocument("TracePlan needs reference".to_string()))?;
    let reference_path = session.resolve_workspace_path(Some(reference), reference)?;
    let document = session.require_doc()?.clone();
    let line_group = args.get("lineGroup").and_then(Value::as_str)
        .unwrap_or_else(|| if document.composition.layers.iter().any(|layer| layer.id == "refined") { "refined" } else { "anchor" });
    let max_regions = args.get("maxRegions").and_then(Value::as_u64).unwrap_or(180) as usize;
    let min_area = args.get("minArea").and_then(Value::as_u64).unwrap_or(120) as usize;
    let simplify = args.get("simplify").and_then(Value::as_f64).unwrap_or(2.0) as f32;
    let output = region_fill::fill(&reference_path, &document, line_group, max_regions, min_area, simplify)?;
    if output.layers.is_empty() {
        return Err(UdeError::InvalidDocument("trace_region_fill produced no regions".to_string()));
    }
    let before = session.snapshot();
    let mut ids = Vec::new();
    {
        let document = session.require_doc_mut()?;
        for spec in output.layers {
            let layer = document.add_layer(spec)?.clone();
            document.reorder_layer(&layer.id, 0)?;
            ids.push(layer.id);
        }
        document.group_layers(&ids, Some("color-regions".to_string()), Some("color-regions".to_string()))?;
        if let Some(index) = document.composition.layers.iter().position(|layer| layer.id == "color-regions") {
            document.reorder_layer("color-regions", index.min(0))?;
        }
    }
    session.commit("trace_region_fill", before);
    Ok(text_result(json!({
        "ok": true, "action": "run", "planId": plan_id, "lineGroup": line_group,
        "regions": output.regions, "pixels": output.pixels,
        "layerCount": session.require_doc()?.layers().len(),
        "revision": session.revision,
        "note": "editable region fills below line art"
    })))
}

fn tool_trace_line_from_regions(session: &mut Session, args: &Value) -> Result<Value> {
    let plan_id = string_arg(args, "planId", "trace_line_from_regions")?;
    let project = args.get("project").and_then(Value::as_str).unwrap_or("default");
    let plan_doc = read_trace_file(session, project, &plan_id, "plan.json")?;
    if !plan_doc.get("approved").and_then(Value::as_bool).unwrap_or(false) {
        return Err(UdeError::Unsupported("hard_workflow: TracePlan is not approved".to_string()));
    }
    let plan = plan_doc.get("plan").cloned().unwrap_or_else(|| json!({}));
    let reference = plan.get("reference").and_then(Value::as_str)
        .ok_or_else(|| UdeError::InvalidDocument("TracePlan needs reference".to_string()))?;
    let reference_path = session.resolve_workspace_path(Some(reference), reference)?;
    let document = session.require_doc()?.clone();
    if document.composition.layers.iter().any(|layer| layer.id == "anchor") {
        return Err(UdeError::InvalidDocument("anchor already exists; start from an empty document".to_string()));
    }
    let tolerance = args.get("tolerance").and_then(Value::as_f64).unwrap_or(20.0) as f32;
    let min_area = args.get("minArea").and_then(Value::as_u64).unwrap_or(30) as usize;
    let max_regions = args.get("maxRegions").and_then(Value::as_u64).unwrap_or(2000) as usize;
    let max_strokes = args.get("maxStrokes").and_then(Value::as_u64).unwrap_or(0) as usize;
    let simplify = args.get("simplify").and_then(Value::as_f64).unwrap_or(2.0) as f32;
    let output = color_seed::extract(&reference_path, document.composition.canvas.width, document.composition.canvas.height, tolerance, min_area, max_regions, max_strokes, simplify)?;
    if output.layers.is_empty() {
        return Err(UdeError::InvalidDocument("no colour boundaries found".to_string()));
    }
    let before = session.snapshot();
    let mut strokes = Vec::new();
    {
        let document = session.require_doc_mut()?;
        let mut ids = Vec::new();
        for spec in output.layers {
            let stroke_id = spec.id.clone().unwrap_or_else(|| format!("seed-{:04}", ids.len()));
            let bbox = [spec.x, spec.y, spec.w, spec.h];
            let layer = document.add_layer(spec)?.clone();
            ids.push(layer.id.clone());
            strokes.push(json!({
                "strokeId": stroke_id, "layerId": layer.id,
                "bbox": bbox, "name": layer.name
            }));
        }
        document.group_layers(&ids, Some("anchor".to_string()), Some("anchor".to_string()))?;
    }
    session.commit("trace_line_from_regions", before);
    let value = json!({
        "traceId": plan_id, "planId": plan_id, "stage": "color-seed",
        "strokes": strokes, "createdAt": now_millis()
    });
    let anchor_path = write_trace_file(session, project, &plan_id, "anchor.json", &value)?;
    let sample: Vec<&str> = strokes.iter().filter_map(|stroke| stroke.get("strokeId").and_then(Value::as_str)).take(8).collect();
    Ok(text_result(json!({
        "ok": true, "action": "run", "planId": plan_id,
        "regions": output.regions, "strokes": output.strokes,
        "anchorPath": anchor_path.display().to_string(),
        "sampleStrokeIds": sample,
        "layerCount": session.require_doc()?.layers().len(),
        "revision": session.revision
    })))
}

fn find_layer<'a>(layers: &'a [ude_core::Layer], id: &str) -> Option<&'a ude_core::Layer> {
    for layer in layers {
        if layer.id == id { return Some(layer); }
        if let Some(found) = find_layer(&layer.children, id) { return Some(found); }
    }
    None
}

fn tool_trace_soft_edges(session: &mut Session, args: &Value) -> Result<Value> {
    let plan_id = string_arg(args, "planId", "trace_soft_edges")?;
    let project = args.get("project").and_then(Value::as_str).unwrap_or("default");
    let plan_doc = read_trace_file(session, project, &plan_id, "plan.json")?;
    if !plan_doc.get("approved").and_then(Value::as_bool).unwrap_or(false) {
        return Err(UdeError::Unsupported("hard_workflow: TracePlan is not approved".to_string()));
    }
    let plan = plan_doc.get("plan").cloned().unwrap_or_else(|| json!({}));
    let reference = plan.get("reference").and_then(Value::as_str)
        .ok_or_else(|| UdeError::InvalidDocument("TracePlan needs reference".to_string()))?;
    let reference_path = session.resolve_workspace_path(Some(reference), reference)?;
    let document = session.require_doc()?.clone();
    let field = soft_edges::analyze(&reference_path, document.composition.canvas.width, document.composition.canvas.height)?;
    let path = trace_dir(session, project, &plan_id)?.join("soft-edges.png");
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
    field.image.save(&path).map_err(|error| UdeError::InvalidDocument(format!("cannot save soft edge field: {error}")))?;
    Ok(text_result(json!({
        "ok": true, "action": "run", "planId": plan_id,
        "width": field.width, "height": field.height,
        "mean": field.mean, "p95": field.p95,
        "path": path.display().to_string(),
        "note": "continuous edge probability; next step SDF + iso-contour"
    })))
}

fn component_bbox(value: &Value) -> Option<(f32, f32, f32, f32)> {
    let array = value.as_array()?;
    Some((
        array.first()?.as_f64()? as f32,
        array.get(1)?.as_f64()? as f32,
        array.get(2)?.as_f64()? as f32,
        array.get(3)?.as_f64()? as f32,
    ))
}

fn tool_trace_component(session: &mut Session, args: &Value) -> Result<Value> {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("scope");
    let plan_id = string_arg(args, "planId", "trace_component")?;
    let project = args.get("project").and_then(Value::as_str).unwrap_or("default");
    let plan_doc = read_trace_file(session, project, &plan_id, "plan.json")?;
    if !plan_doc.get("approved").and_then(Value::as_bool).unwrap_or(false) {
        return Err(UdeError::Unsupported("hard_workflow: TracePlan is not approved".to_string()));
    }
    match action {
        "scope" => {
            let component_map = read_trace_file(session, project, &plan_id, "components.json")?;
            let anchor = read_trace_file(session, project, &plan_id, "anchor.json")?;
            let reference = plan_doc.get("plan").and_then(|plan| plan.get("reference")).and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("TracePlan needs reference".to_string()))?;
            let reference_path = session.resolve_workspace_path(Some(reference), reference)?;
            let document = session.require_doc()?.clone();
            let mut scoped = Vec::new();
            for component in component_map.get("components").and_then(Value::as_array).into_iter().flatten() {
                let id = component.get("componentId").and_then(Value::as_str).unwrap_or("component");
                let Some((x, y, w, h)) = component.get("bbox").and_then(component_bbox) else { continue; };
                let mut stroke_ids = Vec::new();
                for stroke in anchor.get("strokes").and_then(Value::as_array).into_iter().flatten() {
                    let Some(bbox) = stroke.get("bbox").and_then(component_bbox) else { continue; };
                    let cx = bbox.0 + bbox.2 * 0.5;
                    let cy = bbox.1 + bbox.3 * 0.5;
                    if cx >= x && cy >= y && cx <= x + w && cy <= y + h {
                        if let Some(stroke_id) = stroke.get("strokeId").and_then(Value::as_str) {
                            stroke_ids.push(stroke_id.to_string());
                        }
                    }
                }
                let sheet_path = trace_dir(session, project, &plan_id)?.join("components").join(format!("{id}.png"));
                let crop = pool::component_sheet(&reference_path, &document, &anchor, (x, y, w, h), &sheet_path).ok();
                scoped.push(json!({
                    "componentId": id,
                    "semantic": component.get("semantic"),
                    "bbox": [x, y, w, h],
                    "origin": [x, y],
                    "strokeIds": stroke_ids,
                    "strokes": stroke_ids.len(),
                    "crop": crop
                }));
            }
            let value = json!({ "planId": plan_id, "components": scoped, "createdAt": now_millis() });
            write_trace_file(session, project, &plan_id, "component-scope.json", &value)?;
            Ok(text_result(json!({
                "ok": true, "action": "scope",
                "components": value.get("components"),
                "note": "executor owns merge/smooth/refine inside each component"
            })))
        }
        "data" => {
            let component_id = string_arg(args, "componentId", "trace_component")?;
            let scope = read_trace_file(session, project, &plan_id, "component-scope.json")?;
            let component = scope.get("components").and_then(Value::as_array).into_iter().flatten()
                .find(|component| component.get("componentId").and_then(Value::as_str) == Some(component_id.as_str()))
                .ok_or_else(|| UdeError::InvalidDocument(format!("unknown component \"{component_id}\"")))?;
            let stroke_ids: Vec<String> = component.get("strokeIds").and_then(Value::as_array)
                .into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
            let anchor = read_trace_file(session, project, &plan_id, "anchor.json")?;
            let mut layer_of = std::collections::HashMap::new();
            for stroke in anchor.get("strokes").and_then(Value::as_array).into_iter().flatten() {
                if let (Some(stroke_id), Some(layer_id)) = (
                    stroke.get("strokeId").and_then(Value::as_str),
                    stroke.get("layerId").and_then(Value::as_str),
                ) { layer_of.insert(stroke_id.to_string(), layer_id.to_string()); }
            }
            let document = session.require_doc()?.clone();
            let page = args.get("page").and_then(Value::as_u64).unwrap_or(0) as usize;
            let page_size = args.get("pageSize").and_then(Value::as_u64).unwrap_or(20).clamp(1, 100) as usize;
            let start = page.saturating_mul(page_size);
            let end = (start + page_size).min(stroke_ids.len());
            let mut lines = Vec::new();
            if start < stroke_ids.len() {
                for stroke_id in &stroke_ids[start..end] {
                    let Some(layer_id) = layer_of.get(stroke_id) else { continue; };
                    let Some(layer) = find_layer(&document.composition.layers, layer_id) else { continue; };
                    let Some(path) = &layer.path else { continue; };
                    let mut points: Vec<[f32; 2]> = Vec::new();
                    let mut previous: Option<(f32, f32)> = None;
                    for [px, py] in &path.points {
                        let p = (layer.x + px * layer.w, layer.y + py * layer.h);
                        points.push([p.0.round(), p.1.round()]);
                        previous = Some(p);
                    }
                    for curve in &path.curves {
                        let Some(from) = previous else { break; };
                        let c1 = (layer.x + curve[0] * layer.w, layer.y + curve[1] * layer.h);
                        let c2 = (layer.x + curve[2] * layer.w, layer.y + curve[3] * layer.h);
                        let to = (layer.x + curve[4] * layer.w, layer.y + curve[5] * layer.h);
                        for step in 1..=6 {
                            let t = step as f32 / 6.0;
                            let inv = 1.0 - t;
                            let p = (
                                inv * inv * inv * from.0 + 3.0 * inv * inv * t * c1.0 + 3.0 * inv * t * t * c2.0 + t * t * t * to.0,
                                inv * inv * inv * from.1 + 3.0 * inv * inv * t * c1.1 + 3.0 * inv * t * t * c2.1 + t * t * t * to.1,
                            );
                            points.push([p.0.round(), p.1.round()]);
                        }
                        previous = Some(to);
                    }
                    if path.closed {
                        if let (Some(from), Some(first)) = (previous, points.first().copied()) {
                            points.push(first);
                            let _ = from;
                        }
                    }
                    let length = points.windows(2).map(|pair| {
                        let dx = pair[1][0] - pair[0][0];
                        let dy = pair[1][1] - pair[0][1];
                        (dx * dx + dy * dy).sqrt()
                    }).sum::<f32>();
                    lines.push(json!({
                        "lineId": stroke_id,
                        "componentId": component_id,
                        "points": points,
                        "bbox": [layer.x, layer.y, layer.w, layer.h],
                        "length": (length * 100.0).round() / 100.0,
                        "closed": path.closed,
                        "curveSegments": path.curves.len()
                    }));
                }
            }
            Ok(text_result(json!({
                "ok": true, "action": "data", "componentId": component_id,
                "page": page, "pageSize": page_size,
                "total": stroke_ids.len(), "returned": lines.len(),
                "hasMore": end < stroke_ids.len(), "lines": lines
            })))
        }
        "refine" => {
            let component_id = string_arg(args, "componentId", "trace_component")?;
            let scope = read_trace_file(session, project, &plan_id, "component-scope.json")?;
            let component = scope.get("components").and_then(Value::as_array).into_iter().flatten()
                .find(|component| component.get("componentId").and_then(Value::as_str) == Some(component_id.as_str()))
                .ok_or_else(|| UdeError::InvalidDocument(format!("unknown component \"{component_id}\"")))?;
            let allowed: std::collections::HashSet<&str> = component.get("strokeIds").and_then(Value::as_array)
                .into_iter().flatten().filter_map(Value::as_str).collect();
            let operations = args.get("operations").and_then(Value::as_array)
                .ok_or_else(|| UdeError::InvalidDocument("trace_component refine needs operations[]".to_string()))?;
            for operation in operations {
                for stroke_id in operation.get("strokeIds").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                    if !allowed.contains(stroke_id) {
                        return Err(UdeError::InvalidDocument(format!("stroke {stroke_id} is not in component {component_id}")));
                    }
                }
            }
            tool_trace_refine(session, &json!({
                "action": "run", "planId": plan_id, "project": project, "operations": operations
            }))?;
            Ok(text_result(json!({
                "ok": true, "action": "refine", "componentId": component_id,
                "operations": operations.len(), "revision": session.revision
            })))
        }
        _ => Err(UdeError::InvalidDocument("trace_component action must be scope|refine".to_string())),
    }
}

fn render_base_for_trace(session: &mut Session) -> Result<(lineart::BaseImage, u128)> {
    let started = std::time::Instant::now();
    let document = session.require_doc()?.clone();
    let workspace = session.workspace()?;
    if session.renderer.is_none() {
        session.renderer = Some(RenderService::new()?);
    }
    let renderer = session
        .renderer
        .as_ref()
        .ok_or_else(|| UdeError::Gpu("renderer was not initialised".to_string()))?;
    let output = renderer.render_document(
        &document,
        &ServiceRenderRequest {
            kind: RenderKind::Preview,
            scale: 1.0,
            stage: RenderStage::Review,
        },
        &workspace,
    )?;
    Ok((
        lineart::BaseImage { width: output.width, height: output.height, rgba: output.rgba },
        started.elapsed().as_millis(),
    ))
}

fn tool_reference_trace(session: &mut Session, args: &Value) -> Result<Value> {
    if args.get("action").and_then(Value::as_str).unwrap_or("run") == "status" {
        return Ok(text_result(json!({
            "ok": true,
            "action": "status",
            "tool": "reference_trace",
            "output": "native compound path families",
            "note": "run accepts a workspace reference image, base trace and optional detail ROI pass"
        })));
    }
    let plan_id = args.get("planId").and_then(Value::as_str)
        .ok_or_else(|| UdeError::Unsupported("hard_workflow: trace requires an approved TracePlan; call trace_task brief/plan/approve first".to_string()))?;
    let project = args.get("project").and_then(Value::as_str).unwrap_or("default");
    let mode = args.get("mode").and_then(Value::as_str).unwrap_or("fast");
    if !matches!(mode, "fast" | "line" | "handdrawn" | "full") {
        return Err(UdeError::InvalidDocument("reference_trace mode must be fast|line|handdrawn".to_string()));
    }
    let plan_doc = read_trace_file(session, project, plan_id, "plan.json")?;
    if !plan_doc.get("approved").and_then(Value::as_bool).unwrap_or(false) {
        return Err(UdeError::Unsupported("hard_workflow: TracePlan is not approved".to_string()));
    }
    let mut effective_args = plan_doc.get("plan").cloned().unwrap_or_else(|| json!({}));
    // The product path never auto-applies raw noisy line art. line/full adds
    // an anchor scaffold after the base; refinement remains explicit.
    effective_args["lineArt"] = json!(false);
    let args = &effective_args;
    let reference = string_arg(args, "reference", "reference_trace")?;
    let path = session.resolve_workspace_path(Some(&reference), &reference)?;
    if !path.is_file() {
        return Err(UdeError::InvalidDocument(format!("reference not found: {reference}")));
    }
    let options = trace::TraceOptions {
        colors: args.get("colors").and_then(Value::as_u64).unwrap_or(12) as u32,
        grid: args.get("grid").and_then(Value::as_u64).unwrap_or(499) as u32,
        epsilon: args.get("epsilon").and_then(Value::as_f64).unwrap_or(2.0) as f32,
        min_area: args.get("minArea").and_then(Value::as_u64).unwrap_or(10) as u32,
        remove_bg: args.get("removeBg").and_then(Value::as_bool).unwrap_or(true),
        x: args.get("x").and_then(Value::as_u64).map(|v| v as u32),
        y: args.get("y").and_then(Value::as_u64).map(|v| v as u32),
        w: args.get("w").and_then(Value::as_u64).map(|v| v as u32),
        h: args.get("h").and_then(Value::as_u64).map(|v| v as u32),
        max_paths: args.get("maxPaths").and_then(Value::as_u64).unwrap_or(320) as u32,
        resolution_scale: args.get("resolutionScale").and_then(Value::as_u64).unwrap_or(1).clamp(1, 4) as u32,
    };
    let base_started = std::time::Instant::now();
    let output = trace::trace_raster(&path, &options)?;
    let base_ms = base_started.elapsed().as_millis();
    let before = session.snapshot();
    let before_revision = session.revision;
    if let Some(document) = &before {
        let snapshot = json!({ "revision": before_revision, "document": document });
        let _ = write_trace_file(session, project, plan_id, "before.json", &snapshot);
    }
    let before_count = session.require_doc()?.layers().len();
    if before_count + output.layers.len() > 500 {
        return Err(UdeError::InvalidDocument(format!(
            "reference_trace would exceed the 500 layer limit ({before_count} + {})",
            output.layers.len()
        )));
    }
    let (mut ids, mut layer_count) = {
        let document = session.require_doc_mut()?;
        let mut ids = Vec::new();
        for spec in output.layers {
            let layer = document.add_layer(spec)?.clone();
            ids.push(layer.id);
        }
        (ids, document.layers().len())
    };
    let mut detail_report = json!({"enabled": false});
    let detail_enabled = args.get("detail").and_then(Value::as_bool).unwrap_or(false);
    if detail_enabled {
        let detail_started = std::time::Instant::now();
        let rois = trace::detail_rois(
            &path,
            args.get("detailTile").and_then(Value::as_u64).unwrap_or(32) as u32,
            args.get("detailMaxRegions").and_then(Value::as_u64).unwrap_or(3) as u32,
        )?;
        let detail_colors = args.get("detailColors").and_then(Value::as_u64).unwrap_or(16) as u32;
        let detail_epsilon = args.get("detailEpsilon").and_then(Value::as_f64).unwrap_or(1.0) as f32;
        let mut detail_paths = 0usize;
        let mut detail_rois = Vec::new();
        let mut detail_errors = Vec::new();
        for (index, roi) in rois.iter().enumerate() {
            let detail_options = trace::TraceOptions {
                colors: detail_colors,
                grid: 499,
                epsilon: detail_epsilon,
                min_area: 4,
                remove_bg: true,
                x: Some(roi.x),
                y: Some(roi.y),
                w: Some(roi.w),
                h: Some(roi.h),
                max_paths: 80,
                resolution_scale: 1,
            };
            match trace::trace_raster(&path, &detail_options) {
                Ok(detail) => {
                    if session.require_doc()?.layers().len() + detail.layers.len() > 500 {
                        detail_errors.push(format!("roi {index}: layer limit"));
                        continue;
                    }
                    let mut count = 0usize;
                    let document = session.require_doc_mut()?;
                    for mut spec in detail.layers {
                        spec.x += roi.x as f32;
                        spec.y += roi.y as f32;
                        spec.id = Some(format!("detail-{index:02}-{count:02}"));
                        spec.name = Some(format!("detail/roi-{index:02}/{count:02}"));
                        document.add_layer(spec)?;
                        count += 1;
                    }
                    detail_paths += count;
                    detail_rois.push(json!({
                        "x": roi.x, "y": roi.y, "w": roi.w, "h": roi.h,
                        "score": roi.score, "paths": count
                    }));
                }
                Err(error) => detail_errors.push(format!("roi {index}: {error}")),
            }
        }
        layer_count = session.require_doc()?.layers().len();
        detail_report = json!({
            "enabled": true,
            "ms": detail_started.elapsed().as_millis(),
            "rois": detail_rois,
            "paths": detail_paths,
            "errors": detail_errors
        });
    }
    let mut line_report = json!({"enabled": false});
    if args.get("lineArt").and_then(Value::as_bool).unwrap_or(false) {
        let line_started = std::time::Instant::now();
        let (base_image, base_render_ms) = match render_base_for_trace(session) {
            Ok(value) => (Some(value.0), value.1),
            Err(_) => (None, 0),
        };
        let line_options = lineart::LineArtOptions {
            scale: args.get("lineScale").and_then(Value::as_u64).unwrap_or(2) as u32,
            threshold: args.get("lineThreshold").and_then(Value::as_u64).unwrap_or(18) as u8,
            max_strokes: args.get("lineMaxStrokes").and_then(Value::as_u64).unwrap_or(120) as usize,
            width: args.get("lineWidth").and_then(Value::as_f64).unwrap_or(1.15) as f32,
            ..Default::default()
        };
        match lineart::trace(&path, base_image.as_ref(), &line_options) {
            Ok(line) => {
                let mut ids = Vec::new();
                let document = session.require_doc_mut()?;
                for spec in line.layers {
                    let layer = document.add_layer(spec)?.clone();
                    ids.push(layer.id);
                }
                if !ids.is_empty() {
                    document.group_layers(&ids, Some("lineart".to_string()), Some("lineart".to_string()))?;
                }
                line_report = json!({
                    "enabled": true,
                    "ms": line_started.elapsed().as_millis(),
                    "baseRenderMs": base_render_ms,
                    "strokes": ids.len(),
                    "metrics": line.metrics
                });
            }
            Err(error) => line_report = json!({"enabled": true, "error": error.to_string()}),
        }
        layer_count = session.require_doc()?.layers().len();
    }
    session.commit("reference_trace", before);
    let report = json!({
        "traceId": plan_id,
        "planId": plan_id,
        "engine": "native-runs",
        "layerCount": layer_count,
        "basePaths": ids.len(),
        "detailPaths": detail_report.get("paths").and_then(Value::as_u64).unwrap_or(0),
        "metrics": output.metrics,
        "cost": {
            "baseMs": base_ms,
            "detail": detail_report,
            "lineart": line_report,
            "totalMs": base_ms as u64 + detail_report.get("ms").and_then(Value::as_u64).unwrap_or(0) + line_report.get("ms").and_then(Value::as_u64).unwrap_or(0)
        },
        "status": "pending_review",
        "beforeRevision": before_revision,
        "afterRevision": session.revision,
        "createdAt": now_millis()
    });
    let _ = write_trace_file(session, project, plan_id, "report.json", &report);
    let mut anchor_report = Value::Null;
    let mut final_layer_count = layer_count;
    if matches!(mode, "line" | "handdrawn" | "full") {
        anchor_report = tool_trace_anchor(session, &json!({
            "action": "run", "planId": plan_id, "project": project
        }))?;
        final_layer_count = session.require_doc()?.layers().len();
    }
    Ok(text_result(json!({
        "ok": true,
        "action": "run",
        "traceId": output.trace_id,
        "mode": mode,
        "anchor": anchor_report,
        "planId": plan_id,
        "engine": "native-runs",
        "revision": session.revision,
        "layerCount": final_layer_count,
        "basePaths": ids.len(),
        "detailPaths": detail_report.get("paths").and_then(Value::as_u64).unwrap_or(0),
        "paths": final_layer_count,
        "linePaths": line_report.get("strokes").and_then(Value::as_u64).unwrap_or(0),
        "sampleIds": ids.iter().take(8).cloned().collect::<Vec<_>>(),
        "metrics": output.metrics,
        "cost": {
            "baseMs": base_ms,
            "detail": detail_report,
            "lineart": line_report,
            "totalMs": base_ms as u64 + detail_report.get("ms").and_then(Value::as_u64).unwrap_or(0) + line_report.get("ms").and_then(Value::as_u64).unwrap_or(0)
        },
        "note": "native compound path families; optional detail ROI pass"
    })))
}

fn tool_layer_add(session: &mut Session, args: &Value) -> Result<Value> {
    add_shape_layer(session, args, LayerKind::Rect, "layer_add")
}

fn tool_ellipse_add(session: &mut Session, args: &Value) -> Result<Value> {
    add_shape_layer(session, args, LayerKind::Ellipse, "ellipse_add")
}

fn tool_particle_add(session: &mut Session, args: &Value) -> Result<Value> {
    let x = numeric_arg(args, "x", "particle_add")?;
    let y = numeric_arg(args, "y", "particle_add")?;
    let w = numeric_arg(args, "w", "particle_add")?;
    let h = numeric_arg(args, "h", "particle_add")?;
    let count = args.get("count").and_then(Value::as_u64).unwrap_or(1000) as u32;
    let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(7);
    let colors = args
        .get("colors")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_else(|| vec!["#FFFFFF".to_string()]);
    let particle = ParticleSpec {
        count,
        seed,
        colors,
        size_min: args.get("size_min").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        size_max: args.get("size_max").and_then(Value::as_f64).unwrap_or(4.0) as f32,
        speed_x: args.get("speed_x").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        speed_y: args.get("speed_y").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        speed_jitter: args
            .get("speed_jitter")
            .and_then(Value::as_f64)
            .unwrap_or(0.25) as f32,
        alpha_min: args
            .get("alpha_min")
            .and_then(Value::as_f64)
            .unwrap_or(0.25) as f32,
        alpha_max: args.get("alpha_max").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        wrap: args.get("wrap").and_then(Value::as_bool).unwrap_or(true),
    };
    let mut spec = LayerSpec::new(LayerKind::Particle, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = optional_string(args, "name");
    spec.particle = Some(particle);
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    let document = session.require_doc_mut()?;
    let layer = document.add_layer(spec)?.clone();
    Ok(text_result(json!({
        "ok": true,
        "layer": layer,
        "layerCount": document.layers().len()
    })))
}

fn tool_path_add(session: &mut Session, args: &Value) -> Result<Value> {
    let x = numeric_arg(args, "x", "path_add")?;
    let y = numeric_arg(args, "y", "path_add")?;
    let w = numeric_arg(args, "w", "path_add")?;
    let h = numeric_arg(args, "h", "path_add")?;
    let stroke = args
        .get("stroke")
        .and_then(Value::as_str)
        .unwrap_or("#00000000")
        .to_string();
    let fill = optional_string(args, "fill");
    let points = args
        .get("points")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_array)
                .filter_map(|pair| {
                    let px = pair.first()?.as_f64()? as f32;
                    let py = pair.get(1)?.as_f64()? as f32;
                    Some([px, py])
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let holes = args
        .get("holes")
        .and_then(Value::as_array)
        .map(|contours| {
            contours
                .iter()
                .filter_map(Value::as_array)
                .map(|points| {
                    points
                        .iter()
                        .filter_map(Value::as_array)
                        .filter_map(|pair| {
                            Some([
                                pair.first()?.as_f64()? as f32,
                                pair.get(1)?.as_f64()? as f32,
                            ])
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let curves = args
        .get("curves")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_array)
                .filter_map(|items| {
                    let mut curve = [0.0f32; 6];
                    if items.len() != 6 {
                        return None;
                    }
                    for (index, item) in items.iter().enumerate() {
                        curve[index] = item.as_f64()? as f32;
                    }
                    Some(curve)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let width_profile = args
        .get("width_profile")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_f64)
                .map(|value| value as f32)
                .collect()
        })
        .unwrap_or_default();
    let dash = args
        .get("dash")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_f64)
                .map(|value| value as f32)
                .collect()
        })
        .unwrap_or_default();
    let path = PathSpec {
        points,
        subpaths: Vec::new(),
        fill,
        holes,
        fill_rule: args
            .get("fill_rule")
            .and_then(Value::as_str)
            .unwrap_or("evenodd")
            .to_string(),
        stroke,
        width: args.get("width").and_then(Value::as_f64).unwrap_or(2.0) as f32,
        closed: args.get("closed").and_then(Value::as_bool).unwrap_or(false),
        progress: args.get("progress").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        curves,
        width_profile,
        dash,
    };
    let mut spec = LayerSpec::new(LayerKind::Path, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = optional_string(args, "name");
    spec.path = Some(path);
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    let document = session.require_doc_mut()?;
    let layer = document.add_layer(spec)?.clone();
    Ok(text_result(json!({
        "ok": true,
        "layer": layer,
        "layerCount": document.layers().len()
    })))
}

fn add_shape_layer(
    session: &mut Session,
    args: &Value,
    kind: LayerKind,
    tool_name: &str,
) -> Result<Value> {
    let x = numeric_arg(args, "x", tool_name)?;
    let y = numeric_arg(args, "y", tool_name)?;
    let w = numeric_arg(args, "w", tool_name)?;
    let h = numeric_arg(args, "h", tool_name)?;
    let fill = string_arg(args, "fill", tool_name)?;
    let material = args
        .get("material")
        .map(|value| serde_json::from_value::<MaterialSpec>(value.clone()))
        .transpose()
        .map_err(|error| UdeError::InvalidDocument(format!("invalid material: {error}")))?;
    let mut spec = LayerSpec::new(kind, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = optional_string(args, "name");
    spec.fill = Some(fill);
    spec.material = material;
    spec.corner_radius = if kind == LayerKind::Rect {
        args.get("corner_radius")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32
    } else {
        0.0
    };
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;

    let document = session.require_doc_mut()?;
    let layer = document.add_layer(spec)?.clone();
    Ok(text_result(json!({
        "ok": true,
        "layer": layer,
        "layerCount": document.layers().len()
    })))
}

fn tool_image_add(session: &mut Session, args: &Value) -> Result<Value> {
    let x = numeric_arg(args, "x", "image_add")?;
    let y = numeric_arg(args, "y", "image_add")?;
    let w = numeric_arg(args, "w", "image_add")?;
    let h = numeric_arg(args, "h", "image_add")?;
    let src = string_arg(args, "src", "image_add")?;
    let fit = match args.get("fit") {
        None => ImageFit::Cover,
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|_| UdeError::InvalidDocument("unknown image fit".to_string()))?,
    };
    let mut spec = LayerSpec::new(LayerKind::Image, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = optional_string(args, "name");
    spec.image = Some(ImageSpec { src, fit });
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;

    let document = session.require_doc_mut()?;
    let layer = document.add_layer(spec)?.clone();
    Ok(text_result(json!({
        "ok": true,
        "layer": layer,
        "layerCount": document.layers().len()
    })))
}

fn tool_video_add(session: &mut Session, args: &Value) -> Result<Value> {
    let x = numeric_arg(args, "x", "video_add")?;
    let y = numeric_arg(args, "y", "video_add")?;
    let w = numeric_arg(args, "w", "video_add")?;
    let h = numeric_arg(args, "h", "video_add")?;
    let src = string_arg(args, "src", "video_add")?;
    let fit = match args.get("fit") {
        None => ImageFit::Cover,
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|_| UdeError::InvalidDocument("unknown video fit".to_string()))?,
    };
    let start_frame = args.get("start_frame").and_then(Value::as_u64).unwrap_or(0) as u32;
    let fps = optional_string(args, "fps");
    let mut spec = LayerSpec::new(LayerKind::Video, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = optional_string(args, "name");
    spec.video = Some(VideoSpec {
        src,
        fit,
        start_frame,
        fps,
    });
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    let document = session.require_doc_mut()?;
    let layer = document.add_layer(spec)?.clone();
    Ok(text_result(json!({
        "ok": true,
        "layer": layer,
        "layerCount": document.layers().len()
    })))
}

fn tool_text_add(session: &mut Session, args: &Value) -> Result<Value> {
    let x = numeric_arg(args, "x", "text_add")?;
    let y = numeric_arg(args, "y", "text_add")?;
    let w = numeric_arg(args, "w", "text_add")?;
    let h = numeric_arg(args, "h", "text_add")?;
    let text = string_arg(args, "text", "text_add")?;
    let size = numeric_arg(args, "size", "text_add")?;
    let color = string_arg(args, "color", "text_add")?;
    let font = args
        .get("font")
        .and_then(Value::as_str)
        .unwrap_or("sans-serif")
        .to_string();
    if !ude_gpu::has_font_family(&font) {
        return Err(UdeError::InvalidDocument(format!(
            "font \"{font}\" is not installed on this machine; query design://fonts"
        )));
    }
    let weight = args
        .get("weight")
        .and_then(Value::as_u64)
        .unwrap_or(400)
        .clamp(100, 900) as u16;
    let line_height = args
        .get("line_height")
        .and_then(Value::as_f64)
        .unwrap_or(1.2) as f32;
    let italic = args.get("italic").and_then(Value::as_bool).unwrap_or(false);
    let vertical = args
        .get("vertical")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let runs: Vec<TextRun> = args
        .get("runs")
        .map(|value| {
            serde_json::from_value(value.clone())
                .map_err(|error| UdeError::InvalidDocument(format!("invalid text runs: {error}")))
        })
        .transpose()?
        .unwrap_or_default();
    for run in &runs {
        if let Some(font) = &run.font {
            if !ude_gpu::has_font_family(font) {
                return Err(UdeError::InvalidDocument(format!(
                    "font \"{font}\" is not installed on this machine; query design://fonts"
                )));
            }
        }
    }
    let align = match args.get("align").and_then(Value::as_str).unwrap_or("left") {
        "left" => TextAlign::Left,
        "center" => TextAlign::Center,
        "right" => TextAlign::Right,
        other => {
            return Err(UdeError::InvalidDocument(format!(
                "unknown text align \"{other}\""
            )));
        }
    };

    let mut spec = LayerSpec::new(LayerKind::Text, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = optional_string(args, "name");
    spec.text = Some(TextSpec {
        text,
        size,
        font,
        weight,
        color,
        italic,
        vertical,
        align,
        line_height,
        runs,
    });
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;

    let document = session.require_doc_mut()?;
    let layer = document.add_layer(spec)?.clone();
    Ok(text_result(json!({
        "ok": true,
        "layer": layer,
        "layerCount": document.layers().len()
    })))
}

fn styled_text_spec(
    base: &TextSpec,
    run: Option<&TextRun>,
    content: String,
    align: TextAlign,
) -> TextSpec {
    TextSpec {
        text: content,
        size: run.and_then(|r| r.size).unwrap_or(base.size),
        font: run
            .and_then(|r| r.font.clone())
            .unwrap_or_else(|| base.font.clone()),
        weight: run.and_then(|r| r.weight).unwrap_or(base.weight),
        color: run
            .and_then(|r| r.color.clone())
            .unwrap_or_else(|| base.color.clone()),
        italic: run.and_then(|r| r.italic).unwrap_or(base.italic),
        vertical: base.vertical,
        align,
        line_height: base.line_height,
        runs: Vec::new(),
    }
}

fn remap_line_runs(base: &TextSpec, line_start: usize, line_end: usize) -> Vec<TextRun> {
    base.runs
        .iter()
        .filter_map(|run| {
            let start = run.start.max(line_start);
            let end = run.end.min(line_end);
            (start < end).then(|| TextRun {
                start: start - line_start,
                end: end - line_start,
                font: run.font.clone(),
                size: run.size,
                weight: run.weight,
                color: run.color.clone(),
                italic: run.italic,
            })
        })
        .collect()
}

fn tool_text_split(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "text_split")?;
    let mode = args.get("mode").and_then(Value::as_str).unwrap_or("chars");
    let group = args.get("group").and_then(Value::as_bool).unwrap_or(false);
    let id_prefix = optional_string(args, "id_prefix").unwrap_or_else(|| format!("{layer_id}-g"));
    let document = session.require_doc()?;
    let original = document
        .layers()
        .iter()
        .find(|layer| layer.id == layer_id)
        .cloned()
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
    if original.kind != LayerKind::Text {
        return Err(UdeError::InvalidDocument(
            "text_split needs a text layer".to_string(),
        ));
    }
    let text = original
        .text
        .as_ref()
        .ok_or_else(|| UdeError::InvalidDocument("text layer has no text content".to_string()))?;
    let advance = args
        .get("advance")
        .and_then(Value::as_f64)
        .map(|value| value as f32)
        .unwrap_or_else(|| {
            let cjk = text.text.chars().any(|ch| !ch.is_ascii());
            text.size * if cjk { 0.95 } else { 0.6 }
        });
    if !advance.is_finite() || advance <= 0.0 {
        return Err(UdeError::InvalidDocument(
            "advance must be positive".to_string(),
        ));
    }

    let mut children = Vec::new();
    let mut child_ids = Vec::new();
    let line_step = text.size * text.line_height;
    if mode == "lines" {
        let mut line_start = 0usize;
        for (index, line) in text.text.split('\n').enumerate() {
            let line_end = line_start + line.len();
            let mut spec = LayerSpec::new(
                LayerKind::Text,
                original.x,
                original.y + index as f32 * line_step,
                original.w,
                line_step,
            );
            spec.id = Some(format!("{id_prefix}{index}"));
            spec.name = Some(format!("{} line {index}", original.name));
            let mut child = styled_text_spec(text, None, line.to_string(), text.align);
            child.runs = remap_line_runs(text, line_start, line_end);
            spec.text = Some(child);
            line_start = line_end + 1;
            spec.opacity = original.opacity;
            spec.blend = original.blend;
            spec.timing = original.timing.clone();
            spec.effects = original.effects.clone();
            spec.mask = original.mask.clone();
            children.push(spec);
        }
    } else {
        let mut x = original.x;
        let mut y = original.y;
        let mut byte = 0usize;
        for (index, ch) in text.text.chars().enumerate() {
            let char_start = byte;
            byte += ch.len_utf8();
            if ch == '\n' {
                x = original.x;
                y += line_step;
                continue;
            }
            if !ch.is_whitespace() {
                let run = text
                    .runs
                    .iter()
                    .find(|run| run.start <= char_start && char_start < run.end);
                let mut spec = LayerSpec::new(LayerKind::Text, x, y, advance, line_step);
                spec.id = Some(format!("{id_prefix}{index}"));
                spec.name = Some(format!("{} glyph {index}", original.name));
                spec.text = Some(styled_text_spec(text, run, ch.to_string(), TextAlign::Left));
                spec.opacity = original.opacity;
                spec.blend = original.blend;
                spec.timing = original.timing.clone();
                if !group {
                    spec.effects = original.effects.clone();
                    spec.mask = original.mask.clone();
                }
                child_ids.push(format!("{id_prefix}{index}"));
                children.push(spec);
            }
            x += advance;
        }
    }
    if children.is_empty() {
        return Err(UdeError::InvalidDocument(
            "text_split produced no visible layers".to_string(),
        ));
    }
    let child_count = children.len();
    let document = session.require_doc_mut()?;
    for child in children {
        document.add_layer(child)?;
    }
    let output_group = if group {
        let group_id = format!("{id_prefix}-group");
        let group = document
            .group_layers(
                &child_ids,
                Some(group_id),
                Some(format!("{} group", original.name)),
            )?
            .clone();
        if let Some(index) = document
            .layers()
            .iter()
            .position(|layer| layer.id == layer_id)
        {
            document.delete_layer(&layer_id)?;
            document.reorder_layer(&group.id, index)?;
        } else {
            document.delete_layer(&layer_id)?;
        }
        Some(group)
    } else {
        document.delete_layer(&layer_id)?;
        None
    };
    Ok(text_result(json!({
        "ok": true,
        "group": output_group,
        "children": child_ids,
        "count": child_count,
        "layerCount": document.layers().len()
    })))
}

fn layer_mut_by_id<'a>(layers: &'a mut [Layer], id: &str) -> Option<&'a mut Layer> {
    for layer in layers {
        if layer.id == id {
            return Some(layer);
        }
        if let Some(found) = layer_mut_by_id(&mut layer.children, id) {
            return Some(found);
        }
    }
    None
}

fn text_path_polyline(layer: &Layer) -> Vec<(f32, f32)> {
    let Some(path) = &layer.path else {
        return Vec::new();
    };
    let to_doc = |p: [f32; 2]| (layer.x + p[0] * layer.w, layer.y + p[1] * layer.h);
    let mut points: Vec<(f32, f32)> = Vec::new();
    if path.curves.is_empty() {
        points.extend(path.points.iter().map(|p| to_doc(*p)));
    } else if let Some(start) = path.points.first() {
        let mut current = to_doc(*start);
        points.push(current);
        for curve in &path.curves {
            let c1 = to_doc([curve[0], curve[1]]);
            let c2 = to_doc([curve[2], curve[3]]);
            let end = to_doc([curve[4], curve[5]]);
            for step in 1..=24 {
                let t = step as f32 / 24.0;
                let inv = 1.0 - t;
                points.push((
                    inv * inv * inv * current.0
                        + 3.0 * inv * inv * t * c1.0
                        + 3.0 * inv * t * t * c2.0
                        + t * t * t * end.0,
                    inv * inv * inv * current.1
                        + 3.0 * inv * inv * t * c1.1
                        + 3.0 * inv * t * t * c2.1
                        + t * t * t * end.1,
                ));
            }
            current = end;
        }
    }
    if path.closed && points.len() > 2 {
        points.push(points[0]);
    }
    points
}

fn sample_polyline(points: &[(f32, f32)], distance: f32) -> Option<((f32, f32), f32)> {
    if points.len() < 2 {
        return None;
    }
    let mut remaining = distance.max(0.0);
    for pair in points.windows(2) {
        let dx = pair[1].0 - pair[0].0;
        let dy = pair[1].1 - pair[0].1;
        let length = (dx * dx + dy * dy).sqrt();
        if length <= 0.0001 {
            continue;
        }
        if remaining <= length {
            let t = remaining / length;
            return Some((
                (pair[0].0 + dx * t, pair[0].1 + dy * t),
                dy.atan2(dx).to_degrees(),
            ));
        }
        remaining -= length;
    }
    points.last().map(|point| {
        let previous = points[points.len() - 2];
        (
            *point,
            (point.1 - previous.1)
                .atan2(point.0 - previous.0)
                .to_degrees(),
        )
    })
}

fn tool_text_on_path(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "text_on_path")?;
    let path_id = string_arg(args, "path_id", "text_on_path")?;
    let document = session.require_doc()?;
    let original = document
        .layers()
        .iter()
        .find(|layer| layer.id == layer_id)
        .cloned()
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown text layer \"{layer_id}\"")))?;
    let path_layer = document
        .layers()
        .iter()
        .find(|layer| layer.id == path_id)
        .cloned()
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown path layer \"{path_id}\"")))?;
    if original.kind != LayerKind::Text {
        return Err(UdeError::InvalidDocument(
            "text_on_path needs a text layer".to_string(),
        ));
    }
    if path_layer.kind != LayerKind::Path {
        return Err(UdeError::InvalidDocument(
            "text_on_path needs a path layer".to_string(),
        ));
    }
    let path_points = text_path_polyline(&path_layer);
    if path_points.len() < 2 {
        return Err(UdeError::InvalidDocument(
            "text_on_path needs a non-empty path".to_string(),
        ));
    }
    let text = original
        .text
        .as_ref()
        .ok_or_else(|| UdeError::InvalidDocument("text layer has no text content".to_string()))?;
    let chars: Vec<char> = text.text.chars().filter(|ch| *ch != '\n').collect();
    if chars.is_empty() {
        return Err(UdeError::InvalidDocument(
            "text_on_path needs text content".to_string(),
        ));
    }
    let visible_text: String = chars.iter().collect();
    let advances: Vec<f32> = if let Some(fixed) = args.get("advance").and_then(Value::as_f64) {
        vec![fixed as f32; chars.len()]
    } else {
        let mut measured =
            ude_gpu::measure_text_advances(&text.font, text.size, text.weight, &visible_text);
        measured.resize(chars.len(), text.size * 0.6);
        measured
    };
    let total_advance: f32 = advances.iter().copied().filter(|w| w.is_finite()).sum();
    if total_advance <= 0.0 {
        return Err(UdeError::InvalidDocument(
            "text_on_path measured zero width".to_string(),
        ));
    }
    let unit_advance = total_advance / chars.len() as f32;
    let offset = args.get("offset").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let align = args.get("align").and_then(Value::as_str).unwrap_or("start");
    let group = args.get("group").and_then(Value::as_bool).unwrap_or(true);
    let id_prefix =
        optional_string(args, "id_prefix").unwrap_or_else(|| format!("{layer_id}-on-path"));
    let split_args = json!({
        "layer_id": layer_id,
        "mode": "chars",
        "advance": unit_advance,
        "group": group,
        "id_prefix": id_prefix,
    });
    let split = tool_text_split(session, &split_args)?;
    let split_text = split["content"][0]["text"]
        .as_str()
        .ok_or_else(|| UdeError::InvalidDocument("text_split returned no text".to_string()))?;
    let split: Value = serde_json::from_str(split_text)?;
    let children: Vec<String> = split["children"]
        .as_array()
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    let path_length: f32 = path_points
        .windows(2)
        .map(|pair| ((pair[1].0 - pair[0].0).powi(2) + (pair[1].1 - pair[0].1).powi(2)).sqrt())
        .sum();
    let visible_indices: Vec<usize> = chars
        .iter()
        .enumerate()
        .filter(|(_, ch)| !ch.is_whitespace())
        .map(|(index, _)| index)
        .collect();
    let text_length = total_advance;
    let mut start = match align {
        "center" => (path_length - text_length) * 0.5,
        "end" => path_length - text_length,
        _ => 0.0,
    };
    start += offset * path_length;
    let line_height = text.size * text.line_height;
    let document = session.require_doc_mut()?;
    for (index, child_id) in children.iter().enumerate() {
        let char_index = visible_indices.get(index).copied().unwrap_or(index);
        let width = advances.get(char_index).copied().unwrap_or(unit_advance);
        let before: f32 = advances.iter().take(char_index).copied().sum();
        let distance = start + before + width * 0.5;
        if let Some(((px, py), angle)) = sample_polyline(&path_points, distance) {
            if let Some(layer) = layer_mut_by_id(document.layers_mut(), child_id) {
                layer.x = px - width * 0.5;
                layer.y = py - line_height * 0.5;
                layer.w = width;
                layer.h = line_height;
                layer.transform.rotation = angle;
                layer.transform.anchor_x = 0.5;
                layer.transform.anchor_y = 0.5;
            }
        }
    }
    let group = document
        .layers()
        .iter()
        .find(|layer| layer.id == format!("{id_prefix}-group"))
        .cloned();
    Ok(text_result(json!({
        "ok": true,
        "group": group,
        "children": children,
        "count": children.len(),
        "pathLength": path_length,
        "layerCount": document.layers().len()
    })))
}

fn tool_text_reflow(session: &mut Session, args: &Value) -> Result<Value> {
    let group_id = string_arg(args, "group_id", "text_reflow")?;
    let advance = numeric_arg(args, "advance", "text_reflow")?;
    let document = session.require_doc_mut()?;
    let count = document.reflow_text_group(&group_id, advance)?;
    Ok(text_result(json!({
        "ok": true,
        "group": group_id,
        "count": count,
        "layerCount": document.layers().len()
    })))
}

fn tool_scene3d_layer_add(session: &mut Session, args: &Value) -> Result<Value> {
    let x = numeric_arg(args, "x", "scene3d_layer_add")?;
    let y = numeric_arg(args, "y", "scene3d_layer_add")?;
    let w = numeric_arg(args, "w", "scene3d_layer_add")?;
    let h = numeric_arg(args, "h", "scene3d_layer_add")?;
    if w <= 0.0 || h <= 0.0 {
        return Err(UdeError::InvalidDocument(
            "scene3d_layer_add size must be positive".to_string(),
        ));
    }
    let scene_value = args
        .get("scene")
        .ok_or_else(|| UdeError::InvalidDocument("scene3d_layer_add needs scene".to_string()))?;
    let scene: Scene3d = serde_json::from_value(scene_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid scene3d: {error}")))?;
    if scene.render.context == "video"
        && scene.render.mode != "raster"
        && scene.render.scope == "full"
        && !scene.render.allow_global_pathtrace
    {
        return Err(UdeError::InvalidDocument(
            "global ray tracing in a video needs allow_global_pathtrace=true; use scope=selected for per-part precision"
                .to_string(),
        ));
    }
    let mut spec = LayerSpec::new(LayerKind::Scene3d, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = args
        .get("name")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .or_else(|| Some("3D scene".to_string()));
    spec.scene3d = Some(scene.clone());
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    let document = session.require_doc_mut()?;
    let layer = document.add_layer(spec)?.clone();
    Ok(text_result(json!({
        "ok": true,
        "layer": layer,
        "layerCount": document.layers().len(),
        "native": true,
        "cameraKeyframes": scene.camera.keyframes.len(),
        "toolset": "design"
    })))
}

fn tool_material_preview(session: &mut Session, args: &Value) -> Result<Value> {
    let width = args.get("width").and_then(Value::as_u64).unwrap_or(720) as u32;
    let height = args.get("height").and_then(Value::as_u64).unwrap_or(720) as u32;
    if width == 0 || height == 0 || width > 2048 || height > 2048 {
        return Err(UdeError::InvalidDocument(
            "material_preview size must be in 1..=2048".to_string(),
        ));
    }
    let graph_value = args
        .get("graph")
        .ok_or_else(|| UdeError::InvalidDocument("material_preview needs graph".to_string()))?;
    let graph: MaterialGraph = serde_json::from_value(graph_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid material graph: {error}")))?;
    let workspace = session.workspace()?;
    let rgba = ude_service::MaterialService::preview(&graph, width, height, &workspace)?;
    let bytes = encode_image(ImageFormat::Png, width, height, &rgba, None)?;
    let path = session.resolve_workspace_path(
        args.get("path").and_then(Value::as_str),
        "cache/material-preview.png",
    )?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;
    let text = serde_json::to_string_pretty(&json!({
        "ok": true,
        "path": path.display().to_string(),
        "format": "png",
        "mimeType": "image/png",
        "bytes": bytes.len(),
        "width": width,
        "height": height,
        "nodes": graph.nodes.len()
    }))
    .unwrap_or_else(|_| "{}".to_string());
    Ok(json!({
        "content": [
            { "type": "text", "text": text },
            { "type": "image", "data": STANDARD.encode(&bytes), "mimeType": "image/png" }
        ],
        "isError": false
    }))
}

fn tool_material_layer_add(session: &mut Session, args: &Value) -> Result<Value> {
    let x = numeric_arg(args, "x", "material_layer_add")?;
    let y = numeric_arg(args, "y", "material_layer_add")?;
    let w = numeric_arg(args, "w", "material_layer_add")?;
    let h = numeric_arg(args, "h", "material_layer_add")?;
    if w <= 0.0 || h <= 0.0 || w > 2048.0 || h > 2048.0 {
        return Err(UdeError::InvalidDocument(
            "material_layer_add size must be in 1..=2048".to_string(),
        ));
    }
    let width = w.round() as u32;
    let height = h.round() as u32;
    let graph_value = args
        .get("graph")
        .ok_or_else(|| UdeError::InvalidDocument("material_layer_add needs graph".to_string()))?;
    let graph: MaterialGraph = serde_json::from_value(graph_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid material graph: {error}")))?;
    let id = args
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("material")
        .to_string();
    let safe_id: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let default_path = format!("cache/material-{safe_id}.png");
    let requested = args.get("path").and_then(Value::as_str);
    let relative = requested.unwrap_or(&default_path).to_string();
    let path = session.resolve_workspace_path(Some(&relative), &default_path)?;
    let rgba = ude_service::MaterialService::swatch(&graph, width, height, &session.workspace()?)?;
    let bytes = encode_image(ImageFormat::Png, width, height, &rgba, None)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;

    let mut spec = LayerSpec::new(LayerKind::Image, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = args
        .get("name")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .or_else(|| Some("Material layer".to_string()));
    spec.image = Some(ImageSpec {
        src: relative.replace('\\', "/"),
        fit: ImageFit::Stretch,
    });
    spec.material_graph = Some(graph);
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    let document = session.require_doc_mut()?;
    let layer = document.add_layer(spec)?.clone();
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "layer": layer,
        "layerCount": document.layers().len(),
        "bytes": bytes.len(),
        "baked": true
    })))
}

fn image_metrics(a: &[u8], b: &[u8]) -> Value {
    let length = a.len().min(b.len());
    if length == 0 {
        return json!({ "identical": false, "mae": null, "psnr": null });
    }
    let mut sum = 0.0f64;
    let mut squared = 0.0f64;
    let mut count = 0u64;
    for index in 0..length {
        if index % 4 == 3 {
            continue;
        }
        let delta = a[index] as f64 - b[index] as f64;
        sum += delta.abs();
        squared += delta * delta;
        count += 1;
    }
    let mae = sum / count.max(1) as f64;
    let mse = squared / count.max(1) as f64;
    let psnr = if mse <= 1e-9 {
        99.0
    } else {
        10.0 * (255.0f64 * 255.0 / mse).log10()
    };
    json!({
        "identical": mae == 0.0,
        "mae": mae,
        "rmse": mse.sqrt(),
        "psnr": psnr
    })
}

fn tool_material_compare(session: &mut Session, args: &Value) -> Result<Value> {
    let width = args.get("width").and_then(Value::as_u64).unwrap_or(640) as u32;
    let height = args.get("height").and_then(Value::as_u64).unwrap_or(360) as u32;
    if width == 0 || height == 0 || width > 2048 || height > 2048 {
        return Err(UdeError::InvalidDocument(
            "material_compare size must be in 1..=2048".to_string(),
        ));
    }
    let scene_value = args
        .get("scene")
        .ok_or_else(|| UdeError::InvalidDocument("material_compare needs scene".to_string()))?;
    let scene: Scene3d = serde_json::from_value(scene_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid scene3d: {error}")))?;
    let prefix = args
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("cache/material-compare");
    let workspace = session.workspace()?;

    let started = std::time::Instant::now();
    if session.renderer.is_none() {
        session.renderer = Some(RenderService::new()?);
    }
    let renderer = session
        .renderer
        .as_ref()
        .ok_or_else(|| UdeError::Gpu("renderer was not initialised".to_string()))?;
    drop(renderer);
    ensure_vulkan(session, width, height)?;
    let vulkan_bridge = session
        .vulkan
        .as_ref()
        .ok_or_else(|| UdeError::Gpu("Vulkan backend was not initialised".to_string()))?;
    let renderer = session
        .renderer
        .as_ref()
        .ok_or_else(|| UdeError::Gpu("renderer was not initialised".to_string()))?;
    let compared = ude_service::MaterialService::compare_all(
        &scene,
        width,
        height,
        renderer,
        vulkan_bridge,
        &workspace,
    )?;
    let cpu = compared.cpu;
    let native = compared.wgpu;
    let vulkan = compared.vulkan;

    let mut paths = Vec::new();
    for (name, rgba) in [("cpu", &cpu), ("wgpu", &native), ("vulkan", &vulkan)] {
        let path = session.resolve_workspace_path(
            Some(&format!("{prefix}-{name}.png")),
            "cache/material-compare.png",
        )?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = encode_image(ImageFormat::Png, width, height, rgba, None)?;
        std::fs::write(&path, &bytes)?;
        paths.push(
            json!({ "backend": name, "path": path.display().to_string(), "bytes": bytes.len() }),
        );
    }

    let cpu_wgpu = json!({
        "identical": compared.cpu_wgpu.0 == 0.0,
        "mae": compared.cpu_wgpu.0,
        "rmse": compared.cpu_wgpu.1,
        "psnr": compared.cpu_wgpu.2
    });
    let cpu_vulkan = json!({
        "identical": compared.cpu_vulkan.0 == 0.0,
        "mae": compared.cpu_vulkan.0,
        "rmse": compared.cpu_vulkan.1,
        "psnr": compared.cpu_vulkan.2
    });
    let wgpu_vulkan = json!({
        "identical": compared.wgpu_vulkan.0 == 0.0,
        "mae": compared.wgpu_vulkan.0,
        "rmse": compared.wgpu_vulkan.1,
        "psnr": compared.wgpu_vulkan.2
    });
    let text = serde_json::to_string_pretty(&json!({
        "ok": true,
        "width": width,
        "height": height,
        "elapsedMs": started.elapsed().as_secs_f64() * 1000.0,
        "images": paths,
        "diff": {
            "cpuVsWgpu": cpu_wgpu,
            "cpuVsVulkan": cpu_vulkan,
            "wgpuVsVulkan": wgpu_vulkan
        },
        "note": "CPU is the reference; wgpu/Vulkan differences include sampling, denoise and tonemap."
    })).unwrap_or_else(|_| "{}".to_string());
    Ok(text_result(
        serde_json::from_str(&text).unwrap_or_else(|_| json!({})),
    ))
}

fn tool_scene3d_add(session: &mut Session, args: &Value) -> Result<Value> {
    let x = numeric_arg(args, "x", "scene3d_add")?;
    let y = numeric_arg(args, "y", "scene3d_add")?;
    let w = numeric_arg(args, "w", "scene3d_add")?;
    let h = numeric_arg(args, "h", "scene3d_add")?;
    if w <= 0.0 || h <= 0.0 || w > 4096.0 || h > 4096.0 {
        return Err(UdeError::InvalidDocument(
            "scene3d_add size must be in 1..=4096".to_string(),
        ));
    }
    let width = w.round() as u32;
    let height = h.round() as u32;
    let scene_value = args
        .get("scene")
        .ok_or_else(|| UdeError::InvalidDocument("scene3d_add needs scene".to_string()))?;
    let scene: Scene3d = serde_json::from_value(scene_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid scene3d: {error}")))?;
    if scene.render.context == "video" {
        return Err(UdeError::InvalidDocument(
            "scene3d_add is a static snapshot; use context=still".to_string(),
        ));
    }
    if scene.render.scope == "selected" && scene.render.selected_objects.is_empty() {
        return Err(UdeError::InvalidDocument(
            "scene3d scope=selected needs selected_objects".to_string(),
        ));
    }
    let (rgba, stats) = ude_service::SceneService::preview_with_port(
        &ude_scene3d::CpuScenePort,
        &scene,
        width,
        height,
    )
    .map_err(ude_core::UdeError::Unsupported)?;
    let bytes = encode_image(ImageFormat::Png, width, height, &rgba, None)?;
    let id = args
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("scene3d")
        .to_string();
    let safe_id: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let default_path = format!("cache/scene3d-{safe_id}.png");
    let requested = args.get("path").and_then(Value::as_str);
    let relative = requested.unwrap_or(&default_path).to_string();
    let path = session.resolve_workspace_path(Some(&relative), &default_path)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;

    let mut spec = LayerSpec::new(LayerKind::Image, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = args
        .get("name")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .or_else(|| Some("3D snapshot".to_string()));
    spec.image = Some(ImageSpec {
        src: relative.replace('\\', "/"),
        fit: ImageFit::Stretch,
    });
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    let document = session.require_doc_mut()?;
    let layer = document.add_layer(spec)?.clone();
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "layer": layer,
        "layerCount": document.layers().len(),
        "snapshot": true,
        "mode": scene.render.mode,
        "stats": stats,
        "toolset": "design"
    })))
}

fn tool_scene3d_preview(session: &mut Session, args: &Value) -> Result<Value> {
    let width = args.get("width").and_then(Value::as_u64).unwrap_or(960) as u32;
    let height = args.get("height").and_then(Value::as_u64).unwrap_or(540) as u32;
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(UdeError::InvalidDocument(
            "scene3d_preview size must be in 1..=4096".to_string(),
        ));
    }
    let scene_value = args
        .get("scene")
        .ok_or_else(|| UdeError::InvalidDocument("scene3d_preview needs scene".to_string()))?;
    let scene: Scene3d = serde_json::from_value(scene_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid scene3d: {error}")))?;
    if scene.render.scope == "selected" {
        if scene.render.selected_objects.is_empty() {
            return Err(UdeError::InvalidDocument(
                "scene3d scope=selected needs selected_objects".to_string(),
            ));
        }
        if scene
            .render
            .selected_objects
            .iter()
            .any(|index| *index >= scene.objects.len())
        {
            return Err(UdeError::InvalidDocument(
                "scene3d selected_objects contains an out-of-range index".to_string(),
            ));
        }
    }
    if scene.render.context == "video"
        && scene.render.mode != "raster"
        && scene.render.scope == "full"
        && !scene.render.allow_global_pathtrace
    {
        return Err(UdeError::InvalidDocument(
            "global ray tracing in a video needs allow_global_pathtrace=true; use scope=selected for per-part precision"
                .to_string(),
        ));
    }
    let path_traced = scene.render.mode == "pathtrace" || scene.render.mode == "gi";
    if path_traced && width as u64 * height as u64 > 2_200_000 {
        return Err(UdeError::InvalidDocument(
            "path-traced scene3d preview is capped at 1080p; use raytrace/raster for larger stills"
                .to_string(),
        ));
    }
    let (rgba, stats) = ude_service::SceneService::preview(&scene, width, height);
    let bytes = encode_image(ImageFormat::Png, width, height, &rgba, None)?;
    let path = session.resolve_workspace_path(
        args.get("path").and_then(Value::as_str),
        "cache/scene3d.png",
    )?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;
    let text = serde_json::to_string_pretty(&json!({
        "ok": true,
        "path": path.display().to_string(),
        "format": "png",
        "mimeType": "image/png",
        "bytes": bytes.len(),
        "width": width,
        "height": height,
        "objects": scene.objects.len(),
        "mode": scene.render.mode.clone(),
        "backend": "cpu",
        "samples": scene.render.effective_samples(),
        "bounces": scene.render.effective_bounces(),
        "context": scene.render.context.clone(),
        "quality": scene.render.quality.clone(),
        "scope": scene.render.scope.clone(),
        "selectedObjects": scene.render.selected_objects,
        "estimatedPrimaryRays": stats.primary_rays,
        "stats": stats,
        "toolset": "scene3d"
    }))
    .unwrap_or_else(|_| "{}".to_string());
    Ok(json!({
        "content": [
            { "type": "text", "text": text },
            { "type": "image", "data": STANDARD.encode(&bytes), "mimeType": "image/png" }
        ],
        "isError": false
    }))
}

fn ensure_vulkan(session: &mut Session, width: u32, height: u32) -> Result<()> {
    let workspace = session.workspace()?;
    let resize = session
        .vulkan
        .as_ref()
        .map(|backend| backend.width != width || backend.height != height)
        .unwrap_or(true);
    if resize {
        session.vulkan = None;
        session.vulkan = Some(ude_service::vulkan_bridge::VulkanBridge::load(
            width, height, &workspace,
        )?);
    }
    Ok(())
}

fn vulkan_render(
    session: &mut Session,
    scene: &Scene3d,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    let workspace = session.workspace()?;
    let resize = session
        .vulkan
        .as_ref()
        .map(|backend| backend.width != width || backend.height != height)
        .unwrap_or(true);
    if resize {
        session.vulkan = None;
        session.vulkan = Some(ude_service::vulkan_bridge::VulkanBridge::load(
            width, height, &workspace,
        )?);
    }
    let backend = session
        .vulkan
        .as_ref()
        .ok_or_else(|| UdeError::Gpu("Vulkan backend was not initialised".to_string()))?;
    use ude_scene3d::{ScenePort, SceneRequest};
    backend
        .render_scene(&SceneRequest { scene, width, height, frame: 0 })
        .map_err(UdeError::Unsupported)
}

fn tool_scene3d_vulkan_add(session: &mut Session, args: &Value) -> Result<Value> {
    let x = numeric_arg(args, "x", "scene3d_vulkan_add")?;
    let y = numeric_arg(args, "y", "scene3d_vulkan_add")?;
    let w = numeric_arg(args, "w", "scene3d_vulkan_add")?;
    let h = numeric_arg(args, "h", "scene3d_vulkan_add")?;
    if w <= 0.0 || h <= 0.0 || w > 4096.0 || h > 4096.0 {
        return Err(UdeError::InvalidDocument(
            "scene3d_vulkan_add size must be in 1..=4096".to_string(),
        ));
    }
    let width = w.round() as u32;
    let height = h.round() as u32;
    let scene_value = args
        .get("scene")
        .ok_or_else(|| UdeError::InvalidDocument("scene3d_vulkan_add needs scene".to_string()))?;
    let scene: Scene3d = serde_json::from_value(scene_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid scene3d: {error}")))?;
    if scene.render.context == "video" {
        return Err(UdeError::InvalidDocument(
            "scene3d_vulkan_add is a static snapshot; use context=still".to_string(),
        ));
    }
    let frame = args.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
    let scene = scene.at_frame(frame);
    let started = std::time::Instant::now();
    let (rgba, backend) = (vulkan_render(session, &scene, width, height)?, "vulkan");
    let bytes = encode_image(ImageFormat::Png, width, height, &rgba, None)?;
    let id = args
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("scene3d-vulkan")
        .to_string();
    let safe_id: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let default_path = format!("cache/scene3d-vulkan-{safe_id}.png");
    let requested = args.get("path").and_then(Value::as_str);
    let relative = requested.unwrap_or(&default_path).to_string();
    let path = session.resolve_workspace_path(Some(&relative), &default_path)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;

    let mut spec = LayerSpec::new(LayerKind::Image, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = args
        .get("name")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .or_else(|| Some("Vulkan 3D snapshot".to_string()));
    spec.image = Some(ImageSpec {
        src: relative.replace('\\', "/"),
        fit: ImageFit::Stretch,
    });
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    let document = session.require_doc_mut()?;
    let layer = document.add_layer(spec)?.clone();
    Ok(text_result(json!({
        "ok": true,
        "backend": backend,
        "path": path.display().to_string(),
        "layer": layer,
        "layerCount": document.layers().len(),
        "snapshot": true,
        "frame": frame,
        "elapsedMs": started.elapsed().as_secs_f64() * 1000.0,
        "toolset": "design"
    })))
}

fn tool_scene3d_vulkan_preview(session: &mut Session, args: &Value) -> Result<Value> {
    let width = args.get("width").and_then(Value::as_u64).unwrap_or(960) as u32;
    let height = args.get("height").and_then(Value::as_u64).unwrap_or(540) as u32;
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(UdeError::InvalidDocument(
            "scene3d_vulkan_preview size must be in 1..=4096".to_string(),
        ));
    }
    let scene_value = args.get("scene").ok_or_else(|| {
        UdeError::InvalidDocument("scene3d_vulkan_preview needs scene".to_string())
    })?;
    let scene: Scene3d = serde_json::from_value(scene_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid scene3d: {error}")))?;
    let frame = args.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
    let scene = scene.at_frame(frame);
    let started = std::time::Instant::now();
    let workspace = session.workspace()?;
    let resize = session
        .vulkan
        .as_ref()
        .map(|backend| backend.width != width || backend.height != height)
        .unwrap_or(true);
    if resize {
        session.vulkan = None;
        session.vulkan = Some(ude_service::vulkan_bridge::VulkanBridge::load(
            width, height, &workspace,
        )?);
    }
    let (rgba, backend) = (
        session
            .vulkan
            .as_ref()
            .ok_or_else(|| UdeError::Gpu("Vulkan backend was not initialised".to_string()))?
            .render(&scene)?,
        "vulkan",
    );
    let bytes = encode_image(ImageFormat::Png, width, height, &rgba, None)?;
    let path = session.resolve_workspace_path(
        args.get("path").and_then(Value::as_str),
        "cache/scene3d-vulkan.png",
    )?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;
    let text = serde_json::to_string_pretty(&json!({
        "ok": true,
        "backend": backend,
        "path": path.display().to_string(),
        "format": "png",
        "mimeType": "image/png",
        "bytes": bytes.len(),
        "width": width,
        "height": height,
        "objects": scene.objects.len(),
        "frame": frame,
        "elapsedMs": started.elapsed().as_secs_f64() * 1000.0,
        "context": "persistent for this project session"
    }))
    .unwrap_or_else(|_| "{}".to_string());
    Ok(json!({
        "content": [
            { "type": "text", "text": text },
            { "type": "image", "data": STANDARD.encode(&bytes), "mimeType": "image/png" }
        ],
        "isError": false
    }))
}

fn tool_effect_add(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_add")?;
    let effect: LayerEffect = serde_json::from_value(args.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid effect: {error}")))?;
    let scope = scope_arg(args)?;
    let document = session.require_doc_mut()?;
    let layer = document
        .add_effect(
            &layer_id,
            EffectEntry::Scoped {
                id: None,
                effect,
                scope,
            },
        )?
        .clone();
    Ok(text_result(json!({
        "ok": true,
        "layer": layer,
        "effectCount": layer.effects.len()
    })))
}

fn tool_filter_add(session: &mut Session, args: &Value) -> Result<Value> {
    let filter: CanvasFilter = serde_json::from_value(args.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid filter: {error}")))?;
    let scope = scope_arg(args)?;
    let document = session.require_doc_mut()?;
    document.add_filter(FilterEntry::Scoped {
        id: None,
        filter,
        scope,
    })?;
    Ok(text_result(json!({
        "ok": true,
        "filterCount": document.filters().len(),
        "filters": document.filters()
    })))
}

fn scope_arg(args: &Value) -> Result<Option<MaskSpec>> {
    match args.get("scope") {
        None | Some(Value::Null) => Ok(None),
        Some(value) => serde_json::from_value(value.clone())
            .map(Some)
            .map_err(|error| UdeError::InvalidDocument(format!("invalid scope: {error}"))),
    }
}

fn merge_object(base: &mut Value, patch: &Value) -> Result<()> {
    let (Some(base), Some(patch)) = (base.as_object_mut(), patch.as_object()) else {
        return Err(UdeError::InvalidDocument(
            "patch must be a JSON object".to_string(),
        ));
    };
    for (key, value) in patch {
        base.insert(key.clone(), value.clone());
    }
    Ok(())
}

fn tool_mask_set(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "mask_set")?;
    let mask = match args.get("mask") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            serde_json::from_value(value.clone())
                .map_err(|error| UdeError::InvalidDocument(format!("invalid mask: {error}")))?,
        ),
    };
    let frame = args
        .get("frame")
        .and_then(Value::as_u64)
        .map(|value| value as u32);
    let document = session.require_doc_mut()?;
    let layer = if let Some(frame) = frame {
        let mask = mask.ok_or_else(|| {
            UdeError::InvalidDocument("mask_set with frame needs a mask".to_string())
        })?;
        document.set_mask_keyframe(&layer_id, frame, mask)?.clone()
    } else {
        document.set_mask(&layer_id, mask)?.clone()
    };
    Ok(text_result(json!({
        "ok": true,
        "layer": layer
    })))
}

fn tool_transform_set(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "transform_set")?;
    let transform = Transform {
        scale_x: args.get("scale_x").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        scale_y: args.get("scale_y").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        rotation: args.get("rotation").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        skew_x: args.get("skew_x").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        skew_y: args.get("skew_y").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        perspective_x: args
            .get("perspective_x")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32,
        perspective_y: args
            .get("perspective_y")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32,
        anchor_x: args.get("anchor_x").and_then(Value::as_f64).unwrap_or(0.5) as f32,
        anchor_y: args.get("anchor_y").and_then(Value::as_f64).unwrap_or(0.5) as f32,
    };
    let document = session.require_doc_mut()?;
    let layer = document.set_transform(&layer_id, transform)?.clone();
    Ok(text_result(json!({
        "ok": true,
        "layer": layer
    })))
}

fn tool_layer_update(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "layer_update")?;
    let document = session.require_doc_mut()?;
    let index = document
        .layers()
        .iter()
        .position(|layer| layer.id == layer_id)
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
    let old = document.layers()[index].clone();
    let mut next = old.clone();

    if let Some(font) = args.get("font").and_then(Value::as_str) {
        if !ude_gpu::has_font_family(font) {
            return Err(UdeError::InvalidDocument(format!(
                "font \"{font}\" is not installed on this machine; query design://fonts"
            )));
        }
    }
    if let Some(name) = args.get("name").and_then(Value::as_str) {
        if name.trim().is_empty() {
            return Err(UdeError::InvalidDocument("layer name is empty".to_string()));
        }
        next.name = name.to_string();
    }
    if let Some(visible) = args.get("visible").and_then(Value::as_bool) {
        next.visible = visible;
    }
    if let Some(opacity) = args.get("opacity").and_then(Value::as_f64) {
        next.opacity = opacity as f32;
    }
    if let Some(blend) = args.get("blend") {
        next.blend = serde_json::from_value(blend.clone())
            .map_err(|_| UdeError::InvalidDocument("unknown blend mode".to_string()))?;
    }
    for key in ["x", "y", "w", "h"] {
        if let Some(value) = args.get(key).and_then(Value::as_f64) {
            match key {
                "x" => next.x = value as f32,
                "y" => next.y = value as f32,
                "w" => next.w = value as f32,
                "h" => next.h = value as f32,
                _ => unreachable!(),
            }
        }
    }
    if let Some(radius) = args.get("corner_radius").and_then(Value::as_f64) {
        next.corner_radius = radius as f32;
    }
    if let Some(fill) = args.get("fill").and_then(Value::as_str) {
        next.fill = Some(fill.to_string());
    }
    if let Some(transform) = args.get("transform") {
        next.transform = serde_json::from_value(transform.clone())
            .map_err(|error| UdeError::InvalidDocument(format!("invalid transform: {error}")))?;
    }
    if let Some(mask) = args.get("mask") {
        next.mask = if mask.is_null() {
            None
        } else {
            Some(
                serde_json::from_value(mask.clone())
                    .map_err(|error| UdeError::InvalidDocument(format!("invalid mask: {error}")))?,
            )
        };
    }

    if let Some(particle) = args.get("particle") {
        let spec = next.particle.as_mut().ok_or_else(|| {
            UdeError::InvalidDocument("particle fields require a particle layer".to_string())
        })?;
        let mut value = serde_json::to_value(&*spec)?;
        merge_object(&mut value, particle)?;
        *spec = serde_json::from_value(value)
            .map_err(|error| UdeError::InvalidDocument(format!("invalid particle: {error}")))?;
    }
    if let Some(path) = args.get("path") {
        let spec = next.path.as_mut().ok_or_else(|| {
            UdeError::InvalidDocument("path fields require a path layer".to_string())
        })?;
        let mut value = serde_json::to_value(&*spec)?;
        merge_object(&mut value, path)?;
        *spec = serde_json::from_value(value)
            .map_err(|error| UdeError::InvalidDocument(format!("invalid path: {error}")))?;
    }
    if let Some(progress) = args.get("path_progress").and_then(Value::as_f64) {
        let spec = next.path.as_mut().ok_or_else(|| {
            UdeError::InvalidDocument("path_progress requires a path layer".to_string())
        })?;
        spec.progress = progress as f32;
    }

    let text_keys = [
        "text",
        "size",
        "font",
        "weight",
        "color",
        "italic",
        "vertical",
        "align",
        "line_height",
        "runs",
    ];
    if text_keys.iter().any(|key| args.get(*key).is_some()) {
        let spec = next.text.as_mut().ok_or_else(|| {
            UdeError::InvalidDocument("text fields require a text layer".to_string())
        })?;
        let mut value = serde_json::to_value(&*spec)?;
        let mut patch = serde_json::Map::new();
        for key in text_keys {
            if let Some(item) = args.get(key) {
                patch.insert(key.to_string(), item.clone());
            }
        }
        merge_object(&mut value, &Value::Object(patch))?;
        *spec = serde_json::from_value(value)
            .map_err(|error| UdeError::InvalidDocument(format!("invalid text: {error}")))?;
    }

    if args.get("src").is_some()
        || args.get("fit").is_some()
        || args.get("video_start_frame").is_some()
        || args.get("video_fps").is_some()
    {
        if let Some(spec) = next.image.as_mut() {
            let mut value = serde_json::to_value(&*spec)?;
            let mut patch = serde_json::Map::new();
            for key in ["src", "fit"] {
                if let Some(item) = args.get(key) {
                    patch.insert(key.to_string(), item.clone());
                }
            }
            merge_object(&mut value, &Value::Object(patch))?;
            *spec = serde_json::from_value(value)
                .map_err(|error| UdeError::InvalidDocument(format!("invalid image: {error}")))?;
        } else if let Some(spec) = next.video.as_mut() {
            let mut value = serde_json::to_value(&*spec)?;
            let mut patch = serde_json::Map::new();
            for key in ["src", "fit"] {
                if let Some(item) = args.get(key) {
                    patch.insert(key.to_string(), item.clone());
                }
            }
            if let Some(item) = args.get("video_start_frame") {
                patch.insert("start_frame".to_string(), item.clone());
            }
            if let Some(item) = args.get("video_fps") {
                patch.insert("fps".to_string(), item.clone());
            }
            merge_object(&mut value, &Value::Object(patch))?;
            *spec = serde_json::from_value(value)
                .map_err(|error| UdeError::InvalidDocument(format!("invalid video: {error}")))?;
        } else {
            return Err(UdeError::InvalidDocument(
                "src/fit require an image or video layer".to_string(),
            ));
        }
    }

    document.layers_mut()[index] = next;
    if let Err(error) = document.validate() {
        document.layers_mut()[index] = old;
        return Err(error);
    }
    let layer = document.layers()[index].clone();
    Ok(text_result(json!({ "ok": true, "layer": layer })))
}

fn tool_layer_delete(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "layer_delete")?;
    let document = session.require_doc_mut()?;
    let removed = document.delete_layer(&layer_id)?;
    Ok(text_result(json!({
        "ok": true,
        "deleted": removed.id,
        "layerCount": document.layers().len()
    })))
}

fn tool_layer_reorder(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "layer_reorder")?;
    let index =
        args.get("index").and_then(Value::as_u64).ok_or_else(|| {
            UdeError::InvalidDocument("layer_reorder needs integer index".to_string())
        })? as usize;
    let document = session.require_doc_mut()?;
    document.reorder_layer(&layer_id, index)?;
    Ok(text_result(json!({
        "ok": true,
        "layerIds": document.layers().iter().map(|layer| &layer.id).collect::<Vec<_>>()
    })))
}

fn tool_layer_duplicate(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "layer_duplicate")?;
    let new_id = optional_string(args, "new_id");
    let document = session.require_doc_mut()?;
    let layer = document.duplicate_layer(&layer_id, new_id)?.clone();
    Ok(text_result(json!({ "ok": true, "layer": layer })))
}

fn tool_group_add(session: &mut Session, args: &Value) -> Result<Value> {
    let ids: Vec<String> = args
        .get("layer_ids")
        .and_then(Value::as_array)
        .ok_or_else(|| UdeError::InvalidDocument("group_add needs layer_ids".to_string()))?
        .iter()
        .filter_map(Value::as_str)
        .map(ToString::to_string)
        .collect();
    let id = optional_string(args, "id");
    let name = optional_string(args, "name");
    let document = session.require_doc_mut()?;
    let group = document.group_layers(&ids, id, name)?.clone();
    Ok(text_result(json!({ "ok": true, "group": group })))
}

fn tool_group_ungroup(session: &mut Session, args: &Value) -> Result<Value> {
    let group_id = string_arg(args, "group_id", "group_ungroup")?;
    let document = session.require_doc_mut()?;
    let moved = document.ungroup(&group_id)?;
    Ok(text_result(json!({
        "ok": true,
        "moved": moved,
        "layerIds": document.layers().iter().map(|layer| &layer.id).collect::<Vec<_>>()
    })))
}

fn tool_precomp_add(session: &mut Session, args: &Value) -> Result<Value> {
    let group_id = string_arg(args, "group_id", "precomp_add")?;
    let document = session.require_doc_mut()?;
    let layer = document.precomp_from_group(&group_id)?.clone();
    Ok(text_result(json!({
        "ok": true,
        "layer": layer,
        "precompId": layer.precomp_id,
        "precompCount": document.precomps.len()
    })))
}

fn tool_precomp_list(session: &Session) -> Result<Value> {
    let document = session.require_doc()?;
    let precomps: Vec<Value> = document
        .precomps
        .iter()
        .map(|(id, composition)| {
            json!({
                "id": id,
                "name": composition.name,
                "canvas": composition.canvas,
                "duration": composition.duration,
                "layerCount": composition.layers.len()
            })
        })
        .collect();
    Ok(text_result(json!({ "ok": true, "precomps": precomps })))
}

fn tool_precomp_ungroup(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "precomp_ungroup")?;
    let document = session.require_doc_mut()?;
    let moved = document.group_from_precomp(&layer_id)?;
    Ok(text_result(json!({
        "ok": true,
        "groupLayerId": layer_id,
        "moved": moved
    })))
}

fn tool_effect_update(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_update")?;
    let effect_id = string_arg(args, "effect_id", "effect_update")?;
    let patch = args.get("patch").cloned().unwrap_or_else(|| json!({}));
    let scope_update = if args.get("scope").is_some() {
        Some(scope_arg(args)?)
    } else {
        None
    };
    let document = session.require_doc_mut()?;
    let layer = document
        .layers_mut()
        .iter_mut()
        .find(|layer| layer.id == layer_id)
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
    let entry = layer
        .effects
        .iter_mut()
        .find(|entry| entry.id() == Some(effect_id.as_str()))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown effect id \"{effect_id}\"")))?;
    let mut value = serde_json::to_value(entry.effect())?;
    if let Some(next_type) = patch.get("type")
        && value.get("type") != Some(next_type)
    {
        return Err(UdeError::Unsupported(
            "effect_update cannot change effect type; add a new effect instead".to_string(),
        ));
    }
    merge_object(&mut value, &patch)?;
    let next: LayerEffect = serde_json::from_value(value)
        .map_err(|error| UdeError::InvalidDocument(format!("invalid effect: {error}")))?;
    next.validate()?;
    entry.set_effect(next);
    if let Some(scope) = scope_update {
        entry.set_scope(scope);
    }
    Ok(text_result(json!({
        "ok": true,
        "effect": entry,
        "effectCount": layer.effects.len()
    })))
}

fn tool_effect_remove(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_remove")?;
    let effect_id = string_arg(args, "effect_id", "effect_remove")?;
    let document = session.require_doc_mut()?;
    let layer = document
        .layers_mut()
        .iter_mut()
        .find(|layer| layer.id == layer_id)
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
    let index = layer
        .effects
        .iter()
        .position(|entry| entry.id() == Some(effect_id.as_str()))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown effect id \"{effect_id}\"")))?;
    layer.effects.remove(index);
    Ok(text_result(json!({
        "ok": true,
        "layerId": layer_id,
        "effectCount": layer.effects.len()
    })))
}

fn tool_effect_reorder(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "effect_reorder")?;
    let effect_id = string_arg(args, "effect_id", "effect_reorder")?;
    let index = args.get("index").and_then(Value::as_u64).ok_or_else(|| {
        UdeError::InvalidDocument("effect_reorder needs integer index".to_string())
    })? as usize;
    let document = session.require_doc_mut()?;
    let layer = document
        .layers_mut()
        .iter_mut()
        .find(|layer| layer.id == layer_id)
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
    let current = layer
        .effects
        .iter()
        .position(|entry| entry.id() == Some(effect_id.as_str()))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown effect id \"{effect_id}\"")))?;
    let target = index.min(layer.effects.len().saturating_sub(1));
    let entry = layer.effects.remove(current);
    layer.effects.insert(target, entry);
    Ok(text_result(json!({
        "ok": true,
        "layerId": layer_id,
        "effectIds": layer.effects.iter().filter_map(|entry| entry.id()).collect::<Vec<_>>()
    })))
}

fn tool_filter_update(session: &mut Session, args: &Value) -> Result<Value> {
    let filter_id = string_arg(args, "filter_id", "filter_update")?;
    let patch = args.get("patch").cloned().unwrap_or_else(|| json!({}));
    let scope_update = if args.get("scope").is_some() {
        Some(scope_arg(args)?)
    } else {
        None
    };
    let document = session.require_doc_mut()?;
    let entry = document
        .filters_mut()
        .iter_mut()
        .find(|entry| entry.id() == Some(filter_id.as_str()))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown filter id \"{filter_id}\"")))?;
    let mut value = serde_json::to_value(entry.filter())?;
    if let Some(next_type) = patch.get("type")
        && value.get("type") != Some(next_type)
    {
        return Err(UdeError::Unsupported(
            "filter_update cannot change filter type; add a new filter instead".to_string(),
        ));
    }
    merge_object(&mut value, &patch)?;
    let next: CanvasFilter = serde_json::from_value(value)
        .map_err(|error| UdeError::InvalidDocument(format!("invalid filter: {error}")))?;
    next.validate()?;
    entry.set_filter(next);
    if let Some(scope) = scope_update {
        entry.set_scope(scope);
    }
    Ok(text_result(json!({ "ok": true, "filter": entry })))
}

fn tool_filter_remove(session: &mut Session, args: &Value) -> Result<Value> {
    let filter_id = string_arg(args, "filter_id", "filter_remove")?;
    let document = session.require_doc_mut()?;
    let index = document
        .filters()
        .iter()
        .position(|entry| entry.id() == Some(filter_id.as_str()))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown filter id \"{filter_id}\"")))?;
    document.filters_mut().remove(index);
    Ok(text_result(json!({
        "ok": true,
        "filterCount": document.filters().len()
    })))
}

fn tool_filter_reorder(session: &mut Session, args: &Value) -> Result<Value> {
    let filter_id = string_arg(args, "filter_id", "filter_reorder")?;
    let index = args.get("index").and_then(Value::as_u64).ok_or_else(|| {
        UdeError::InvalidDocument("filter_reorder needs integer index".to_string())
    })? as usize;
    let document = session.require_doc_mut()?;
    let current = document
        .filters()
        .iter()
        .position(|entry| entry.id() == Some(filter_id.as_str()))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown filter id \"{filter_id}\"")))?;
    let target = index.min(document.filters().len().saturating_sub(1));
    let entry = document.filters_mut().remove(current);
    document.filters_mut().insert(target, entry);
    Ok(text_result(json!({
        "ok": true,
        "filterIds": document.filters().iter().filter_map(|entry| entry.id()).collect::<Vec<_>>()
    })))
}
fn tool_timeline_set_duration(session: &mut Session, args: &Value) -> Result<Value> {
    let frames = args.get("frames").and_then(Value::as_u64).ok_or_else(|| {
        UdeError::InvalidDocument("timeline_set_duration needs frames".to_string())
    })? as u32;
    let fps = optional_string(args, "fps");
    let document = session.require_doc_mut()?;
    document.set_duration(frames, fps)?;
    Ok(text_result(json!({
        "ok": true,
        "frames": document.composition.duration.frames,
        "fps": document.composition.duration.fps
    })))
}

fn tool_keyframe_set(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = optional_string(args, "layer_id");
    let property = string_arg(args, "property", "keyframe_set")?;
    let frame = args
        .get("frame")
        .and_then(Value::as_u64)
        .ok_or_else(|| UdeError::InvalidDocument("keyframe_set needs frame".to_string()))?
        as u32;
    let value = args
        .get("value")
        .and_then(Value::as_f64)
        .ok_or_else(|| UdeError::InvalidDocument("keyframe_set needs value".to_string()))?
        as f32;
    let easing = match args.get("easing") {
        None => Easing::Linear,
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|error| UdeError::InvalidDocument(format!("invalid easing: {error}")))?,
    };
    let document = session.require_doc_mut()?;
    let keyframe = Keyframe {
        frame,
        value,
        easing,
    };
    if let Some(layer_id) = &layer_id {
        document.set_keyframe(layer_id, &property, keyframe)?;
    } else if property.starts_with("filters.") {
        document.set_filter_keyframe(&property, keyframe)?;
    } else {
        return Err(UdeError::InvalidDocument(
            "keyframe_set needs layer_id for layer properties".to_string(),
        ));
    }
    Ok(text_result(json!({
        "ok": true,
        "layerId": layer_id,
        "property": property,
        "frame": frame
    })))
}

fn tool_keyframe_remove(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = optional_string(args, "layer_id");
    let property = string_arg(args, "property", "keyframe_remove")?;
    let frame = args
        .get("frame")
        .and_then(Value::as_u64)
        .ok_or_else(|| UdeError::InvalidDocument("keyframe_remove needs frame".to_string()))?
        as u32;
    let document = session.require_doc_mut()?;
    if let Some(layer_id) = &layer_id {
        document.remove_keyframe(layer_id, &property, frame)?;
    } else if property.starts_with("filters.") {
        document.remove_filter_keyframe(&property, frame)?;
    } else {
        return Err(UdeError::InvalidDocument(
            "keyframe_remove needs layer_id for layer properties".to_string(),
        ));
    }
    Ok(text_result(json!({ "ok": true })))
}

fn tool_keyframe_list(session: &Session, args: &Value) -> Result<Value> {
    let document = session.require_doc()?;
    let layer_id = args.get("layer_id").and_then(Value::as_str);
    let keyframes: Vec<Value> = document
        .layers()
        .iter()
        .filter(|layer| layer_id.is_none_or(|id| layer.id == id))
        .map(|layer| {
            json!({
                "layerId": layer.id,
                "keyframes": layer.keyframes
            })
        })
        .collect();
    Ok(text_result(json!({
        "ok": true,
        "frames": document.composition.duration.frames,
        "fps": document.composition.duration.fps,
        "tracks": keyframes,
        "filterTracks": document.composition.filter_keyframes
    })))
}

fn tool_layer_timing_set(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "layer_timing_set")?;
    let start_frame = args.get("start_frame").and_then(Value::as_u64).unwrap_or(0) as u32;
    let end_frame = args
        .get("end_frame")
        .and_then(Value::as_u64)
        .map(|v| v as u32);
    let document = session.require_doc_mut()?;
    let layer = document
        .set_layer_timing(
            &layer_id,
            LayerTiming {
                start_frame,
                end_frame,
            },
        )?
        .clone();
    Ok(text_result(json!({ "ok": true, "layer": layer })))
}

fn tool_audio_set(session: &mut Session, args: &Value) -> Result<Value> {
    let src = string_arg(args, "src", "audio_set")?;
    let offset_frames = args
        .get("offset_frames")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let volume = args.get("volume").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let document = session.require_doc_mut()?;
    document.set_audio(Some(AudioTrack {
        id: String::new(),
        src,
        offset_frames,
        volume,
        envelope: Vec::new(),
    }))?;
    Ok(text_result(
        json!({ "ok": true, "audioTracks": document.composition.audio_tracks }),
    ))
}

fn tool_audio_clear(session: &mut Session) -> Result<Value> {
    session.require_doc_mut()?.set_audio(None)?;
    Ok(text_result(json!({ "ok": true, "audioTracks": [] })))
}

fn tool_audio_add(session: &mut Session, args: &Value) -> Result<Value> {
    let src = string_arg(args, "src", "audio_add")?;
    let offset_frames = args
        .get("offset_frames")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let volume = args.get("volume").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let id = optional_string(args, "id").unwrap_or_default();
    let document = session.require_doc_mut()?;
    document.add_audio_track(AudioTrack {
        id,
        src,
        offset_frames,
        volume,
        envelope: Vec::new(),
    })?;
    Ok(text_result(
        json!({ "ok": true, "audioTracks": document.composition.audio_tracks }),
    ))
}

fn tool_audio_update(session: &mut Session, args: &Value) -> Result<Value> {
    let id = string_arg(args, "id", "audio_update")?;
    let src = optional_string(args, "src");
    let offset_frames = args.get("offset_frames").and_then(Value::as_i64);
    let volume = args.get("volume").and_then(Value::as_f64).map(|v| v as f32);
    let document = session.require_doc_mut()?;
    document.update_audio_track(&id, src, offset_frames, volume)?;
    Ok(text_result(
        json!({ "ok": true, "audioTracks": document.composition.audio_tracks }),
    ))
}

fn tool_audio_remove(session: &mut Session, args: &Value) -> Result<Value> {
    let id = string_arg(args, "id", "audio_remove")?;
    let document = session.require_doc_mut()?;
    document.remove_audio_track(&id)?;
    Ok(text_result(
        json!({ "ok": true, "audioTracks": document.composition.audio_tracks }),
    ))
}

fn tool_audio_list(session: &Session) -> Result<Value> {
    let document = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "audioTracks": document.composition.audio_tracks
    })))
}

fn numeric_arg(args: &Value, key: &str, tool: &str) -> Result<f32> {
    args.get(key)
        .and_then(Value::as_f64)
        .map(|value| value as f32)
        .ok_or_else(|| UdeError::InvalidDocument(format!("{tool} needs numeric {key}")))
}

fn string_arg(args: &Value, key: &str, tool: &str) -> Result<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .ok_or_else(|| UdeError::InvalidDocument(format!("{tool} needs string {key}")))
}

fn optional_string(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(ToString::to_string)
}

fn opacity_arg(args: &Value) -> Result<f32> {
    Ok(args.get("opacity").and_then(Value::as_f64).unwrap_or(1.0) as f32)
}

fn blend_arg(args: &Value) -> Result<BlendMode> {
    match args.get("blend") {
        None => Ok(BlendMode::Normal),
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|_| UdeError::InvalidDocument("unknown blend mode".to_string())),
    }
}

fn tool_skill_approval(session: &mut Session, args: &Value) -> Result<Value> {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("list");
    match action {
        "list" | "check" => {
            let approvals = load_skill_approvals(session)?;
            let approved = if action == "check" {
                let id = args.get("id").and_then(Value::as_str).unwrap_or("");
                let version = args.get("version").and_then(Value::as_str).unwrap_or("");
                let hash = args.get("hash").and_then(Value::as_str).unwrap_or("");
                Some(skill_is_approved(session, id, version, hash)?)
            } else {
                None
            };
            Ok(text_result(json!({
                "ok": true,
                "approvals": approvals,
                "approved": approved
            })))
        }
        "approve" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("approve needs id".to_string()))?;
            let version = args
                .get("version")
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("approve needs version".to_string()))?;
            let hash = args
                .get("hash")
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("approve needs hash".to_string()))?;
            if id.is_empty() || version.is_empty() || hash.is_empty() {
                return Err(UdeError::InvalidDocument(
                    "id/version/hash must be non-empty".to_string(),
                ));
            }
            let mut approvals = load_skill_approvals(session)?;
            approvals.retain(|entry| {
                !(entry.get("id").and_then(Value::as_str) == Some(id)
                    && entry.get("version").and_then(Value::as_str) == Some(version))
            });
            approvals.push(json!({
                "id": id,
                "version": version,
                "hash": hash,
                "scope": args.get("scope").and_then(Value::as_str).unwrap_or("local"),
                "approvedBy": args.get("approvedBy").and_then(Value::as_str).unwrap_or("local-user"),
                "approvedAt": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
            }));
            save_skill_approvals(session, &approvals)?;
            Ok(text_result(
                json!({ "ok": true, "approved": true, "id": id, "version": version, "hash": hash }),
            ))
        }
        "revoke" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("revoke needs id".to_string()))?;
            let version = args.get("version").and_then(Value::as_str);
            let mut approvals = load_skill_approvals(session)?;
            let before = approvals.len();
            approvals.retain(|entry| {
                let same_id = entry.get("id").and_then(Value::as_str) == Some(id);
                let same_version =
                    version.is_none() || entry.get("version").and_then(Value::as_str) == version;
                !(same_id && same_version)
            });
            save_skill_approvals(session, &approvals)?;
            Ok(text_result(
                json!({ "ok": true, "revoked": before - approvals.len() }),
            ))
        }
        other => Err(UdeError::InvalidDocument(format!(
            "unknown skill_approval action \"{other}\""
        ))),
    }
}

fn tool_selection_set(session: &mut Session, args: &Value) -> Result<Value> {
    let kind = args.get("kind").and_then(Value::as_str).unwrap_or("none");
    let ids = args.get("ids").cloned().unwrap_or_else(|| json!([]));
    if !ids.is_array() {
        return Err(UdeError::InvalidDocument(
            "selection ids must be an array".to_string(),
        ));
    }
    session.selection = json!({
        "kind": kind,
        "ids": ids,
        "bounds": args.get("bounds").cloned().unwrap_or(Value::Null),
        "revision": session.revision
    });
    Ok(text_result(json!({
        "ok": true,
        "revision": session.revision,
        "selection": session.selection
    })))
}

fn recording_ai_allowed(workspace: &Path) -> (bool, String) {
    if let Ok(value) = std::env::var("UDE_RECORDING_AI_ALLOWED") {
        return (
            value == "1" || value.eq_ignore_ascii_case("true"),
            "env".to_string(),
        );
    }
    let mut candidates = vec![workspace.join("cache").join("recording-policy.json")];
    if let Some(parent) = workspace.parent() {
        candidates.push(parent.join("cache").join("recording-policy.json"));
    }
    for path in candidates {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                return (
                    value
                        .get("aiAllowed")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    path.display().to_string(),
                );
            }
        }
    }
    (false, "default".to_string())
}

fn ensure_recorder(session: &mut Session) -> &mut ude_service::recorder::RecorderService {
    if session.recorder.is_none() {
        session.recorder = Some(ude_service::recorder::RecorderService::new());
    }
    session.recorder.as_mut().expect("recorder")
}

fn tool_recording_sources(session: &mut Session, _args: &Value) -> Result<Value> {
    let workspace = session.workspace()?;
    let recorder = ensure_recorder(session);
    Ok(text_result(recorder.sources(&workspace)))
}

fn tool_recording_start(session: &mut Session, args: &Value) -> Result<Value> {
    let settings = session.workspace_settings.clone().unwrap_or(Value::Null);
    let recording = settings.get("recording").cloned().unwrap_or(Value::Null);
    let source = args
        .get("source")
        .and_then(Value::as_str)
        .or_else(|| recording.get("source").and_then(Value::as_str))
        .unwrap_or("desktop")
        .to_string();
    let audio = args
        .get("audio")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            recording
                .get("audio")
                .and_then(Value::as_str)
                .filter(|value| *value != "none")
                .map(str::to_string)
        });
    let fps = args.get("fps").and_then(Value::as_u64).unwrap_or(30) as u32;
    let codec = args
        .get("codec")
        .and_then(Value::as_str)
        .or_else(|| recording.get("codec").and_then(Value::as_str))
        .unwrap_or("h264")
        .to_string();
    let bitrate_kbps = args
        .get("bitrateKbps")
        .and_then(Value::as_u64)
        .or_else(|| recording.get("bitrateKbps").and_then(Value::as_u64))
        .unwrap_or(12000) as u32;
    let workspace = session.workspace()?;
    let (allowed, policy_source) = recording_ai_allowed(&workspace);
    if !allowed {
        return Err(UdeError::Unsupported(format!(
            "recording_permission_required: AI recording is disabled (source: {policy_source}); set cache/recording-policy.json aiAllowed=true or UDE_RECORDING_AI_ALLOWED=1"
        )));
    }
    let requested_dir = args
        .get("outputDir")
        .and_then(Value::as_str)
        .or_else(|| recording.get("output").and_then(Value::as_str))
        .unwrap_or("output/recordings")
        .trim_end_matches(['/', '\\']);
    let probe = format!("{requested_dir}/recording.mp4");
    let output_dir = session
        .resolve_workspace_path(Some(&probe), "output/recordings/recording.mp4")?
        .parent()
        .unwrap_or(&workspace)
        .to_path_buf();
    let recorder = ensure_recorder(session);
    let result = recorder.start(
        &workspace,
        ude_service::recorder::RecordingConfig {
            source,
            audio,
            fps,
            codec,
            bitrate_kbps,
            output_dir,
        },
    )?;
    Ok(text_result(result))
}

fn tool_recording_status(session: &mut Session, _args: &Value) -> Result<Value> {
    let recorder = ensure_recorder(session);
    Ok(text_result(recorder.status()))
}

fn tool_recording_stop(session: &mut Session, _args: &Value) -> Result<Value> {
    let recorder = ensure_recorder(session);
    let result = recorder.stop()?;
    Ok(text_result(result))
}

fn tool_render_preview(session: &mut Session, args: &Value) -> Result<Value> {
    let document = session.require_doc()?.clone();
    let frame = args.get("frame").and_then(Value::as_u64).map(|v| v as u32);
    let document = match frame {
        Some(frame) => document.evaluate(frame)?,
        None => document,
    };
    let scale = args.get("scale").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let format_name = args.get("format").and_then(Value::as_str).unwrap_or("png");
    let format = ImageFormat::parse(format_name).ok_or_else(|| {
        UdeError::Unsupported(format!(
            "unsupported image format \"{format_name}\"; use png, jpeg or webp"
        ))
    })?;
    let quality = args
        .get("quality")
        .and_then(Value::as_u64)
        .map(|value| value.clamp(1, 100) as u8);
    let workspace = session.workspace()?;
    let default_path = format!("cache/preview.{}", format.extension());
    let requested = args.get("path").and_then(Value::as_str);
    let path = session.resolve_workspace_path(requested, &default_path)?;
    let frame_revision = session.revision;
    let frame_id = format!(
        "f{}_{}_{}x{}_s{:.2}_{}",
        frame_revision,
        frame.map_or("live".to_string(), |f| f.to_string()),
        document.canvas().width,
        document.canvas().height,
        scale,
        format_name
    );

    if let Some(cached) = session.frames.get(&frame_id) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, &cached.bytes)?;
        session.last_render_revision = frame_revision;
        let text = serde_json::to_string_pretty(&json!({
            "ok": true,
            "path": path.display().to_string(),
            "format": format_name,
            "mimeType": cached.mime_type,
            "bytes": cached.bytes.len(),
            "frame": frame,
            "frameId": frame_id,
            "revision": frame_revision,
            "cached": true,
            "report": cached.report
        }))
        .unwrap_or_else(|_| "{}".to_string());
        return Ok(json!({
            "content": [
                { "type": "text", "text": text },
                { "type": "image", "data": STANDARD.encode(&cached.bytes), "mimeType": cached.mime_type }
            ],
            "isError": false
        }));
    }

    if session.renderer.is_none() {
        session.renderer = Some(RenderService::new()?);
    }
    let renderer = session
        .renderer
        .as_ref()
        .ok_or_else(|| UdeError::Gpu("renderer was not initialised".to_string()))?;
    let output = renderer.render_document(
        &document,
        &ServiceRenderRequest {
            kind: RenderKind::Preview,
            scale,
            stage: ude_service::RenderStage::Review,
        },
        &workspace,
    )?;
    let bytes = encode_image(format, output.width, output.height, &output.rgba, quality)?;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;

    let report = serde_json::to_value(&output.report)?;
    session.frames.insert(
        frame_id.clone(),
        CachedFrame {
            bytes: bytes.clone(),
            mime_type: format.mime().to_string(),
            report: report.clone(),
            rgba: output.rgba.clone(),
            width: output.width,
            height: output.height,
        },
    );
    session.last_render_revision = frame_revision;
    if session.frames.len() > 16 {
        if let Some(oldest) = session.frames.keys().next().cloned() {
            session.frames.remove(&oldest);
        }
    }
    let text = serde_json::to_string_pretty(&json!({
        "ok": true,
        "path": path.display().to_string(),
        "format": format_name,
        "mimeType": format.mime(),
        "bytes": bytes.len(),
        "frame": frame,
        "frameId": frame_id,
        "revision": frame_revision,
        "cached": false,
        "report": report
    }))
    .unwrap_or_else(|_| "{}".to_string());

    Ok(json!({
        "content": [
            { "type": "text", "text": text },
            { "type": "image", "data": STANDARD.encode(&bytes), "mimeType": format.mime() }
        ],
        "isError": false
    }))
}

fn tool_render_export(session: &mut Session, args: &Value) -> Result<Value> {
    let document = session.require_doc()?.clone();
    let frame = args.get("frame").and_then(Value::as_u64).map(|v| v as u32);
    let document = match frame {
        Some(frame) => document.evaluate(frame)?,
        None => document,
    };
    let format_name = args.get("format").and_then(Value::as_str).unwrap_or("png");
    let scale = args.get("scale").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let quality = args
        .get("quality")
        .and_then(Value::as_u64)
        .map(|value| value.clamp(1, 100) as u8);
    let include_hidden = args
        .get("include_hidden")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let requested_async = args.get("async").and_then(Value::as_bool).unwrap_or(false);
    if requested_async {
        let document = session.require_doc()?.clone();
        let workspace = session.workspace()?;
        let is_psd = format_name.eq_ignore_ascii_case("psd");
        let default_path = if is_psd {
            "cache/export.psd".to_string()
        } else {
            let format = ImageFormat::parse(format_name).ok_or_else(|| {
                UdeError::Unsupported(format!(
                    "unsupported export format \"{format_name}\"; use png, jpeg, webp or psd"
                ))
            })?;
            format!("cache/export.{}", format.extension())
        };
        let path = session
            .resolve_workspace_path(args.get("path").and_then(Value::as_str), &default_path)?;
        let mut worker_args = args.clone();
        worker_args["async"] = Value::Bool(false);
        let queue = session.jobs.clone();
        let (id, cancelled, _children) = queue.create(format_name, &path.display().to_string())?;
        let job_id = id.clone();
        let format_owned = format_name.to_string();
        std::thread::spawn(move || {
            queue.update(&id, "running", 0.05, 0, None);
            if cancelled.load(Ordering::SeqCst) {
                queue.update(&id, "cancelled", 0.0, 0, None);
                return;
            }
            let result = (|| -> Result<Value> {
                let mut worker = Session::with_workspace(workspace);
                worker.doc = Some(document);
                worker.renderer = Some(RenderService::new()?);
                tool_render_export(&mut worker, &worker_args)
            })();
            match result {
                Ok(value) => {
                    if cancelled.load(Ordering::SeqCst) {
                        queue.update(&id, "cancelled", 0.0, 0, None);
                    } else {
                        let bytes = tool_result_bytes(&value);
                        queue.update(&id, "succeeded", 1.0, bytes, None);
                    }
                }
                Err(error) => {
                    if cancelled.load(Ordering::SeqCst) {
                        queue.update(&id, "cancelled", 0.0, 0, None);
                    } else {
                        queue.update(&id, "failed", 0.0, 0, Some(error.to_string()));
                    }
                }
            }
        });
        return Ok(text_result(json!({
            "ok": true,
            "async": true,
            "jobId": job_id,
            "state": "queued",
            "format": format_owned,
            "path": path.display().to_string()
        })));
    }
    let workspace = session.workspace()?;
    let is_psd = format_name.eq_ignore_ascii_case("psd");
    let default_path = if is_psd {
        "cache/export.psd".to_string()
    } else {
        let format = ImageFormat::parse(format_name).ok_or_else(|| {
            UdeError::Unsupported(format!(
                "unsupported export format \"{format_name}\"; use png, jpeg, webp or psd"
            ))
        })?;
        format!("cache/export.{}", format.extension())
    };
    let requested = args.get("path").and_then(Value::as_str);
    let path = session.resolve_workspace_path(requested, &default_path)?;

    if session.renderer.is_none() {
        session.renderer = Some(RenderService::new()?);
    }
    let renderer = session
        .renderer
        .as_ref()
        .ok_or_else(|| UdeError::Gpu("renderer was not initialised".to_string()))?;

    if is_psd {
        if (scale - 1.0).abs() > f32::EPSILON {
            return Err(UdeError::Unsupported(
                "PSD export uses document scale 1.0; pass scale 1".to_string(),
            ));
        }
        let composite = renderer.render_document(
            &document,
            &ServiceRenderRequest {
                kind: RenderKind::Preview,
                scale: 1.0,
                stage: ude_service::RenderStage::Review,
            },
            &workspace,
        )?;
        let mut layers = Vec::new();
        let mut skipped_hidden = 0usize;
        let mut skipped_empty = 0usize;
        for layer in document.renderable_layers() {
            if !layer.visible && !include_hidden {
                skipped_hidden += 1;
                continue;
            }
            let Some(rendered) = renderer.render_layer(&document, layer, &workspace)? else {
                skipped_empty += 1;
                continue;
            };
            layers.push(PsdLayerInput {
                name: layer.name.clone(),
                x: rendered.x as i32,
                y: rendered.y as i32,
                width: rendered.width,
                height: rendered.height,
                rgba: rendered.rgba,
                opacity: layer.opacity,
                visible: layer.visible,
                blend: layer.blend,
            });
        }
        let canvas_w = document.canvas().width;
        let canvas_h = document.canvas().height;
        let expected = canvas_w as usize * canvas_h as usize * 4;
        let mut rebuilt = false;
        let composite_rgba = if composite.rgba.len() == expected {
            composite.rgba.clone()
        } else {
            // Some preview paths return a downscaled/single-channel buffer.
            // Rebuild the merged preview from the baked layer RGBA instead of
            // failing PSD export.
            rebuilt = true;
            let mut merged = vec![0u8; expected];
            for layer in &layers {
                for row in 0..layer.height as usize {
                    let dy = layer.y as usize + row;
                    if dy >= canvas_h as usize { break; }
                    for col in 0..layer.width as usize {
                        let dx = layer.x as usize + col;
                        if dx >= canvas_w as usize { break; }
                        let src = (row * layer.width as usize + col) * 4;
                        let dst = (dy * canvas_w as usize + dx) * 4;
                        let a = layer.rgba[src + 3] as f32 / 255.0;
                        for c in 0..3 {
                            merged[dst + c] = ((layer.rgba[src + c] as f32 * a) + (merged[dst + c] as f32 * (1.0 - a))).round() as u8;
                        }
                        merged[dst + 3] = ((a + merged[dst + 3] as f32 / 255.0 * (1.0 - a)) * 255.0).round().min(255.0) as u8;
                    }
                }
            }
            merged
        };
        let bytes = write_psd(canvas_w, canvas_h, &layers, &composite_rgba)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, &bytes)?;

        let mut limitations = vec!["effects_baked", "text_rasterized", "no_adjustment_layers"];
        if skipped_hidden > 0 {
            limitations.push("hidden_layers_skipped");
        }
        if skipped_empty > 0 {
            limitations.push("transparent_layers_skipped");
        }
        if rebuilt {
            limitations.push("composite_rebuilt_from_layers");
        }
        let report = serde_json::to_value(&composite.report)?;
        return Ok(text_result(json!({
            "ok": true,
            "path": path.display().to_string(),
            "format": "psd",
            "bytes": bytes.len(),
            "report": report,
            "psd": {
                "layerCount": layers.len(),
                "merged": true,
                "limitations": limitations
            }
        })));
    }

    let format = ImageFormat::parse(format_name).ok_or_else(|| {
        UdeError::Unsupported(format!(
            "unsupported export format \"{format_name}\"; use png, jpeg, webp or psd"
        ))
    })?;
    let output = renderer.render_document(
        &document,
        &ServiceRenderRequest {
            kind: RenderKind::Preview,
            scale,
            stage: ude_service::RenderStage::Final,
        },
        &workspace,
    )?;
    let bytes = encode_image(format, output.width, output.height, &output.rgba, quality)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;
    let report = serde_json::to_value(&output.report)?;
    let text = serde_json::to_string_pretty(&json!({
        "ok": true,
        "path": path.display().to_string(),
        "format": format_name,
        "bytes": bytes.len(),
        "report": report
    }))
    .unwrap_or_else(|_| "{}".to_string());
    Ok(json!({
        "content": [
            { "type": "text", "text": text },
            { "type": "image", "data": STANDARD.encode(&bytes), "mimeType": format.mime() }
        ],
        "isError": false
    }))
}

fn tool_result_bytes(value: &Value) -> usize {
    let Some(text) = value
        .get("content")
        .and_then(Value::as_array)
        .and_then(|content| content.first())
        .and_then(|item| item.get("text"))
        .and_then(Value::as_str)
    else {
        return 0;
    };
    let Ok(report) = serde_json::from_str::<Value>(text) else {
        return 0;
    };
    report.get("bytes").and_then(Value::as_u64).unwrap_or(0) as usize
}

#[derive(Clone)]
struct AudioInput {
    path: PathBuf,
    offset_seconds: f32,
    volume: f32,
}

fn audio_inputs(document: &Document, workspace: &Path, fps: f32) -> Result<Vec<AudioInput>> {
    let mut inputs = Vec::new();
    for audio in document.all_audio_tracks() {
        let relative = Path::new(&audio.src);
        if relative.is_absolute()
            || relative.components().any(|component| {
                matches!(
                    component,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err(UdeError::PathEscape(audio.src.clone()));
        }
        let path = workspace.join(relative);
        if !path.exists() {
            return Err(UdeError::Asset(format!(
                "audio asset does not exist: {}",
                path.display()
            )));
        }
        inputs.push(AudioInput {
            path,
            offset_seconds: audio.offset_frames as f32 / fps.max(0.0001),
            volume: audio.volume,
        });
    }
    Ok(inputs)
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn frame_cache_key(document: &Document, scale: f32) -> Result<String> {
    let mut bytes = serde_json::to_vec(document)?;
    bytes.extend_from_slice(&scale.to_bits().to_le_bytes());
    Ok(format!("{:016x}", fnv1a(&bytes)))
}

fn tool_proxy_export(session: &mut Session, args: &Value) -> Result<Value> {
    let mut proxy = args.clone();
    proxy["proxy"] = Value::Bool(true);
    if proxy.get("format").is_none() {
        proxy["format"] = Value::String("mp4".to_string());
    }
    tool_video_export(session, &proxy)
}

fn tool_video_export(session: &mut Session, args: &Value) -> Result<Value> {
    let document = session.require_doc()?.clone();
    let format = args.get("format").and_then(Value::as_str).unwrap_or("mp4");
    let extension = match format {
        "mp4" => "mp4",
        "webm" => "webm",
        "gif" => "gif",
        other => {
            return Err(UdeError::Unsupported(format!(
                "unsupported video format \"{other}\"; use mp4, webm or gif"
            )));
        }
    };
    let format = format.to_string();
    let proxy = args.get("proxy").and_then(Value::as_bool).unwrap_or(false);
    let hard_cancel = args
        .get("hardCancel")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let scale = args
        .get("scale")
        .and_then(Value::as_f64)
        .unwrap_or(if proxy { 0.5 } else { 1.0 }) as f32;
    let mut workers = args
        .get("workers")
        .and_then(Value::as_u64)
        .unwrap_or(2)
        .clamp(1, 8) as usize;
    if hard_cancel {
        workers = 1;
    }
    let cache_enabled = args.get("cache").and_then(Value::as_bool).unwrap_or(true);
    let workspace = session.workspace()?;
    let default_path = if proxy {
        format!("cache/proxy.{extension}")
    } else {
        format!("cache/export.{extension}")
    };
    let path =
        session.resolve_workspace_path(args.get("path").and_then(Value::as_str), &default_path)?;
    let fps = args
        .get("fps")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .unwrap_or_else(|| document.composition.duration.fps.clone());
    let fps_value = fps_to_f32(&fps)?;
    let frames = document.composition.duration.frames;
    if frames < 1 {
        return Err(UdeError::InvalidDocument(
            "composition has no frames".to_string(),
        ));
    }
    let audio = if format == "gif" {
        Vec::new()
    } else {
        audio_inputs(&document, &workspace, fps_value)?
    };
    let cache_key = if cache_enabled {
        Some(frame_cache_key(&document, scale)?)
    } else {
        None
    };
    let queue = session.jobs.clone();
    let (id, cancelled, children) = queue.create(&format, &path.display().to_string())?;
    let job_id = id.clone();
    let format_label = format.clone();
    let path_label = path.display().to_string();
    let frames_dir = match &cache_key {
        Some(key) => workspace.join("cache").join("frames").join(key),
        None => workspace.join("cache").join("jobs").join(&id),
    };
    std::fs::create_dir_all(&frames_dir)?;
    let cache_label = cache_key.clone();
    let proxy_key = cache_label.clone();
    let frames_label = frames_dir.display().to_string();
    let audio_label = !audio.is_empty();
    let manifest_dir = workspace.join("cache").join("jobs").join(&job_id);
    std::fs::create_dir_all(&manifest_dir)?;
    let manifest = json!({
        "id": job_id.clone(),
        "kind": "video",
        "format": format_label.clone(),
        "path": path_label.clone(),
        "frames": frames,
        "fps": fps.clone(),
        "scale": scale,
        "workers": workers,
        "proxy": proxy,
        "hardCancel": hard_cancel,
        "args": args,
        "document": serde_json::to_value(&document)?
    });
    std::fs::write(
        manifest_dir.join("job.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;
    let doc_path = manifest_dir.join("doc.json");
    std::fs::write(&doc_path, serde_json::to_string(&document)?)?;
    std::thread::spawn(move || {
        queue.update(&id, "running", 0.02, 0, None);
        let result = (|| -> Result<usize> {
            if hard_cancel {
                render_hard_frames(
                    &doc_path,
                    &frames_dir,
                    frames,
                    scale,
                    &workspace,
                    &cancelled,
                    &children,
                    cache_enabled,
                    &queue,
                    &id,
                )?;
            } else {
                let next_frame = AtomicUsize::new(0);
                let rendered = AtomicUsize::new(0);
                let failure: Mutex<Option<String>> = Mutex::new(None);
                std::thread::scope(|scope| {
                    for _ in 0..workers {
                        scope.spawn(|| {
                            let renderer = match RenderService::new() {
                                Ok(renderer) => renderer,
                                Err(error) => {
                                    *failure.lock().expect("failure lock") =
                                        Some(error.to_string());
                                    return;
                                }
                            };
                            loop {
                                if cancelled.load(Ordering::SeqCst)
                                    || failure.lock().expect("failure lock").is_some()
                                {
                                    return;
                                }
                                let frame = next_frame.fetch_add(1, Ordering::SeqCst);
                                if frame >= frames as usize {
                                    return;
                                }
                                let frame = frame as u32;
                                let frame_path = frames_dir.join(format!("frame-{frame:06}.png"));
                                if !frame_path.exists() {
                                    let doc = match document.evaluate(frame) {
                                        Ok(doc) => doc,
                                        Err(error) => {
                                            *failure.lock().expect("failure lock") =
                                                Some(error.to_string());
                                            return;
                                        }
                                    };
                                    let output = match renderer.render_with_cancel(
                                        &doc,
                                        &ServiceRenderRequest {
                                            kind: RenderKind::Preview,
                                            scale,
                                            stage: ude_service::RenderStage::Review,
                                        },
                                        &workspace,
                                        &cancelled,
                                    ) {
                                        Ok(output) => output,
                                        Err(error) => {
                                            *failure.lock().expect("failure lock") =
                                                Some(error.to_string());
                                            return;
                                        }
                                    };
                                    let bytes = match encode_image(
                                        ImageFormat::Png,
                                        output.width,
                                        output.height,
                                        &output.rgba,
                                        None,
                                    ) {
                                        Ok(bytes) => bytes,
                                        Err(error) => {
                                            *failure.lock().expect("failure lock") =
                                                Some(error.to_string());
                                            return;
                                        }
                                    };
                                    if let Err(error) = std::fs::write(&frame_path, bytes) {
                                        *failure.lock().expect("failure lock") =
                                            Some(error.to_string());
                                        return;
                                    }
                                }
                                let count = rendered.fetch_add(1, Ordering::SeqCst) + 1;
                                let progress = 0.02 + 0.78 * (count as f32 / frames as f32);
                                queue.update(&id, "running", progress, 0, None);
                            }
                        });
                    }
                });
                if let Some(error) = failure.into_inner().expect("failure lock") {
                    return Err(UdeError::Encode(error));
                }
            }
            if cancelled.load(Ordering::SeqCst) {
                return Err(UdeError::Unsupported("cancelled".to_string()));
            }
            queue.update(&id, "running", 0.85, 0, None);
            run_ffmpeg(
                &workspace,
                &format,
                fps_value,
                &frames_dir,
                &path,
                &audio,
                &cancelled,
            )?;
            let bytes = std::fs::metadata(&path)
                .map(|meta| meta.len() as usize)
                .unwrap_or(0);
            if proxy {
                let manifest = json!({
                    "kind": "video-proxy",
                    "format": format,
                    "path": path.display().to_string(),
                    "sourceFrames": frames,
                    "fps": fps_value,
                    "scale": scale,
                    "cacheKey": proxy_key,
                    "bytes": bytes
                });
                if let Ok(text) = serde_json::to_string_pretty(&manifest) {
                    let _ = std::fs::write(path.with_extension("proxy.json"), text);
                }
            }
            if !cache_enabled {
                let _ = std::fs::remove_dir_all(&frames_dir);
            }
            Ok(bytes)
        })();
        match result {
            Ok(bytes) => {
                if cancelled.load(Ordering::SeqCst) {
                    queue.update(&id, "cancelled", 0.0, 0, None);
                } else {
                    queue.update(&id, "succeeded", 1.0, bytes, None);
                }
            }
            Err(error) => {
                if cancelled.load(Ordering::SeqCst) {
                    queue.update(&id, "cancelled", 0.0, 0, None);
                } else {
                    queue.update(&id, "failed", 0.0, 0, Some(error.to_string()));
                }
            }
        }
    });
    Ok(text_result(json!({
        "ok": true,
        "async": true,
        "jobId": job_id,
        "state": "queued",
        "format": format_label,
        "frames": frames,
        "fps": fps,
        "workers": workers,
        "proxy": proxy,
        "hardCancel": hard_cancel,
        "cache": cache_enabled,
        "cacheKey": cache_label,
        "framesDir": frames_label,
        "audio": audio_label,
        "path": path_label
    })))
}

fn fps_to_f32(fps: &str) -> Result<f32> {
    let (numerator, denominator) = fps
        .split_once('/')
        .ok_or_else(|| UdeError::InvalidDocument("fps must look like \"30/1\"".to_string()))?;
    let numerator = numerator
        .parse::<f32>()
        .map_err(|_| UdeError::InvalidDocument("invalid fps".to_string()))?;
    let denominator = denominator
        .parse::<f32>()
        .map_err(|_| UdeError::InvalidDocument("invalid fps".to_string()))?;
    if numerator <= 0.0 || denominator <= 0.0 {
        return Err(UdeError::InvalidDocument(
            "fps must be positive".to_string(),
        ));
    }
    Ok(numerator / denominator)
}

#[allow(clippy::too_many_arguments)]
fn render_hard_frames(
    doc_path: &Path,
    frames_dir: &Path,
    frames: u32,
    scale: f32,
    workspace: &Path,
    cancelled: &AtomicBool,
    children: &Arc<Mutex<Vec<Child>>>,
    cache_enabled: bool,
    queue: &JobQueue,
    id: &str,
) -> Result<()> {
    let exe = std::env::current_exe()?;
    for frame in 0..frames {
        if cancelled.load(Ordering::SeqCst) {
            return Err(UdeError::Unsupported("cancelled".to_string()));
        }
        let frame_path = frames_dir.join(format!("frame-{frame:06}.png"));
        if cache_enabled && frame_path.exists() {
            continue;
        }
        let child = std::process::Command::new(&exe)
            .arg("render-frame")
            .arg("--doc")
            .arg(doc_path)
            .arg("--out")
            .arg(&frame_path)
            .arg("--frame")
            .arg(frame.to_string())
            .arg("--scale")
            .arg(scale.to_string())
            .arg("--base")
            .arg(workspace)
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|error| UdeError::Encode(format!("hard-cancel worker failed: {error}")))?;
        let pid = child.id();
        children.lock().expect("worker lock").push(child);
        let status = loop {
            if cancelled.load(Ordering::SeqCst) {
                if let Ok(mut workers) = children.lock()
                    && let Some(worker) = workers.iter_mut().find(|worker| worker.id() == pid)
                {
                    let _ = worker.kill();
                }
                return Err(UdeError::Unsupported("cancelled".to_string()));
            }
            let mut workers = children.lock().expect("worker lock");
            let Some(index) = workers.iter().position(|worker| worker.id() == pid) else {
                return Err(UdeError::Encode(
                    "hard-cancel worker disappeared".to_string(),
                ));
            };
            match workers[index].try_wait()? {
                Some(status) => {
                    let mut worker = workers.remove(index);
                    let _ = worker.wait();
                    break status;
                }
                None => {
                    drop(workers);
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
        };
        if !status.success() {
            return Err(UdeError::Encode(format!(
                "hard-cancel worker exited with {status}"
            )));
        }
        let progress = 0.02 + 0.78 * ((frame + 1) as f32 / frames as f32);
        queue.update(id, "running", progress, 0, None);
    }
    Ok(())
}

fn run_ffmpeg(
    workspace: &Path,
    format: &str,
    fps: f32,
    temp: &Path,
    output: &Path,
    audio: &[AudioInput],
    cancel: &AtomicBool,
) -> Result<()> {
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let ffmpeg = std::env::var("FFMPEG_PATH")
        .ok()
        .filter(|path| !path.trim().is_empty())
        .unwrap_or_else(|| {
            let local = workspace.join("tools").join("bin").join("ffmpeg.exe");
            let sibling = workspace
                .parent()
                .map(|parent| parent.join("tools").join("bin").join("ffmpeg.exe"));
            if local.exists() {
                local.display().to_string()
            } else if sibling.as_ref().is_some_and(|path| path.exists()) {
                sibling.expect("checked above").display().to_string()
            } else {
                "ffmpeg".to_string()
            }
        });
    let pattern = temp.join("frame-%06d.png");
    let mut command = std::process::Command::new(&ffmpeg);
    command
        .arg("-y")
        .arg("-loglevel")
        .arg("error")
        .arg("-nostats")
        .arg("-framerate")
        .arg(format!("{fps}"))
        .arg("-i")
        .arg(&pattern);
    for track in audio {
        if track.offset_seconds > 0.0 {
            command
                .arg("-itsoffset")
                .arg(format!("{}", track.offset_seconds));
        } else if track.offset_seconds < 0.0 {
            command.arg("-ss").arg(format!("{}", -track.offset_seconds));
        }
        command.arg("-i").arg(&track.path);
    }
    match format {
        "mp4" => {
            command
                .arg("-vf")
                .arg("pad=ceil(iw/2)*2:ceil(ih/2)*2")
                .arg("-c:v")
                .arg("libx264")
                .arg("-crf")
                .arg("18")
                .arg("-preset")
                .arg("medium")
                .arg("-pix_fmt")
                .arg("yuv420p")
                .arg("-movflags")
                .arg("+faststart");
            if !audio.is_empty() {
                command.arg("-c:a").arg("aac").arg("-b:a").arg("192k");
            }
        }
        "webm" => {
            command
                .arg("-vf")
                .arg("pad=ceil(iw/2)*2:ceil(ih/2)*2")
                .arg("-c:v")
                .arg("libvpx-vp9")
                .arg("-pix_fmt")
                .arg("yuv420p")
                .arg("-b:v")
                .arg("0")
                .arg("-crf")
                .arg("30");
            if !audio.is_empty() {
                command.arg("-c:a").arg("libopus").arg("-b:a").arg("160k");
            }
        }
        "gif" => {
            command.arg("-vf").arg(format!(
                "fps={fps},pad=ceil(iw/2)*2:ceil(ih/2)*2,split[s0][s1];[s0]palettegen=stats_mode=single[p];[s1][p]paletteuse"
            ));
        }
        other => {
            return Err(UdeError::Unsupported(format!(
                "unsupported video format \"{other}\""
            )));
        }
    }
    if !audio.is_empty() {
        let mut filter = String::new();
        for (index, track) in audio.iter().enumerate() {
            if index > 0 {
                filter.push(';');
            }
            filter.push_str(&format!(
                "[{}:a]volume={}[a{}]",
                index + 1,
                track.volume,
                index
            ));
        }
        if audio.len() == 1 {
            filter.push_str(";[a0]anull[aout]");
        } else {
            let labels: String = (0..audio.len())
                .map(|index| format!("[a{index}]"))
                .collect();
            filter.push_str(&format!(
                ";{labels}amix=inputs={}:duration=longest[aout]",
                audio.len()
            ));
        }
        command
            .arg("-filter_complex")
            .arg(filter)
            .arg("-map")
            .arg("0:v:0")
            .arg("-map")
            .arg("[aout]")
            .arg("-shortest");
    } else {
        command.arg("-an");
    }
    command.arg(output);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            UdeError::Unsupported("ffmpeg_missing".to_string())
        } else {
            UdeError::Io(error)
        }
    })?;
    // Drain stderr on a worker. Reading only after the child exits deadlocks
    // once ffmpeg's diagnostics fill the pipe buffer.
    let stderr_reader = child.stderr.take().map(|mut stderr| {
        std::thread::spawn(move || {
            let mut buffer = Vec::new();
            let _ = stderr.read_to_end(&mut buffer);
            buffer
        })
    });
    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(UdeError::Unsupported("cancelled".to_string()));
        }
        match child.try_wait()? {
            Some(status) => {
                let stderr = stderr_reader
                    .map(|reader| reader.join().unwrap_or_default())
                    .unwrap_or_default();
                if !status.success() {
                    return Err(UdeError::Encode(format!(
                        "ffmpeg failed: {}",
                        String::from_utf8_lossy(&stderr)
                    )));
                }
                return Ok(());
            }
            None => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }
}

fn tool_job_status(session: &Session, args: &Value) -> Result<Value> {
    let id = string_arg(args, "id", "job_status")?;
    let job = session
        .jobs
        .get(&id)
        .ok_or_else(|| UdeError::Unsupported(format!("unknown job \"{id}\"")))?;
    Ok(text_result(json!({ "ok": true, "job": job })))
}

fn tool_job_cancel(session: &Session, args: &Value) -> Result<Value> {
    let id = string_arg(args, "id", "job_cancel")?;
    let job = session
        .jobs
        .cancel(&id)
        .ok_or_else(|| UdeError::Unsupported(format!("unknown job \"{id}\"")))?;
    Ok(text_result(json!({ "ok": true, "job": job })))
}

fn tool_job_list(session: &Session) -> Result<Value> {
    Ok(text_result(json!({
        "ok": true,
        "jobs": session.jobs.list()
    })))
}

fn tool_job_resume(session: &mut Session, args: &Value) -> Result<Value> {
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

/// Stable capability manifest for external, tool-mode callers.
pub fn tool_manifest(session: &Session) -> Value {
    let tool_count = tools_list(session)
        .get("tools")
        .and_then(Value::as_array)
        .map(|tools| tools.len())
        .unwrap_or(0);
    json!({
        "schemaVersion": 1,
        "name": "ude",
        "version": env!("CARGO_PKG_VERSION"),
        "mode": "tool",
        "modelDecisions": false,
        "transport": {
            "kind": "stdio",
            "protocol": "mcp",
            "protocolVersion": MODERN_PROTOCOL_VERSION,
            "entry": ["ude", "mcp", "--stdio"]
        },
        "session": {
            "kind": "process",
            "stateful": true,
            "stateResource": "ude://session"
        },
        "writePolicy": {
            "planLock": false,
            "manifestRequired": false
        },
        "toolset": active_toolset(),
        "toolsets": toolset_names(),
        "toolCount": tool_count,
        "resources": ["ude://session", "ude://tool-manifest"],
        "entrypoints": {
            "mcp": "ude mcp --stdio",
            "manifest": "ude tool-manifest"
        },
        "description": "Direct external calls; no implicit LLM or design-agent decision."
    })
}

fn resources_list() -> Value {
    json!({
        "resources": [
            {
                "uri": "ude://session",
                "name": "session",
                "mimeType": "application/json",
                "description": "Live engine session: revision, dirty, selection, cached frames"
            },
            {
                "uri": "ude://skill-approvals",
                "name": "skill-approvals",
                "mimeType": "application/json",
                "description": "Local skill approvals bound to id + version + hash"
            },
            {
                "uri": "ude://recording-policy",
                "name": "recording-policy",
                "mimeType": "application/json",
                "description": "Whether AI recording is allowed and which policy source controls it"
            },
            {
                "uri": "ude://recording",
                "name": "recording",
                "mimeType": "application/json",
                "description": "Live recorder status: active, source, elapsed, bytes, path"
            },
            {
                "uri": "ude://tool-manifest",
                "name": "tool-manifest",
                "mimeType": "application/json",
                "description": "Direct tool-mode capability contract: transport, session, write policy, toolsets"
            },
            {
                "uri": "ude://selection",
                "name": "selection",
                "mimeType": "application/json",
                "description": "Current native selection (layer/object/material/camera/mask)"
            },
            {
                "uri": "ude://diff/{from}/{to}",
                "name": "frame-diff",
                "mimeType": "image/png",
                "description": "Difference between two cached frames: changed bbox and overlay"
            },
            {
                "uri": "ude://diagnostics/{revision}",
                "name": "diagnostics",
                "mimeType": "application/json",
                "description": "Document QA: validation errors, missing assets, warnings"
            },
            {
                "uri": "ude://frame/{frame_id}",
                "name": "frame",
                "mimeType": "image/png",
                "description": "A cached preview frame; supports ?roi=selection|x,y,w,h&max=N"
            },
            {
                "uri": "design://doc",
                "name": "document",
                "mimeType": "application/json",
                "description": "Current in-memory document"
            },
            {
                "uri": "design://capabilities",
                "name": "capabilities",
                "mimeType": "application/json",
                "description": "Engine capabilities and limits"
            },
            {
                "uri": "design://fonts",
                "name": "fonts",
                "mimeType": "application/json",
                "description": "Font families installed in the operating system font directories"
            },
            {
                "uri": "design://jobs",
                "name": "jobs",
                "mimeType": "application/json",
                "description": "Export job list"
            },
            {
                "uri": "design://jobs/{id}",
                "name": "job",
                "mimeType": "application/json",
                "description": "One export job"
            }
        ]
    })
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == key).then_some(value)
    })
}

fn crop_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    x: u32,
    y: u32,
    crop_w: u32,
    crop_h: u32,
    max_side: u32,
) -> (Vec<u8>, u32, u32) {
    let x = x.min(width.saturating_sub(1));
    let y = y.min(height.saturating_sub(1));
    let crop_w = crop_w.min(width.saturating_sub(x)).max(1);
    let crop_h = crop_h.min(height.saturating_sub(y)).max(1);
    let mut out = Vec::with_capacity((crop_w * crop_h * 4) as usize);
    for row in 0..crop_h {
        let start = (((y + row) * width + x) * 4) as usize;
        out.extend_from_slice(&rgba[start..start + (crop_w * 4) as usize]);
    }
    let longest = crop_w.max(crop_h);
    if max_side > 0 && longest > max_side {
        let scale = max_side as f32 / longest as f32;
        let target_w = ((crop_w as f32 * scale).round() as u32).max(1);
        let target_h = ((crop_h as f32 * scale).round() as u32).max(1);
        let mut resized = Vec::with_capacity((target_w * target_h * 4) as usize);
        for ty in 0..target_h {
            let sy = (ty as f32 / target_h as f32 * crop_h as f32) as u32;
            for tx in 0..target_w {
                let sx = (tx as f32 / target_w as f32 * crop_w as f32) as u32;
                let index = ((sy * crop_w + sx) * 4) as usize;
                resized.extend_from_slice(&out[index..index + 4]);
            }
        }
        return (resized, target_w, target_h);
    }
    (out, crop_w, crop_h)
}

fn read_resource(session: &mut Session, params: &Value) -> Result<Value> {
    let uri = params
        .get("uri")
        .and_then(Value::as_str)
        .ok_or_else(|| UdeError::Unsupported("resources/read needs a uri".to_string()))?;
    if let Some(pair) = uri.strip_prefix("ude://diff/") {
        let (from, to) = pair.split_once('/').ok_or_else(|| {
            UdeError::Unsupported("diff needs ude://diff/{from}/{to}".to_string())
        })?;
        let a = session
            .frames
            .get(from)
            .ok_or_else(|| UdeError::Unsupported(format!("unknown frame \"{from}\"")))?;
        let b = session
            .frames
            .get(to)
            .ok_or_else(|| UdeError::Unsupported(format!("unknown frame \"{to}\"")))?;
        if a.width != b.width || a.height != b.height {
            return Err(UdeError::Unsupported(
                "diff frames have different sizes".to_string(),
            ));
        }
        let mut min_x = b.width;
        let mut min_y = b.height;
        let mut max_x = 0u32;
        let mut max_y = 0u32;
        let mut changed = 0u64;
        let mut max_delta = 0u8;
        let mut overlay = vec![0u8; b.rgba.len()];
        for y in 0..b.height {
            for x in 0..b.width {
                let index = ((y * b.width + x) * 4) as usize;
                let mut delta = 0u8;
                for channel in 0..4 {
                    let diff = a.rgba[index + channel].abs_diff(b.rgba[index + channel]);
                    delta = delta.max(diff);
                }
                if delta > 2 {
                    changed += 1;
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
                max_delta = max_delta.max(delta);
                if delta > 2 {
                    overlay[index] = 255;
                    overlay[index + 1] = 40;
                    overlay[index + 2] = 40;
                    overlay[index + 3] = 220;
                } else {
                    let luma = ((b.rgba[index] as u16
                        + b.rgba[index + 1] as u16
                        + b.rgba[index + 2] as u16)
                        / 3) as u8;
                    overlay[index] = luma;
                    overlay[index + 1] = luma;
                    overlay[index + 2] = luma;
                    overlay[index + 3] = 255;
                }
            }
        }
        let bbox = if changed == 0 {
            Value::Null
        } else {
            json!({ "x": min_x, "y": min_y, "w": max_x - min_x + 1, "h": max_y - min_y + 1 })
        };
        let bytes = encode_image(ImageFormat::Png, b.width, b.height, &overlay, None)?;
        return Ok(json!({
            "contents": [
                { "uri": uri, "mimeType": "application/json", "text": serde_json::to_string_pretty(&json!({
                    "from": from,
                    "to": to,
                    "changedPixels": changed,
                    "maxDelta": max_delta,
                    "bbox": bbox
                }))? },
                { "uri": uri, "mimeType": "image/png", "blob": STANDARD.encode(bytes) }
            ]
        }));
    }
    if let Some(frame_id) = uri.strip_prefix("ude://frame/") {
        let (frame_id, query) = frame_id.split_once('?').unwrap_or((frame_id, ""));
        let cached = session
            .frames
            .get(frame_id)
            .ok_or_else(|| UdeError::Unsupported(format!("unknown frame \"{frame_id}\"")))?;
        let mut x = 0u32;
        let mut y = 0u32;
        let mut crop_w = cached.width;
        let mut crop_h = cached.height;
        if let Some(roi) = query_param(query, "roi") {
            if roi == "selection" {
                if let Some(bounds) = session.selection.get("bounds").and_then(Value::as_object) {
                    x = bounds
                        .get("x")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0)
                        .max(0.0) as u32;
                    y = bounds
                        .get("y")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0)
                        .max(0.0) as u32;
                    crop_w = bounds
                        .get("w")
                        .and_then(Value::as_f64)
                        .unwrap_or(cached.width as f64)
                        .max(1.0) as u32;
                    crop_h = bounds
                        .get("h")
                        .and_then(Value::as_f64)
                        .unwrap_or(cached.height as f64)
                        .max(1.0) as u32;
                }
            } else if roi != "full" {
                let parts: Vec<f64> = roi
                    .split(',')
                    .filter_map(|part| part.trim().parse().ok())
                    .collect();
                if parts.len() == 4 {
                    x = parts[0].max(0.0) as u32;
                    y = parts[1].max(0.0) as u32;
                    crop_w = parts[2].max(1.0) as u32;
                    crop_h = parts[3].max(1.0) as u32;
                }
            }
        }
        crop_w = crop_w.min(cached.width.saturating_sub(x)).max(1);
        crop_h = crop_h.min(cached.height.saturating_sub(y)).max(1);
        let max_side = query_param(query, "max")
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(0);
        let (out, out_w, out_h) = crop_rgba(
            &cached.rgba,
            cached.width,
            cached.height,
            x,
            y,
            crop_w,
            crop_h,
            max_side,
        );
        let bytes = if x == 0
            && y == 0
            && crop_w == cached.width
            && crop_h == cached.height
            && max_side == 0
        {
            cached.bytes.clone()
        } else {
            encode_image(ImageFormat::Png, out_w, out_h, &out, None)?
        };
        return Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "image/png",
                "blob": STANDARD.encode(bytes)
            }]
        }));
    }
    if let Some(revision) = uri.strip_prefix("ude://diagnostics/") {
        let _ = revision;
        let document = session.require_doc()?;
        let qa = collect_doc_qa(&document, session.workspace().ok().as_deref());
        return Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "application/json",
                "text": serde_json::to_string_pretty(&json!({
                    "revision": session.revision,
                    "dirty": session.revision != session.last_render_revision,
                    "qa": qa
                }))?
            }]
        }));
    }
    let recording_status = session.recorder.as_mut().map(|recorder| recorder.status());
    let recording_permission = session
        .workspace()
        .ok()
        .map(|workspace| recording_ai_allowed(&workspace));
    let text = match uri {
        "ude://skill-approvals" => serde_json::to_string_pretty(&json!({
            "ok": true,
            "approvals": load_skill_approvals(session)?
        }))?,
        "ude://recording-policy" => serde_json::to_string_pretty(&json!({
            "ok": true,
            "aiAllowed": recording_permission.as_ref().map(|(allowed, _)| *allowed).unwrap_or(false),
            "source": recording_permission.map(|(_, source)| source).unwrap_or_else(|| "workspace unavailable".to_string()),
            "hint": "set cache/recording-policy.json {\"aiAllowed\":true} or UDE_RECORDING_AI_ALLOWED=1"
        }))?,
        "ude://recording" => {
            serde_json::to_string_pretty(&recording_status.unwrap_or_else(|| {
                json!({
                    "ok": true,
                    "recording": false
                })
            }))?
        }
        "ude://session" => serde_json::to_string_pretty(&json!({
            "ok": true,
            "revision": session.revision,
            "dirty": session.revision != session.last_render_revision,
            "hasDocument": session.doc.is_some(),
            "rendererReady": session.renderer.is_some(),
            "lastRenderRevision": session.last_render_revision,
            "selection": session.selection,
            "recording": recording_status,
            "designMode": session.design_mode,
            "planLock": session.plan_lock,
            "manifestAccepted": session.manifest_accepted,
            "manifestAcceptedRevision": session.manifest_accepted_revision,
            "manifestHash": session.manifest_hash,
            "cachedFrames": session.frames.keys().cloned().collect::<Vec<_>>()
        }))?,
        "ude://selection" => serde_json::to_string_pretty(&session.selection)?,
        "ude://tool-manifest" => serde_json::to_string_pretty(&tool_manifest(session))?,
        "design://doc" => {
            let document = session.require_doc()?;
            document.to_json()?
        }
        "design://capabilities" => serde_json::to_string_pretty(&json!({
            "name": "ude",
            "version": env!("CARGO_PKG_VERSION"),
            "schemaVersion": SCHEMA_VERSION,
            "toolset": active_toolset(),
            "toolsets": toolset_names(),
            "canvas": { "max": MAX_CANVAS },
            "layers": { "types": ["rect", "ellipse", "image", "text", "video", "particle", "path", "group", "precomp"], "max": MAX_LAYERS, "masks": ["rect", "ellipse", "path"] },
            "formats": { "image": ["png", "jpeg", "webp"], "video": ["mp4", "webm", "gif"], "psd": true },
            "blendModes": blend_enum(),
            "effects": ["dropShadow", "outerGlow", "innerShadow", "innerGlow", "colorOverlay", "stroke", "gradientOverlay", "patternOverlay", "bevel", "satin"],
            "filters": ["blur", "posterize", "duotone", "levels", "hueSaturation", "filmGrain", "sharpen", "motionBlur", "unsharp", "highPass", "curves", "vignette", "glass"],
            "history": { "undoLimit": 50, "autosave": true, "recovery": true },
        "timeline": { "keyframes": ["x", "y", "w", "h", "opacity", "rotation", "scale_x", "scale_y", "effects.<id>.<field>", "filters.<id>.<field>"], "audio": true },
            "fonts": ude_gpu::system_font_summary(),
            "jobs": { "async": true, "formats": ["png", "jpeg", "webp", "psd", "mp4", "webm", "gif"] }
        }))?,
        "design://fonts" => serde_json::to_string_pretty(&json!({
            "source": "os-font-dirs",
            "summary": ude_gpu::system_font_summary(),
            "families": ude_gpu::system_font_families()
        }))?,
        "design://jobs" => serde_json::to_string_pretty(&json!({
            "jobs": session.jobs.list()
        }))?,
        other if other.starts_with("design://jobs/") => {
            let id = other.trim_start_matches("design://jobs/");
            serde_json::to_string_pretty(
                &session
                    .jobs
                    .get(id)
                    .ok_or_else(|| UdeError::Unsupported(format!("unknown job \"{id}\"")))?,
            )?
        }
        other => {
            return Err(UdeError::Unsupported(format!(
                "unknown resource \"{other}\""
            )));
        }
    };
    Ok(json!({
        "contents": [{ "uri": uri, "mimeType": "application/json", "text": text }]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: u64, method: &str, params: Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
    }

    fn temp_workspace(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "ude-mcp-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn call_json(session: &mut Session, id: u64, name: &str, args: Value) -> Value {
        let response = handle_message(
            session,
            request(id, "tools/call", json!({ "name": name, "arguments": args })),
        )
        .expect("response");
        assert_eq!(response["result"]["isError"], false, "{response}");
        let text = response["result"]["content"][0]["text"]
            .as_str()
            .expect("text");
        serde_json::from_str(text).expect("json")
    }

    #[test]
    fn initialize_and_discovery_report_protocol_versions() {
        let mut session = Session::new();
        let response = handle_message(
            &mut session,
            request(1, "initialize", json!({ "protocolVersion": "2025-06-18" })),
        )
        .expect("response");
        assert_eq!(response["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(response["result"]["serverInfo"]["name"], "ude");

        let discover =
            handle_message(&mut session, request(2, "server/discover", json!({}))).expect("response");
        let versions = discover["result"]["supportedVersions"]
            .as_array()
            .expect("supported versions");
        assert!(versions.iter().any(|value| value == "2026-07-28"));
        assert_eq!(discover["result"]["resultType"], "complete");

        let modern = handle_message(
            &mut session,
            request(
                3,
                "tools/list",
                json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" } }),
            ),
        )
        .expect("response");
        assert_eq!(modern["result"]["resultType"], "complete");
        assert_eq!(modern["result"]["ttlMs"], 0);
        assert_eq!(modern["result"]["cacheScope"], "private");
    }

    #[test]
    fn lists_m2_tools() {
        let mut session = Session::new();
        let response =
            handle_message(&mut session, request(2, "tools/list", json!({}))).expect("response");
        let tools = response["result"]["tools"].as_array().expect("tools");
        assert_eq!(tools.len(), 112);
        let names: Vec<&str> = tools
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert!(names.contains(&"doc_create"));
        assert!(names.contains(&"layer_add"));
        assert!(names.contains(&"ellipse_add"));
        assert!(names.contains(&"particle_add"));
        assert!(names.contains(&"path_add"));
        assert!(names.contains(&"image_add"));
        assert!(names.contains(&"text_add"));
        assert!(names.contains(&"text_split"));
        assert!(names.contains(&"text_reflow"));
        assert!(names.contains(&"effect_add"));
        assert!(names.contains(&"filter_add"));
        assert!(names.contains(&"mask_set"));
        assert!(names.contains(&"transform_set"));
        assert!(names.contains(&"undo"));
        assert!(names.contains(&"redo"));
        assert!(names.contains(&"job_status"));
        assert!(names.contains(&"layer_update"));
        assert!(names.contains(&"effect_update"));
        assert!(names.contains(&"filter_update"));
        assert!(names.contains(&"render_preview"));
        assert!(names.contains(&"render_export"));
    }

    #[test]
    fn design_plan_applies_atomically_and_qa_passes() {
        let workspace = temp_workspace("design-plan");
        std::fs::create_dir_all(workspace.join("assets")).unwrap();
        std::fs::write(workspace.join("assets/test.png"), b"placeholder").unwrap();
        let mut session = Session::with_workspace(&workspace);
        let plan = json!({
            "width": 320,
            "height": 200,
            "frames": 30,
            "fps": "30/1",
            "background": "#080A0D",
            "shots": [{
                "id": "intro",
                "start_frame": 0,
                "end_frame": 30,
                "background": "#101216",
                "elements": [
                    { "id": "title", "kind": "text", "x": 20, "y": 20, "w": 280, "h": 50,
                      "text": "UNITY", "size": 24, "color": "#F2EFE6" },
                    { "id": "card", "kind": "rect", "x": 20, "y": 90, "w": 120, "h": 80,
                      "fill": "#D7FF3F" },
                    { "id": "still", "kind": "image", "x": 160, "y": 90, "w": 120, "h": 80,
                      "src": "assets/test.png" }
                ]
            }]
        });

        let planned = call_json(&mut session, 10, "design_plan", json!({ "plan": plan }));
        assert_eq!(planned["summary"]["layerCount"], 4);
        assert!(planned["warnings"].as_array().is_some());

        let applied = call_json(&mut session, 11, "design_apply", json!({ "plan": plan }));
        assert!(applied["revision"].as_u64().unwrap_or(0) >= 1);
        assert_eq!(applied["summary"]["layerCount"], 4);

        let summary = call_json(&mut session, 12, "design_summary", json!({}));
        assert_eq!(summary["summary"]["width"], 320);
        let qa = call_json(&mut session, 13, "design_qa", json!({}));
        assert_eq!(qa["ok"], true);

        let revised = call_json(
            &mut session,
            15,
            "shot_compose",
            json!({
                "shot": {
                    "id": "intro",
                    "start_frame": 0,
                    "end_frame": 30,
                    "background": "#101216",
                    "elements": [
                        { "id": "revised", "kind": "rect", "x": 20, "y": 20,
                          "w": 180, "h": 100, "fill": "#D7FF3F" }
                    ]
                }
            }),
        );
        assert_eq!(revised["shot"], "intro");
        assert_eq!(revised["summary"]["layerCount"], 2);
    }

    #[test]
    fn stores_a_keyed_path_mask() {
        let mut session = Session::new();
        call_json(
            &mut session,
            140,
            "doc_create",
            json!({ "width": 320, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            141,
            "timeline_set_duration",
            json!({ "frames": 60, "fps": "30/1" }),
        );
        call_json(
            &mut session,
            142,
            "layer_add",
            json!({ "id": "field", "x": 0, "y": 0, "w": 320, "h": 200, "fill": "#FFFFFF" }),
        );
        let masked = call_json(
            &mut session,
            143,
            "mask_set",
            json!({
                "layer_id": "field", "frame": 0,
                "mask": { "shape": "path", "points": [[10.0, 10.0], [100.0, 20.0], [50.0, 80.0]] }
            }),
        );
        assert_eq!(masked["layer"]["mask_keys"][0]["frame"], 0);
    }

    #[test]
    fn updates_particle_and_path_parameters() {
        let mut session = Session::new();
        call_json(
            &mut session,
            120,
            "doc_create",
            json!({ "width": 320, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            121,
            "timeline_set_duration",
            json!({ "frames": 60, "fps": "30/1" }),
        );
        call_json(
            &mut session,
            122,
            "particle_add",
            json!({
                "id": "field", "x": 0, "y": 0, "w": 320, "h": 200, "count": 100, "seed": 1
            }),
        );
        let updated = call_json(
            &mut session,
            123,
            "layer_update",
            json!({
                "layer_id": "field",
                "particle": { "count": 500, "seed": 9, "size_max": 2.0, "speed_y": -0.05 }
            }),
        );
        assert_eq!(updated["layer"]["particle"]["count"], 500);
        assert_eq!(updated["layer"]["particle"]["seed"], 9);

        call_json(
            &mut session,
            124,
            "path_add",
            json!({
                "id": "line", "x": 0, "y": 0, "w": 320, "h": 200,
                "points": [[0.1, 0.8], [0.5, 0.2], [0.9, 0.8]], "stroke": "#FFFFFF", "width": 2
            }),
        );
        let updated = call_json(
            &mut session,
            125,
            "layer_update",
            json!({
                "layer_id": "line",
                "path": { "points": [[0.2, 0.7], [0.5, 0.3], [0.8, 0.7]], "width": 6.0, "progress": 0.5 }
            }),
        );
        assert_eq!(updated["layer"]["path"]["width"], 6.0);
        assert_eq!(updated["layer"]["path"]["progress"], 0.5);
    }

    #[test]
    fn adds_path_and_keys_progress() {
        let mut session = Session::new();
        call_json(
            &mut session,
            110,
            "doc_create",
            json!({ "width": 320, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            1101,
            "timeline_set_duration",
            json!({ "frames": 60, "fps": "30/1" }),
        );
        let path = call_json(
            &mut session,
            111,
            "path_add",
            json!({
                "id": "line", "x": 0, "y": 0, "w": 320, "h": 200,
                "points": [[0.1, 0.8], [0.3, 0.2], [0.6, 0.6], [0.9, 0.3]],
                "stroke": "#FFFFFF", "width": 4
            }),
        );
        assert_eq!(path["layer"]["kind"], "path");
        call_json(
            &mut session,
            112,
            "keyframe_set",
            json!({
                "layer_id": "line", "property": "path_progress", "frame": 0, "value": 0
            }),
        );
        call_json(
            &mut session,
            113,
            "keyframe_set",
            json!({
                "layer_id": "line", "property": "path_progress", "frame": 30, "value": 1
            }),
        );
        let doc = call_json(&mut session, 114, "doc_get", json!({}));
        assert_eq!(doc["document"]["composition"]["layers"][0]["kind"], "path");
    }

    #[test]
    fn reflows_a_text_group() {
        let mut session = Session::new();
        call_json(
            &mut session,
            130,
            "doc_create",
            json!({ "width": 320, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            131,
            "text_add",
            json!({
                "id": "line", "x": 20, "y": 40, "w": 280, "h": 80,
                "text": "AB", "size": 60, "font": "Arial", "color": "#FFFFFF"
            }),
        );
        let split = call_json(
            &mut session,
            132,
            "text_split",
            json!({
                "layer_id": "line", "mode": "chars", "group": true
            }),
        );
        assert_eq!(split["count"], 2);
        let group_id = split["group"]["id"].as_str().unwrap();
        let reflow = call_json(
            &mut session,
            133,
            "text_reflow",
            json!({
                "group_id": group_id, "advance": 40.0
            }),
        );
        assert_eq!(reflow["count"], 2);
    }

    #[test]
    fn splits_text_into_glyph_layers() {
        let mut session = Session::new();
        call_json(
            &mut session,
            100,
            "doc_create",
            json!({ "width": 320, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            101,
            "text_add",
            json!({
                "id": "line", "x": 20, "y": 40, "w": 280, "h": 80,
                "text": "AB", "size": 60, "font": "Arial", "color": "#FFFFFF"
            }),
        );
        let split = call_json(
            &mut session,
            102,
            "text_split",
            json!({
                "layer_id": "line", "mode": "chars", "group": false
            }),
        );
        assert_eq!(split["count"], 2);
        assert_eq!(split["children"][0], "line-g0");
        let doc = call_json(&mut session, 103, "doc_get", json!({}));
        assert_eq!(
            doc["document"]["composition"]["layers"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn creates_and_reads_udep_project() {
        let workspace = temp_workspace("udep-mcp");
        std::fs::create_dir_all(workspace.join("proj/assets/images")).unwrap();
        std::fs::write(
            workspace.join("proj/assets/images/plate.png"),
            b"placeholder",
        )
        .unwrap();
        let mut session = Session::with_workspace(&workspace);
        let plan = json!({
            "name": "UDEP test",
            "width": 320,
            "height": 200,
            "frames": 60,
            "shots": [
                { "id": "intro", "start_frame": 0, "end_frame": 30,
                  "elements": [{ "id": "a", "kind": "rect", "x": 10, "y": 10,
                                 "w": 100, "h": 50, "fill": "#D7FF3F" }] },
                { "id": "body", "start_frame": 30, "end_frame": 60,
                  "elements": [{ "id": "b", "kind": "text", "x": 10, "y": 60,
                                 "w": 200, "h": 40, "text": "BODY", "size": 20,
                                 "color": "#FFFFFF" }] }
            ]
        });

        let created = call_json(
            &mut session,
            20,
            "project_create",
            json!({ "path": "proj/design.udep", "plan": plan }),
        );
        assert_eq!(created["shots"].as_array().unwrap().len(), 2);
        assert_eq!(created["assetCount"], 1);

        let opened = call_json(
            &mut session,
            21,
            "project_open",
            json!({ "path": "proj/design.udep" }),
        );
        assert_eq!(opened["meta"]["name"], "UDEP test");

        let index = call_json(
            &mut session,
            22,
            "project_index",
            json!({ "path": "proj/design.udep" }),
        );
        assert_eq!(index["shots"][1]["id"], "body");

        let shot = call_json(
            &mut session,
            23,
            "project_shot",
            json!({ "path": "proj/design.udep", "shot_id": "body" }),
        );
        assert_eq!(shot["shot"]["elements"][0]["text"], "BODY");

        let patched = call_json(
            &mut session,
            24,
            "project_shot_patch",
            json!({
                "path": "proj/design.udep",
                "shot_id": "body",
                "shot": {
                    "id": "body",
                    "start_frame": 30,
                    "end_frame": 60,
                    "elements": [{ "id": "b", "kind": "text", "x": 10, "y": 60,
                                   "w": 200, "h": 40, "text": "PATCHED", "size": 20,
                                   "color": "#FFFFFF" }]
                }
            }),
        );
        assert_eq!(patched["generation"], 2);
        let reopened = call_json(
            &mut session,
            25,
            "project_shot",
            json!({ "path": "proj/design.udep", "shot_id": "body" }),
        );
        assert_eq!(reopened["shot"]["elements"][0]["text"], "PATCHED");

        let asset_id = created["assets"][0]["asset_id"]
            .as_str()
            .unwrap()
            .to_string();
        std::fs::rename(
            workspace.join("proj/assets/images/plate.png"),
            workspace.join("proj/assets/images/plate2.png"),
        )
        .unwrap();
        let relinked = call_json(
            &mut session,
            26,
            "project_assets_relink",
            json!({
                "path": "proj/design.udep",
                "asset_id": asset_id,
                "new_path": "assets/images/plate2.png"
            }),
        );
        assert_eq!(relinked["asset"]["stored_path"], "assets/images/plate2.png");

        let committed = call_json(
            &mut session,
            27,
            "project_commit",
            json!({ "path": "proj/design.udep" }),
        );
        assert!(committed["generation"].as_u64().unwrap_or(0) >= 4);

        let exported = call_json(
            &mut session,
            28,
            "project_export_json",
            json!({ "path": "proj/design.udep", "json_path": "proj/export/plan.json" }),
        );
        assert_eq!(exported["shots"], 2);
        assert!(workspace.join("proj/export/plan.json").is_file());

        let imported = call_json(
            &mut session,
            29,
            "project_import_json",
            json!({ "path": "proj/imported.udep", "json_path": "proj/export/plan.json" }),
        );
        assert_eq!(imported["shots"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn saves_document_snapshot_and_checkouts_exactly() {
        let workspace = temp_workspace("udep-save");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            30,
            "doc_create",
            json!({ "width": 320, "height": 200, "background": "#080A0D" }),
        );
        call_json(
            &mut session,
            31,
            "layer_add",
            json!({ "id": "box", "x": 10, "y": 10, "w": 100, "h": 50, "fill": "#D7FF3F" }),
        );
        call_json(
            &mut session,
            32,
            "effect_add",
            json!({ "layer_id": "box", "type": "dropShadow" }),
        );
        let saved = call_json(
            &mut session,
            33,
            "project_save",
            json!({ "path": "proj/snapshot.udep" }),
        );
        assert_eq!(saved["shots"].as_array().unwrap().len(), 1);

        let checked_out = call_json(
            &mut session,
            34,
            "project_checkout",
            json!({ "path": "proj/snapshot.udep" }),
        );
        assert_eq!(checked_out["fromSnapshot"], true);
        let document = session.doc.as_ref().expect("document");
        assert_eq!(document.layers()[0].effects.len(), 1);
    }

    #[test]
    fn design_plan_rejects_unmarked_asset_reuse() {
        let mut session = Session::new();
        let plan = json!({
            "width": 320,
            "height": 200,
            "frames": 10,
            "shots": [{
                "id": "s",
                "start_frame": 0,
                "end_frame": 10,
                "elements": [
                    { "id": "a", "kind": "image", "x": 0, "y": 0, "w": 100, "h": 100,
                      "src": "assets/same.png" },
                    { "id": "b", "kind": "image", "x": 100, "y": 0, "w": 100, "h": 100,
                      "src": "assets/same.png" }
                ]
            }]
        });
        let response = handle_message(
            &mut session,
            request(
                14,
                "tools/call",
                json!({ "name": "design_plan", "arguments": { "plan": plan } }),
            ),
        )
        .expect("response");
        assert_eq!(response["result"]["isError"], true);
        let text = response["result"]["content"][0]["text"]
            .as_str()
            .expect("text");
        assert!(text.contains("asset_reuse"), "{text}");
    }

    #[test]
    fn design_plan_rejects_absolute_asset_path() {
        let workspace = temp_workspace("design-absolute");
        let mut session = Session::with_workspace(&workspace);
        let plan = json!({
            "width": 320,
            "height": 200,
            "frames": 10,
            "shots": [{
                "id": "s",
                "start_frame": 0,
                "end_frame": 10,
                "elements": [
                    { "id": "a", "kind": "image", "x": 0, "y": 0, "w": 100, "h": 100,
                      "src": "/tmp/outside.png" }
                ]
            }]
        });
        let response = handle_message(
            &mut session,
            request(
                16,
                "tools/call",
                json!({ "name": "design_plan", "arguments": { "plan": plan } }),
            ),
        )
        .expect("response");
        assert_eq!(response["result"]["isError"], true);
        let text = response["result"]["content"][0]["text"]
            .as_str()
            .expect("text");
        assert!(text.contains("asset_path_not_relative"), "{text}");
    }

    #[test]
    fn creates_document_and_adds_layer() {
        let mut session = Session::new();
        let create = handle_message(
            &mut session,
            request(
                3,
                "tools/call",
                json!({
                    "name": "doc_create",
                    "arguments": { "width": 320, "height": 200, "background": "#F2F2EC" }
                }),
            ),
        )
        .expect("create response");
        assert_eq!(create["result"]["isError"], false);

        let add = handle_message(
            &mut session,
            request(
                4,
                "tools/call",
                json!({
                    "name": "layer_add",
                    "arguments": { "id": "bar", "x": 20, "y": 20, "w": 120, "h": 40, "fill": "#20241C" }
                }),
            ),
        )
        .expect("add response");
        assert_eq!(add["result"]["isError"], false);

        let ellipse = handle_message(
            &mut session,
            request(
                6,
                "tools/call",
                json!({
                    "name": "ellipse_add",
                    "arguments": {
                        "id": "dot", "x": 180, "y": 40, "w": 60, "h": 60,
                        "fill": "#B45A3C", "opacity": 0.5, "blend": "multiply"
                    }
                }),
            ),
        )
        .expect("ellipse response");
        assert_eq!(ellipse["result"]["isError"], false);

        let particles = handle_message(
            &mut session,
            request(
                61,
                "tools/call",
                json!({
                    "name": "particle_add",
                    "arguments": {
                        "id": "field", "x": 0, "y": 0, "w": 320, "h": 200,
                        "count": 20000, "seed": 7, "colors": ["#BFE8FF", "#FFD59A"]
                    }
                }),
            ),
        )
        .expect("particle response");
        assert_eq!(particles["result"]["isError"], false);
        let particles_text = particles["result"]["content"][0]["text"]
            .as_str()
            .expect("particle text");
        let particles_json: Value = serde_json::from_str(particles_text).expect("particle json");
        assert_eq!(particles_json["layer"]["kind"], "particle");
        assert_eq!(particles_json["layer"]["particle"]["count"], 20000);

        let text_layer = handle_message(
            &mut session,
            request(
                7,
                "tools/call",
                json!({
                    "name": "text_add",
                    "arguments": {
                        "id": "title", "x": 20, "y": 120, "w": 280, "h": 60,
                        "text": "UDE M2", "size": 24, "font": "Arial",
                        "color": "#20241C", "weight": 600, "align": "center"
                    }
                }),
            ),
        )
        .expect("text response");
        assert_eq!(text_layer["result"]["isError"], false);

        let effect_layer = handle_message(
            &mut session,
            request(
                8,
                "tools/call",
                json!({
                    "name": "effect_add",
                    "arguments": {
                        "layer_id": "bar", "type": "dropShadow",
                        "color": "#000000", "opacity": 0.4, "distance": 6, "size": 8
                    }
                }),
            ),
        )
        .expect("effect response");
        assert_eq!(effect_layer["result"]["isError"], false);

        let gradient = handle_message(
            &mut session,
            request(
                10,
                "tools/call",
                json!({
                    "name": "effect_add",
                    "arguments": {
                        "layer_id": "title", "type": "gradientOverlay",
                        "opacity": 0.4,
                        "gradient": { "angle": 45, "stops": ["#B45A3C", "#20241C"] }
                    }
                }),
            ),
        )
        .expect("gradient effect response");
        assert_eq!(gradient["result"]["isError"], false);

        let mask = handle_message(
            &mut session,
            request(
                11,
                "tools/call",
                json!({
                    "name": "mask_set",
                    "arguments": {
                        "layer_id": "bar",
                        "mask": {
                            "shape": "rect", "x": 20, "y": 20, "w": 60, "h": 40,
                            "feather": 4, "invert": false, "opacity": 0.8
                        }
                    }
                }),
            ),
        )
        .expect("mask response");
        assert_eq!(mask["result"]["isError"], false);

        let transform = handle_message(
            &mut session,
            request(
                12,
                "tools/call",
                json!({
                    "name": "transform_set",
                    "arguments": {
                        "layer_id": "dot",
                        "scale_x": 1.2, "scale_y": 0.8,
                        "rotation": 15, "anchor_x": 0.5, "anchor_y": 0.5
                    }
                }),
            ),
        )
        .expect("transform response");
        assert_eq!(transform["result"]["isError"], false, "{transform}");

        let filter = handle_message(
            &mut session,
            request(
                9,
                "tools/call",
                json!({
                    "name": "filter_add",
                    "arguments": { "type": "posterize", "levels": 6 }
                }),
            ),
        )
        .expect("filter response");
        assert_eq!(filter["result"]["isError"], false);

        let get = handle_message(
            &mut session,
            request(
                5,
                "tools/call",
                json!({ "name": "doc_get", "arguments": {} }),
            ),
        )
        .expect("get response");
        let text = get["result"]["content"][0]["text"].as_str().expect("text");
        let value: Value = serde_json::from_str(text).expect("json");
        assert_eq!(
            value["document"]["composition"]["layers"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        assert_eq!(
            value["document"]["composition"]["layers"][1]["kind"],
            "ellipse"
        );
        assert_eq!(
            value["document"]["composition"]["layers"][1]["blend"],
            "multiply"
        );
        assert_eq!(
            value["document"]["composition"]["layers"][2]["kind"],
            "particle"
        );
        assert_eq!(
            value["document"]["composition"]["layers"][3]["kind"],
            "text"
        );
        assert_eq!(
            value["document"]["composition"]["layers"][0]["effects"][0]["effect"]["type"],
            "dropShadow"
        );
        assert_eq!(
            value["document"]["composition"]["layers"][0]["mask"]["shape"],
            "rect"
        );
        assert_eq!(
            value["document"]["composition"]["layers"][1]["transform"]["rotation"],
            15.0
        );
        assert_eq!(
            value["document"]["composition"]["filters"][0]["filter"]["type"],
            "posterize"
        );
    }

    #[test]
    fn updates_layers_effects_and_filters_in_place() {
        let mut session = Session::new();
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 100, "height": 100, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 10, "y": 10, "w": 40, "h": 30, "fill": "#C83232" }),
        );
        let with_effect = call_json(
            &mut session,
            3,
            "effect_add",
            json!({ "layer_id": "a", "type": "dropShadow", "color": "#000000", "opacity": 0.5, "distance": 4, "size": 3 }),
        );
        let effect_id = with_effect["layer"]["effects"][0]["id"]
            .as_str()
            .expect("effect id")
            .to_string();
        let updated = call_json(
            &mut session,
            4,
            "effect_update",
            json!({
                "layer_id": "a",
                "effect_id": effect_id,
                "patch": { "opacity": 0.2, "distance": 2 }
            }),
        );
        assert_eq!(updated["effect"]["id"], effect_id);
        let patched_opacity = updated["effect"]["effect"]["opacity"]
            .as_f64()
            .expect("opacity");
        assert!((patched_opacity - 0.2).abs() < 1e-6);
        assert_eq!(updated["effectCount"], 1);

        call_json(
            &mut session,
            5,
            "effect_remove",
            json!({ "layer_id": "a", "effect_id": effect_id }),
        );
        let after_remove = call_json(&mut session, 6, "doc_get", json!({}));
        assert_eq!(
            after_remove["document"]["composition"]["layers"][0]["effects"]
                .as_array()
                .unwrap()
                .len(),
            0
        );

        let updated_layer = call_json(
            &mut session,
            7,
            "layer_update",
            json!({
                "layer_id": "a", "fill": "#3264C8", "opacity": 0.5, "visible": false,
                "x": 12, "y": 14, "w": 50, "h": 36
            }),
        );
        assert_eq!(updated_layer["layer"]["fill"], "#3264C8");
        assert_eq!(updated_layer["layer"]["opacity"], 0.5);
        assert_eq!(updated_layer["layer"]["visible"], false);

        let filter = call_json(
            &mut session,
            8,
            "filter_add",
            json!({ "type": "blur", "radius": 2 }),
        );
        let filter_id = filter["filters"][0]["id"]
            .as_str()
            .expect("filter id")
            .to_string();
        let filter_updated = call_json(
            &mut session,
            9,
            "filter_update",
            json!({ "filter_id": filter_id, "patch": { "radius": 5 } }),
        );
        assert_eq!(
            filter_updated["filter"]["filter"]["radius"]
                .as_f64()
                .expect("radius"),
            5.0
        );
        call_json(
            &mut session,
            10,
            "filter_remove",
            json!({ "filter_id": filter_id }),
        );

        call_json(
            &mut session,
            11,
            "layer_duplicate",
            json!({ "layer_id": "a" }),
        );
        call_json(
            &mut session,
            12,
            "layer_reorder",
            json!({ "layer_id": "a-copy", "index": 0 }),
        );
        let state = call_json(&mut session, 13, "doc_get", json!({}));
        assert_eq!(
            state["document"]["composition"]["layers"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        call_json(
            &mut session,
            14,
            "layer_delete",
            json!({ "layer_id": "a-copy" }),
        );
        let state = call_json(&mut session, 15, "doc_get", json!({}));
        assert_eq!(
            state["document"]["composition"]["layers"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn sets_duration_and_keyframes() {
        let mut session = Session::new();
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 100, "height": 100, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 0, "y": 0, "w": 10, "h": 10, "fill": "#000000" }),
        );
        let duration = call_json(
            &mut session,
            3,
            "timeline_set_duration",
            json!({ "frames": 10, "fps": "24/1" }),
        );
        assert_eq!(duration["frames"], 10);
        call_json(
            &mut session,
            4,
            "keyframe_set",
            json!({ "layer_id": "a", "property": "x", "frame": 0, "value": 0 }),
        );
        call_json(
            &mut session,
            5,
            "keyframe_set",
            json!({ "layer_id": "a", "property": "x", "frame": 9, "value": 90, "easing": "easeInOut" }),
        );
        let list = call_json(&mut session, 6, "keyframe_list", json!({ "layer_id": "a" }));
        assert_eq!(list["frames"], 10);
        assert_eq!(
            list["tracks"][0]["keyframes"]["x"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        call_json(
            &mut session,
            7,
            "keyframe_remove",
            json!({ "layer_id": "a", "property": "x", "frame": 9 }),
        );
        call_json(
            &mut session,
            8,
            "layer_timing_set",
            json!({ "layer_id": "a", "start_frame": 2, "end_frame": 8 }),
        );
        let state = call_json(&mut session, 9, "doc_get", json!({}));
        assert_eq!(
            state["document"]["composition"]["layers"][0]["timing"]["start_frame"],
            2
        );
        call_json(
            &mut session,
            10,
            "audio_set",
            json!({ "src": "tone.wav", "volume": 0.5 }),
        );
        let with_audio = call_json(&mut session, 11, "doc_get", json!({}));
        assert_eq!(
            with_audio["document"]["composition"]["audio_tracks"][0]["volume"],
            0.5
        );
        call_json(&mut session, 12, "audio_clear", json!({}));
        let cleared = call_json(&mut session, 13, "doc_get", json!({}));
        assert!(
            cleared["document"]["composition"]["audio_tracks"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn undo_redo_autosave_and_recover() {
        let workspace = temp_workspace("history");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 120, "height": 80, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 10, "y": 10, "w": 20, "h": 20, "fill": "#C83232" }),
        );
        let state = call_json(&mut session, 3, "doc_get", json!({}));
        assert_eq!(state["revision"], 1);
        assert_eq!(state["canUndo"], true);

        let undone = call_json(&mut session, 4, "undo", json!({}));
        assert_eq!(undone["layerCount"], 0);
        let redone = call_json(&mut session, 5, "redo", json!({}));
        assert_eq!(redone["layerCount"], 1);

        let autosave = workspace.join("cache").join("autosave.json");
        assert!(autosave.exists(), "autosave should be written after edits");

        let mut recovered = Session::with_workspace(&workspace);
        let recovered_state = call_json(&mut recovered, 6, "doc_recover", json!({}));
        assert_eq!(recovered_state["layerCount"], 1);

        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn job_queue_enforces_budget() {
        let queue = JobQueue::default();
        for i in 0..16 {
            queue.create("png", &format!("cache/job-{i}.png")).expect("within budget");
        }
        assert!(queue.create("png", "cache/overflow.png").is_err());
    }

    #[test]
    fn job_queue_exposes_state_and_cancellation() {
        let queue = JobQueue::default();
        let (id, cancelled, _children) = queue.create("png", "cache/job.png").expect("job");
        assert_eq!(queue.get(&id).unwrap()["state"], "queued");
        queue.update(&id, "running", 0.5, 10, None);
        assert_eq!(queue.get(&id).unwrap()["progress"], 0.5);
        let stopped = queue.cancel(&id).unwrap();
        assert_eq!(stopped["state"], "cancelled");
        assert!(cancelled.load(Ordering::SeqCst));
        assert_eq!(queue.list().len(), 1);
        assert!(queue.get("missing").is_none());
    }

    #[test]
    #[ignore = "requires a GPU and FFMPEG_PATH"]
    fn video_export_job_completes() {
        if std::env::var("FFMPEG_PATH").is_err() {
            eprintln!("skip: FFMPEG_PATH is not set");
            return;
        }
        let workspace = temp_workspace("video");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 120, "height": 80, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 10, "y": 10, "w": 20, "h": 20, "fill": "#C83232" }),
        );
        call_json(
            &mut session,
            3,
            "timeline_set_duration",
            json!({ "frames": 6, "fps": "12/1" }),
        );
        call_json(
            &mut session,
            4,
            "keyframe_set",
            json!({ "layer_id": "a", "property": "x", "frame": 0, "value": 10 }),
        );
        call_json(
            &mut session,
            5,
            "keyframe_set",
            json!({ "layer_id": "a", "property": "x", "frame": 5, "value": 80 }),
        );
        let started = call_json(
            &mut session,
            6,
            "video_export",
            json!({ "format": "mp4", "scale": 0.5, "path": "cache/video.mp4" }),
        );
        let id = started["jobId"].as_str().expect("job id").to_string();
        let mut state = String::new();
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let status = call_json(&mut session, 7, "job_status", json!({ "id": id }));
            state = status["job"]["state"].as_str().unwrap_or("").to_string();
            if state == "succeeded" || state == "failed" || state == "cancelled" {
                break;
            }
        }
        assert_eq!(state, "succeeded");
        let path = workspace.join("cache").join("video.mp4");
        assert!(path.exists());
        let size = std::fs::metadata(path).unwrap().len();
        assert!(size > 0);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    #[ignore = "requires a GPU and FFMPEG_PATH"]
    fn video_export_with_audio_and_frame_cache() {
        let Ok(ffmpeg) = std::env::var("FFMPEG_PATH") else {
            eprintln!("skip: FFMPEG_PATH is not set");
            return;
        };
        let workspace = temp_workspace("video-audio");
        let audio = workspace.join("tone.wav");
        let status = std::process::Command::new(&ffmpeg)
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.5",
                "-ar",
                "44100",
            ])
            .arg(&audio)
            .status()
            .expect("generate audio");
        assert!(status.success());
        let audio2 = workspace.join("tone2.wav");
        let status = std::process::Command::new(&ffmpeg)
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=660:duration=0.5",
                "-ar",
                "44100",
            ])
            .arg(&audio2)
            .status()
            .expect("generate audio 2");
        assert!(status.success());

        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 80, "height": 60, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 10, "y": 10, "w": 20, "h": 20, "fill": "#C83232" }),
        );
        call_json(
            &mut session,
            3,
            "timeline_set_duration",
            json!({ "frames": 6, "fps": "12/1" }),
        );
        call_json(
            &mut session,
            4,
            "keyframe_set",
            json!({ "layer_id": "a", "property": "x", "frame": 0, "value": 10 }),
        );
        call_json(
            &mut session,
            5,
            "keyframe_set",
            json!({ "layer_id": "a", "property": "x", "frame": 5, "value": 50 }),
        );
        call_json(
            &mut session,
            6,
            "audio_set",
            json!({ "src": "tone.wav", "volume": 0.5 }),
        );
        call_json(
            &mut session,
            60,
            "audio_add",
            json!({ "id": "audio-2", "src": "tone2.wav", "offset_frames": 2, "volume": 0.3 }),
        );
        let audio_list = call_json(&mut session, 61, "audio_list", json!({}));
        assert_eq!(audio_list["audioTracks"].as_array().unwrap().len(), 2);
        let started = call_json(
            &mut session,
            7,
            "video_export",
            json!({
                "format": "mp4", "scale": 0.5, "workers": 2, "cache": true,
                "path": "cache/audio.mp4"
            }),
        );
        let id = started["jobId"].as_str().expect("job id").to_string();
        let frames_dir = started["framesDir"]
            .as_str()
            .expect("frames dir")
            .to_string();
        let mut state = String::new();
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let status = call_json(&mut session, 8, "job_status", json!({ "id": id }));
            state = status["job"]["state"].as_str().unwrap_or("").to_string();
            if state == "succeeded" || state == "failed" || state == "cancelled" {
                break;
            }
        }
        assert_eq!(state, "succeeded");
        assert!(workspace.join("cache").join("audio.mp4").exists());
        let cached = std::fs::read_dir(&frames_dir).unwrap().count();
        assert_eq!(cached, 6);

        let proxy = call_json(
            &mut session,
            62,
            "proxy_export",
            json!({ "format": "mp4", "scale": 0.25, "path": "cache/proxy.mp4" }),
        );
        let proxy_id = proxy["jobId"].as_str().expect("proxy id").to_string();
        let mut proxy_state = String::new();
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let status = call_json(&mut session, 63, "job_status", json!({ "id": proxy_id }));
            proxy_state = status["job"]["state"].as_str().unwrap_or("").to_string();
            if proxy_state == "succeeded" || proxy_state == "failed" || proxy_state == "cancelled" {
                break;
            }
        }
        assert_eq!(proxy_state, "succeeded");
        assert!(workspace.join("cache").join("proxy.mp4").exists());
        assert!(workspace.join("cache").join("proxy.proxy.json").exists());
        let resumed = call_json(&mut session, 64, "job_resume", json!({ "id": id }));
        let inner = resumed["result"]["content"][0]["text"]
            .as_str()
            .expect("resume text");
        let resumed_report: Value = serde_json::from_str(inner).expect("resume json");
        assert_eq!(resumed_report["cache"], true);
        let resumed_id = resumed_report["jobId"]
            .as_str()
            .expect("resume job")
            .to_string();
        let mut resumed_state = String::new();
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let status = call_json(&mut session, 65, "job_status", json!({ "id": resumed_id }));
            resumed_state = status["job"]["state"].as_str().unwrap_or("").to_string();
            if resumed_state == "succeeded"
                || resumed_state == "failed"
                || resumed_state == "cancelled"
            {
                break;
            }
        }
        assert_eq!(resumed_state, "succeeded");
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    #[ignore = "requires a GPU and FFMPEG_PATH"]
    fn video_export_webm_and_gif() {
        if std::env::var("FFMPEG_PATH").is_err() {
            eprintln!("skip: FFMPEG_PATH is not set");
            return;
        }
        let workspace = temp_workspace("video-codecs");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 64, "height": 48, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 10, "y": 10, "w": 20, "h": 20, "fill": "#C83232" }),
        );
        call_json(
            &mut session,
            3,
            "timeline_set_duration",
            json!({ "frames": 2, "fps": "12/1" }),
        );
        for (index, format) in ["webm", "gif"].iter().enumerate() {
            let started = call_json(
                &mut session,
                4 + index as u64,
                "video_export",
                json!({
                    "format": format, "workers": 1, "cache": false,
                    "path": format!("cache/codec.{format}")
                }),
            );
            let id = started["jobId"].as_str().expect("job id").to_string();
            let mut state = String::new();
            for _ in 0..200 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                let status = call_json(
                    &mut session,
                    10 + index as u64,
                    "job_status",
                    json!({ "id": id }),
                );
                state = status["job"]["state"].as_str().unwrap_or("").to_string();
                if state == "succeeded" || state == "failed" || state == "cancelled" {
                    break;
                }
            }
            assert_eq!(state, "succeeded", "{format} failed: {state}");
            assert!(
                workspace
                    .join("cache")
                    .join(format!("codec.{format}"))
                    .exists()
            );
        }
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn group_and_precomp_render() {
        let workspace = temp_workspace("group-precomp");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 100, "height": 100, "background": "#FFFFFF" }),
        );
        for (id, x) in [("a", 10), ("b", 40)] {
            call_json(
                &mut session,
                2,
                "layer_add",
                json!({ "id": id, "x": x, "y": 20, "w": 30, "h": 30, "fill": "#3366CC" }),
            );
        }
        call_json(
            &mut session,
            3,
            "group_add",
            json!({ "id": "g", "name": "group", "layer_ids": ["a", "b"] }),
        );
        call_json(
            &mut session,
            4,
            "effect_add",
            json!({ "layer_id": "g", "type": "dropShadow", "opacity": 0.4 }),
        );
        call_json(
            &mut session,
            5,
            "layer_update",
            json!({ "layer_id": "g", "transform": { "scale_x": 1.2, "scale_y": 1.2 } }),
        );
        let group_render = call_json(
            &mut session,
            6,
            "render_preview",
            json!({ "path": "cache/group.png" }),
        );
        assert!(group_render["bytes"].as_u64().unwrap() > 0);

        call_json(&mut session, 7, "precomp_add", json!({ "group_id": "g" }));
        let listed = call_json(&mut session, 8, "precomp_list", json!({}));
        assert_eq!(listed["precomps"].as_array().unwrap().len(), 1);
        let precomp_render = call_json(
            &mut session,
            9,
            "render_preview",
            json!({ "path": "cache/precomp.png" }),
        );
        assert!(precomp_render["bytes"].as_u64().unwrap() > 0);
        assert!(workspace.join("cache").join("precomp.png").exists());

        let ungrouped = call_json(
            &mut session,
            10,
            "precomp_ungroup",
            json!({ "layer_id": "g" }),
        );
        assert_eq!(ungrouped["moved"].as_u64().unwrap(), 2);
        let listed_again = call_json(&mut session, 11, "precomp_list", json!({}));
        assert!(listed_again["precomps"].as_array().unwrap().is_empty());
        let group_again = call_json(
            &mut session,
            12,
            "render_preview",
            json!({ "path": "cache/group-again.png" }),
        );
        assert!(group_again["bytes"].as_u64().unwrap() > 0);

        let snapshot = workspace.join("cache").join("snapshot.json");
        std::fs::write(
            &snapshot,
            serde_json::to_string(session.require_doc().unwrap()).unwrap(),
        )
        .unwrap();
        let worker_out = workspace.join("cache").join("worker.png");
        render_frame_file(&snapshot, &worker_out, 0, 1.0, &workspace).unwrap();
        assert!(worker_out.exists());
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    #[ignore = "requires a GPU and FFMPEG_PATH"]
    fn video_asset_frame_decoding() {
        let Ok(ffmpeg) = std::env::var("FFMPEG_PATH") else {
            eprintln!("skip: FFMPEG_PATH is not set");
            return;
        };
        let workspace = temp_workspace("video-asset");
        let source = workspace.join("clip.mp4");
        let status = std::process::Command::new(&ffmpeg)
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=64x48:d=1",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&source)
            .status()
            .expect("generate video");
        assert!(status.success());

        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 100, "height": 100, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "timeline_set_duration",
            json!({ "frames": 10, "fps": "12/1" }),
        );
        call_json(
            &mut session,
            3,
            "video_add",
            json!({
                "id": "clip", "x": 10, "y": 10, "w": 80, "h": 80,
                "src": "clip.mp4", "fps": "12/1"
            }),
        );
        let rendered = call_json(
            &mut session,
            4,
            "render_preview",
            json!({ "frame": 3, "path": "cache/video-frame.png" }),
        );
        assert!(rendered["bytes"].as_u64().unwrap() > 0);
        assert!(workspace.join("cache").join("video-frame.png").exists());
        assert!(
            std::fs::read_dir(workspace.join("cache").join("video_frames"))
                .unwrap()
                .count()
                > 0
        );
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn async_export_job_completes() {
        let workspace = temp_workspace("job");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 120, "height": 80, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 10, "y": 10, "w": 40, "h": 30, "fill": "#C83232" }),
        );
        let started = call_json(
            &mut session,
            3,
            "render_export",
            json!({ "format": "png", "async": true, "path": "cache/async.png" }),
        );
        let id = started["jobId"].as_str().expect("job id").to_string();
        let mut state = String::new();
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let status = call_json(&mut session, 4, "job_status", json!({ "id": id }));
            state = status["job"]["state"].as_str().unwrap_or("").to_string();
            if state == "succeeded" || state == "failed" || state == "cancelled" {
                break;
            }
        }
        assert_eq!(state, "succeeded");
        assert!(workspace.join("cache").join("async.png").exists());
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn toolset_membership_is_partitioned() {
        let all = all_tools();
        let tools = all["tools"].as_array().expect("tools");
        let count = |set: &str| {
            tools
                .iter()
                .filter(|tool| {
                    tool["name"]
                        .as_str()
                        .is_some_and(|name| tool_in_toolset(name, set))
                })
                .count()
        };
        assert_eq!(count("all"), tools.len());
        assert!(count("design") > count("session"));
        assert!(count("project") > 0);
        assert!(count("audio") > 0);
        assert!(count("output") > 0);
        assert_eq!(count("scene3d"), 3);
        assert!(tool_in_toolset("layer_add", "design"));
        assert!(!tool_in_toolset("layer_add", "project"));
        assert!(tool_in_toolset("project_create", "project"));
        assert!(!tool_in_toolset("project_create", "design"));
    }

    #[test]
    fn text_on_path_expands_to_rotated_glyphs() {
        let workspace = temp_workspace("text-path");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 400, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            2,
            "text_add",
            json!({ "id": "label", "x": 20, "y": 20, "w": 300, "h": 50, "text": "ON PATH", "size": 30, "color": "#FFFFFF", "font": "Arial" }),
        );
        call_json(
            &mut session,
            3,
            "path_add",
            json!({ "id": "arc", "x": 20, "y": 100, "w": 360, "h": 80, "points": [[0.0,0.5]], "curves": [[0.2,0.0,0.8,0.0,1.0,0.5]], "stroke": "#FFFFFF", "width": 2 }),
        );
        let out = call_json(
            &mut session,
            4,
            "text_on_path",
            json!({ "layer_id": "label", "path_id": "arc", "advance": 34.0, "group": true }),
        );
        assert_eq!(out["ok"], true);
        assert_eq!(out["count"], 6);
        let group = out["group"].as_object().expect("group");
        assert!(group["id"].as_str().unwrap().ends_with("-group"));
        assert_eq!(out["group"]["children"].as_array().map(Vec::len), Some(6));
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn text_split_preserves_rich_run_style() {
        let workspace = temp_workspace("split-runs");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 300, "height": 100, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "text_add",
            json!({
                "id": "rich", "x": 10, "y": 10, "w": 280, "h": 60,
                "text": "AB", "size": 30, "color": "#111111", "font": "Arial",
                "runs": [{ "start": 0, "end": 1, "size": 44, "color": "#C83232", "italic": true }]
            }),
        );
        call_json(
            &mut session,
            3,
            "text_split",
            json!({ "layer_id": "rich", "mode": "chars", "group": false }),
        );
        let doc = call_json(&mut session, 4, "doc_get", json!({}));
        let glyphs = doc["document"]["composition"]["layers"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|layer| {
                layer["id"]
                    .as_str()
                    .is_some_and(|id| id.ends_with('0') || id.ends_with('1'))
            })
            .filter(|layer| layer["text"].is_object())
            .collect::<Vec<_>>();
        assert_eq!(glyphs.len(), 2);
        let first = glyphs
            .iter()
            .find(|layer| layer["id"] == "rich-g0")
            .expect("glyph 0");
        assert_eq!(first["text"]["size"], 44.0);
        assert_eq!(first["text"]["color"], "#C83232");
        assert_eq!(first["text"]["italic"], true);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn scene3d_preview_renders_isolated_scene() {
        let workspace = temp_workspace("scene3d");
        let mut session = Session::with_workspace(&workspace);
        let out = call_json(
            &mut session,
            1,
            "scene3d_preview",
            json!({
                "width": 320, "height": 180, "path": "cache/scene3d.png",
                "scene": {
                    "camera": { "position": [3, 2, 4], "target": [0, 0.5, 0], "fov": 45 },
                    "objects": [
                        { "shape": "plane", "position": [0,0,0], "size": [4,0,4], "color": "#2E5A50" },
                        { "shape": "box", "position": [0,0.7,0], "rotation": [0,30,0], "size": [1.2,1.2,1.2], "color": "#D4AF37" }
                    ]
                }
            }),
        );
        assert_eq!(out["objects"], 2);
        assert!(workspace.join("cache/scene3d.png").exists());
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn scene3d_layer_add_inserts_native_layer() {
        let workspace = temp_workspace("scene3d-layer");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 640, "height": 360 }),
        );
        let out = call_json(
            &mut session,
            2,
            "scene3d_layer_add",
            json!({
                "x": 0, "y": 0, "w": 640, "h": 360, "id": "native3d",
                "scene": {
                    "camera": {
                        "position": [3,2,4], "target": [0,0.5,0],
                        "keyframes": [
                            { "frame": 0, "position": [3,2,4], "target": [0,0.5,0] },
                            { "frame": 24, "position": [-3,2,4], "target": [0,0.5,0] }
                        ]
                    },
                    "objects": [
                        { "shape": "plane", "size": [4,0,4], "color": "#2E5A50" },
                        { "shape": "box", "position": [0,0.5,0], "size": [1,1,1], "color": "#D4AF37" }
                    ]
                }
            }),
        );
        assert_eq!(out["layer"]["kind"], "scene3d");
        assert_eq!(out["native"], true);
        assert_eq!(out["cameraKeyframes"], 2);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn scene3d_add_inserts_image_snapshot_layer() {
        let workspace = temp_workspace("scene3d-add");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 640, "height": 360 }),
        );
        let out = call_json(
            &mut session,
            2,
            "scene3d_add",
            json!({
                "x": 40, "y": 40, "w": 400, "h": 220,
                "id": "hero3d", "name": "Hero 3D",
                "scene": {
                    "camera": { "position": [3,2,4], "target": [0,0.5,0] },
                    "objects": [
                        { "shape": "plane", "size": [4,0,4], "color": "#2E5A50" },
                        { "shape": "box", "position": [0,0.5,0], "size": [1,1,1], "color": "#D4AF37" }
                    ]
                }
            }),
        );
        assert_eq!(out["layer"]["kind"], "image");
        assert_eq!(out["layer"]["image"]["src"], "cache/scene3d-hero3d.png");
        assert!(workspace.join("cache/scene3d-hero3d.png").exists());
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn scene3d_video_requires_opt_in_or_selected_scope() {
        let workspace = temp_workspace("scene3d-video");
        let mut session = Session::with_workspace(&workspace);
        let scene = json!({
            "camera": { "position": [3,2,4], "target": [0,0.5,0] },
            "render": { "mode": "raytrace", "context": "video", "scope": "full" },
            "objects": [
                { "shape": "plane", "size": [4,0,4] },
                { "shape": "box", "position": [0,0.5,0], "size": [1,1,1] }
            ]
        });
        let response = handle_message(
            &mut session,
            request(
                1,
                "tools/call",
                json!({ "name": "scene3d_preview", "arguments": { "width": 160, "height": 100, "scene": scene } }),
            ),
        )
        .expect("response");
        assert_eq!(response["result"]["isError"].as_bool(), Some(true));

        let selective = json!({
            "camera": { "position": [3,2,4], "target": [0,0.5,0] },
            "render": { "mode": "raytrace", "context": "video", "scope": "selected", "selected_objects": [1] },
            "objects": [
                { "shape": "plane", "size": [4,0,4] },
                { "shape": "box", "position": [0,0.5,0], "size": [1,1,1] }
            ]
        });
        let out = call_json(
            &mut session,
            2,
            "scene3d_preview",
            json!({ "width": 160, "height": 100, "path": "cache/selective.png", "scene": selective }),
        );
        assert_eq!(out["scope"], "selected");
        assert_eq!(out["selectedObjects"][0], 1);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn text_add_accepts_vertical() {
        let workspace = temp_workspace("vertical");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 200, "height": 300, "background": "#FFFFFF" }),
        );
        let added = call_json(
            &mut session,
            2,
            "text_add",
            json!({ "id": "v", "x": 20, "y": 20, "w": 120, "h": 260, "text": "山河入梦", "size": 48, "color": "#111111", "font": "Microsoft YaHei", "vertical": true }),
        );
        assert_eq!(added["layer"]["text"]["vertical"], true);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn text_add_accepts_rich_runs() {
        let workspace = temp_workspace("rich-text");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 300, "height": 100, "background": "#FFFFFF" }),
        );
        let added = call_json(
            &mut session,
            2,
            "text_add",
            json!({
                "id": "rich", "x": 10, "y": 10, "w": 280, "h": 60,
                "text": "BIG small", "size": 24, "color": "#111111", "font": "Arial",
                "runs": [
                    { "start": 0, "end": 3, "size": 40, "color": "#C83232", "weight": 700 },
                    { "start": 4, "end": 9, "size": 18, "color": "#1D3557" }
                ]
            }),
        );
        let runs = added["layer"]["text"]["runs"].as_array().expect("runs");
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0]["size"], 40.0);
        assert_eq!(runs[0]["color"], "#C83232");
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn text_add_rejects_unknown_font() {
        let workspace = temp_workspace("font");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 200, "height": 100, "background": "#FFFFFF" }),
        );
        let response = handle_message(
            &mut session,
            request(
                2,
                "tools/call",
                json!({
                    "name": "text_add",
                    "arguments": {
                        "x": 10, "y": 10, "w": 160, "h": 40,
                        "text": "test", "size": 20, "color": "#000000",
                        "font": "__ude_font_that_does_not_exist__"
                    }
                }),
            ),
        )
        .expect("response");
        assert_eq!(
            response["result"]["isError"].as_bool(),
            Some(true),
            "unknown font must fail"
        );
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn transform_set_accepts_skew_and_perspective() {
        let workspace = temp_workspace("transform");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 200, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "card", "x": 20, "y": 20, "w": 100, "h": 80, "fill": "#C83232" }),
        );
        let out = call_json(
            &mut session,
            3,
            "transform_set",
            json!({ "layer_id": "card", "skew_x": 20, "skew_y": -10, "perspective_x": 0.35, "perspective_y": 0.1 }),
        );
        assert_eq!(out["layer"]["transform"]["skew_x"], 20.0);
        assert_eq!(out["layer"]["transform"]["skew_y"], -10.0);
        assert!((out["layer"]["transform"]["perspective_x"].as_f64().unwrap() - 0.35).abs() < 1e-5);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn path_add_accepts_fill_only_shape() {
        let workspace = temp_workspace("fill-path");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 200, "height": 200, "background": "#000000" }),
        );
        let added = call_json(
            &mut session,
            2,
            "path_add",
            json!({
                "id": "tri", "x": 0, "y": 0, "w": 200, "h": 200,
                "points": [[0.5, 0.1], [0.9, 0.9], [0.1, 0.9]],
                "fill": "#C83232", "closed": true, "width": 0
            }),
        );
        assert_eq!(added["layer"]["path"]["fill"], "#C83232");
        assert_eq!(added["layer"]["path"]["width"], 0.0);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn layer_corner_radius_add_and_update() {
        let workspace = temp_workspace("corner");
        let mut session = Session::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 200, "height": 120, "background": "#FFFFFF" }),
        );
        let added = call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "card", "x": 10, "y": 10, "w": 80, "h": 50, "fill": "#C83232", "corner_radius": 18 }),
        );
        assert_eq!(added["layer"]["corner_radius"], 18.0);
        let updated = call_json(
            &mut session,
            3,
            "layer_update",
            json!({ "layer_id": "card", "corner_radius": 24 }),
        );
        assert_eq!(updated["layer"]["corner_radius"], 24.0);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn capabilities_lists_actual_filter_and_layer_surface() {
        let session = Session::new();
        let response = capabilities_result(&session);
        let text = response["content"][0]["text"]
            .as_str()
            .expect("capabilities text");
        let value: Value = serde_json::from_str(text).expect("capabilities json");
        assert!(
            value["filters"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "glass")
        );
        assert!(
            value["layers"]["types"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "particle")
        );
        assert!(
            value["layers"]["types"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "path")
        );
        assert!(
            value["layers"]["masks"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "path")
        );
    }
    #[test]
    fn observation_channel_cache_selection_and_frame_resource() {
        let mut session = Session::with_workspace(temp_workspace("observation"));
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 320, "height": 180, "background": "#111" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "x": 20, "y": 20, "w": 80, "h": 50, "fill": "#F00", "id": "A" }),
        );
        let first = call_json(
            &mut session,
            3,
            "render_preview",
            json!({ "width": 320, "height": 180, "path": "cache/obs-a.png" }),
        );
        let second = call_json(
            &mut session,
            4,
            "render_preview",
            json!({ "width": 320, "height": 180, "path": "cache/obs-b.png" }),
        );
        assert_eq!(first["cached"], false, "{first}");
        assert_eq!(second["cached"], true, "{second}");
        assert_eq!(first["frameId"], second["frameId"]);
        assert!(first["frameId"].as_str().unwrap().starts_with('f'));

        call_json(
            &mut session,
            5,
            "selection_set",
            json!({
                "kind": "layer",
                "ids": ["A"],
                "bounds": { "x": 20, "y": 20, "w": 80, "h": 50 }
            }),
        );
        let selection = read_resource_json(&mut session, "ude://selection");
        assert_eq!(selection["kind"], "layer");
        assert_eq!(selection["ids"][0], "A");

        let state = read_resource_json(&mut session, "ude://session");
        assert_eq!(state["dirty"], false, "{state}");
        assert_eq!(state["revision"], session.revision);
        assert!(state["cachedFrames"].as_array().unwrap().len() >= 1);

        let frame_uri = format!("ude://frame/{}", first["frameId"].as_str().unwrap());
        let frame = read_resource_value(&mut session, &frame_uri);
        assert!(frame["contents"][0]["blob"].as_str().unwrap().len() > 100);
        assert_eq!(frame["contents"][0]["mimeType"], "image/png");

        let roi_uri = format!(
            "ude://frame/{}?roi=selection&max=64",
            first["frameId"].as_str().unwrap()
        );
        let roi = read_resource_value(&mut session, &roi_uri);
        assert!(roi["contents"][0]["blob"].as_str().unwrap().len() > 50);

        let recording = read_resource_json(&mut session, "ude://recording");
        assert_eq!(recording["recording"], false, "{recording}");
        let diagnostics_revision = session.revision;
        let diagnostics = read_resource_value(
            &mut session,
            &format!("ude://diagnostics/{diagnostics_revision}"),
        );
        let qa: Value =
            serde_json::from_str(diagnostics["contents"][0]["text"].as_str().unwrap()).unwrap();
        assert!(qa["qa"].is_object(), "{qa}");

        call_json(
            &mut session,
            6,
            "layer_update",
            json!({ "layer_id": "A", "x": 120 }),
        );
        let third = call_json(
            &mut session,
            7,
            "render_preview",
            json!({ "width": 320, "height": 180, "path": "cache/obs-c.png" }),
        );
        let diff_uri = format!(
            "ude://diff/{}/{}",
            first["frameId"].as_str().unwrap(),
            third["frameId"].as_str().unwrap()
        );
        let diff = read_resource_value(&mut session, &diff_uri);
        let diff_json: Value =
            serde_json::from_str(diff["contents"][0]["text"].as_str().unwrap()).unwrap();
        assert!(
            diff_json["changedPixels"].as_u64().unwrap() > 0,
            "{diff_json}"
        );
        assert!(diff_json["bbox"].is_object(), "{diff_json}");
        assert!(diff["contents"][1]["blob"].as_str().unwrap().len() > 100);
    }

    #[test]
    fn tool_manifest_resource_describes_direct_mode() {
        let mut session = Session::new();
        let manifest = read_resource_json(&mut session, "ude://tool-manifest");
        assert_eq!(manifest["mode"], "tool");
        assert_eq!(manifest["modelDecisions"], false);
        assert_eq!(manifest["writePolicy"]["planLock"], false);
        assert_eq!(manifest["writePolicy"]["manifestRequired"], false);
        assert!(manifest["toolCount"].as_u64().unwrap_or(0) >= 100);
    }

    fn read_resource_value(session: &mut Session, uri: &str) -> Value {
        let response = handle_message(
            session,
            request(99, "resources/read", json!({ "uri": uri })),
        )
        .expect("resource response");
        response["result"].clone()
    }

    fn read_resource_json(session: &mut Session, uri: &str) -> Value {
        let result = read_resource_value(session, uri);
        let text = result["contents"][0]["text"]
            .as_str()
            .expect("resource text");
        serde_json::from_str(text).expect("resource json")
    }

    #[test]
    fn engine_apply_returns_batch_receipt() {
        let mut session = Session::with_workspace(temp_workspace("apply"));
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 320, "height": 180, "background": "#111" }),
        );
        let applied = call_json(
            &mut session,
            2,
            "engine_apply",
            json!({
                "operations": [
                    { "name": "layer_add", "arguments": { "x": 10, "y": 10, "w": 40, "h": 20, "fill": "#F00", "id": "A" } },
                    { "name": "layer_add", "arguments": { "x": 60, "y": 10, "w": 40, "h": 20, "fill": "#0F0", "id": "B" } }
                ]
            }),
        );
        assert_eq!(applied["ok"], true, "{applied}");
        assert_eq!(applied["changed"], json!(["A", "B"]));
        assert_eq!(applied["dirty"], true);
        assert_eq!(applied["revision"], session.revision);
    }

    #[test]
    fn hard_workflow_blocks_mutation_until_manifest_accepted() {
        let mut session = Session::with_workspace(temp_workspace("hard-workflow"));
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 320, "height": 180, "background": "#111" }),
        );
        let mode = call_json(&mut session, 2, "design_mode", json!({ "mode": "rules" }));
        assert_eq!(mode["planLock"], true);

        let blocked = handle_message(
            &mut session,
            request(
                3,
                "tools/call",
                json!({
                    "name": "layer_add",
                    "arguments": { "x": 10, "y": 10, "w": 20, "h": 20, "fill": "#F00" }
                }),
            ),
        )
        .expect("blocked response");
        assert_eq!(blocked["result"]["isError"], true, "{blocked}");

        call_json(
            &mut session,
            4,
            "design_manifest",
            json!({
                "action": "set_global",
                "global": { "id": "global", "regions": [{ "id": "hero" }, { "id": "body" }] }
            }),
        );
        call_json(
            &mut session,
            5,
            "design_manifest",
            json!({
                "action": "set_region",
                "region": { "id": "hero", "parent": "root", "kind": "region" }
            }),
        );
        call_json(
            &mut session,
            6,
            "design_manifest",
            json!({
                "action": "set_region",
                "region": { "id": "body", "parent": "root", "kind": "region" }
            }),
        );
        let merged = call_json(
            &mut session,
            7,
            "design_manifest",
            json!({ "action": "merge" }),
        );
        assert_eq!(merged["accepted"], false);
        let accepted = call_json(
            &mut session,
            8,
            "design_manifest",
            json!({ "action": "accept" }),
        );
        assert_eq!(accepted["accepted"], true);
        assert!(!accepted["manifestHash"].as_str().unwrap().is_empty());
        let binding = session
            .doc
            .as_ref()
            .unwrap()
            .extensions
            .get("ude.design_manifest")
            .cloned()
            .unwrap();
        assert_eq!(binding["manifestHash"], accepted["manifestHash"]);

        let revised = call_json(
            &mut session,
            9,
            "design_manifest",
            json!({
                "action": "revise_region",
                "region": { "id": "hero", "parent": "root", "kind": "region", "tokens": { "accent": "#F00" } }
            }),
        );
        assert_eq!(revised["accepted"], false);
        assert_ne!(revised["previousHash"], revised["manifestHash"]);
        assert!(
            session
                .doc
                .as_ref()
                .unwrap()
                .extensions
                .get("ude.design_manifest")
                .is_none()
        );
        let state = call_json(
            &mut session,
            10,
            "design_manifest",
            json!({ "action": "get" }),
        );
        let ids: Vec<&str> = state["manifest"]["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|child| child["id"].as_str())
            .collect();
        assert_eq!(ids, vec!["hero", "body"]);

        let accepted_again = call_json(
            &mut session,
            11,
            "design_manifest",
            json!({ "action": "accept" }),
        );
        assert_eq!(accepted_again["accepted"], true);
        call_json(
            &mut session,
            12,
            "layer_add",
            json!({ "x": 10, "y": 10, "w": 20, "h": 20, "fill": "#F00" }),
        );
        assert!(session.doc.is_some());
    }

    #[test]
    fn subagent_role_is_read_only_but_can_build_manifest() {
        let mut session = Session::with_workspace(temp_workspace("subagent-role"));
        session.actor_role = "architecture".to_string();
        let blocked = handle_message(
            &mut session,
            request(
                1,
                "tools/call",
                json!({
                    "name": "doc_create",
                    "arguments": { "width": 100, "height": 100, "background": "#111" }
                }),
            ),
        )
        .expect("blocked");
        assert_eq!(blocked["result"]["isError"], true, "{blocked}");

        call_json(
            &mut session,
            2,
            "design_manifest",
            json!({
                "action": "set_global",
                "global": { "id": "global", "regions": [{ "id": "hero" }] }
            }),
        );
        call_json(
            &mut session,
            3,
            "design_manifest",
            json!({
                "action": "set_region",
                "region": { "id": "hero", "parent": "root", "kind": "region" }
            }),
        );
        call_json(
            &mut session,
            4,
            "design_manifest",
            json!({ "action": "merge" }),
        );
        let accepted = handle_message(
            &mut session,
            request(
                5,
                "tools/call",
                json!({
                    "name": "design_manifest",
                    "arguments": { "action": "accept" }
                }),
            ),
        )
        .expect("accept");
        assert_eq!(accepted["result"]["isError"], true, "{accepted}");
    }

    #[test]
    fn subagent_artifacts_are_loaded_by_main_from_project_files() {
        let workspace = temp_workspace("artifact-handoff");
        let mut subagent = Session::with_workspace(workspace.clone());
        subagent.actor_role = "architecture".to_string();
        call_json(
            &mut subagent,
            1,
            "design_manifest",
            json!({
                "action": "set_global",
                "project": "demo",
                "global": { "id": "global", "regions": [{ "id": "hero" }] }
            }),
        );
        call_json(
            &mut subagent,
            2,
            "design_manifest",
            json!({
                "action": "set_region",
                "project": "demo",
                "region": { "id": "hero", "parent": "root", "kind": "region" }
            }),
        );
        call_json(
            &mut subagent,
            3,
            "design_manifest",
            json!({
                "action": "merge",
                "project": "demo"
            }),
        );
        let path = workspace.join("projects/demo/artifacts/design/manifest.json");
        assert!(path.exists(), "artifact file missing: {}", path.display());

        let mut main = Session::with_workspace(workspace);
        call_json(&mut main, 4, "design_mode", json!({ "mode": "rules" }));
        let loaded = call_json(
            &mut main,
            5,
            "design_manifest",
            json!({
                "action": "load",
                "project": "demo"
            }),
        );
        assert_eq!(loaded["accepted"], false);
        assert!(loaded["manifestHash"].as_str().unwrap().len() >= 8);
        let accepted = call_json(
            &mut main,
            6,
            "design_manifest",
            json!({
                "action": "accept",
                "project": "demo"
            }),
        );
        assert_eq!(accepted["accepted"], true);
    }

    #[test]
    fn ai_recording_requires_local_permission() {
        let workspace = temp_workspace("recording-policy");
        let mut session = Session::with_workspace(workspace.clone());
        let blocked = handle_message(
            &mut session,
            request(
                1,
                "tools/call",
                json!({
                    "name": "recording_start",
                    "arguments": { "source": "desktop" }
                }),
            ),
        )
        .expect("blocked");
        assert_eq!(blocked["result"]["isError"], true, "{blocked}");
        let message = blocked["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            message.contains("recording_permission_required"),
            "{message}"
        );

        std::fs::create_dir_all(workspace.join("cache")).unwrap();
        std::fs::write(
            workspace.join("cache/recording-policy.json"),
            r#"{"aiAllowed":true}"#,
        )
        .unwrap();
        let policy = read_resource_json(&mut session, "ude://recording-policy");
        assert_eq!(policy["aiAllowed"], true, "{policy}");
    }

    #[test]
    fn skill_execution_requires_matching_approval() {
        let mut session = Session::with_workspace(temp_workspace("skill-approval"));
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 100, "height": 100, "background": "#111" }),
        );
        let args = json!({
            "skill": { "id": "rules-mode-pipeline", "version": "0.1.0", "hash": "abc123" },
            "operations": [{ "name": "layer_add", "arguments": { "x": 1, "y": 1, "w": 10, "h": 10, "fill": "#F00" } }]
        });
        let blocked = handle_message(
            &mut session,
            request(
                2,
                "tools/call",
                json!({ "name": "engine_apply", "arguments": args }),
            ),
        )
        .expect("blocked");
        assert_eq!(blocked["result"]["isError"], true, "{blocked}");

        call_json(
            &mut session,
            3,
            "skill_approval",
            json!({
                "action": "approve",
                "id": "rules-mode-pipeline",
                "version": "0.1.0",
                "hash": "abc123",
                "approvedBy": "user"
            }),
        );
        let applied = call_json(
            &mut session,
            4,
            "engine_apply",
            json!({
                "skill": { "id": "rules-mode-pipeline", "version": "0.1.0", "hash": "abc123" },
                "operations": [{ "name": "layer_add", "arguments": { "x": 2, "y": 2, "w": 10, "h": 10, "fill": "#0F0" } }]
            }),
        );
        assert_eq!(applied["ok"], true, "{applied}");

        call_json(
            &mut session,
            5,
            "skill_approval",
            json!({
                "action": "revoke",
                "id": "rules-mode-pipeline",
                "version": "0.1.0"
            }),
        );
        let blocked_again = handle_message(
            &mut session,
            request(
                6,
                "tools/call",
                json!({ "name": "engine_apply", "arguments": args }),
            ),
        )
        .expect("blocked again");
        assert_eq!(blocked_again["result"]["isError"], true, "{blocked_again}");
    }

    #[test]
    fn free_mode_unlocked_calls_tools_directly() {
        let mut session = Session::with_workspace(temp_workspace("free-unlocked"));
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 100, "height": 100, "background": "#111" }),
        );
        let mode = call_json(
            &mut session,
            2,
            "design_mode",
            json!({ "mode": "free", "planLock": false }),
        );
        assert_eq!(mode["architectureRequired"], false);
        call_json(
            &mut session,
            3,
            "layer_add",
            json!({ "x": 1, "y": 1, "w": 10, "h": 10, "fill": "#F00" }),
        );
    }

    #[test]
    fn workspace_settings_seed_design_and_canvas_defaults() {
        let workspace = temp_workspace("settings-defaults");
        std::fs::create_dir_all(workspace.join("cache")).unwrap();
        std::fs::write(
            workspace.join("cache/ude-settings.json"),
            r#"{
            "schemaVersion": 1,
            "designMode": "free",
            "planLock": false,
            "canvasPreset": "4k"
        }"#,
        )
        .unwrap();
        let mut session = Session::with_workspace(workspace);
        assert_eq!(session.design_mode, "free");
        assert_eq!(session.plan_lock, false);
        assert_eq!(session.architecture_required, false);
        let created = call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "background": "#111" }),
        );
        assert_eq!(created["canvas"]["width"], 3840);
        assert_eq!(created["canvas"]["height"], 2160);
    }

    #[test]
    fn executor_runs_recipe_without_tool_whitelist() {
        let workspace = temp_workspace("execution-recipe");
        let mut main = Session::with_workspace(workspace.clone());
        call_json(&mut main, 1, "doc_create", json!({ "width": 100, "height": 100, "background": "#111" }));
        call_json(&mut main, 2, "design_mode", json!({ "mode": "rules" }));
        call_json(&mut main, 3, "design_manifest", json!({
            "action": "set_global",
            "global": { "id": "global", "regions": [{ "id": "hero" }] }
        }));
        call_json(&mut main, 4, "design_manifest", json!({
            "action": "set_region",
            "region": { "id": "hero", "parent": "root", "kind": "region" }
        }));
        call_json(&mut main, 5, "design_manifest", json!({ "action": "merge" }));
        call_json(&mut main, 6, "design_manifest", json!({ "action": "accept" }));

        let mut executor = Session::with_workspace(workspace);
        executor.actor_role = "executor".to_string();
        executor.doc = main.doc.clone();
        let direct = handle_message(
            &mut executor,
            request(7, "tools/call", json!({
                "name": "layer_add",
                "arguments": { "x": 1, "y": 1, "w": 10, "h": 10, "fill": "#F00" }
            })),
        )
        .expect("direct");
        assert_eq!(direct["result"]["isError"], true, "{direct}");

        call_json(&mut executor, 8, "execution_recipe", json!({
            "action": "compile",
            "blockId": "hero",
            "expectedLayerIds": ["a", "b", "c"],
            "steps": [
                { "tool": "layer_add", "arguments": { "id": "a", "x": 1, "y": 1, "w": 10, "h": 10, "fill": "#F00" } },
                { "tool": "layer_add", "arguments": { "id": "b", "x": 12, "y": 1, "w": 10, "h": 10, "fill": "#0F0" } },
                { "tool": "layer_add", "arguments": { "id": "c", "x": 23, "y": 1, "w": 10, "h": 10, "fill": "#00F" } }
            ]
        }));
        let run = call_json(&mut executor, 9, "execution_recipe", json!({ "action": "run" }));
        assert_eq!(run["ok"], true, "{run}");
        assert_eq!(run["results"].as_array().map(Vec::len), Some(3));
        assert_eq!(executor.doc.as_ref().map(|doc| doc.composition.layers.len()), Some(3));
    }



    #[test]
    fn executor_tool_list_hides_management() {
        let mut session = Session::new();
        session.actor_role = "executor".to_string();
        let response =
            handle_message(&mut session, request(2, "tools/list", json!({}))).expect("response");
        let names: Vec<&str> = response["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert!(names.contains(&"execution_recipe"));
        assert!(!names.contains(&"design_manifest"));
        assert!(!names.contains(&"design_mode"));
    }


    #[test]
    fn block_brief_and_design_artifacts() {
        let workspace = temp_workspace("block-artifacts");
        let mut lead = Session::with_workspace(workspace.clone());
        lead.actor_role = "design-lead".to_string();
        let brief = call_json(&mut lead, 1, "design_block", json!({
            "action": "brief",
            "blockId": "hero",
            "brief": {
                "blockId": "hero",
                "intent": "title dominates",
                "bounds": { "x": 0, "y": 0, "w": 100, "h": 50 }
            }
        }));
        let brief_hash = brief["briefHash"].as_str().expect("hash").to_string();

        let mut block = Session::with_workspace(workspace.clone());
        block.actor_role = "block-designer".to_string();
        block.block_scope = Some("hero".to_string());
        call_json(&mut block, 2, "design_block", json!({
            "action": "design",
            "blockId": "hero",
            "briefHash": brief_hash,
            "design": {
                "blockId": "hero",
                "nodes": [{ "id": "hero-title", "kind": "text", "role": "primary" }]
            }
        }));

        call_json(&mut block, 3, "design_block", json!({
            "action": "summary",
            "blockId": "hero",
            "summary": {
                "hierarchy": ["title-primary"],
                "relations": ["title → rule"],
                "density": { "nodes": 1, "layers": 1 },
                "qa": ["inside bounds"]
            }
        }));
        call_json(&mut lead, 4, "design_block", json!({
            "action": "review",
            "blockId": "hero",
            "decision": "approved",
            "notes": "summary passes"
        }));

        let mut executor = Session::with_workspace(workspace);
        executor.actor_role = "executor".to_string();
        let got = call_json(&mut executor, 5, "design_block", json!({
            "action": "get", "blockId": "hero", "kind": "all"
        }));
        assert_eq!(got["brief"]["blockId"], "hero");
        assert_eq!(got["design"]["briefHash"], brief_hash);
        assert_eq!(got["summary"]["summary"]["hierarchy"][0], "title-primary");
        assert_eq!(got["review"]["decision"], "approved");

        let wrong = handle_message(
            &mut block,
            request(6, "tools/call", json!({
                "name": "design_block",
                "arguments": {
                    "action": "get", "blockId": "footer"
                }
            })),
        )
        .expect("wrong scope");
        assert_eq!(wrong["result"]["isError"], true, "{wrong}");
    }


    #[test]
    fn tool_mode_is_direct_call_without_manifest() {
        let mut session = Session::new();
        let mode = call_json(&mut session, 1, "design_mode", json!({ "mode": "tool" }));
        assert_eq!(mode["designMode"], "tool");
        assert_eq!(mode["planLock"], false);
        assert_eq!(mode["architectureRequired"], false);

        let created = call_json(
            &mut session,
            2,
            "doc_create",
            json!({ "width": 32, "height": 32, "background": "#FFFFFF" }),
        );
        assert_eq!(created["ok"], true, "{created}");
        let layer = call_json(
            &mut session,
            3,
            "layer_add",
            json!({ "x": 0, "y": 0, "w": 8, "h": 8, "fill": "#FF0000" }),
        );
        assert_eq!(layer["ok"], true, "{layer}");

        let report = call_json(&mut session, 4, "design_mode", json!({}));
        assert_eq!(report["designMode"], "tool");
        assert_eq!(report["planLock"], false);
    }

    #[test]
    fn reference_trace_creates_native_paths() {
        let workspace = temp_workspace("trace-native");
        let mut image = image::RgbaImage::from_pixel(32, 32, image::Rgba([255, 255, 255, 255]));
        for y in 6..26 {
            for x in 6..26 {
                image.put_pixel(x, y, image::Rgba([210, 40, 40, 255]));
            }
        }
        image.save(workspace.join("ref.png")).expect("png");
        let mut session = Session::with_workspace(workspace);
        call_json(&mut session, 1, "doc_create", json!({ "width": 32, "height": 32, "background": "#FFFFFF" }));
        call_json(&mut session, 2, "design_mode", json!({ "mode": "free", "planLock": false }));
        call_json(&mut session, 3, "trace_task", json!({
            "action": "brief", "traceId": "t1",
            "brief": { "reference": "ref.png", "purpose": "native trace test", "acceptance": { "paths": ">0" } }
        }));
        call_json(&mut session, 4, "trace_task", json!({
            "action": "concepts", "traceId": "t1",
            "concepts": [{ "id": "test-line", "semantic": "test", "description": "continuous test line" }]
        }));
        call_json(&mut session, 5, "trace_task", json!({
            "action": "plan", "traceId": "t1",
            "plan": { "reference": "ref.png", "colors": 4, "grid": 64, "removeBg": true, "minArea": 4 }
        }));
        call_json(&mut session, 6, "trace_task", json!({ "action": "approve", "traceId": "t1" }));
        let traced = call_json(&mut session, 7, "reference_trace", json!({
            "action": "run",
            "planId": "t1"
        }));
        assert_eq!(traced["ok"], true, "{traced}");
        assert!(traced["paths"].as_u64().unwrap_or(0) > 0);
        assert!(session.doc.as_ref().map(|doc| doc.layers().len()).unwrap_or(0) > 0);
    }

}

#[cfg(test)]
mod engine_service_session_tests {
    use super::*;

    #[test]
    fn adapter_entry_uses_engine_service_facade() {
        let mut service = EngineService::new();
        let response = service.handle_message(json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "doc_create", "arguments": {} }
        })).expect("response");
        assert!(response.get("result").is_some(), "{response:?}");
        assert!(service.session().doc.is_some());
    }

    #[test]
    fn session_restores_jobs_as_interrupted() {
        let mut service = EngineService::new();
        let queue = service.session().jobs.clone();
        let (_id, _cancelled, _children) = queue.create("png", "cache/job.png").expect("job");
        let path = std::env::temp_dir().join(format!("ude-jobs-{}.json", std::process::id()));
        service.save_session(&path).expect("save");
        let mut restored = EngineService::new();
        restored.load_session(&path).expect("load");
        let jobs = restored.session().jobs.list();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["state"], "interrupted");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn session_roundtrips_document_and_revision() {
        let mut service = EngineService::new();
        service.execute("doc_create", &json!({})).expect("doc_create");
        service.execute("layer_add", &json!({
            "x": 10, "y": 20, "w": 100, "h": 40, "fill": "#ff0000"
        })).expect("layer_add");
        let revision = service.session().revision;
        let path = std::env::temp_dir().join(format!("ude-session-{}.json", std::process::id()));
        service.save_session(&path).expect("save");
        let mut restored = EngineService::new();
        restored.load_session(&path).expect("load");
        assert!(restored.session().doc.is_some());
        assert_eq!(restored.session().revision, revision);
        let _ = std::fs::remove_file(path);
    }
}
