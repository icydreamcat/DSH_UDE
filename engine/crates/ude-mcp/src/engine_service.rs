//! Adapter-facing EngineService facade.

use crate::*;
use crate::server::handle_message;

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

