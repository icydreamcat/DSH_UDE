//! M1 MCP server over stdio.
//!
//! Protocol: newline-delimited JSON-RPC 2.0. stdout carries protocol messages
//! only; diagnostics go to stderr. The engine owns the document in memory and
//! writes previews/saves into `UDE_WORKSPACE`.

#![recursion_limit = "512"]

mod engine_service;
mod server;
mod schemas;
mod tools;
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
pub use engine_service::{EngineService, RenderToolRequest};
pub use server::serve_stdio;
pub(crate) use server::{MODERN_PROTOCOL_VERSION, handle_message};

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
    let mut value = schemas::all_tools();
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

fn effect_template_map(document: &Document) -> serde_json::Map<String, Value> {
    document
        .extensions
        .get("ude.effect_templates")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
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
        "doc_create" => tools::doc::tool_doc_create(session, &args),
        "doc_get" => tools::doc::tool_doc_get(session),
        "doc_save" => tools::doc::tool_doc_save(session, &args),
        "doc_load" => tools::doc::tool_doc_load(session, &args),
        "doc_recover" => tools::doc::tool_doc_recover(session),
        "undo" => tools::doc::tool_undo(session),
        "redo" => tools::doc::tool_redo(session),
        "design_plan" => tools::design::tool_design_plan(session, &args),
        "design_apply" => tools::design::tool_design_apply(session, &args),
        "shot_compose" => tools::design::tool_shot_compose(session, &args),
        "design_qa" => tools::design::tool_design_qa(session),
        "design_summary" => tools::design::tool_design_summary(session),
        "skill_approval" => tools::misc::tool_skill_approval(session, &args),
        "design_mode" => tools::design::tool_design_mode(session, &args),
        "design_manifest" => tools::design::tool_design_manifest(session, &args),
        "design_block" => tools::design::tool_design_block(session, &args),
        "reference_trace" => tools::trace::tool_reference_trace(session, &args),
        "trace_task" => tools::trace::tool_trace_task(session, &args),
        "trace_brush" => tools::trace::tool_trace_brush(session, &args),
        "trace_anchor" => tools::trace::tool_trace_anchor(session, &args),
        "trace_refine" => tools::trace::tool_trace_refine(session, &args),
        "trace_pool" => tools::trace::tool_trace_pool(session, &args),
        "trace_region_fill" => tools::trace::tool_trace_region_fill(session, &args),
        "trace_line_from_regions" => tools::trace::tool_trace_line_from_regions(session, &args),
        "trace_component" => tools::trace::tool_trace_component(session, &args),
        "trace_soft_edges" => tools::trace::tool_trace_soft_edges(session, &args),
        "execution_recipe" => tools::design::tool_execution_recipe(session, &args),
        "project_create" => tools::project::tool_project_create(session, &args),
        "project_open" => tools::project::tool_project_open(session, &args),
        "project_index" => tools::project::tool_project_index(session, &args),
        "project_shot" => tools::project::tool_project_shot(session, &args),
        "project_shot_patch" => tools::project::tool_project_shot_patch(session, &args),
        "project_preview" => tools::project::tool_project_preview(session, &args),
        "project_commit" => tools::project::tool_project_commit(session, &args),
        "project_export_json" => tools::project::tool_project_export_json(session, &args),
        "project_import_json" => tools::project::tool_project_import_json(session, &args),
        "project_assets_relink" => tools::project::tool_project_assets_relink(session, &args),
        "project_assets_scan" => tools::project::tool_project_assets_scan(session, &args),
        "project_assets_verify" => tools::project::tool_project_assets_verify(session, &args),
        "project_undo" => tools::project::tool_project_undo(session, &args),
        "project_shot_add" => tools::project::tool_project_shot_add(session, &args),
        "project_shot_remove" => tools::project::tool_project_shot_remove(session, &args),
        "project_shot_reorder" => tools::project::tool_project_shot_reorder(session, &args),
        "project_meta_patch" => tools::project::tool_project_meta_patch(session, &args),
        "project_checkout" => tools::project::tool_project_checkout(session, &args),
        "project_save" => tools::project::tool_project_save(session, &args),
        "layer_add" => tools::layer::tool_layer_add(session, &args),
        "layer_update" => tools::layer::tool_layer_update(session, &args),
        "layer_delete" => tools::layer::tool_layer_delete(session, &args),
        "layer_reorder" => tools::layer::tool_layer_reorder(session, &args),
        "layer_duplicate" => tools::layer::tool_layer_duplicate(session, &args),
        "group_add" => tools::layer::tool_group_add(session, &args),
        "group_ungroup" => tools::layer::tool_group_ungroup(session, &args),
        "precomp_add" => tools::layer::tool_precomp_add(session, &args),
        "precomp_list" => tools::layer::tool_precomp_list(session),
        "precomp_ungroup" => tools::layer::tool_precomp_ungroup(session, &args),
        "ellipse_add" => tools::layer::tool_ellipse_add(session, &args),
        "particle_add" => tools::layer::tool_particle_add(session, &args),
        "path_add" => tools::layer::tool_path_add(session, &args),
        "image_add" => tools::layer::tool_image_add(session, &args),
        "video_add" => tools::layer::tool_video_add(session, &args),
        "text_add" => tools::text::tool_text_add(session, &args),
        "text_split" => tools::text::tool_text_split(session, &args),
        "text_reflow" => tools::text::tool_text_reflow(session, &args),
        "text_on_path" => tools::text::tool_text_on_path(session, &args),
        "scene3d_add" => tools::scene3d::tool_scene3d_add(session, &args),
        "scene3d_layer_add" => tools::scene3d::tool_scene3d_layer_add(session, &args),
        "scene3d_preview" => tools::scene3d::tool_scene3d_preview(session, &args),
        "scene3d_vulkan_preview" => tools::scene3d::tool_scene3d_vulkan_preview(session, &args),
        "scene3d_vulkan_add" => tools::scene3d::tool_scene3d_vulkan_add(session, &args),
        "material_preview" => tools::scene3d::tool_material_preview(session, &args),
        "material_layer_add" => tools::scene3d::tool_material_layer_add(session, &args),
        "material_compare" => tools::scene3d::tool_material_compare(session, &args),
        "engine_batch" | "engine_apply" => tools::engine::tool_engine_batch(session, &args),
        "effect_copy" => tools::engine::tool_effect_copy(session, &args),
        "effect_template" => tools::engine::tool_effect_template(session, &args),
        "effect_add" => tools::effect::tool_effect_add(session, &args),
        "effect_update" => tools::effect::tool_effect_update(session, &args),
        "effect_remove" => tools::effect::tool_effect_remove(session, &args),
        "effect_reorder" => tools::effect::tool_effect_reorder(session, &args),
        "filter_add" => tools::effect::tool_filter_add(session, &args),
        "filter_update" => tools::effect::tool_filter_update(session, &args),
        "filter_remove" => tools::effect::tool_filter_remove(session, &args),
        "filter_reorder" => tools::effect::tool_filter_reorder(session, &args),
        "mask_set" => tools::layer::tool_mask_set(session, &args),
        "transform_set" => tools::layer::tool_transform_set(session, &args),
        "layer_timing_set" => tools::timeline::tool_layer_timing_set(session, &args),
        "audio_set" => tools::audio::tool_audio_set(session, &args),
        "audio_clear" => tools::audio::tool_audio_clear(session),
        "audio_add" => tools::audio::tool_audio_add(session, &args),
        "audio_update" => tools::audio::tool_audio_update(session, &args),
        "audio_remove" => tools::audio::tool_audio_remove(session, &args),
        "audio_list" => tools::audio::tool_audio_list(session),
        "timeline_set_duration" => tools::timeline::tool_timeline_set_duration(session, &args),
        "keyframe_set" => tools::timeline::tool_keyframe_set(session, &args),
        "keyframe_remove" => tools::timeline::tool_keyframe_remove(session, &args),
        "keyframe_list" => tools::timeline::tool_keyframe_list(session, &args),
        "selection_set" => tools::misc::tool_selection_set(session, &args),
        "recording_sources" => tools::recording::tool_recording_sources(session, &args),
        "recording_start" => tools::recording::tool_recording_start(session, &args),
        "recording_status" => tools::recording::tool_recording_status(session, &args),
        "recording_stop" => tools::recording::tool_recording_stop(session, &args),
        "render_preview" => tools::render::tool_render_preview(session, &args),
        "render_export" => tools::render::tool_render_export(session, &args),
        "video_export" => tools::render::tool_video_export(session, &args),
        "proxy_export" => tools::render::tool_proxy_export(session, &args),
        "job_status" => tools::job::tool_job_status(session, &args),
        "job_cancel" => tools::job::tool_job_cancel(session, &args),
        "job_list" => tools::job::tool_job_list(session),
        "job_resume" => tools::job::tool_job_resume(session, &args),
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
        "blendModes": schemas::blend_enum(),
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
    schemas::all_tools()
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

fn now_millis() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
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

fn pool_path(session: &Session, project: &str, plan_id: &str) -> Result<PathBuf> {
    Ok(trace_dir(session, project, plan_id)?.join("pool.json"))
}

fn find_layer<'a>(layers: &'a [ude_core::Layer], id: &str) -> Option<&'a ude_core::Layer> {
    for layer in layers {
        if layer.id == id { return Some(layer); }
        if let Some(found) = find_layer(&layer.children, id) { return Some(found); }
    }
    None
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

