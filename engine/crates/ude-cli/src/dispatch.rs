//! Mechanical `POST /api/coord/dispatch` handler: builds role docs, assigns
//! skills deterministically from the skill index, writes dispatch bundles, and
//! emits strictly zero-content wakeups.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use ude_service::skills::{AssignRequest, SkillIndex, assign_skills, load_index};

use crate::coord_protocol::HANDOFF_SCHEMA;
use crate::coord_state::CoordState;
use crate::dispatcher::{Dispatcher, WorkerLaunchRequest};

static DISPATCH_SEQ: AtomicU64 = AtomicU64::new(1);

struct RoleMeta {
    canonical_role: &'static str,
    coord_role: &'static str,
    skill_role: &'static str,
    preset_id: &'static str,
    role_route_key: &'static str,
    default_specialty: Option<&'static str>,
    isolation_rule: &'static str,
    permitted_tools: &'static [&'static str],
    forbidden_tools: &'static [&'static str],
    expected_output: &'static str,
}

fn resolve_role_meta(raw: &str) -> Result<RoleMeta, (u16, Value)> {
    let norm = raw.trim().to_ascii_lowercase();
    let meta = match norm.as_str() {
        "facet" => RoleMeta {
            canonical_role: "facet",
            coord_role: "specialist",
            skill_role: "pm",
            preset_id: "ude-facet",
            role_route_key: "facet",
            default_specialty: None,
            isolation_rule: "Entry intent/facet triage role; read-only for document mutations.",
            permitted_tools: &["doc_get", "design_summary", "skill_search", "skill_read", "coord_inbox", "coord_receipt", "coord_consult"],
            forbidden_tools: &["layer_add", "layer_update", "layer_delete", "engine_batch", "engine_apply", "design_apply"],
            expected_output: "Structured facet brief / routing recommendation + waterlife-receipt/v1.",
        },
        "pm" => RoleMeta {
            canonical_role: "pm",
            coord_role: "pm",
            skill_role: "pm",
            preset_id: "ude-pm",
            role_route_key: "pm",
            default_specialty: None,
            isolation_rule: "Project manager orchestration role; coordinates handoffs, gates, and receipts without mutating document layers directly.",
            permitted_tools: &["doc_get", "design_summary", "design_qa", "skill_search", "skill_read", "agent_dispatch", "agent_dispatch_batch", "coord_inbox", "coord_receipt", "coord_consult"],
            forbidden_tools: &["layer_add", "layer_update", "layer_delete", "engine_batch", "engine_apply", "design_apply"],
            expected_output: "Orchestration plan / dispatch decisions + waterlife-receipt/v1.",
        },
        "design-lead" | "lead" => RoleMeta {
            canonical_role: "design-lead",
            coord_role: "lead",
            skill_role: "design-lead",
            preset_id: "ude-lead",
            role_route_key: "lead",
            default_specialty: None,
            isolation_rule: "Read-only for document mutations; must not read technique or specialty layers directly.",
            permitted_tools: &["doc_get", "design_summary", "design_qa", "perception_observe", "skill_search", "skill_read", "coord_inbox", "coord_receipt", "coord_consult"],
            forbidden_tools: &["layer_add", "layer_update", "layer_delete", "engine_batch", "engine_apply", "design_apply"],
            expected_output: "Structured design architecture / block brief artifact + waterlife-receipt/v1.",
        },
        "specialist-copy" | "specialist_copy" | "copy" | "specialist" => RoleMeta {
            canonical_role: "specialist-copy",
            coord_role: "specialist",
            skill_role: "specialist",
            preset_id: "ude-specialist",
            role_route_key: "specialistCopy",
            default_specialty: Some("copy"),
            isolation_rule: "Receives only specialty-layer skills matching requested specialty; read-only for document mutations.",
            permitted_tools: &["doc_get", "skill_search", "skill_read", "coord_inbox", "coord_receipt", "coord_consult"],
            forbidden_tools: &["layer_add", "layer_update", "layer_delete", "engine_batch", "engine_apply", "design_apply"],
            expected_output: "Copywriting / specialty draft artifact ref + waterlife-receipt/v1.",
        },
        "specialist-video" | "specialist_video" | "video" => RoleMeta {
            canonical_role: "specialist-video",
            coord_role: "specialist",
            skill_role: "specialist",
            preset_id: "ude-specialist",
            role_route_key: "specialistVideo",
            default_specialty: Some("video"),
            isolation_rule: "Receives only video specialty-layer skills; read-only for document mutations.",
            permitted_tools: &["doc_get", "skill_search", "skill_read", "coord_inbox", "coord_receipt", "coord_consult"],
            forbidden_tools: &["layer_add", "layer_update", "layer_delete", "engine_batch", "engine_apply", "design_apply"],
            expected_output: "Video specialty consultation / draft artifact ref + waterlife-receipt/v1.",
        },
        "specialist-audio" | "specialist_audio" | "audio" => RoleMeta {
            canonical_role: "specialist-audio",
            coord_role: "specialist",
            skill_role: "specialist",
            preset_id: "ude-specialist",
            role_route_key: "specialistAudio",
            default_specialty: Some("audio"),
            isolation_rule: "Receives only audio specialty-layer skills; read-only for document mutations.",
            permitted_tools: &["doc_get", "skill_search", "skill_read", "coord_inbox", "coord_receipt", "coord_consult"],
            forbidden_tools: &["layer_add", "layer_update", "layer_delete", "engine_batch", "engine_apply", "design_apply"],
            expected_output: "Audio specialty consultation / draft artifact ref + waterlife-receipt/v1.",
        },
        "specialist-web" | "specialist_web" | "web" => RoleMeta {
            canonical_role: "specialist-web",
            coord_role: "specialist",
            skill_role: "specialist",
            preset_id: "ude-specialist",
            role_route_key: "specialistWeb",
            default_specialty: Some("web"),
            isolation_rule: "Receives only web specialty-layer skills; read-only for document mutations.",
            permitted_tools: &["doc_get", "skill_search", "skill_read", "coord_inbox", "coord_receipt", "coord_consult"],
            forbidden_tools: &["layer_add", "layer_update", "layer_delete", "engine_batch", "engine_apply", "design_apply"],
            expected_output: "Web specialty consultation / draft artifact ref + waterlife-receipt/v1.",
        },
        "block-designer" | "designer" => RoleMeta {
            canonical_role: "block-designer",
            coord_role: "designer",
            skill_role: "block-designer",
            preset_id: "ude-block-designer",
            role_route_key: "blockDesigner",
            default_specialty: None,
            isolation_rule: "Scoped to assigned block_id; read-only for document mutations; emits recipe/spec drafts only.",
            permitted_tools: &["doc_get", "design_summary", "skill_search", "skill_read", "font_catalog_lookup", "coord_inbox", "coord_receipt", "coord_consult"],
            forbidden_tools: &["layer_add", "layer_update", "layer_delete", "engine_batch", "engine_apply", "design_apply"],
            expected_output: "Block visual design spec / execution recipe draft + waterlife-receipt/v1.",
        },
        "block-executor" | "executor" => RoleMeta {
            canonical_role: "block-executor",
            coord_role: "executor",
            skill_role: "executor",
            preset_id: "ude-block-executor",
            role_route_key: "blockExecutor",
            default_specialty: None,
            isolation_rule: "Scoped to assigned block_id; document mutations must run inside execution_recipe.run.",
            permitted_tools: &["doc_get", "execution_recipe", "engine_batch", "engine_apply", "render_preview", "skill_read", "coord_inbox", "coord_receipt", "coord_consult"],
            forbidden_tools: &["design_mode", "design_manifest", "skill_approval", "trace_task"],
            expected_output: "Applied block artifact + preview ref + waterlife-receipt/v1.",
        },
        "reviewer" => RoleMeta {
            canonical_role: "reviewer",
            coord_role: "reviewer",
            skill_role: "reviewer",
            preset_id: "ude-reviewer",
            role_route_key: "reviewer",
            default_specialty: None,
            isolation_rule: "Read-only audit role; verifies evidence refs and flags unverified claims without mutating documents.",
            permitted_tools: &["doc_get", "design_qa", "design_summary", "perception_observe", "review_contact_sheet", "skill_read", "coord_inbox", "coord_receipt", "coord_consult"],
            forbidden_tools: &["layer_add", "layer_update", "layer_delete", "engine_batch", "engine_apply", "design_apply"],
            expected_output: "Review findings + evidence-backed waterlife-receipt/v1.",
        },
        "font-review" | "font_review" | "fontreview" => RoleMeta {
            canonical_role: "font-review",
            coord_role: "reviewer",
            skill_role: "reviewer",
            preset_id: "font-review",
            role_route_key: "fontReview",
            default_specialty: None,
            isolation_rule: "Read-only typography/font audit role; verifies font pairing, legibility, and glyph coverage without mutating documents.",
            permitted_tools: &["doc_get", "design_qa", "design_summary", "font_catalog_lookup", "review_contact_sheet", "skill_read", "coord_inbox", "coord_receipt", "coord_consult"],
            forbidden_tools: &["layer_add", "layer_update", "layer_delete", "engine_batch", "engine_apply", "design_apply"],
            expected_output: "Font review findings + evidence-backed waterlife-receipt/v1.",
        },
        _ => {
            return Err((
                400,
                json!({
                    "ok": false,
                    "error": "ERR_INVALID_ROLE",
                    "message": format!("unsupported dispatch role {raw:?}; expected one of facet, pm, design-lead, lead, specialist, specialist-copy, specialist-video, specialist-audio, specialist-web, block-designer, designer, block-executor, executor, reviewer, font-review")
                }),
            ));
        }
    };
    Ok(meta)
}

