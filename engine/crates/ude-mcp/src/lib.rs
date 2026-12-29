//! M1 MCP server over stdio.
//!
//! Protocol: newline-delimited JSON-RPC 2.0. stdout carries protocol messages
//! only; diagnostics go to stderr. The engine owns the document in memory and
//! writes previews/saves into `UDE_WORKSPACE`.
//!
//! # Index surface
//! This file is the MCP index: shared commands live here as `pub(crate)`
//! helpers, while domain blocks are re-exported below under `[block: ...]`
//! markers. `dispatch_tool` remains the only MCP tool-name route; modules do
//! not register or dispatch themselves.

#![recursion_limit = "512"]

mod server;
mod resources;
mod catalog;
mod design_support;
mod plan;
mod trace_support;
pub(crate) use ude_service::trace_algo::{color_seed, lineart, pool, region_fill, soft_edges, trace};
mod geometry;
mod schemas;
mod tools;

use std::path::{Component, Path, PathBuf};

use serde_json::{Value, json};

use ude_core::{
    BlendMode, Document, Easing, ImageFit, LayerKind, LayerSpec, MAX_CANVAS,
    MAX_LAYERS, MaskSpec, Result, SCHEMA_VERSION, TextAlign, UdeError,
};
use ude_project::{
    bind_plan_assets, replace_shot_src,
};
use ude_service::ffmpeg::{run_ffmpeg, AudioInput};
use ude_service::{CommandApplied, EngineCommand, LayerPlacement};
pub use ude_service::RenderToolRequest;
pub(crate) use ude_service::EngineService;
pub use server::serve_stdio;
// ── [block: resources] MCP resources ────────────────────────────────────────
pub(crate) use resources::{read_resource, resources_list};

// ── [block: catalog] tool catalog / manifest ───────────────────────────────
pub use catalog::tool_manifest;
pub(crate) use catalog::{active_toolset, toolset_names, tools_list};

// ── [block: geometry] shape / text / path geometry ─────────────────────────
pub(crate) use geometry::{add_shape_layer, styled_text_spec, remap_line_runs, text_path_polyline, sample_polyline};

// ── [block: trace_support] trace artifacts / render helpers ───────────────
pub(crate) use trace_support::{trace_dir, read_trace_file, write_trace_file, now_millis, trace_line_options, path_spec_from_absolute, find_layer, component_bbox, render_base_for_trace};

// ── [block: plan] design plan compile / export ─────────────────────────────
pub(crate) use plan::{compile_design_plan, document_to_plan, project_result, sync_project_asset_paths};

// ── [block: design_support] manifest / block / recipe ──────────────────────
pub(crate) use design_support::{summarize_doc, validate_design_assets, collect_doc_qa, manifest_hash, design_project, design_artifact_path, persist_design_artifacts, load_design_artifacts, validate_manifest_node, bind_design_manifest_to_document, rebuild_manifest, block_dir, block_file, ensure_block_scope, recipe_path, normalize_recipe_steps};
pub(crate) use ude_service::session::CachedFrame;
pub(crate) use server::MODERN_PROTOCOL_VERSION;
#[cfg(test)]
pub(crate) use server::handle_message;

