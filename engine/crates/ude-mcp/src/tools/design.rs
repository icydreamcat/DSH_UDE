//! MCP tool family (moved from lib.rs).

use crate::EngineService;
use std::collections::HashSet;
use serde_json::{Value, json};
use ude_core::{Result, UdeError};
use crate::{
    EngineCommand, bind_design_manifest_to_document, block_dir, block_file, collect_doc_qa, compile_design_plan, dispatch_tool,
    design_artifact_path, design_project, ensure_block_scope, load_design_artifacts, manifest_hash,
    normalize_recipe_steps, persist_design_artifacts, plan_arg, rebuild_manifest,
    recipe_path, summarize_doc, text_result, validate_design_assets, validate_manifest_node,
};

pub(crate) fn tool_design_plan(session: &EngineService, args: &Value) -> Result<Value> {
    let plan = plan_arg(args, "design_plan")?;
    let (doc, warnings) = compile_design_plan(plan)?;
    validate_design_assets(&doc, session.workspace().ok().as_deref())?;
    Ok(text_result(json!({
        "ok": true,
        "summary": summarize_doc(&doc),
        "warnings": warnings
    })))
}

pub(crate) fn tool_design_apply(session: &mut EngineService, args: &Value) -> Result<Value> {
    let plan = plan_arg(args, "design_apply")?;
    let (doc, warnings) = compile_design_plan(plan)?;
    validate_design_assets(&doc, session.workspace().ok().as_deref())?;
    let before = session.snapshot();
    session.apply_command(EngineCommand::ReplaceDocument { doc: Some(doc) })?;
    if let Some(before) = before {
        session.commit("design_apply", Some(before));
    } else {
        session.bump_revision();
        session.autosave();
    }
    session.set_design_plan(Some(plan.clone()));
    if let Some(concept) = plan.get("concept") {
        session.set_design_concept(Some(concept.clone()));
    }
    let doc = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "revision": session.revision(),
        "summary": summarize_doc(doc),
        "warnings": warnings
    })))
}

pub(crate) fn tool_shot_compose(session: &mut EngineService, args: &Value) -> Result<Value> {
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
    let mut plan = session.design_plan().cloned().ok_or_else(|| {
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
    session.apply_command(EngineCommand::ReplaceDocument { doc: Some(doc) })?;
    if let Some(before) = before {
        session.commit("shot_compose", Some(before));
    } else {
        session.bump_revision();
        session.autosave();
    }
    session.set_design_plan(Some(plan));
    let doc = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "revision": session.revision(),
        "shot": shot_id,
        "summary": summarize_doc(doc),
        "warnings": warnings
    })))
}

pub(crate) fn tool_design_qa(session: &EngineService) -> Result<Value> {
    let doc = session.require_doc()?;
    Ok(text_result(collect_doc_qa(
        doc,
        session.workspace().ok().as_deref(),
    )))
}

pub(crate) fn tool_design_mode(session: &mut EngineService, args: &Value) -> Result<Value> {
    if let Some(mode) = args.get("mode").and_then(Value::as_str) {
        if !matches!(mode, "rules" | "free" | "tool") {
            return Err(UdeError::InvalidDocument(
                "mode must be rules, free or tool".to_string(),
            ));
        }
        if session.design_mode() != mode || mode != "free" {
            session.clear_manifest_acceptance();
        }
        session.set_design_mode(mode.to_string());
        session.set_plan_lock(if mode == "tool" {
            false
        } else {
            args.get("planLock")
                .and_then(Value::as_bool)
                .unwrap_or(true)
        });
    }
    if let Some(lock) = args.get("planLock").and_then(Value::as_bool) {
        if session.design_mode() == "tool" && lock {
            return Err(UdeError::InvalidDocument(
                "tool mode is direct-call; planLock must be false".to_string(),
            ));
        }
        if lock {
            session.clear_manifest_acceptance();
        }
        session.set_plan_lock(lock);
    }
    
    Ok(text_result(json!({
        "ok": true,
        "designMode": session.design_mode(),
        "planLock": session.plan_lock(),
        "architectureRequired": session.architecture_required(),
        "manifestAccepted": session.manifest_accepted(),
        "manifestHash": session.manifest_hash(),
        "revision": session.revision()
    })))
}