fn add_shape_layer(
    session: &mut Session,
    args: &Value,
    kind: LayerKind,
    tool_name: &str,
) -> Result<Value> {
    let (x, y, w, h) = bounds_arg(args, tool_name)?;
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

    add_layer_result(session, spec)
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

fn numeric_arg(args: &Value, key: &str, tool: &str) -> Result<f32> {
    args.get(key)
        .and_then(Value::as_f64)
        .map(|value| value as f32)
        .ok_or_else(|| UdeError::InvalidDocument(format!("{tool} needs numeric {key}")))
}

fn bounds_arg(args: &Value, tool: &str) -> Result<(f32, f32, f32, f32)> {
    Ok((
        numeric_arg(args, "x", tool)?,
        numeric_arg(args, "y", tool)?,
        numeric_arg(args, "w", tool)?,
        numeric_arg(args, "h", tool)?,
    ))
}

fn add_layer_result(session: &mut Session, spec: LayerSpec) -> Result<Value> {
    let document = session.require_doc_mut()?;
    let layer = document.add_layer(spec)?.clone();
    Ok(text_result(json!({
        "ok": true,
        "layer": layer,
        "layerCount": document.layers().len()
    })))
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
        .map(|workspace| tools::recording::recording_ai_allowed(&workspace));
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
            "blendModes": schemas::blend_enum(),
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
#[cfg(test)]
mod tests;
