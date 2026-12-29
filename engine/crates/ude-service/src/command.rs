//! EngineService session boundary and typed engine commands.
//!
//! EngineService owns session state and persistence. It has no protocol
//! callback into an adapter; MCP/CLI must call engine entry points, not
//! register themselves as the executor.

use std::path::{Path, PathBuf};

use ude_core::Document;

use serde::Deserialize;
use serde_json::{Value, json, Map};
use ude_core::{Result, UdeError};

use crate::session::Session;
use ude_core::{AudioTrack, EffectEntry, FilterEntry, Keyframe, Layer, LayerSpec, LayerTiming, MaskSpec, Transform};


/// Typed engine command. Adapters translate their protocol into this; they do
/// not mutate `Document` directly.
#[derive(Debug, Clone)]
pub struct LayerPlacement {
    pub layer_id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub rotation: f32,
    pub anchor_x: f32,
    pub anchor_y: f32,
}

/// Common layer-update fields. Nested sub-schema patches remain in `extra`
/// until their own typed patch types land.
#[derive(Debug, Clone, Deserialize)]
pub struct LayerUpdate {
    pub layer_id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub visible: Option<bool>,
    #[serde(default)]
    pub opacity: Option<f32>,
    #[serde(default)]
    pub fill_opacity: Option<f32>,
    #[serde(default)]
    pub blend: Option<ude_core::BlendMode>,
    #[serde(default)]
    pub x: Option<f32>,
    #[serde(default)]
    pub y: Option<f32>,
    #[serde(default)]
    pub w: Option<f32>,
    #[serde(default)]
    pub h: Option<f32>,
    #[serde(default)]
    pub corner_radius: Option<f32>,
    #[serde(default)]
    pub fill: Option<String>,
    #[serde(default)]
    pub transform: Option<Transform>,
    #[serde(default)]
    pub mask: Option<Option<MaskSpec>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Validated object patch for effect/filter updates. Field semantics are
/// effect/filter-specific; the command layer only guarantees an object.
#[derive(Debug, Clone, Default)]
pub struct ObjectPatch(Map<String, Value>);

impl ObjectPatch {
    pub fn from_value(value: Value) -> Result<Self> {
        match value {
            Value::Object(map) => Ok(Self(map)),
            Value::Null => Ok(Self::default()),
            _ => Err(UdeError::InvalidDocument("patch must be a JSON object".into())),
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    pub fn as_value(&self) -> Value {
        Value::Object(self.0.clone())
    }
}

impl LayerUpdate {
    pub fn to_value(&self) -> Value {
        let mut map = self.extra.clone();
        map.insert("layer_id".into(), json!(self.layer_id));
        if let Some(value) = &self.name { map.insert("name".into(), json!(value)); }
        if let Some(value) = self.visible { map.insert("visible".into(), json!(value)); }
        if let Some(value) = self.opacity { map.insert("opacity".into(), json!(value)); }
        if let Some(value) = self.fill_opacity { map.insert("fill_opacity".into(), json!(value)); }
        if let Some(value) = &self.blend { map.insert("blend".into(), serde_json::to_value(value).unwrap_or(Value::Null)); }
        for (key, value) in [("x", self.x), ("y", self.y), ("w", self.w), ("h", self.h), ("corner_radius", self.corner_radius)] {
            if let Some(value) = value { map.insert(key.into(), json!(value)); }
        }
        if let Some(value) = &self.fill { map.insert("fill".into(), json!(value)); }
        if let Some(value) = &self.transform { map.insert("transform".into(), serde_json::to_value(value).unwrap_or(Value::Null)); }
        if let Some(value) = &self.mask {
            map.insert("mask".into(), match value { Some(mask) => serde_json::to_value(mask).unwrap_or(Value::Null), None => Value::Null });
        }
        Value::Object(map)
    }
}

pub enum EngineCommand {
    AddLayers { specs: Vec<LayerSpec>, front: bool },
    AddLayer { spec: LayerSpec },
    DeleteLayer { layer_id: String },
    ReorderLayer { layer_id: String, index: usize },
    DuplicateLayer { layer_id: String, new_id: Option<String> },
    SetTransform { layer_id: String, transform: Transform },
    SetMask { layer_id: String, mask: Option<MaskSpec>, frame: Option<u32> },
    GroupLayers { layer_ids: Vec<String>, id: Option<String>, name: Option<String> },
    Ungroup { group_id: String },
    PrecompFromGroup { group_id: String },
    GroupFromPrecomp { layer_id: String },
    AddEffect { layer_id: String, entry: EffectEntry },
    UpdateEffect { layer_id: String, effect_id: String, patch: ObjectPatch, scope: Option<Option<MaskSpec>> },
    RemoveEffect { layer_id: String, effect_id: String },
    ReorderEffect { layer_id: String, effect_id: String, index: usize },
    AddFilter { entry: FilterEntry },
    UpdateFilter { filter_id: String, patch: ObjectPatch, scope: Option<Option<MaskSpec>> },
    RemoveFilter { filter_id: String },
    ReorderFilter { filter_id: String, index: usize },
    Undo,
    Redo,
    SetAudio { track: Option<AudioTrack> },
    AddAudio { track: AudioTrack },
    UpdateAudio { id: String, src: Option<String>, offset_frames: Option<i64>, volume: Option<f32> },
    RemoveAudio { id: String },
    UpdateLayer { update: LayerUpdate },
    CreateDocument { width: u32, height: u32, background: String },
    SaveDocument { path: PathBuf },
    LoadDocument { path: PathBuf },
    RecoverDocument,
    SetDuration { frames: u32, fps: Option<String> },
    SetKeyframe { layer_id: Option<String>, property: String, keyframe: Keyframe },
    RemoveKeyframe { layer_id: Option<String>, property: String, frame: u32 },
    SetLayerTiming { layer_id: String, timing: LayerTiming },
    ReflowText { group_id: String, advance: f32 },
    PlaceLayers { placements: Vec<LayerPlacement> },
    SetExtension { key: String, value: Value },
    RemoveExtension { key: String },
    ReplaceDocument { doc: Option<Document> },
    RestoreState { doc: Option<Document>, design_plan: Option<Value>, design_concept: Option<Value>, revision: u64 },
}

pub enum CommandApplied {
    LayersAdded { layers: Vec<Layer>, layer_count: usize },
    Layer { layer: Layer, layer_count: usize },
    Deleted { layer_id: String, layer_count: usize },
    Reordered { layer_ids: Vec<String> },
    Duplicated { layer: Layer },
    Transformed { layer: Layer },
    MaskUpdated { layer: Layer },
    Grouped { group: Layer },
    Ungrouped { moved: usize, layer_ids: Vec<String> },
    Precomp { layer: Layer, precomp_count: usize },
    PrecompUngrouped { moved: usize },
    EffectAdded { layer: Layer, effect_count: usize },
    EffectUpdated { entry: EffectEntry, effect_count: usize },
    EffectRemoved { layer_id: String, effect_count: usize },
    EffectReordered { effect_ids: Vec<String> },
    FilterAdded { filters: Vec<FilterEntry> },
    FilterUpdated { entry: FilterEntry },
    FilterRemoved { filter_count: usize },
    FilterReordered { filter_ids: Vec<String> },
    History { revision: u64, layer_count: usize, can_undo: bool, can_redo: bool },
    AudioTracks { tracks: Vec<AudioTrack> },
    LayerUpdated { layer: Layer },
    DocumentCreated { width: u32, height: u32, background: String, revision: u64 },
    DocumentSaved { path: String, bytes: usize },
    DocumentLoaded { path: String, schema_version: u32, layer_count: usize, revision: u64 },
    Duration { frames: u32, fps: String },
    KeyframeChanged { layer_id: Option<String>, property: String, frame: u32 },
    LayerTimingSet { layer: Layer },
    TextReflowed { count: usize, layer_count: usize },
    LayersPlaced { count: usize },
    ExtensionSet,
    DocumentSet,
}

impl Session {
    /// Apply one typed engine command. Adapters must use the free function
    /// `apply_command` below; this method is service-internal.
    pub(crate) fn apply_command(&mut self, command: EngineCommand) -> Result<CommandApplied> {
        match command {
            EngineCommand::AddLayers { specs, front } => {
                let document = self.require_doc_mut()?;
                let mut layers = Vec::with_capacity(specs.len());
                for spec in specs {
                    let layer = document.add_layer(spec)?.clone();
                    if front {
                        document.reorder_layer(&layer.id, 0)?;
                    }
                    layers.push(layer);
                }
                let layer_count = document.layers().len();
                Ok(CommandApplied::LayersAdded { layers, layer_count })
            }
            EngineCommand::AddLayer { spec } => {
                let document = self.require_doc_mut()?;
                let layer = document.add_layer(spec)?.clone();
                let layer_count = document.layers().len();
                Ok(CommandApplied::Layer { layer, layer_count })
            }
            EngineCommand::DeleteLayer { layer_id } => {
                let document = self.require_doc_mut()?;
                let removed = document.delete_layer(&layer_id)?;
                Ok(CommandApplied::Deleted {
                    layer_id: removed.id,
                    layer_count: document.layers().len(),
                })
            }
            EngineCommand::ReorderLayer { layer_id, index } => {
                let document = self.require_doc_mut()?;
                document.reorder_layer(&layer_id, index)?;
                Ok(CommandApplied::Reordered {
                    layer_ids: document.layers().iter().map(|layer| layer.id.clone()).collect(),
                })
            }
            EngineCommand::DuplicateLayer { layer_id, new_id } => {
                let document = self.require_doc_mut()?;
                let layer = document.duplicate_layer(&layer_id, new_id)?.clone();
                Ok(CommandApplied::Duplicated { layer })
            }
            EngineCommand::SetTransform { layer_id, transform } => {
                let document = self.require_doc_mut()?;
                let layer = document.set_transform(&layer_id, transform)?.clone();
                Ok(CommandApplied::Transformed { layer })
            }
            EngineCommand::SetMask { layer_id, mask, frame } => {
                let document = self.require_doc_mut()?;
                let layer = if let Some(frame) = frame {
                    let mask = mask.ok_or_else(|| {
                        UdeError::InvalidDocument("mask_set with frame needs a mask".to_string())
                    })?;
                    document.set_mask_keyframe(&layer_id, frame, mask)?.clone()
                } else {
                    document.set_mask(&layer_id, mask)?.clone()
                };
                Ok(CommandApplied::MaskUpdated { layer })
            }
            EngineCommand::GroupLayers { layer_ids, id, name } => {
                let document = self.require_doc_mut()?;
                let group = document.group_layers(&layer_ids, id, name)?.clone();
                Ok(CommandApplied::Grouped { group })
            }
            EngineCommand::Ungroup { group_id } => {
                let document = self.require_doc_mut()?;
                let moved = document.ungroup(&group_id)?;
                let layer_ids = document.layers().iter().map(|layer| layer.id.clone()).collect();
                Ok(CommandApplied::Ungrouped { moved, layer_ids })
            }
            EngineCommand::PrecompFromGroup { group_id } => {
                let document = self.require_doc_mut()?;
                let layer = document.precomp_from_group(&group_id)?.clone();
                let precomp_count = document.precomps.len();
                Ok(CommandApplied::Precomp { layer, precomp_count })
            }
            EngineCommand::GroupFromPrecomp { layer_id } => {
                let document = self.require_doc_mut()?;
                let moved = document.group_from_precomp(&layer_id)?;
                Ok(CommandApplied::PrecompUngrouped { moved })
            }
            EngineCommand::AddEffect { layer_id, entry } => {
                let document = self.require_doc_mut()?;
                let layer = document.add_effect(&layer_id, entry)?.clone();
                let effect_count = layer.effects.len();
                Ok(CommandApplied::EffectAdded { layer, effect_count })
            }
            EngineCommand::UpdateEffect { layer_id, effect_id, patch, scope } => {
                let document = self.require_doc_mut()?;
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
                merge_object(&mut value, &patch.as_value())?;
                let next: ude_core::LayerEffect = serde_json::from_value(value)
                    .map_err(|error| UdeError::InvalidDocument(format!("invalid effect: {error}")))?;
                next.validate()?;
                entry.set_effect(next);
                if let Some(scope) = scope {
                    entry.set_scope(scope);
                }
                let entry = entry.clone();
                let effect_count = layer.effects.len();
                Ok(CommandApplied::EffectUpdated { entry, effect_count })
            }
            EngineCommand::RemoveEffect { layer_id, effect_id } => {
                let document = self.require_doc_mut()?;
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
                Ok(CommandApplied::EffectRemoved { layer_id, effect_count: layer.effects.len() })
            }
            EngineCommand::ReorderEffect { layer_id, effect_id, index } => {
                let document = self.require_doc_mut()?;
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
                Ok(CommandApplied::EffectReordered {
                    effect_ids: layer.effects.iter().filter_map(|entry| entry.id()).map(str::to_string).collect(),
                })
            }
            EngineCommand::AddFilter { entry } => {
                let document = self.require_doc_mut()?;
                document.add_filter(entry)?;
                Ok(CommandApplied::FilterAdded { filters: document.filters().to_vec() })
            }
            EngineCommand::UpdateFilter { filter_id, patch, scope } => {
                let document = self.require_doc_mut()?;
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
                merge_object(&mut value, &patch.as_value())?;
                let next: ude_core::CanvasFilter = serde_json::from_value(value)
                    .map_err(|error| UdeError::InvalidDocument(format!("invalid filter: {error}")))?;
                next.validate()?;
                entry.set_filter(next);
                if let Some(scope) = scope {
                    entry.set_scope(scope);
                }
                Ok(CommandApplied::FilterUpdated { entry: entry.clone() })
            }
            EngineCommand::RemoveFilter { filter_id } => {
                let document = self.require_doc_mut()?;
                let index = document
                    .filters()
                    .iter()
                    .position(|entry| entry.id() == Some(filter_id.as_str()))
                    .ok_or_else(|| UdeError::InvalidDocument(format!("unknown filter id \"{filter_id}\"")))?;
                document.filters_mut().remove(index);
                Ok(CommandApplied::FilterRemoved { filter_count: document.filters().len() })
            }
            EngineCommand::Undo => {
                self.undo()?;
                let layer_count = self.require_doc()?.layers().len();
                Ok(CommandApplied::History {
                    revision: self.revision,
                    layer_count,
                    can_undo: !self.undo.is_empty(),
                    can_redo: !self.redo.is_empty(),
                })
            }
            EngineCommand::Redo => {
                self.redo()?;
                let layer_count = self.require_doc()?.layers().len();
                Ok(CommandApplied::History {
                    revision: self.revision,
                    layer_count,
                    can_undo: !self.undo.is_empty(),
                    can_redo: !self.redo.is_empty(),
                })
            }
            EngineCommand::UpdateLayer { update } => {
                let layer = self.update_layer_from_args(&update.to_value())?;
                Ok(CommandApplied::LayerUpdated { layer })
            }
            EngineCommand::SetAudio { track } => {
                let document = self.require_doc_mut()?;
                document.set_audio(track)?;
                Ok(CommandApplied::AudioTracks { tracks: document.composition.audio_tracks.clone() })
            }
            EngineCommand::AddAudio { track } => {
                let document = self.require_doc_mut()?;
                document.add_audio_track(track)?;
                Ok(CommandApplied::AudioTracks { tracks: document.composition.audio_tracks.clone() })
            }
            EngineCommand::UpdateAudio { id, src, offset_frames, volume } => {
                let document = self.require_doc_mut()?;
                document.update_audio_track(&id, src, offset_frames, volume)?;
                Ok(CommandApplied::AudioTracks { tracks: document.composition.audio_tracks.clone() })
            }
            EngineCommand::RemoveAudio { id } => {
                let document = self.require_doc_mut()?;
                document.remove_audio_track(&id)?;
                Ok(CommandApplied::AudioTracks { tracks: document.composition.audio_tracks.clone() })
            }
            EngineCommand::CreateDocument { width, height, background } => {
                let document = Document::new(width, height, &background)?;
                self.doc = Some(document);
                self.reset_history();
                self.autosave();
                Ok(CommandApplied::DocumentCreated { width, height, background, revision: self.revision })
            }
            EngineCommand::SaveDocument { path } => {
                let document = self.require_doc()?;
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
                Ok(CommandApplied::DocumentSaved {
                    path: path.display().to_string(),
                    bytes: text.len(),
                })
            }
            EngineCommand::LoadDocument { path } => {
                let text = std::fs::read_to_string(&path)?;
                let mut document: Document = serde_json::from_str(&text)?;
                document.ensure_ids();
                document.validate()?;
                self.doc = Some(document);
                self.reset_history();
                self.autosave();
                let doc = self.require_doc()?;
                Ok(CommandApplied::DocumentLoaded {
                    path: path.display().to_string(),
                    schema_version: doc.schema_version,
                    layer_count: doc.layers().len(),
                    revision: self.revision,
                })
            }
            EngineCommand::SetDuration { frames, fps } => {
                let document = self.require_doc_mut()?;
                document.set_duration(frames, fps)?;
                Ok(CommandApplied::Duration {
                    frames: document.composition.duration.frames,
                    fps: document.composition.duration.fps.clone(),
                })
            }
            EngineCommand::SetKeyframe { layer_id, property, keyframe } => {
                let frame = keyframe.frame;
                let document = self.require_doc_mut()?;
                if let Some(layer_id) = &layer_id {
                    document.set_keyframe(layer_id, &property, keyframe)?;
                } else if property.starts_with("filters.") {
                    document.set_filter_keyframe(&property, keyframe)?;
                } else {
                    return Err(UdeError::InvalidDocument(
                        "keyframe_set needs layer_id for layer properties".to_string(),
                    ));
                }
                Ok(CommandApplied::KeyframeChanged { layer_id, property, frame })
            }
            EngineCommand::RemoveKeyframe { layer_id, property, frame } => {
                let document = self.require_doc_mut()?;
                if let Some(layer_id) = &layer_id {
                    document.remove_keyframe(layer_id, &property, frame)?;
                } else if property.starts_with("filters.") {
                    document.remove_filter_keyframe(&property, frame)?;
                } else {
                    return Err(UdeError::InvalidDocument(
                        "keyframe_remove needs layer_id for layer properties".to_string(),
                    ));
                }
                Ok(CommandApplied::KeyframeChanged { layer_id, property, frame })
            }
            EngineCommand::ReplaceDocument { doc } => {
                self.doc = doc;
                Ok(CommandApplied::DocumentSet)
            }
            EngineCommand::RestoreState { doc, design_plan, design_concept, revision } => {
                self.doc = doc;
                self.design_plan = design_plan;
                self.design_concept = design_concept;
                self.revision = revision;
                Ok(CommandApplied::DocumentSet)
            }
            EngineCommand::SetExtension { key, value } => {
                let document = self.require_doc_mut()?;
                document.extensions.insert(key, value);
                Ok(CommandApplied::ExtensionSet)
            }
            EngineCommand::RemoveExtension { key } => {
                let document = self.require_doc_mut()?;
                document.extensions.remove(&key);
                Ok(CommandApplied::ExtensionSet)
            }
            EngineCommand::PlaceLayers { placements } => {
                let document = self.require_doc_mut()?;
                let mut count = 0usize;
                for placement in placements {
                    if let Some(layer) = document
                        .layers_mut()
                        .iter_mut()
                        .find(|layer| layer.id == placement.layer_id)
                    {
                        layer.x = placement.x;
                        layer.y = placement.y;
                        layer.w = placement.w;
                        layer.h = placement.h;
                        layer.transform.rotation = placement.rotation;
                        layer.transform.anchor_x = placement.anchor_x;
                        layer.transform.anchor_y = placement.anchor_y;
                        count += 1;
                    }
                }
                Ok(CommandApplied::LayersPlaced { count })
            }
            EngineCommand::ReflowText { group_id, advance } => {
                let document = self.require_doc_mut()?;
                let count = document.reflow_text_group(&group_id, advance)?;
                Ok(CommandApplied::TextReflowed { count, layer_count: document.layers().len() })
            }
            EngineCommand::SetLayerTiming { layer_id, timing } => {
                let document = self.require_doc_mut()?;
                let layer = document.set_layer_timing(&layer_id, timing)?.clone();
                Ok(CommandApplied::LayerTimingSet { layer })
            }
            EngineCommand::RecoverDocument => {
                let root = self.workspace()?;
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
                self.doc = Some(document);
                self.reset_history();
                let doc = self.require_doc()?;
                Ok(CommandApplied::DocumentLoaded {
                    path: path.display().to_string(),
                    schema_version: doc.schema_version,
                    layer_count: doc.layers().len(),
                    revision: self.revision,
                })
            }
            EngineCommand::ReorderFilter { filter_id, index } => {
                let document = self.require_doc_mut()?;
                let current = document
                    .filters()
                    .iter()
                    .position(|entry| entry.id() == Some(filter_id.as_str()))
                    .ok_or_else(|| UdeError::InvalidDocument(format!("unknown filter id \"{filter_id}\"")))?;
                let target = index.min(document.filters().len().saturating_sub(1));
                let entry = document.filters_mut().remove(current);
                document.filters_mut().insert(target, entry);
                Ok(CommandApplied::FilterReordered {
                    filter_ids: document.filters().iter().filter_map(|entry| entry.id()).map(str::to_string).collect(),
                })
            }
        }
    }
}

/// Adapter-facing command entry. Adapters may pass typed commands but may not
/// call Session mutation methods directly.
pub fn apply_command(session: &mut Session, command: EngineCommand) -> Result<CommandApplied> {
    session.apply_command(command)
}

pub struct EngineService {
    session: Session,
}

impl EngineService {
    pub fn apply_command(&mut self, command: EngineCommand) -> Result<CommandApplied> { self.session.apply_command(command) }
    pub(crate) fn session_mut(&mut self) -> &mut Session { &mut self.session }
    pub fn vulkan_bridge(&self) -> Option<&crate::vulkan_bridge::VulkanBridge> { self.session.vulkan.as_ref() }
    pub fn render_document(&mut self, document: &Document, request: &crate::RenderRequest, base_dir: &Path) -> Result<ude_gpu::RenderOutput> {
        crate::render_runtime::render_document(self, document, request, base_dir)
    }
    pub fn render_layer(&mut self, document: &Document, layer: &ude_core::Layer, base_dir: &Path) -> Result<Option<ude_gpu::LayerRender>> {
        crate::render_runtime::render_layer(self, document, layer, base_dir)
    }
    pub fn render_with_cancel(&mut self, document: &Document, request: &crate::RenderRequest, base_dir: &Path, cancel: &std::sync::atomic::AtomicBool) -> Result<ude_gpu::RenderOutput> {
        crate::render_runtime::render_with_cancel(self, document, request, base_dir, cancel)
    }
    pub fn renderer_ready(&self) -> bool { crate::render_runtime::renderer_ready(self) }
    pub fn renderer_ref(&self) -> Option<&crate::RenderService> { self.session.renderer.as_ref() }
    pub fn ensure_vulkan(&mut self, width: u32, height: u32) -> Result<()> { crate::vulkan_runtime::ensure_vulkan(&mut self.session, width, height) }
    pub fn vulkan_render(&mut self, scene: &ude_scene3d::Scene3d, width: u32, height: u32) -> Result<Vec<u8>> { crate::vulkan_runtime::vulkan_render(&mut self.session, scene, width, height) }
    pub fn doc(&self) -> Option<&Document> { self.session.doc.as_ref() }
    pub fn set_jobs(&mut self, jobs: crate::session::JobQueue) { self.session.jobs = jobs; }
    pub fn recording_sources(&mut self, args: &Value) -> Result<Value> { crate::recording::sources(&mut self.session, args) }
    pub fn recording_start(&mut self, args: &Value) -> Result<Value> { crate::recording::start(&mut self.session, args) }
    pub fn recording_status(&mut self, args: &Value) -> Result<Value> { crate::recording::status(&mut self.session, args) }
    pub fn recording_stop(&mut self, args: &Value) -> Result<Value> { crate::recording::stop(&mut self.session, args) }
    pub fn frame_cached(&self, id: &str) -> Option<crate::session::CachedFrame> { self.session.frames.get(id).cloned() }
    pub fn insert_frame(&mut self, id: String, frame: crate::session::CachedFrame) {
        if self.session.frames.insert(id.clone(), frame).is_some() {
            self.session.frame_order.retain(|key| key != &id);
        }
        self.session.frame_order.push_back(id);
    }
    pub fn frame_count(&self) -> usize { self.session.frames.len() }
    pub fn frame_keys(&self) -> Vec<String> { self.session.frame_order.iter().cloned().collect() }
    pub fn recorder_status(&mut self) -> Option<Value> { self.session.recorder.as_mut().map(|recorder| recorder.status()) }
    pub fn oldest_frame(&self) -> Option<String> { self.session.frame_order.front().cloned() }
    pub fn remove_frame(&mut self, id: &str) {
        self.session.frames.remove(id);
        self.session.frame_order.retain(|key| key != id);
    }
    pub fn require_doc(&self) -> Result<&Document> { self.session.require_doc() }
    pub fn revision(&self) -> u64 { self.session.revision() }
    pub fn runtime_config(&self) -> &crate::RuntimeConfig { self.session.runtime_config() }
    pub fn bump_revision(&mut self) { self.session.bump_revision(); }
    pub fn workspace(&self) -> Result<PathBuf> { self.session.workspace() }
    pub fn resolve_workspace_path(&self, requested: Option<&str>, default: &str) -> Result<PathBuf> { self.session.resolve_workspace_path(requested, default) }
    pub fn actor_role(&self) -> &str { self.session.actor_role() }
    pub fn set_actor_role(&mut self, role: String) { self.session.set_actor_role(role); }
    pub fn snapshot(&self) -> Option<Document> { self.session.snapshot() }
    pub fn commit(&mut self, label: &str, before: Option<Document>) { self.session.commit(label, before); }
    pub fn autosave(&self) { self.session.autosave(); }
    pub fn canvas_dimensions(&self) -> (u32, u32) { self.session.canvas_dimensions() }
    pub fn canvas_preset(&self) -> &str { self.session.canvas_preset() }
    pub fn settings_source(&self) -> Option<&str> { self.session.settings_source() }
    pub fn workspace_settings(&self) -> Option<&Value> { self.session.workspace_settings() }
    pub fn block_scope(&self) -> Option<&str> { self.session.block_scope() }
    pub fn set_block_scope(&mut self, scope: Option<String>) { self.session.set_block_scope(scope); }
    pub fn protocol_version(&self) -> &str { self.session.protocol_version() }
    pub fn set_protocol_version(&mut self, version: String) { self.session.set_protocol_version(version); }
    pub fn control_plane_url(&self) -> Option<&str> { self.session.control_plane_url() }
    pub fn set_control_plane_url(&mut self, url: String) { self.session.set_control_plane_url(url); }
    pub fn plan_lock(&self) -> bool { self.session.plan_lock() }
    pub fn architecture_required(&self) -> bool { self.session.architecture_required() }
    pub fn set_plan_lock(&mut self, lock: bool) { self.session.set_plan_lock(lock); }
    pub fn design_mode(&self) -> &str { self.session.design_mode() }
    pub fn set_design_mode(&mut self, mode: String) { self.session.set_design_mode(mode); }
    pub fn design_plan(&self) -> Option<&Value> { self.session.design_plan() }
    pub fn set_design_plan(&mut self, plan: Option<Value>) { self.session.set_design_plan(plan); }
    pub fn design_concept(&self) -> Option<&Value> { self.session.design_concept() }
    pub fn set_design_concept(&mut self, concept: Option<Value>) { self.session.set_design_concept(concept); }
    pub fn execution_recipe(&self) -> Option<&Value> { self.session.execution_recipe() }
    pub fn set_execution_recipe(&mut self, recipe: Option<Value>) { self.session.set_execution_recipe(recipe); }
    pub fn recipe_active(&self) -> bool { self.session.recipe_active() }
    pub fn set_recipe_active(&mut self, active: bool) { self.session.set_recipe_active(active); }
    pub fn selection(&self) -> &Value { self.session.selection() }
    pub fn set_selection(&mut self, selection: Value) { self.session.set_selection(selection); }
    pub fn manifest_hash(&self) -> &str { self.session.manifest_hash() }
    pub fn set_manifest_hash(&mut self, hash: String) { self.session.set_manifest_hash(hash); }
    pub fn manifest_accepted(&self) -> bool { self.session.manifest_accepted() }
    pub fn manifest_accepted_revision(&self) -> u64 { self.session.manifest_accepted_revision() }
    pub fn set_manifest_acceptance(&mut self, accepted: bool, revision: u64) { self.session.set_manifest_acceptance(accepted, revision); }
    pub fn clear_manifest_acceptance(&mut self) { self.session.clear_manifest_acceptance(); }
    pub fn manifest(&self) -> Option<&Value> { self.session.manifest() }
    pub fn set_manifest(&mut self, manifest: Option<Value>) { self.session.set_manifest(manifest); }
    pub fn manifest_global(&self) -> Option<&Value> { self.session.manifest_global() }
    pub fn set_manifest_global(&mut self, global: Option<Value>) { self.session.set_manifest_global(global); }
    pub fn manifest_regions(&self) -> &std::collections::HashMap<String, Value> { self.session.manifest_regions() }
    pub fn set_manifest_regions(&mut self, regions: std::collections::HashMap<String, Value>) { self.session.set_manifest_regions(regions); }
    pub fn set_manifest_region(&mut self, id: String, region: Value) { self.session.set_manifest_region(id, region); }
    pub fn clear_manifest_regions(&mut self) { self.session.clear_manifest_regions(); }
    pub fn last_render_revision(&self) -> u64 { self.session.last_render_revision }
    pub fn set_last_render_revision(&mut self, revision: u64) { self.session.last_render_revision = revision; }
    pub fn frames(&self) -> &std::collections::HashMap<String, crate::session::CachedFrame> { &self.session.frames }
    pub fn clear_frames(&mut self) {
        self.session.frames.clear();
        self.session.frame_order.clear();
    }
    pub fn jobs(&self) -> &crate::session::JobQueue { &self.session.jobs }
    pub fn jobs_status(&self, id: &str) -> Result<Value> { crate::jobs::status(&self.session, id) }
    pub fn jobs_cancel(&self, id: &str) -> Result<Value> { crate::jobs::cancel(&self.session, id) }
    pub fn jobs_list(&self) -> Value { crate::jobs::list(&self.session) }
    pub fn undo_depth(&self) -> usize { self.session.undo.len() }
    pub fn redo_depth(&self) -> usize { self.session.redo.len() }
    pub fn vulkan(&self) -> Option<&crate::vulkan_bridge::VulkanBridge> { self.session.vulkan.as_ref() }
    pub fn set_vulkan(&mut self, vulkan: Option<crate::vulkan_bridge::VulkanBridge>) { self.session.vulkan = vulkan; }
    pub fn recorder(&self) -> Option<&crate::recorder::RecorderService> { self.session.recorder.as_ref() }

    pub fn observe_perception(
        &mut self,
        rgba: &[u8],
        width: u32,
        height: u32,
        mountain: Option<&crate::perception::MountainExpectation>,
        mode: &str,
    ) -> Result<crate::perception::ObservationDecision> {
        let doc_revision = self.session.revision();
        let backend = self.session.perception_backend();
        let doc = self.session.require_doc()?;
        let snapshot = crate::perception::observe_document(
            backend.as_ref(),
            &crate::perception::PerceptionInput {
                document: doc,
                doc_revision,
                rgba,
                width,
                height,
                mountain,
            },
        )?;
        let mode_norm = mode.trim().to_ascii_lowercase();
        let critical_qa_count = if matches!(mode_norm.as_str(), "auto" | "l3") {
            let ws = self.session.workspace().ok();
            let qa = crate::perception::collect_deterministic_qa(doc, ws.as_deref());
            qa.get("criticalCount")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize
        } else {
            0
        };
        self.session
            .observations
            .record_and_decide(snapshot, mode, critical_qa_count)
            .map_err(crate::perception::map_err)
    }

    pub fn observe_aspects(
        &mut self,
        rgba: &[u8],
        width: u32,
        height: u32,
        mountain: Option<&crate::perception::MountainExpectation>,
        mode: &str,
        aspects: &[String],
        debug: bool,
    ) -> Result<(crate::perception::ObservationDecision, Value)> {
        let doc = self.session.require_doc()?;
        let doc_revision = self.session.revision();
        let mode_norm = mode.trim().to_ascii_lowercase();
        let mhash = crate::perception::mountain_hash(mountain);
        let want_qa = aspects.iter().any(|a| a == "qa");

        if mode_norm == "auto"
            && let Some(cached) = self.session.observations.cached_for(doc_revision, mhash).cloned()
        {
            let qa = want_qa.then(|| {
                let ws = self.session.workspace().ok();
                crate::perception::collect_deterministic_qa(doc, ws.as_deref())
            });
            let decision = crate::perception::ObservationDecision {
                level: "L0".to_string(),
                wake_agent: false,
                reason: "cached revision slice".to_string(),
                base_version: Some(cached.obs_version),
                version: cached.obs_version,
                doc_revision,
                delta: None,
                snapshot: debug.then(|| cached.clone()),
                roi_hint: None,
            };
            let payload = crate::perception::format_aspect_payload(
                &decision,
                &cached,
                aspects,
                qa.as_ref(),
                debug,
            );
            return Ok((decision, payload));
        }

        let backend = self.session.perception_backend();
        let doc = self.session.require_doc()?;
        let snapshot = crate::perception::observe_document(
            backend.as_ref(),
            &crate::perception::PerceptionInput {
                document: doc,
                doc_revision,
                rgba,
                width,
                height,
                mountain,
            },
        )?;
        let qa = (matches!(mode_norm.as_str(), "auto" | "l3") || want_qa).then(|| {
            let ws = self.session.workspace().ok();
            crate::perception::collect_deterministic_qa(doc, ws.as_deref())
        });
        let critical_qa_count = qa
            .as_ref()
            .and_then(|q| q.get("criticalCount"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let decision = self
            .session
            .observations
            .record_and_decide(snapshot, mode, critical_qa_count)
            .map_err(crate::perception::map_err)?;
        self.session.observations.set_cache_key(doc_revision, mhash);
        let latest = self
            .session
            .observations
            .latest()
            .ok_or_else(|| UdeError::InvalidDocument("missing recorded observation".to_string()))?;
        let payload = crate::perception::format_aspect_payload(
            &decision,
            latest,
            aspects,
            qa.as_ref(),
            debug,
        );
        Ok((decision, payload))
    }

    pub fn perception_aspect_slice(&self, aspect: &str) -> Result<Value> {
        let aspects = crate::perception::parse_aspects(Some(&json!(aspect)))?;
        let snapshot = self
            .session
            .observations
            .latest()
            .ok_or_else(|| UdeError::InvalidDocument("no perception observation recorded".to_string()))?;
        let qa = if aspects.iter().any(|a| a == "qa") {
            let doc = self.session.require_doc()?;
            let ws = self.session.workspace().ok();
            Some(crate::perception::collect_deterministic_qa(doc, ws.as_deref()))
        } else {
            None
        };
        let decision = crate::perception::ObservationDecision {
            level: "L2".to_string(),
            wake_agent: false,
            reason: "cached aspect slice".to_string(),
            base_version: None,
            version: snapshot.obs_version,
            doc_revision: snapshot.doc_revision,
            delta: None,
            snapshot: None,
            roi_hint: None,
        };
        Ok(crate::perception::format_aspect_payload(
            &decision,
            snapshot,
            &aspects,
            qa.as_ref(),
            false,
        ))
    }

    pub fn perception_latest(&self) -> Option<&crate::perception::PerceptionSnapshot> {
        self.session.observations.latest()
    }

    pub fn perception_snapshot(&self, id_or_rev: u64) -> Option<&crate::perception::PerceptionSnapshot> {
        self.session
            .observations
            .snapshot_by_version_or_revision(id_or_rev)
    }

    pub fn perception_diff(&self, from: u64, to: u64) -> Result<crate::perception::PerceptionDelta> {
        self.session
            .observations
            .diff(from, to)
            .map_err(crate::perception::map_err)
    }

    pub fn collect_doc_qa(&self) -> Result<Value> {
        let doc = self.session.require_doc()?;
        let ws = self.session.workspace().ok();
        Ok(crate::perception::collect_deterministic_qa(doc, ws.as_deref()))
    }

    pub fn clear_observations(&mut self) {
        self.session.observations.clear();
    }

    pub fn new() -> Self {
        Self { session: Session::new() }
    }

    pub fn with_workspace(path: impl Into<PathBuf>) -> Self {
        Self { session: Session::with_workspace(path) }
    }

    pub(crate) fn session(&self) -> &Session {
        &self.session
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
        self.session.set_plan_lock(value.get("plan_lock").and_then(Value::as_bool).unwrap_or(false));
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
            _ => unreachable!("add layer command result"),
        }
    }
    #[test]
    fn layer_structural_commands_roundtrip() {
        let mut session = Session::new();
        session.doc = Some(Document::new(32, 32, "#000000").expect("doc"));
        let mut first = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 8.0, 8.0);
        first.id = Some("a".to_string());
        first.fill = Some("#FF0000".to_string());
        let mut second = LayerSpec::new(LayerKind::Rect, 4.0, 4.0, 8.0, 8.0);
        second.id = Some("b".to_string());
        second.fill = Some("#00FF00".to_string());
        session.apply_command(EngineCommand::AddLayer { spec: first }).expect("first");
        session.apply_command(EngineCommand::AddLayer { spec: second }).expect("second");

        match session.apply_command(EngineCommand::ReorderLayer { layer_id: "b".to_string(), index: 0 }).expect("reorder") {
            CommandApplied::Reordered { layer_ids } => assert_eq!(layer_ids, vec!["b".to_string(), "a".to_string()]),
            _ => unreachable!("reorder result"),
        }
        match session.apply_command(EngineCommand::DuplicateLayer { layer_id: "a".to_string(), new_id: Some("a-copy".to_string()) }).expect("duplicate") {
            CommandApplied::Duplicated { layer } => assert_eq!(layer.id, "a-copy"),
            _ => unreachable!("duplicate result"),
        }
        match session.apply_command(EngineCommand::DeleteLayer { layer_id: "b".to_string() }).expect("delete") {
            CommandApplied::Deleted { layer_id, layer_count } => {
                assert_eq!(layer_id, "b");
                assert_eq!(layer_count, 2);
            }
            _ => unreachable!("delete result"),
        }
    }

}

fn merge_object(base: &mut Value, patch: &Value) -> Result<()> {
    let (Some(base), Some(patch)) = (base.as_object_mut(), patch.as_object()) else {
        return Err(UdeError::InvalidDocument("patch must be a JSON object".to_string()));
    };
    for (key, value) in patch {
        base.insert(key.clone(), value.clone());
    }
    Ok(())
}

impl Session {
    pub fn update_layer_from_args(&mut self, args: &Value) -> Result<Layer> {
    let layer_id = string_arg(args, "layer_id", "layer_update")?;
    let document = self.require_doc_mut()?;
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
    if let Some(opacity) = args.get("fill_opacity").and_then(Value::as_f64) {
        next.fill_opacity = opacity as f32;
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
        Ok(layer)
    }
}

fn string_arg(args: &Value, key: &str, tool: &str) -> Result<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .ok_or_else(|| UdeError::InvalidDocument(format!("{tool} needs string {key}")))
}