pub(crate) fn tool_design_block(session: &mut EngineService, args: &Value) -> Result<Value> {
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
            if !matches!(session.actor_role(), "main" | "design-lead") {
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
            if !matches!(session.actor_role(), "main" | "block-designer") {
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
            if !matches!(session.actor_role(), "main" | "block-designer") {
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
            if !matches!(session.actor_role(), "main" | "design-lead") {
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

pub(crate) fn tool_execution_recipe(session: &mut EngineService, args: &Value) -> Result<Value> {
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
            if !matches!(session.actor_role(), "executor" | "main") {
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
            session.set_execution_recipe(Some(recipe.clone()));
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
            session.set_execution_recipe(Some(recipe.clone()));
            Ok(text_result(json!({
                "ok": true,
                "action": "load",
                "path": path.display().to_string(),
                "recipe": recipe
            })))
        }
        "run" => {
            if session.actor_role() != "executor" && session.actor_role() != "main" {
                return Err(UdeError::Unsupported(
                    "execution_recipe: only the executor runs recipes".to_string(),
                ));
            }
            let recipe = session.execution_recipe().cloned().ok_or_else(|| {
                UdeError::Unsupported(
                    "execution_recipe: load or compile a recipe first".to_string(),
                )
            })?;
            let steps = normalize_recipe_steps(&recipe)?;
            let before = session.snapshot();
            let before_plan = session.design_plan().cloned();
            let before_concept = session.design_concept().cloned();
            let before_revision = session.revision();
            session.set_recipe_active(true);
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
            session.set_recipe_active(false);
            if !failed {
                if let Some(expected) = recipe.get("expectedLayerIds").and_then(Value::as_array) {
                    if !expected.is_empty() {
                        let expected: Vec<String> = expected
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect();
                        let actual: Vec<String> = session
                            .doc()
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
                session.apply_command(EngineCommand::RestoreState { doc: before, design_plan: before_plan, design_concept: before_concept, revision: before_revision })?;
            } else if session.revision() == before_revision {
                session.commit("execution_recipe", before);
            }
            Ok(text_result(json!({
                "ok": !failed,
                "action": "run",
                "recipeId": recipe.get("recipeId"),
                "failed": failed,
                "revision": session.revision(),
                "results": results
            })))
        }
        _ => Ok(text_result(json!({
            "ok": true,
            "action": "status",
            "recipe": session.execution_recipe(),
            "active": session.recipe_active()
        }))),
    }
}

pub(crate) fn tool_design_manifest(session: &mut EngineService, args: &Value) -> Result<Value> {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("status");
    let project = design_project(session, args)?;
    match action {
        "load" => Ok(text_result(load_design_artifacts(session, &project)?)),
        "status" | "get" => Ok(text_result(json!({
            "ok": true,
            "actorRole": session.actor_role(),
            "designMode": session.design_mode(),
            "planLock": session.plan_lock(),
            "architectureRequired": session.architecture_required(),
            "canvasPreset": session.canvas_preset(),
            "settingsSource": session.settings_source(),
            "recordingDefaults": session.workspace_settings().and_then(|value| value.get("recording")).cloned(),
            "executionRecipe": session.execution_recipe().and_then(|recipe| recipe.get("recipeId")).cloned(),
            "recipeActive": session.recipe_active(),
            "hasGlobal": session.manifest_global().is_some(),
            "regions": session.manifest_regions().keys().cloned().collect::<Vec<_>>(),
            "merged": session.manifest().is_some(),
            "accepted": session.manifest_accepted(),
            "manifestHash": session.manifest_hash(),
            "acceptedRevision": session.manifest_accepted_revision(),
            "documentBinding": session.doc().and_then(|doc| doc.extensions.get("ude.design_manifest").cloned()),
            "global": if action == "get" { session.manifest_global().clone() } else { None },
            "manifest": if action == "get" { session.manifest().clone() } else { None }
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
            session.set_manifest_global(Some(global));
            session.set_manifest(None);
            session.set_manifest_hash(String::new());
            session.clear_manifest_acceptance();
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
            session.set_manifest_region(id.clone(), region);
            session.set_manifest(None);
            session.set_manifest_hash(String::new());
            session.clear_manifest_acceptance();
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
                "manifestHash": session.manifest_hash(),
                "manifestPath": design_artifact_path(session, &project)?.display().to_string(),
                "accepted": false
            })))
        }
        "revise_region" => {
            if session.manifest().is_none() {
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
            if !session.manifest_regions().contains_key(&id) {
                return Err(UdeError::InvalidDocument(format!(
                    "region \"{id}\" is not part of the global architecture"
                )));
            }
            let before = session.manifest_hash().to_string();
            session.set_manifest_region(id.clone(), region);
            rebuild_manifest(session)?;
            persist_design_artifacts(session, &project)?;
            Ok(text_result(json!({
                "ok": true,
                "action": "revise_region",
                "region": id,
                "previousHash": before,
                "manifestHash": session.manifest_hash(),
                "accepted": false
            })))
        }
        "accept" => {
            let manifest = session.manifest().cloned().ok_or_else(|| {
                UdeError::InvalidDocument("accept needs a merged manifest".to_string())
            })?;
            let mut seen = HashSet::new();
            validate_manifest_node(&manifest, &mut seen, Some("root"))?;
            session.set_manifest_hash(manifest_hash(&manifest));
            let revision = session.revision();
            session.set_manifest_acceptance(true, revision);
            bind_design_manifest_to_document(session);
            persist_design_artifacts(session, &project)?;
            Ok(text_result(json!({
                "ok": true,
                "action": "accept",
                "manifestHash": session.manifest_hash(),
                "accepted": true,
                "acceptedRevision": session.manifest_accepted_revision(),
                "manifestPath": design_artifact_path(session, &project)?.display().to_string(),
                "revision": session.revision()
            })))
        }
        "reset" => {
            session.set_manifest_global(None);
            session.clear_manifest_regions();
            session.set_manifest(None);
            session.set_manifest_hash(String::new());
            session.clear_manifest_acceptance();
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

pub(crate) fn tool_design_summary(session: &EngineService) -> Result<Value> {
    let doc = session.require_doc()?;
    Ok(text_result(json!({
        "ok": true,
        "summary": summarize_doc(doc),
        "concept": session.design_concept(),
        "revision": session.revision()
    })))
}

fn brand_kit_from_value(value: &Value) -> Result<ude_service::brand_kit::BrandKit> {
    serde_json::from_value(value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid brand kit: {error}")))
}

fn bound_brand_kit(session: &EngineService) -> Option<ude_service::brand_kit::BrandKit> {
    session.doc()
        .and_then(|doc| doc.extensions.get("ude.brand_kit").cloned())
        .and_then(|value| serde_json::from_value(value).ok())
}

pub(crate) fn tool_brand_kit(session: &mut EngineService, args: &Value) -> Result<Value> {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("get");
    match action {
        "set" => {
            let kit = brand_kit_from_value(args.get("kit").unwrap_or(args))?;
            let before = session.snapshot();
            session.apply_command(EngineCommand::SetExtension {
                key: "ude.brand_kit".to_string(),
                value: serde_json::to_value(&kit)?,
            })?;
            session.commit("brand_kit.set", before);
            Ok(text_result(json!({ "ok": true, "action": "set", "kit": kit })))
        }
        "get" => Ok(text_result(json!({ "ok": true, "action": "get", "kit": bound_brand_kit(session) }))),
        "save" => {
            let kit = match args.get("kit") {
                Some(value) => brand_kit_from_value(value)?,
                None => bound_brand_kit(session).ok_or_else(|| UdeError::InvalidDocument("no bound brand kit".into()))?,
            };
            let path = ude_service::brand_kit::save_kit(&session.workspace()?, &kit)?;
            Ok(text_result(json!({ "ok": true, "action": "save", "id": kit.id, "path": path.display().to_string(), "kit": kit })))
        }
        "load" => {
            let id = args.get("id").and_then(Value::as_str)
                .ok_or_else(|| UdeError::InvalidDocument("brand_kit load needs id".into()))?;
            let kit = ude_service::brand_kit::load_kit(&session.workspace()?, id)?;
            let before = session.snapshot();
            session.apply_command(EngineCommand::SetExtension {
                key: "ude.brand_kit".to_string(),
                value: serde_json::to_value(&kit)?,
            })?;
            session.commit("brand_kit.load", before);
            Ok(text_result(json!({ "ok": true, "action": "load", "kit": kit })))
        }
        "list" => {
            let kits = ude_service::brand_kit::list_kits(&session.workspace()?);
            Ok(text_result(json!({ "ok": true, "action": "list", "kits": kits, "count": kits.len() })))
        }
        "validate" => {
            let kit = match args.get("kit") {
                Some(value) => brand_kit_from_value(value)?,
                None => bound_brand_kit(session).ok_or_else(|| UdeError::InvalidDocument("no bound brand kit".into()))?,
            };
            let document = session.require_doc()?;
            let issues = ude_service::brand_kit::validate_document_against_kit(document, &kit);
            Ok(text_result(json!({
                "ok": true, "action": "validate", "compliant": issues.is_empty(),
                "issueCount": issues.len(), "issues": issues
            })))
        }
        other => Err(UdeError::InvalidDocument(format!("unknown brand_kit action: {other}"))),
    }
}
