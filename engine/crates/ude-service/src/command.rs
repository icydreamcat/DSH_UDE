//! Adapter-facing EngineService and command boundary.
//!
//! The service owns session state and the command facade. Adapters (MCP, CLI,
//! panel) register a `CommandHandler` that translates their protocol into
//! operations; the service never depends on an adapter crate.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use ude_core::{Result, UdeError};

use crate::session::Session;
use ude_core::{Layer, LayerSpec};


/// Typed engine command. Adapters translate their protocol into this; they do
/// not mutate `Document` directly.
pub enum EngineCommand {
    AddLayer { spec: LayerSpec },
}

pub enum CommandApplied {
    Layer { layer: Layer, layer_count: usize },
}

impl Session {
    /// Apply one typed engine command through the service boundary.
    pub fn apply_command(&mut self, command: EngineCommand) -> Result<CommandApplied> {
        match command {
            EngineCommand::AddLayer { spec } => {
                let document = self.require_doc_mut()?;
                let layer = document.add_layer(spec)?.clone();
                let layer_count = document.layers().len();
                Ok(CommandApplied::Layer { layer, layer_count })
            }
        }
    }
}

pub struct CommandRequest {
    pub name: String,
    pub args: Value,
}

impl CommandRequest {
    pub fn new(name: impl Into<String>, args: Value) -> Self {
        Self { name: name.into(), args }
    }
}

pub trait CommandHandler {
    fn execute(&mut self, session: &mut Session, request: CommandRequest) -> Result<Value>;
    fn handle_message(&mut self, _session: &mut Session, _message: Value) -> Option<Value> {
        None
    }
}

pub struct EngineService {
    session: Session,
    handler: Option<Box<dyn CommandHandler>>,
}

impl EngineService {
    /// Service-only constructor. Adapters must use `with_handler`.
    pub fn new() -> Self {
        Self { session: Session::new(), handler: None }
    }

    pub fn with_handler(handler: Box<dyn CommandHandler>) -> Self {
        Self { session: Session::new(), handler: Some(handler) }
    }

    pub fn with_workspace(path: impl Into<PathBuf>) -> Self {
        Self { session: Session::with_workspace(path), handler: None }
    }

    pub fn with_workspace_and_handler(path: impl Into<PathBuf>, handler: Box<dyn CommandHandler>) -> Self {
        Self { session: Session::with_workspace(path), handler: Some(handler) }
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn session_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    /// Execute one adapter command through the registered handler.
    pub fn execute(&mut self, name: &str, args: &Value) -> Result<Value> {
        let handler = self
            .handler
            .as_mut()
            .ok_or_else(|| UdeError::Unsupported("EngineService has no command handler".to_string()))?;
        handler.execute(&mut self.session, CommandRequest::new(name, args.clone()))
    }

    /// Adapter entry for raw JSON-RPC.
    pub fn handle_message(&mut self, message: Value) -> Option<Value> {
        self.handler
            .as_mut()
            .and_then(|handler| handler.handle_message(&mut self.session, message))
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

    pub fn save_session(&self, path: &Path) -> Result<()> {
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
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(&state)?)?;
        Ok(())
    }

    pub fn load_session(&mut self, path: &Path) -> Result<()> {
        let value: Value = serde_json::from_slice(&std::fs::read(path)?)?;
        if let Some(doc) = value.get("document") {
            self.session.doc = if doc.is_null() { None } else { Some(serde_json::from_value(doc.clone())?) };
        }
        self.session.revision = value.get("revision").and_then(Value::as_u64).unwrap_or(0);
        self.session.workspace = value.get("workspace").and_then(Value::as_str).map(PathBuf::from);
        if let Some(sel) = value.get("selection") {
            self.session.selection = sel.clone();
        }
        if let Some(mode) = value.get("design_mode").and_then(Value::as_str) {
            self.session.design_mode = mode.to_string();
        }
        self.session.plan_lock = value.get("plan_lock").and_then(Value::as_bool).unwrap_or(false);
        if let Some(plan) = value.get("design_plan") {
            self.session.design_plan = (!plan.is_null()).then(|| plan.clone());
        }
        if let Some(concept) = value.get("design_concept") {
            self.session.design_concept = (!concept.is_null()).then(|| concept.clone());
        }
        if let Some(preset) = value.get("canvas_preset").and_then(Value::as_str) {
            self.session.canvas_preset = preset.to_string();
        }
        if let Some(jobs) = value.get("jobs").and_then(Value::as_array) {
            self.session.jobs.restore(jobs);
        }
        Ok(())
    }
}

impl Default for EngineService {
    fn default() -> Self {
        Self::new()
    }
}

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
        Ok(Self {
            kind: value.get("kind").and_then(Value::as_str).unwrap_or("preview").to_string(),
            width: value.get("width").and_then(Value::as_u64).unwrap_or(1280) as u32,
            height: value.get("height").and_then(Value::as_u64).unwrap_or(720) as u32,
            scale: value.get("scale").and_then(Value::as_f64).unwrap_or(1.0) as f32,
            path: value.get("path").and_then(Value::as_str).map(str::to_string),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ude_core::{Document, LayerKind};

    #[test]
    fn add_layer_command_goes_through_session() {
        let mut session = Session::new();
        session.doc = Some(Document::new(32, 32, "#000000").expect("doc"));
        let mut spec = LayerSpec::new(LayerKind::Rect, 1.0, 2.0, 8.0, 9.0);
        spec.fill = Some("#FF0000".to_string());
        match session.apply_command(EngineCommand::AddLayer { spec }).expect("command") {
            CommandApplied::Layer { layer, layer_count } => {
                assert_eq!(layer_count, 1);
                assert_eq!(layer.id, "layer-1");
            }
        }
    }
}
