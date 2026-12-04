//! MCP tool family (moved from lib.rs).

use crate::EngineService;
use std::collections::HashMap;
use serde_json::{Value, json};
use ude_core::{Document, ImageFit, ImageSpec, LayerKind, LayerSpec, PathSpec, Result, UdeError};
use crate::{
    CommandApplied, EngineCommand, Session, add_layer_command, add_layers_command,
    color_seed, component_bbox, find_layer, lineart, manifest_hash, now_millis, soft_edges, path_spec_from_absolute, pool, read_trace_file,
    region_fill, render_base_for_trace, string_arg, text_result, trace, trace_dir,
    trace_line_options, write_trace_file,
};

pub(crate) fn tool_trace_task(session: &mut EngineService, args: &Value) -> Result<Value> {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("status");
    let project = args.get("project").and_then(Value::as_str).unwrap_or("default");
    let trace_id = args.get("traceId").and_then(Value::as_str).unwrap_or("trace");
    match action {
        "brief" => {
            if session.actor_role() != "main" {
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
            if !matches!(session.actor_role(), "main" | "design-lead") {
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
            if session.actor_role() != "main" {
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
            if session.actor_role() != "main" {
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
            if session.actor_role() != "main" {
                return Err(UdeError::Unsupported("trace_task: only PM/main approves a TracePlan".to_string()));
            }
            let mut value = read_trace_file(session, project, trace_id, "plan.json")?;
            value["approved"] = json!(true);
            value["approvedAt"] = json!(now_millis());
            let path = write_trace_file(session, project, trace_id, "plan.json", &value)?;
            Ok(text_result(json!({"ok": true, "action": "approve", "path": path.display().to_string(), "approved": true})))
        }
        "review" => {
            if session.actor_role() != "main" {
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
                if session.revision() != after {
                    return Err(UdeError::Unsupported(format!(
                        "trace rollback refused: document revision {} changed since run {}",
                        session.revision(), after
                    )));
                }
                let before_lines = trace_dir(session, project, trace_id)?.join("before_lines.json").exists();
                let snapshot_name = if before_lines { "before_lines.json" } else { "before.json" };
                let snapshot = read_trace_file(session, project, trace_id, snapshot_name)?;
                let document: Document = serde_json::from_value(snapshot.get("document").cloned().unwrap_or(Value::Null))
                    .map_err(|error| UdeError::InvalidDocument(format!("cannot restore trace snapshot: {error}")))?;
                let after_doc = session.snapshot();
                ude_service::command::apply_command(session, EngineCommand::ReplaceDocument { doc: Some(document) })?;
                session.commit("trace_rejected_rollback", after_doc);
                accepted_report["rolledBack"] = json!(true);
                accepted_report["rollbackRevision"] = json!(session.revision());
                rollback = json!({
                    "restoredRevision": snapshot.get("revision"),
                    "rollbackRevision": session.revision()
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

pub(crate) fn tool_trace_brush(session: &mut EngineService, args: &Value) -> Result<Value> {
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
    let brush_revision = session.revision();
    let group_id = format!("concept-{concept_id}");
    let mut group_ids = {
        let document = session.require_doc()?;
        document
            .layers()
            .iter()
            .find(|layer| layer.id == group_id)
            .map(|group| group.children.iter().map(|child| child.id.clone()).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    if !group_ids.is_empty() || session.require_doc()?.layers().iter().any(|layer| layer.id == group_id) {
        ude_service::command::apply_command(session, EngineCommand::Ungroup { group_id: group_id.clone() })?;
    }
    let mut specs = Vec::new();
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
        specs.push(spec);
    }
    let (layers, _) = add_layers_command(session, specs, false)?;
    let added: Vec<String> = layers.into_iter().map(|layer| layer.id).collect();
    group_ids.extend(added.iter().cloned());
    if !group_ids.is_empty() {
        ude_service::command::apply_command(session, EngineCommand::GroupLayers {
            layer_ids: group_ids,
            id: Some(group_id),
            name: Some(format!("concept/{concept_id}")),
        })?;
    }
    if let Some(document) = &before {
        let lines_path = trace_dir(session, project, &plan_id)?.join("before_lines.json");
        if !lines_path.exists() {
            let snapshot = json!({ "revision": session.revision(), "document": document });
            let _ = write_trace_file(session, project, &plan_id, "before_lines.json", &snapshot);
        }
    }
    session.commit("trace_brush", before);
    if let Ok(mut report) = read_trace_file(session, project, &plan_id, "report.json") {
        report["afterRevision"] = json!(session.revision());
        report["brushRevision"] = json!(session.revision());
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
        "revision": session.revision()
    })))
}

pub(crate) fn tool_trace_anchor(session: &mut EngineService, args: &Value) -> Result<Value> {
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
    let mut specs = Vec::new();
    let mut stroke_ids = Vec::new();
    for mut spec in output.layers {
        let stroke_id = spec.id.clone().unwrap_or_else(|| format!("anchor-{:03}", specs.len()));
        spec.id = Some(stroke_id.clone());
        spec.name = Some("anchor".to_string());
        specs.push(spec);
        stroke_ids.push(stroke_id);
    }
    let (layers, _) = add_layers_command(session, specs, false)?;
    let ids: Vec<String> = layers.iter().map(|layer| layer.id.clone()).collect();
    let mut strokes = Vec::new();
    for (layer, stroke_id) in layers.iter().zip(stroke_ids) {
        strokes.push(json!({
            "strokeId": stroke_id,
            "layerId": layer.id,
            "bbox": [layer.x, layer.y, layer.w, layer.h],
            "name": layer.name
        }));
    }
    if !ids.is_empty() {
        ude_service::command::apply_command(session, EngineCommand::GroupLayers {
            layer_ids: ids,
            id: Some("anchor".to_string()),
            name: Some("anchor".to_string()),
        })?;
    }
    if let Some(document) = &before {
        let lines_path = trace_dir(session, project, &plan_id)?.join("before_lines.json");
        if !lines_path.exists() {
            let snapshot = json!({ "revision": session.revision(), "document": document });
            let _ = write_trace_file(session, project, &plan_id, "before_lines.json", &snapshot);
        }
    }
    session.commit("trace_anchor", before);
    if let Ok(mut report) = read_trace_file(session, project, &plan_id, "report.json") {
        report["afterRevision"] = json!(session.revision());
        report["anchorRevision"] = json!(session.revision());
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
        "revision": session.revision(),
        "note": "noisy anchor is intentional; refine by strokeId"
    })))
}

pub(crate) fn tool_trace_refine(session: &mut EngineService, args: &Value) -> Result<Value> {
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
    let mut anchor_ids = {
        let document = session.require_doc()?;
        document
            .layers()
            .iter()
            .find(|layer| layer.id == "anchor")
            .map(|group| group.children.iter().map(|child| child.id.clone()).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    if !anchor_ids.is_empty() || session.require_doc()?.layers().iter().any(|layer| layer.id == "anchor") {
        ude_service::command::apply_command(session, EngineCommand::Ungroup { group_id: "anchor".to_string() })?;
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
                match ude_service::command::apply_command(session, EngineCommand::DeleteLayer { layer_id: layer_id.clone() })? {
                    CommandApplied::Deleted { layer_id, .. } => deleted.push(layer_id),
                    _ => unreachable!("delete command result"),
                }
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
            let (layer, _) = add_layer_command(session, spec)?;
            new_layer = json!(layer.id);
            added.push(layer.id);
        }
        results.push(json!({ "op": op, "strokeIds": stroke_ids, "deleted": deleted, "newLayerId": new_layer }));
    }
    let mut refined_ids: Vec<String> = anchor_ids;
    refined_ids.extend(added.iter().cloned());
    {
        let document = session.require_doc()?;
        refined_ids.retain(|id| document.layers().iter().any(|layer| layer.id == *id));
    }
    if !refined_ids.is_empty() {
        ude_service::command::apply_command(session, EngineCommand::GroupLayers {
            layer_ids: refined_ids,
            id: Some("refined".to_string()),
            name: Some("refined".to_string()),
        })?;
    }
    session.commit("trace_refine", before);
    let value = json!({ "planId": plan_id, "stage": "refine", "operations": operations, "results": results, "createdAt": now_millis() });
    let _ = write_trace_file(session, project, &plan_id, "refine.json", &value);
    Ok(text_result(json!({
        "ok": true, "action": "refine", "planId": plan_id,
        "operations": operations.len(),
        "refined": added.len(),
        "revision": session.revision(),
        "results": results
    })))
}

pub(crate) fn tool_trace_pool(session: &mut EngineService, args: &Value) -> Result<Value> {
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
            pool["lastApply"] = json!({ "operations": operations.len(), "revision": session.revision() });
            write_trace_file(session, project, &plan_id, "pool.json", &pool)?;
            Ok(text_result(json!({
                "ok": true, "action": "apply", "operations": operations.len(),
                "revision": session.revision()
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

pub(crate) fn tool_trace_region_fill(session: &mut EngineService, args: &Value) -> Result<Value> {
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
    let (layers, _) = add_layers_command(session, output.layers, true)?;
    let ids: Vec<String> = layers.iter().map(|layer| layer.id.clone()).collect();
    if !ids.is_empty() {
        ude_service::command::apply_command(session, EngineCommand::GroupLayers {
            layer_ids: ids,
            id: Some("color-regions".to_string()),
            name: Some("color-regions".to_string()),
        })?;
        ude_service::command::apply_command(session, EngineCommand::ReorderLayer {
            layer_id: "color-regions".to_string(),
            index: 0,
        })?;
    }
    session.commit("trace_region_fill", before);
    Ok(text_result(json!({
        "ok": true, "action": "run", "planId": plan_id, "lineGroup": line_group,
        "regions": output.regions, "pixels": output.pixels,
        "layerCount": session.require_doc()?.layers().len(),
        "revision": session.revision(),
        "note": "editable region fills below line art"
    })))
}

pub(crate) fn tool_trace_line_from_regions(session: &mut EngineService, args: &Value) -> Result<Value> {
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
    let mut specs = Vec::new();
    let mut stroke_ids = Vec::new();
    for mut spec in output.layers {
        let stroke_id = spec.id.clone().unwrap_or_else(|| format!("seed-{:04}", specs.len()));
        spec.id = Some(stroke_id.clone());
        specs.push(spec);
        stroke_ids.push(stroke_id);
    }
    let (layers, _) = add_layers_command(session, specs, false)?;
    let ids: Vec<String> = layers.iter().map(|layer| layer.id.clone()).collect();
    let mut strokes = Vec::new();
    for (layer, stroke_id) in layers.iter().zip(stroke_ids) {
        strokes.push(json!({
            "strokeId": stroke_id, "layerId": layer.id,
            "bbox": [layer.x, layer.y, layer.w, layer.h], "name": layer.name
        }));
    }
    if !ids.is_empty() {
        ude_service::command::apply_command(session, EngineCommand::GroupLayers {
            layer_ids: ids,
            id: Some("anchor".to_string()),
            name: Some("anchor".to_string()),
        })?;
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
        "revision": session.revision()
    })))
}

pub(crate) fn tool_trace_soft_edges(session: &mut EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_trace_component(session: &mut EngineService, args: &Value) -> Result<Value> {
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
                "operations": operations.len(), "revision": session.revision()
            })))
        }
        _ => Err(UdeError::InvalidDocument("trace_component action must be scope|refine".to_string())),
    }
}

pub(crate) fn tool_reference_trace(session: &mut EngineService, args: &Value) -> Result<Value> {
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
    let before_revision = session.revision();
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
        let (layers, layer_count) = add_layers_command(session, output.layers, false)?;
        (layers.into_iter().map(|layer| layer.id).collect::<Vec<_>>(), layer_count)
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
                    let mut specs = Vec::new();
                    for mut spec in detail.layers {
                        spec.x += roi.x as f32;
                        spec.y += roi.y as f32;
                        let count = specs.len();
                        spec.id = Some(format!("detail-{index:02}-{count:02}"));
                        spec.name = Some(format!("detail/roi-{index:02}/{count:02}"));
                        specs.push(spec);
                    }
                    let count = specs.len();
                    if !specs.is_empty() {
                        add_layers_command(session, specs, false)?;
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
                let (layers, _) = add_layers_command(session, line.layers, false)?;
                let ids: Vec<String> = layers.into_iter().map(|layer| layer.id).collect();
                if !ids.is_empty() {
                    ude_service::command::apply_command(session, EngineCommand::GroupLayers {
                        layer_ids: ids.clone(),
                        id: Some("lineart".to_string()),
                        name: Some("lineart".to_string()),
                    })?;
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
        "afterRevision": session.revision(),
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
        "revision": session.revision(),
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
