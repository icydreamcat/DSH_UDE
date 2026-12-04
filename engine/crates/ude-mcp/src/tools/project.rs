//! `.udep` project tools: save/open/patch/shot/assets.

use crate::EngineService;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::{CommandApplied, EngineCommand, Result, Session, compile_design_plan, document_to_plan, project_result, string_arg, sync_project_asset_paths, text_result};
use crate::tools::render::tool_render_preview;
use ude_project::{
    PreviewInfo, Project, auto_relink_assets, bind_plan_assets, ensure_asset_layout,
    missing_assets, relink_asset, replace_shot_src, scan_assets, upgrade_asset_hashes,
    verify_assets,
};
use ude_core::{Document, LayerKind, UdeError};

pub(crate) fn project_path(session: &EngineService, args: &Value) -> Result<PathBuf> {
    session.resolve_workspace_path(
        args.get("path").and_then(Value::as_str),
        "projects/default/design.udep",
    )
}

pub(crate) fn create_project_at(path: &Path, plan: &Value) -> Result<Value> {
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

pub(crate) fn tool_project_create(session: &EngineService, args: &Value) -> Result<Value> {
    let plan = args
        .get("plan")
        .filter(|value| value.is_object())
        .ok_or_else(|| UdeError::InvalidDocument("project_create: missing `plan`".to_string()))?;
    let path = project_path(session, args)?;
    create_project_at(&path, plan)
}

pub(crate) fn tool_project_import_json(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_project_export_json(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_project_preview(session: &EngineService, args: &Value) -> Result<Value> {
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
    let mut preview_session = EngineService::with_workspace(root);
    ude_service::command::apply_command(&mut preview_session, EngineCommand::ReplaceDocument { doc: Some(document) })?;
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

pub(crate) fn tool_project_commit(session: &EngineService, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    project_result(Project::compact(&path))?;
    let project = project_result(Project::open(&path))?;
    Ok(text_result(project_summary(&project, &path)))
}

pub(crate) fn tool_project_save(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn project_summary(project: &Project, path: &Path) -> Value {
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

pub(crate) fn tool_project_open(session: &EngineService, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let (project, recovered) = project_result(Project::open_recovering(&path))?;
    let mut summary = project_summary(&project, &path);
    summary["recovered"] = json!(recovered);
    Ok(text_result(summary))
}

pub(crate) fn tool_project_index(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_project_shot(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_project_shot_patch(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_project_assets_relink(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_project_assets_scan(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_project_assets_verify(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_project_undo(session: &EngineService, args: &Value) -> Result<Value> {
    let path = project_path(session, args)?;
    let project = project_result(Project::undo_last(&path))?;
    Ok(text_result(project_summary(&project, &path)))
}

pub(crate) fn tool_project_shot_add(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_project_shot_remove(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_project_shot_reorder(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_project_meta_patch(session: &EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_project_checkout(session: &mut EngineService, args: &Value) -> Result<Value> {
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
    ude_service::command::apply_command(session, EngineCommand::ReplaceDocument { doc: Some(document) })?;
    let document = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "layers": document.layers().len(),
        "fromSnapshot": from_snapshot,
        "warnings": warnings
    })))
}
