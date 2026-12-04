//! Design plan/manifest, block scopes and recipe support.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use serde_json::{Value, json};

use ude_core::{Document, Result, UdeError};

use crate::{EngineService, schemas};

pub(crate) fn summarize_doc(doc: &Document) -> Value {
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

pub(crate) fn validate_design_assets(doc: &Document, workspace: Option<&Path>) -> Result<()> {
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

pub(crate) fn collect_doc_qa(doc: &Document, workspace: Option<&Path>) -> Value {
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

pub(crate) fn manifest_hash(value: &Value) -> String {
    let text = serde_json::to_string(value).unwrap_or_default();
    let mut hash = 1469598103934665603u64;
    for byte in text.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(1099511628211);
    }
    format!("{hash:016x}")
}

pub(crate) fn design_project(session: &EngineService, args: &Value) -> Result<String> {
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

pub(crate) fn design_artifact_path(session: &EngineService, project: &str) -> Result<PathBuf> {
    Ok(session
        .workspace()?
        .join("projects")
        .join(project)
        .join("artifacts")
        .join("design")
        .join("manifest.json"))
}

pub(crate) fn persist_design_artifacts(session: &EngineService, project: &str) -> Result<()> {
    let path = design_artifact_path(session, project)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let value = json!({
        "schemaVersion": 1,
        "project": project,
        "global": session.manifest_global(),
        "regions": session.manifest_regions(),
        "manifest": session.manifest(),
        "manifestHash": session.manifest_hash(),
        "accepted": session.manifest_accepted(),
        "acceptedRevision": session.manifest_accepted_revision(),
        "updatedAt": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
    });
    let text = serde_json::to_string_pretty(&value)?;
    std::fs::write(path, text)?;
    Ok(())
}

pub(crate) fn load_design_artifacts(session: &mut EngineService, project: &str) -> Result<Value> {
    let path = design_artifact_path(session, project)?;
    let text = std::fs::read_to_string(&path).map_err(|error| {
        UdeError::InvalidDocument(format!(
            "cannot load manifest artifacts {}: {error}",
            path.display()
        ))
    })?;
    let value: Value = serde_json::from_str(&text)?;
    session.set_manifest_global(value
        .get("global")
        .cloned()
        .filter(|value| !value.is_null()));
    session.set_manifest_regions(value
        .get("regions")
        .and_then(Value::as_object)
        .map(|regions| {
            regions
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default());
    session.set_manifest(value
        .get("manifest")
        .cloned()
        .filter(|value| !value.is_null()));
    session.set_manifest_hash(value
        .get("manifestHash")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string());
    session.set_manifest_acceptance(
        value.get("accepted").and_then(Value::as_bool).unwrap_or(false),
        value.get("acceptedRevision").and_then(Value::as_u64).unwrap_or(0),
    );
    Ok(json!({
        "ok": true,
        "action": "load",
        "project": project,
        "path": path.display().to_string(),
        "accepted": session.manifest_accepted(),
        "manifestHash": session.manifest_hash(),
        "regions": session.manifest_regions().keys().cloned().collect::<Vec<_>>()
    }))
}

pub(crate) fn validate_manifest_node(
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

pub(crate) fn clear_design_manifest_binding(session: &mut EngineService) {
    if let Some(doc) = session.doc_mut() {
        doc.extensions.remove("ude.design_manifest");
    }
}

pub(crate) fn bind_design_manifest_to_document(session: &mut EngineService) {
    let hash = session.manifest_hash().to_string();
    let accepted_revision = session.manifest_accepted_revision();
    let recipe = session.execution_recipe().and_then(|recipe| recipe.get("recipeId")).cloned();
    let recipe_active = session.recipe_active();
    let regions: Vec<String> = session.manifest_regions().keys().cloned().collect();
    let Some(doc) = session.doc_mut() else {
        return;
    };
    doc.extensions.insert(
        "ude.design_manifest".to_string(),
        json!({
            "manifestHash": hash,
            "acceptedRevision": accepted_revision,
            "executionRecipe": recipe,
            "recipeActive": recipe_active,
            "regions": regions
        }),
    );
}

pub(crate) fn rebuild_manifest(session: &mut EngineService) -> Result<()> {
    let global = session
        .manifest_global()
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
            .manifest_regions()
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
    session.set_manifest_hash(manifest_hash(&manifest));
    session.set_manifest(Some(manifest));
    session.clear_manifest_acceptance();
    clear_design_manifest_binding(session);
    Ok(())
}

pub(crate) fn block_dir(session: &EngineService, project: &str) -> Result<PathBuf> {
    Ok(design_artifact_path(session, project)?
        .parent()
        .ok_or_else(|| UdeError::WorkspaceNotSet)?
        .join("blocks"))
}

pub(crate) fn block_file(session: &EngineService, project: &str, kind: &str, block_id: &str) -> Result<PathBuf> {
    let safe: String = block_id
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') { ch } else { '-' })
        .collect();
    Ok(block_dir(session, project)?.join(format!("{kind}-{safe}.json")))
}

pub(crate) fn ensure_block_scope(session: &EngineService, block_id: &str) -> Result<()> {
    if session.actor_role() == "block-designer" {
        if let Some(scope) = session.block_scope() {
            if scope != block_id {
                return Err(UdeError::Unsupported(format!(
                    "design_block: block scope is \"{scope}\", not \"{block_id}\""
                )));
            }
        }
    }
    Ok(())
}

pub(crate) fn recipe_path(session: &EngineService, project: &str, recipe_id: &str) -> Result<PathBuf> {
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

pub(crate) fn recipe_tool_known(name: &str) -> bool {
    schemas::all_tools()
        .get("tools")
        .and_then(Value::as_array)
        .is_some_and(|tools| tools.iter().any(|tool| tool.get("name").and_then(Value::as_str) == Some(name)))
}

pub(crate) fn normalize_recipe_steps(value: &Value) -> Result<Vec<Value>> {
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