fn sanitize_id_part(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() || ch == '/' || ch == ':' {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "global".to_string()
    } else {
        trimmed.to_string()
    }
}

fn str_vec(body: &Value, key: &str) -> Vec<String> {
    body.get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn array_or_empty(body: &Value, key: &str) -> Vec<Value> {
    body.get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn map_skill_meta(index: &SkillIndex, ids: &[String]) -> Vec<Value> {
    ids.iter()
        .filter_map(|id| index.entry(id.as_str()))
        .map(|entry| {
            json!({
                "id": entry.id,
                "code": entry.code,
                "codeLabel": entry.code_label,
                "layer": entry.layer,
                "path": entry.path,
                "summary": entry.summary,
                "tokenEstimate": entry.token_estimate,
            })
        })
        .collect()
}

fn build_skills_bundle(
    skill_role: &str,
    specialty: Option<&str>,
    block_type: Option<&str>,
    required_tags_in: Vec<String>,
    required_ids: Vec<String>,
    enhance_tags: Vec<String>,
    excluded_tags: Vec<String>,
) -> Value {
    let Ok(index) = load_index(None) else {
        return json!({
            "skills_status": "index_not_found",
            "required": [],
            "enhanced": [],
            "assigned_ids": [],
            "total_tokens": 0,
            "conflicts": [],
            "needs_reassign": false,
        });
    };

    let mut required_tags = required_tags_in;
    if let Some(spec) = specialty.map(str::trim).filter(|s| !s.is_empty()) {
        if !required_tags.iter().any(|t| t.eq_ignore_ascii_case(spec)) {
            required_tags.push(spec.to_string());
        }
    }

    let req = AssignRequest {
        role: skill_role.to_string(),
        block_type: block_type.map(str::to_string),
        required_tags,
        required_ids,
        enhance_tags,
        excluded_tags,
        excluded_ids: Vec::new(),
        budget_override: None,
        include_drafts: false,
    };
    let res = assign_skills(&index, &req);
    let required_meta = map_skill_meta(&index, &res.required);
    let enhanced_meta = map_skill_meta(&index, &res.enhanced);
    let mut assigned_ids = res.required.clone();
    assigned_ids.extend(res.enhanced.iter().cloned());

    json!({
        "skills_status": "ok",
        "required": required_meta,
        "enhanced": enhanced_meta,
        "assigned_ids": assigned_ids,
        "budget": res.budget,
        "total_tokens": res.total_tokens,
        "conflicts": res.conflicts,
        "needs_reassign": res.needs_reassign,
    })
}

fn new_dispatch_id(role: &str) -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = DISPATCH_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("disp_{}_{}_{}", sanitize_id_part(role), ms, seq)
}

pub fn handle_dispatch(
    workspace: &Path,
    port: u16,
    settings: &Value,
    coord: &mut CoordState,
    body: &Value,
) -> (u16, Value) {
    let raw_role = body.get("role").and_then(Value::as_str).unwrap_or("");
    let meta = match resolve_role_meta(raw_role) {
        Ok(m) => m,
        Err(e) => return e,
    };

    let message = body.get("message").and_then(Value::as_str).unwrap_or("").trim();
    if message.is_empty() {
        return (
            400,
            json!({ "ok": false, "error": "ERR_INVALID_ARGS", "message": "non-empty message is required" }),
        );
    }

    let scope_id = body
        .get("scope_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("global")
        .to_string();
    let specialty = body
        .get("specialty")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| meta.default_specialty.map(str::to_string));
    let block_type = body
        .get("block_type")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let agent_id = body
        .get("agent_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            let suffix = specialty.as_deref().unwrap_or(&scope_id);
            format!("{}-{}", meta.canonical_role, sanitize_id_part(suffix))
        });

    let confirm = body.get("confirm").and_then(Value::as_bool).unwrap_or(false);
    let project_rev = body.get("project_rev").cloned().unwrap_or_else(|| json!(1));
    let wave = body.get("wave").cloned().unwrap_or_else(|| json!(1));

    let required_tags = str_vec(body, "required_tags");
    let required_ids = str_vec(body, "required_ids");
    let enhance_tags = str_vec(body, "enhance_tags");
    let excluded_tags = str_vec(body, "excluded_tags");
    let artifact_refs = array_or_empty(body, "artifact_refs");
    let hard_bounds = array_or_empty(body, "hard_bounds");
    let claims = array_or_empty(body, "claims");

    let max_layers_per_block = settings
        .get("maxLayersPerBlock")
        .and_then(Value::as_u64)
        .unwrap_or(65);
    let profile = settings
        .get("agentProfiles")
        .and_then(|p| p.get(meta.role_route_key));
    let enabled = profile
        .and_then(|p| p.get("enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let allow_disabled = body
        .get("allow_disabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let route_fallback = settings
        .get("roleRoutes")
        .and_then(|r| r.get(meta.role_route_key))
        .and_then(Value::as_str)
        .unwrap_or("dsh");
    let profile_harness = profile
        .and_then(|p| p.get("harness"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let harness = body
        .get("harness")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(profile_harness)
        .unwrap_or(route_fallback)
        .to_string();
    let route = harness.clone();
    let profile_model = profile
        .and_then(|p| p.get("model"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let model = body
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(profile_model)
        .to_string();
    let profile_preset = profile
        .and_then(|p| p.get("preset"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(meta.preset_id);
    let preset = body
        .get("preset")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(profile_preset)
        .to_string();
    let extra_args: Vec<String> = profile
        .and_then(|p| p.get("extraArgs"))
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();

    let role_doc = json!({
        "canonical_role": meta.canonical_role,
        "coord_role": meta.coord_role,
        "skill_role": meta.skill_role,
        "preset_id": meta.preset_id,
        "role_route_key": meta.role_route_key,
        "isolation_rule": meta.isolation_rule,
        "permitted_tools": meta.permitted_tools,
        "forbidden_tools": meta.forbidden_tools,
        "maxLayersPerBlock": max_layers_per_block,
        "expected_output": meta.expected_output,
        "receipt_semantics": {
            "schema": "waterlife-receipt/v1",
            "statuses": ["done_my_part", "needs_decision", "unverified_handoff"],
            "rule": "Use done_my_part with artifact_ref on completion, needs_decision with question{text,target_hint,conflict_ref} on ambiguity, or unverified_handoff with unverified_items if incomplete."
        }
    });

    let skills = build_skills_bundle(
        meta.skill_role,
        specialty.as_deref(),
        block_type.as_deref(),
        required_tags,
        required_ids,
        enhance_tags,
        excluded_tags,
    );

    let target = json!({
        "agent_id": agent_id,
        "role": meta.coord_role,
        "canonical_role": meta.canonical_role,
        "scope_id": scope_id,
        "preset": preset,
        "harness": harness,
        "model": model,
        "route": route,
        "specialty": specialty,
        "block_type": block_type,
        "enabled": enabled,
    });

    let mut card = json!({
        "project_rev": project_rev,
        "scope_id": scope_id,
        "wave": wave,
        "role_doc": role_doc,
        "assigned_skills": skills["assigned_ids"],
        "artifact_refs": artifact_refs,
        "hard_bounds": hard_bounds,
        "claims": claims,
    });

    if !confirm {
        let handoff_preview = json!({
            "schema": HANDOFF_SCHEMA,
            "letter": message,
            "card": card,
        });
        let note = if !enabled {
            format!("Preview only. WARNING: role '{}' is currently disabled in Settings (agentProfiles.{}.enabled=false). Enable it before calling with confirm=true.", meta.canonical_role, meta.role_route_key)
        } else {
            "Preview only. No agents were registered and no inbox or dispatch files were written. Re-call with confirm=true to dispatch.".to_string()
        };
        return (
            200,
            json!({
                "ok": true,
                "mode": "preview",
                "confirmed": false,
                "target": target,
                "role_doc": role_doc,
                "skills": skills,
                "handoff_preview": handoff_preview,
                "note": note,
            }),
        );
    }

    if !enabled && !allow_disabled {
        return (
            400,
            json!({
                "ok": false,
                "error": "ERR_ROLE_DISABLED",
                "message": format!("role '{}' is disabled in Settings (agentProfiles.{}.enabled=false); enable it in Settings before dispatching", meta.canonical_role, meta.role_route_key)
            }),
        );
    }

    // Confirmed dispatch mode
    if let Err(e) = coord.ensure_agent_token("pm", "pm", "global") {
        return e;
    }
    let target_token = match coord.ensure_agent_token(&agent_id, meta.coord_role, &scope_id) {
        Ok(tok) => tok,
        Err(e) => return e,
    };

    let dispatch_id = new_dispatch_id(meta.canonical_role);
    let dispatch_rel = format!("cache/dispatches/{dispatch_id}.json");
    let dispatch_path = workspace.join("cache").join("dispatches").join(format!("{dispatch_id}.json"));
    if let Some(parent) = dispatch_path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            return (500, json!({ "ok": false, "error": "ERR_IO", "message": format!("create dispatch dir: {e}") }));
        }
    }

    let settings_excerpt = json!({
        "designMode": settings.get("designMode").cloned().unwrap_or(Value::Null),
        "planLock": settings.get("planLock").cloned().unwrap_or(Value::Null),
        "maxLayersPerBlock": max_layers_per_block,
        "canvasPreset": settings.get("canvasPreset").cloned().unwrap_or(Value::Null),
        "route": route,
    });

    let bundle = json!({
        "dispatch_id": dispatch_id,
        "dispatch_ref": dispatch_rel,
        "target": target,
        "role_doc": role_doc,
        "skills": skills,
        "pm_message": message,
        "hard_bounds": hard_bounds,
        "artifact_refs": artifact_refs,
        "claims": claims,
        "settings_excerpt": settings_excerpt,
    });
    if let Err(e) = std::fs::write(&dispatch_path, serde_json::to_string_pretty(&bundle).unwrap_or_else(|_| "{}".to_string())) {
        return (500, json!({ "ok": false, "error": "ERR_IO", "message": format!("write dispatch bundle: {e}") }));
    }

    if let Some(obj) = card.as_object_mut() {
        obj.insert("dispatch_id".to_string(), json!(dispatch_id));
        obj.insert("dispatch_ref".to_string(), json!(dispatch_rel));
    }
    let handoff = json!({
        "schema": HANDOFF_SCHEMA,
        "letter": message,
        "card": card,
    });

    let handoff_id = match coord.dispatch_handoff_from_pm("pm", &agent_id, &handoff, &dispatch_id, &route) {
        Ok(id) => id,
        Err(e) => return e,
    };

    let control_plane_url = format!("http://127.0.0.1:{port}");
    // Strictly zero-content wakeup: MUST NOT include message, hard_bounds prose, or brief details.
    let wakeup_prompt = format!(
        "control_plane_url={control_plane_url} agent_id={agent_id} role={} scope_id={scope_id} token={target_token} dispatch_id={dispatch_id}. \
Call coord_inbox (or GET {control_plane_url}/api/coord/inbox with X-Agent-Token) to retrieve your handoff, \
read the attached role_doc and assigned skills from your inbox or dispatch bundle, perform your role within scope, \
and submit coord_receipt (or POST {control_plane_url}/api/coord/receipt).",
        meta.coord_role
    );
    let cli_hint = match harness.as_str() {
        "codex" => format!("codex exec --profile {} \"{}\"", preset, dispatch_id),
        "agy" => format!("agy -p - --output-format json # {}", dispatch_id),
        "claude" => format!("claude -p --output-format json # {}", dispatch_id),
        "host" => format!("host-wakeup {} {}", agent_id, dispatch_id),
        _ => format!("dsh run --preset {} --dispatch {}", preset, dispatch_id),
    };
    let wakeup = json!({
        "control_plane_url": control_plane_url,
        "agent_id": agent_id,
        "role": meta.coord_role,
        "scope_id": scope_id,
        "token": target_token,
        "harness": harness,
        "model": model,
        "preset": preset,
        "extraArgs": extra_args,
        "route": route,
        "dispatch_id": dispatch_id,
        "handoff_id": handoff_id,
        "wakeup_prompt": wakeup_prompt,
        "cli_hint": cli_hint,
    });

    (
        200,
        json!({
            "ok": true,
            "mode": "dispatched",
            "confirmed": true,
            "dispatch_id": dispatch_id,
            "handoff_id": handoff_id,
            "target": target,
            "role_doc": role_doc,
            "skills": skills,
            "wakeup": wakeup,
        }),
    )
}

pub fn should_auto_spawn(body: &Value, settings: &Value) -> bool {
    match body.get("spawn").and_then(Value::as_bool) {
        Some(v) => v,
        None => settings
            .pointer("/concurrency/autoSpawnOnDispatch")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

pub fn handle_dispatch_batch(
    workspace: &Path,
    port: u16,
    settings: &Value,
    coord: &Arc<Mutex<CoordState>>,
    dispatcher: &Arc<Dispatcher>,
    body: &Value,
) -> (u16, Value) {
    let Some(items) = body.get("items").and_then(Value::as_array) else {
        return (
            400,
            json!({ "ok": false, "error": "ERR_INVALID_ARGS", "message": "items array is required" }),
        );
    };
    let top_confirm = body.get("confirm").and_then(Value::as_bool);
    let top_wave = body.get("wave");
    let top_rev = body.get("project_rev");
    let run_id = body.get("run_id").and_then(Value::as_str).unwrap_or("");
    let do_spawn = should_auto_spawn(body, settings);

    let mut results: Vec<Value> = Vec::with_capacity(items.len());
    let mut to_spawn: Vec<(usize, Value)> = Vec::new();
    let mut any_error = false;

    {
        let mut c = coord.lock().unwrap_or_else(|e| e.into_inner());
        for (idx, item) in items.iter().enumerate() {
            let mut merged = item.clone();
            if let Some(obj) = merged.as_object_mut() {
                if !obj.contains_key("confirm") {
                    if let Some(cf) = top_confirm {
                        obj.insert("confirm".to_string(), json!(cf));
                    }
                }
                if !obj.contains_key("wave") {
                    if let Some(w) = top_wave {
                        obj.insert("wave".to_string(), w.clone());
                    }
                }
                if !obj.contains_key("project_rev") {
                    if let Some(r) = top_rev {
                        obj.insert("project_rev".to_string(), r.clone());
                    }
                }
            }
            let (st, mut resp) = handle_dispatch(workspace, port, settings, &mut c, &merged);
            if st >= 400 {
                any_error = true;
            } else {
                let confirmed = resp.get("confirmed").and_then(Value::as_bool).unwrap_or(false);
                if confirmed && do_spawn {
                    if let Some(wakeup) = resp.get("wakeup").cloned() {
                        to_spawn.push((idx, wakeup));
                    }
                }
                if let Some(obj) = resp.as_object_mut() {
                    obj.insert("status".to_string(), json!(st));
                }
            }
            results.push(resp);
        }
    }

    let mut jobs: Vec<Value> = Vec::new();
    for (idx, wakeup) in to_spawn {
        let req = WorkerLaunchRequest::from_wakeup(&wakeup, settings, run_id);
        let job = dispatcher.enqueue(req);
        if let Some(obj) = results[idx].as_object_mut() {
            obj.insert("worker_job".to_string(), job.clone());
        }
        jobs.push(job);
    }

    let status = if any_error && results.iter().all(|r| r.get("ok") != Some(&json!(true))) {
        400
    } else {
        200
    };
    (
        status,
        json!({
            "ok": !any_error,
            "count": results.len(),
            "spawned": jobs.len(),
            "jobs": jobs,
            "results": results,
        }),
    )
}
