//! Session state, undo history, frame cache, and jobs.

use std::collections::{HashMap, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};
use ude_core::{Document, Result, UdeError};
use ude_gpu::RuntimeConfig;
use crate::RenderService;

pub struct CommandRecord {
    pub label: String,
    pub doc: Document,
}

#[derive(Debug, Clone)]
pub struct JobView {
    pub id: String,
    pub state: String,
    pub format: String,
    pub path: String,
    pub progress: f32,
    pub bytes: usize,
    pub error: Option<String>,
}

impl JobView {
    pub fn to_json(&self) -> Value {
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

pub struct JobState {
    pub view: JobView,
    pub cancelled: Arc<AtomicBool>,
    pub children: Arc<Mutex<Vec<Child>>>,
}

#[derive(Clone)]
pub struct JobQueue {
    pub inner: Arc<Mutex<JobInner>>,
    pub budget: usize,
}

#[derive(Default)]
pub struct JobInner {
    pub next: u64,
    pub jobs: HashMap<String, JobState>,
}

impl Default for JobQueue {
    fn default() -> Self { Self { inner: Arc::new(Mutex::new(JobInner::default())), budget: 16 } }
}

fn job_is_active(job: &JobState) -> bool {
    matches!(job.view.state.as_str(), "queued" | "running")
}

impl JobQueue {
    fn trim_history(&self, inner: &mut JobInner) {
        let limit = self.budget.saturating_mul(4);
        if inner.jobs.len() <= limit { return; }
        let mut terminal: Vec<(u64, String)> = inner.jobs.iter()
            .filter(|(_, job)| !job_is_active(job))
            .map(|(id, _)| {
                let number = id.strip_prefix("job-").and_then(|value| value.parse::<u64>().ok()).unwrap_or(0);
                (number, id.clone())
            })
            .collect();
        terminal.sort_by_key(|(number, _)| *number);
        for (_, id) in terminal {
            if inner.jobs.len() <= limit { break; }
            inner.jobs.remove(&id);
        }
    }

    pub fn create(
        &self,
        format: &str,
        path: &str,
    ) -> Result<(String, Arc<AtomicBool>, Arc<Mutex<Vec<Child>>>)> {
        let mut inner = self.inner.lock().expect("job queue lock");
        self.trim_history(&mut inner);
        let active = inner.jobs.values().filter(|job| job_is_active(job)).count();
        if active >= self.budget {
            return Err(UdeError::Unsupported(format!(
                "job budget exceeded: {active} active of {}", self.budget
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
        self.trim_history(&mut inner);
        Ok((id, cancelled, children))
    }

    pub fn update(&self, id: &str, state: &str, progress: f32, bytes: usize, error: Option<String>) {
        if let Ok(mut inner) = self.inner.lock()
            && let Some(job) = inner.jobs.get_mut(id)
        {
            job.view.state = state.to_string();
            job.view.progress = progress;
            job.view.bytes = bytes;
            job.view.error = error;
        }
    }

    pub fn snapshot(&self) -> Vec<Value> {
        self.list()
    }

    pub fn restore(&self, values: &[Value]) {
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

    pub fn get(&self, id: &str) -> Option<Value> {
        self.inner
            .lock()
            .ok()
            .and_then(|inner| inner.jobs.get(id).map(|job| job.view.to_json()))
    }

    pub fn list(&self) -> Vec<Value> {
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

    pub fn cancel(&self, id: &str) -> Option<Value> {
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
pub struct CachedFrame {
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub report: Value,
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

pub struct Session {
    pub doc: Option<Document>,
    pub renderer: Option<RenderService>,
    pub workspace: Option<PathBuf>,
    runtime_config: RuntimeConfig,
    pub revision: u64,
    pub undo: Vec<CommandRecord>,
    pub redo: Vec<CommandRecord>,
    pub jobs: JobQueue,
    /// Last successfully applied design plan; used by shot_compose for
    /// plan-level incremental edits without transferring the full document.
    pub(crate) design_plan: Option<Value>,
    pub(crate) design_concept: Option<Value>,
    pub vulkan: Option<crate::vulkan_bridge::VulkanBridge>,
    pub(crate) selection: Value,
    pub frames: HashMap<String, CachedFrame>,
    pub(crate) frame_order: VecDeque<String>,
    pub last_render_revision: u64,
    pub recorder: Option<crate::recorder::RecorderService>,
    pub(crate) design_mode: String,
    pub(crate) plan_lock: bool,
    pub(crate) architecture_required: bool,
    pub(crate) manifest_global: Option<Value>,
    pub(crate) manifest_regions: HashMap<String, Value>,
    pub(crate) manifest: Option<Value>,
    pub(crate) manifest_hash: String,
    pub(crate) manifest_accepted: bool,
    pub(crate) manifest_accepted_revision: u64,
    pub(crate) actor_role: String,
    pub(crate) canvas_preset: String,
    pub(crate) settings_source: Option<String>,
    pub(crate) workspace_settings: Option<Value>,
    pub(crate) execution_recipe: Option<Value>,
    pub(crate) recipe_active: bool,
    pub(crate) block_scope: Option<String>,
    pub(crate) protocol_version: String,
}

const HISTORY_LIMIT: usize = 50;

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

fn autosave_warn(step: &str, path: &Path, error: &dyn std::fmt::Display) {
    eprintln!("ude-service: autosave {step} {} failed: {error}", path.display());
}

fn autosave_discard(path: &Path) {
    if let Err(error) = std::fs::remove_file(path) {
        autosave_warn("cleanup", path, &error);
    }
}

impl Session {
    pub fn design_mode(&self) -> &str { &self.design_mode }
    pub fn set_design_mode(&mut self, mode: String) { self.design_mode = mode; }
    pub fn design_plan(&self) -> Option<&Value> { self.design_plan.as_ref() }
    pub fn set_design_plan(&mut self, plan: Option<Value>) { self.design_plan = plan; }
    pub fn design_concept(&self) -> Option<&Value> { self.design_concept.as_ref() }
    pub fn set_design_concept(&mut self, concept: Option<Value>) { self.design_concept = concept; }
    pub fn execution_recipe(&self) -> Option<&Value> { self.execution_recipe.as_ref() }
    pub fn set_execution_recipe(&mut self, recipe: Option<Value>) { self.execution_recipe = recipe; }
    pub fn recipe_active(&self) -> bool { self.recipe_active }
    pub fn set_recipe_active(&mut self, active: bool) { self.recipe_active = active; }
    pub fn selection(&self) -> &Value { &self.selection }
    pub fn set_selection(&mut self, selection: Value) { self.selection = selection; }
    pub fn manifest_global(&self) -> Option<&Value> { self.manifest_global.as_ref() }
    pub fn set_manifest_global(&mut self, global: Option<Value>) { self.manifest_global = global; }
    pub fn manifest_regions(&self) -> &std::collections::HashMap<String, Value> { &self.manifest_regions }
    pub fn set_manifest_regions(&mut self, regions: std::collections::HashMap<String, Value>) { self.manifest_regions = regions; }
    pub fn set_manifest_region(&mut self, id: String, region: Value) { self.manifest_regions.insert(id, region); }
    pub fn clear_manifest_regions(&mut self) { self.manifest_regions.clear(); }
    pub fn manifest(&self) -> Option<&Value> { self.manifest.as_ref() }
    pub fn set_manifest(&mut self, manifest: Option<Value>) { self.manifest = manifest; }
    pub fn manifest_hash(&self) -> &str { &self.manifest_hash }
    pub fn manifest_accepted(&self) -> bool { self.manifest_accepted }
    pub fn manifest_accepted_revision(&self) -> u64 { self.manifest_accepted_revision }
    pub fn set_manifest_hash(&mut self, hash: String) { self.manifest_hash = hash; }
    pub fn set_manifest_accepted(&mut self, accepted: bool) { self.manifest_accepted = accepted; }
    pub fn set_manifest_accepted_revision(&mut self, revision: u64) { self.manifest_accepted_revision = revision; }
    pub fn set_manifest_acceptance(&mut self, accepted: bool, revision: u64) {
        self.manifest_accepted = accepted;
        self.manifest_accepted_revision = revision;
    }
    pub fn clear_manifest_acceptance(&mut self) { self.set_manifest_acceptance(false, 0); }
    pub fn plan_lock(&self) -> bool { self.plan_lock }
    pub fn architecture_required(&self) -> bool { self.architecture_required }
    pub fn set_plan_lock(&mut self, lock: bool) {
        self.plan_lock = lock;
        self.architecture_required = lock;
    }
    pub fn runtime_config(&self) -> &RuntimeConfig { &self.runtime_config }

    pub fn revision(&self) -> u64 { self.revision }
    pub fn bump_revision(&mut self) { self.revision += 1; }
    pub fn actor_role(&self) -> &str { &self.actor_role }
    pub fn set_actor_role(&mut self, role: String) { self.actor_role = role; }
    pub fn canvas_preset(&self) -> &str { &self.canvas_preset }
    pub fn settings_source(&self) -> Option<&str> { self.settings_source.as_deref() }
    pub fn workspace_settings(&self) -> Option<&Value> { self.workspace_settings.as_ref() }
    pub fn block_scope(&self) -> Option<&str> { self.block_scope.as_deref() }
    pub fn set_block_scope(&mut self, scope: Option<String>) { self.block_scope = scope; }
    pub fn protocol_version(&self) -> &str { &self.protocol_version }
    pub fn set_protocol_version(&mut self, version: String) { self.protocol_version = version; }
}

impl Session {
    pub fn new() -> Self {
        let mut session = Self {
            doc: None,
            renderer: None,
            workspace: None,
            runtime_config: RuntimeConfig::default(),
            revision: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            jobs: JobQueue::default(),
            design_plan: None,
            design_concept: None,
            vulkan: None,
            selection: json!({ "kind": "none", "ids": [] }),
            frames: HashMap::new(),
            frame_order: VecDeque::new(),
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
            runtime_config: RuntimeConfig::default(),
            revision: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            jobs: JobQueue::default(),
            design_plan: None,
            design_concept: None,
            vulkan: None,
            selection: json!({ "kind": "none", "ids": [] }),
            frames: HashMap::new(),
            frame_order: VecDeque::new(),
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

    pub fn load_workspace_settings(&mut self) {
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
        let mut runtime = self.runtime_config.clone();
        if let Some(cores) = value.get("cpuCores").and_then(Value::as_u64)
            && (1..=256).contains(&cores)
        {
            runtime.cpu_cores = Some(cores as usize);
        }
        if let Some(gpu) = value.get("gpuMode").and_then(Value::as_str) {
            runtime.gpu_mode = Some(gpu.to_string());
        }
        if let Some(mb) = value.get("gpuMemoryMb").and_then(Value::as_u64)
            && (64..=65536).contains(&mb)
        {
            runtime.gpu_memory_mb = Some(mb);
        }
        self.runtime_config = runtime;
        self.settings_source = Some(path.display().to_string());
    }

    pub fn canvas_dimensions(&self) -> (u32, u32) {
        match self.canvas_preset.as_str() {
            "4k" | "4K" => (3840, 2160),
            _ => (1920, 1080),
        }
    }

    pub fn snapshot(&self) -> Option<Document> {
        self.doc.clone()
    }

    pub fn commit(&mut self, label: &str, before: Option<Document>) {
        let Some(before) = before else {
            return;
        };
        self.undo.push(CommandRecord {
            label: label.to_string(),
            doc: before,
        });
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.revision += 1;
        self.autosave();
    }

    pub fn reset_history(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.revision = 0;
        self.design_plan = None;
    }

    pub fn undo(&mut self) -> Result<()> {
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
        });
        self.doc = Some(entry.doc);
        self.revision = self.revision.saturating_add(1);
        self.frames.clear();
        self.frame_order.clear();
        self.design_plan = None;
        self.autosave();
        Ok(())
    }

    pub fn redo(&mut self) -> Result<()> {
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
        });
        self.doc = Some(entry.doc);
        self.revision = self.revision.saturating_add(1);
        self.frames.clear();
        self.frame_order.clear();
        self.design_plan = None;
        self.autosave();
        Ok(())
    }

    pub fn autosave(&self) {
        let (Some(doc), Ok(root)) = (self.doc.as_ref(), self.workspace()) else {
            return;
        };
        let path = root.join("cache").join("autosave.json");
        if let Some(parent) = path.parent()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            autosave_warn("mkdir", parent, &error);
            return;
        }
        let text = match serde_json::to_string_pretty(doc) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("ude-service: autosave serialize failed: {error}");
                return;
            }
        };
        let tmp = path.with_extension("json.tmp");
        if let Err(error) = std::fs::write(&tmp, text) {
            autosave_warn("write", &tmp, &error);
            return;
        }
        let backup = path.with_extension("json.bak");
        if path.exists()
            && let Err(error) = std::fs::copy(&path, &backup)
        {
            autosave_warn("backup", &backup, &error);
            autosave_discard(&tmp);
            return;
        }
        if path.exists()
            && let Err(error) = std::fs::remove_file(&path)
        {
            autosave_warn("replace", &path, &error);
            autosave_discard(&tmp);
            return;
        }
        if let Err(error) = std::fs::rename(&tmp, &path) {
            autosave_warn("rename", &path, &error);
            if !path.exists() && backup.exists() {
                if let Err(restore) = std::fs::copy(&backup, &path) {
                    autosave_warn("restore", &path, &restore);
                }
            }
        }
    }

    pub fn workspace(&self) -> Result<PathBuf> {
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
                        if let Err(error) = std::fs::create_dir_all(output.join("cache")) {
                            eprintln!("ude-service: workspace cache {} failed: {error}", output.display());
                            return Err(UdeError::WorkspaceNotSet);
                        }
                        return Ok(output);
                    }
                }
                Err(UdeError::WorkspaceNotSet)
            }
        }
    }

    pub fn require_doc(&self) -> Result<&Document> {
        self.doc.as_ref().ok_or_else(|| {
            UdeError::InvalidDocument("no document; call doc_create first".to_string())
        })
    }

    pub fn require_doc_mut(&mut self) -> Result<&mut Document> {
        self.doc.as_mut().ok_or_else(|| {
            UdeError::InvalidDocument("no document; call doc_create first".to_string())
        })
    }

    pub fn resolve_workspace_path(&self, requested: Option<&str>, default: &str) -> Result<PathBuf> {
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


#[cfg(test)]
mod history_tests {
    use super::*;

    fn frame() -> CachedFrame {
        CachedFrame {
            bytes: vec![0, 0, 0, 255],
            mime_type: "image/png".to_string(),
            report: json!({}),
            rgba: vec![0, 0, 0, 255],
            width: 1,
            height: 1,
        }
    }

    #[test]
    fn workspace_settings_populate_runtime_config_without_env_writes() {
        let root = std::env::temp_dir().join(format!("ude-runtime-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("cache")).expect("cache");
        std::fs::write(
            root.join("cache").join("ude-settings.json"),
            r#"{"cpuCores":6,"gpuMode":"integrated","gpuMemoryMb":2048}"#,
        )
        .expect("settings");
        let before = (
            std::env::var("RAYON_NUM_THREADS").ok(),
            std::env::var("UDE_GPU_MODE").ok(),
            std::env::var("UDE_GPU_TEXTURE_BUDGET_MB").ok(),
        );
        let session = Session::with_workspace(&root);
        let config = session.runtime_config();
        assert_eq!(config.cpu_cores, Some(6));
        assert_eq!(config.gpu_mode.as_deref(), Some("integrated"));
        assert_eq!(config.gpu_memory_mb, Some(2048));
        let after = (
            std::env::var("RAYON_NUM_THREADS").ok(),
            std::env::var("UDE_GPU_MODE").ok(),
            std::env::var("UDE_GPU_TEXTURE_BUDGET_MB").ok(),
        );
        assert_eq!(before, after);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn undo_redo_keep_revision_monotonic_and_clear_frames() {
        let mut session = Session::new();
        session.doc = Some(Document::new(10, 10, "#000000").unwrap());
        session.revision = 5;
        session.frames.insert("old".to_string(), frame());
        session.undo.push(CommandRecord {
            label: "edit".to_string(),
            doc: Document::new(10, 10, "#FFFFFF").unwrap(),
        });

        session.undo().expect("undo");
        assert_eq!(session.revision, 6);
        assert!(session.frames.is_empty());
        assert!(session.frame_order.is_empty());

        session.frames.insert("undo".to_string(), frame());
        session.frame_order.push_back("undo".to_string());
        session.redo().expect("redo");
        assert_eq!(session.revision, 7);
        assert!(session.frames.is_empty());
        assert!(session.frame_order.is_empty());
    }

    #[test]
    fn frame_cache_evicts_in_insertion_order() {
        let mut service = crate::EngineService::new();
        service.insert_frame("a".to_string(), frame());
        service.insert_frame("b".to_string(), frame());
        service.insert_frame("c".to_string(), frame());
        assert_eq!(service.oldest_frame().as_deref(), Some("a"));
        service.insert_frame("a".to_string(), frame());
        assert_eq!(service.oldest_frame().as_deref(), Some("b"));
        service.remove_frame("b");
        assert_eq!(service.oldest_frame().as_deref(), Some("c"));
        service.clear_frames();
        assert_eq!(service.oldest_frame(), None);
    }
}

#[cfg(test)]
mod job_queue_tests {
    use super::JobQueue;

    fn complete(queue: &JobQueue, id: &str) {
        queue.update(id, "completed", 1.0, 1, None);
    }

    #[test]
    fn job_budget_counts_only_active_jobs() {
        let queue = JobQueue::default();
        for _ in 0..20 {
            let (id, _, _) = queue.create("png", "out.png").expect("create");
            complete(&queue, &id);
        }
        assert_eq!(queue.list().len(), 20);

        for _ in 0..16 {
            queue.create("png", "out.png").expect("active create");
        }
        assert!(queue.create("png", "out.png").is_err(), "17th active job must be rejected");

        let active = queue
            .list()
            .into_iter()
            .find(|job| job["state"] == "queued")
            .expect("queued job");
        complete(&queue, active["id"].as_str().expect("id"));
        assert!(queue.create("png", "out.png").is_ok(), "terminal job frees a slot");
    }

    #[test]
    fn job_history_is_trimmed() {
        let queue = JobQueue::default();
        for _ in 0..100 {
            let (id, _, _) = queue.create("png", "out.png").expect("create");
            complete(&queue, &id);
        }
        assert!(queue.list().len() <= 64, "history must be capped");
    }
}