// ── shared commands (lib-owned; exposed crate-wide) ────────────────────────
/// Run the stdio MCP server until EOF.
pub(crate) fn result_receipt(value: &Value) -> Option<Value> {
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

pub(crate) fn skill_approval_path(session: &EngineService) -> Result<PathBuf> {
    Ok(session
        .workspace()?
        .join("cache")
        .join("skill-approvals.json"))
}

pub(crate) fn load_skill_approvals(session: &EngineService) -> Result<Vec<Value>> {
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

pub(crate) fn save_skill_approvals(session: &EngineService, approvals: &[Value]) -> Result<()> {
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

pub(crate) fn skill_is_approved(session: &EngineService, id: &str, version: &str, hash: &str) -> Result<bool> {
    Ok(load_skill_approvals(session)?.iter().any(|entry| {
        entry.get("id").and_then(Value::as_str) == Some(id)
            && entry.get("version").and_then(Value::as_str) == Some(version)
            && entry.get("hash").and_then(Value::as_str) == Some(hash)
    }))
}

pub(crate) fn effect_template_map(document: &Document) -> serde_json::Map<String, Value> {
    document
        .extensions
        .get("ude.effect_templates")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

pub(crate) fn is_edit_tool(name: &str) -> bool {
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
            | "text_on_path"
            | "scene3d_add"
            | "scene3d_layer_add"
            | "scene3d_vulkan_add"
            | "material_layer_add"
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
pub(crate) fn execute_on_session(session: &mut EngineService, name: &str, args: &Value) -> Result<Value> {
    let edit = is_edit_tool(name)
        && !matches!(name, "engine_batch" | "engine_apply" | "reference_trace" | "trace_brush" | "trace_anchor" | "trace_refine" | "trace_region_fill" | "trace_line_from_regions" | "trace_component");
    let before = if edit { session.snapshot() } else { None };
    let result = dispatch_tool(session, name, args);
    if edit && result.is_ok() {
        session.commit(name, before);
    }
    result
}

pub(crate) fn call_tool(session: &mut EngineService, params: &Value) -> Value {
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

pub(crate) fn is_protected_mutation(name: &str) -> bool {
    is_edit_tool(name) || matches!(name, "undo" | "redo" | "doc_load" | "doc_recover")
}

pub(crate) fn is_actor_mutation(name: &str) -> bool {
    is_protected_mutation(name) || name == "doc_create"
}

pub(crate) fn is_executor_mutation(name: &str) -> bool {
    is_actor_mutation(name)
}

// ── [index: MCP tool routing] only MCP tool-name → module route ────────────
pub(crate) fn dispatch_tool(session: &mut EngineService, name: &str, args: &Value) -> Result<Value> {
    if session.actor_role() == "executor" {
        let approved_trace = name == "reference_trace"
            && args.get("planId").and_then(Value::as_str).is_some();
        if is_executor_mutation(name) && !session.recipe_active() && !approved_trace {
            return Err(UdeError::Unsupported(
                "execution_recipe: executor mutations must run inside execution_recipe.run"
                    .to_string(),
            ));
        }
    } else if session.actor_role() != "main" && is_actor_mutation(name) {
        return Err(UdeError::Unsupported(format!(
            "hard_workflow: actor role \"{}\" is read-only for document mutations",
            session.actor_role()
        )));
    }
    if session.actor_role() != "main"
        && name == "design_manifest"
        && args.get("action").and_then(Value::as_str) == Some("accept")
    {
        return Err(UdeError::Unsupported(
            "hard_workflow: only the main producing agent can accept a manifest".to_string(),
        ));
    }
    if session.actor_role() != "executor"
        && session.architecture_required()
        && session.manifest_global().is_none()
        && is_protected_mutation(name)
    {
        return Err(UdeError::Unsupported(
            "hard_workflow: architecture is required; set design_manifest global before mutating"
                .to_string(),
        ));
    }
    if session.actor_role() != "executor"
        && session.plan_lock()
        && !session.manifest_accepted()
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
        "doc_get" => tools::doc::tool_doc_get(session, &args),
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
        "perception_observe" => tools::perception::tool_perception_observe(session, &args),
        "skill_approval" => tools::misc::tool_skill_approval(session, &args),
        "skill_search" => tools::skill::tool_skill_search(session, &args),
        "skill_read" => tools::skill::tool_skill_read(session, &args),
        "skill_assign" => tools::skill::tool_skill_assign(session, &args),
        "skill_validate" => tools::skill::tool_skill_validate(session, &args),
        "agent_dispatch" => tools::coord::tool_agent_dispatch(session, &args),
        "agent_dispatch_batch" => tools::coord::tool_agent_dispatch_batch(session, &args),
        "coord_inbox" => tools::coord::tool_coord_inbox(session, &args),
        "coord_handoff" => tools::coord::tool_coord_handoff(session, &args),
        "coord_query" => tools::coord::tool_coord_query(session, &args),
        "coord_receipt" => tools::coord::tool_coord_receipt(session, &args),
        "coord_consult" => tools::coord::tool_coord_consult(session, &args),
        "tools_index" => tools::misc::tool_tools_index(session, &args),
        "tools_schema" => tools::misc::tool_tools_schema(session, &args),
        "review_contact_sheet" => tools::render::tool_review_contact_sheet(session, &args),
        "brand_kit" => tools::design::tool_brand_kit(session, &args),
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
        "font_catalog_build" => tools::font::tool_font_catalog_build(session, &args),
        "font_catalog_page" => tools::font::tool_font_catalog_page(session, &args),
        "font_catalog_import" => tools::font::tool_font_catalog_import(session, &args),
        "font_catalog_lookup" => tools::font::tool_font_catalog_lookup(session, &args),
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

pub(crate) fn text_result(value: Value) -> Value {
    let text =
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{\"ok\":false}".to_string());
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": false
    })
}

pub(crate) fn tool_error(error: &UdeError) -> Value {
    json!({
        "content": [{ "type": "text", "text": format!("{}: {}", error.code(), error) }],
        "isError": true
    })
}

pub(crate) fn capabilities_result(session: &EngineService) -> Value {
    text_result(json!({
        "name": "ude",
        "version": env!("CARGO_PKG_VERSION"),
        "schemaVersion": SCHEMA_VERSION,
        "mcpProtocol": session.protocol_version(),
        "toolset": active_toolset(),
        "toolsets": toolset_names(),
        "modes": ["simple", "pro", "free"],
        "canvas": { "max": MAX_CANVAS },
        "layers": { "types": ["rect", "ellipse", "image", "text", "video", "particle", "path", "group", "precomp", "scene3d"], "max": MAX_LAYERS, "masks": ["rect", "ellipse", "path"] },
        "formats": { "image": ["png", "jpeg", "webp"], "video": ["mp4", "webm", "gif"], "psd": true },
        "blendModes": schemas::blend_enum(),
        "effects": ["dropShadow", "outerGlow", "innerShadow", "innerGlow", "colorOverlay", "stroke", "gradientOverlay", "patternOverlay", "bevel", "satin"],
        "filters": ["blur", "posterize", "duotone", "levels", "hueSaturation", "filmGrain", "sharpen", "motionBlur", "unsharp", "highPass", "curves", "vignette", "glass"],
        "history": { "undoLimit": 50, "autosave": true, "recovery": true },
        "timeline": { "keyframes": ["x", "y", "w", "h", "opacity", "rotation", "scale_x", "scale_y", "effects.<id>.<field>", "filters.<id>.<field>"], "audio": true },
        "fonts": ude_service::system_font_summary(),
        "jobs": { "async": true, "formats": ["png", "jpeg", "webp", "psd", "mp4", "webm", "gif"] },
        "renderer": {
            "backend": "wgpu",
            "initialized": ude_service::render_runtime::renderer_ready(session)
        },
        "scene3d": {
            "backends": ude_scene3d::backend_status(),
            "software": true,
            "hardwareRayQuery": false
        }
    }))
}

pub(crate) fn plan_arg<'a>(args: &'a Value, tool: &str) -> Result<&'a Value> {
    args.get("plan")
        .filter(|value| value.is_object())
        .ok_or_else(|| UdeError::InvalidDocument(format!("{tool}: missing object `plan`")))
}

pub(crate) fn plan_f64(value: &Value, key: &str, context: &str) -> Result<f64> {
    value
        .get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| UdeError::InvalidDocument(format!("{context}: `{key}` must be a number")))
}

pub(crate) fn plan_opt_f64(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(Value::as_f64)
}

pub(crate) fn plan_u32(value: &Value, key: &str, context: &str) -> Result<u32> {
    let number = plan_f64(value, key, context)?;
    if !number.is_finite() || number < 0.0 || number.fract() != 0.0 || number > u32::MAX as f64 {
        return Err(UdeError::InvalidDocument(format!(
            "{context}: `{key}` must be a non-negative integer"
        )));
    }
    Ok(number as u32)
}

pub(crate) fn plan_opt_str(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

pub(crate) fn parse_layer_kind(kind: &str, context: &str) -> Result<LayerKind> {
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

pub(crate) fn parse_text_align(value: &Value) -> TextAlign {
    match value.get("align").and_then(Value::as_str).unwrap_or("left") {
        "center" => TextAlign::Center,
        "right" => TextAlign::Right,
        _ => TextAlign::Left,
    }
}

pub(crate) fn parse_image_fit(value: &Value) -> ImageFit {
    match value.get("fit").and_then(Value::as_str).unwrap_or("cover") {
        "contain" => ImageFit::Contain,
        "stretch" => ImageFit::Stretch,
        _ => ImageFit::Cover,
    }
}

pub(crate) fn parse_easing(value: Option<&Value>) -> Easing {
    match value.and_then(Value::as_str).unwrap_or("linear") {
        "hold" => Easing::Hold,
        "easeIn" => Easing::EaseIn,
        "easeOut" => Easing::EaseOut,
        "easeInOut" => Easing::EaseInOut,
        _ => Easing::Linear,
    }
}

pub(crate) fn scope_arg(args: &Value) -> Result<Option<MaskSpec>> {
    match args.get("scope") {
        None | Some(Value::Null) => Ok(None),
        Some(value) => serde_json::from_value(value.clone())
            .map(Some)
            .map_err(|error| UdeError::InvalidDocument(format!("invalid scope: {error}"))),
    }
}

pub(crate) fn numeric_arg(args: &Value, key: &str, tool: &str) -> Result<f32> {
    args.get(key)
        .and_then(Value::as_f64)
        .map(|value| value as f32)
        .ok_or_else(|| UdeError::InvalidDocument(format!("{tool} needs numeric {key}")))
}

pub(crate) fn bounds_arg(args: &Value, tool: &str) -> Result<(f32, f32, f32, f32)> {
    Ok((
        numeric_arg(args, "x", tool)?,
        numeric_arg(args, "y", tool)?,
        numeric_arg(args, "w", tool)?,
        numeric_arg(args, "h", tool)?,
    ))
}

pub(crate) fn add_layer_command(session: &mut EngineService, spec: LayerSpec) -> Result<(ude_core::Layer, usize)> {
    match session.apply_command(EngineCommand::AddLayer { spec })? {
        CommandApplied::Layer { layer, layer_count } => Ok((layer, layer_count)),
        _ => unreachable!("add layer command result"),
    }
}

pub(crate) fn add_layers_command(session: &mut EngineService, specs: Vec<LayerSpec>, front: bool) -> Result<(Vec<ude_core::Layer>, usize)> {
    match session.apply_command(EngineCommand::AddLayers { specs, front })? {
        CommandApplied::LayersAdded { layers, layer_count } => Ok((layers, layer_count)),
        _ => unreachable!("add layers command result"),
    }
}

pub(crate) fn add_layer_result(session: &mut EngineService, spec: LayerSpec) -> Result<Value> {
    let (layer, layer_count) = add_layer_command(session, spec)?;
    Ok(text_result(json!({
        "ok": true,
        "layer": layer,
        "layerCount": layer_count
    })))
}

pub(crate) fn string_arg(args: &Value, key: &str, tool: &str) -> Result<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .ok_or_else(|| UdeError::InvalidDocument(format!("{tool} needs string {key}")))
}

pub(crate) fn optional_string(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(ToString::to_string)
}

pub(crate) fn opacity_arg(args: &Value) -> Result<f32> {
    Ok(args.get("opacity").and_then(Value::as_f64).unwrap_or(1.0) as f32)
}

pub(crate) fn blend_arg(args: &Value) -> Result<BlendMode> {
    match args.get("blend") {
        None => Ok(BlendMode::Normal),
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|_| UdeError::InvalidDocument("unknown blend mode".to_string())),
    }
}

pub(crate) fn tool_result_bytes(value: &Value) -> usize {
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

pub(crate) fn audio_inputs(document: &Document, workspace: &Path, fps: f32) -> Result<Vec<AudioInput>> {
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

pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

pub(crate) fn frame_cache_key(document: &Document, scale: f32) -> Result<String> {
    let mut bytes = serde_json::to_vec(document)?;
    bytes.extend_from_slice(&scale.to_bits().to_le_bytes());
    Ok(format!("{:016x}", fnv1a(&bytes)))
}

pub(crate) fn fps_to_f32(fps: &str) -> Result<f32> {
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

/// Stable capability manifest for external, tool-mode callers.
#[cfg(test)]
mod tests;

/// HTTP/CLI-visible JSON-RPC entry. Reuses the stdio server's routing exactly.
pub fn handle_jsonrpc(
    service: &mut ude_service::EngineService,
    message: serde_json::Value,
) -> Option<serde_json::Value> {
    crate::server::handle_message(service, message)
}
