//! [block: resources] MCP resources: listing, reading, frame crops and manifests.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use ude_encode::{ImageFormat, encode_image};
use serde_json::{Value, json};

use crate::{EngineService, MAX_CANVAS, MAX_LAYERS, Result, SCHEMA_VERSION, active_toolset, collect_doc_qa, load_skill_approvals, schemas, tool_manifest, toolset_names, UdeError};

pub(crate) fn resources_list() -> Value {
    json!({
        "resources": [
            {
                "uri": "ude://session",
                "name": "session",
                "mimeType": "application/json",
                "description": "Live engine session: revision, dirty, selection, cached frames"
            },
            {
                "uri": "ude://skill-approvals",
                "name": "skill-approvals",
                "mimeType": "application/json",
                "description": "Local skill approvals bound to id + version + hash"
            },
            {
                "uri": "ude://recording-policy",
                "name": "recording-policy",
                "mimeType": "application/json",
                "description": "Whether AI recording is allowed and which policy source controls it"
            },
            {
                "uri": "ude://recording",
                "name": "recording",
                "mimeType": "application/json",
                "description": "Live recorder status: active, source, elapsed, bytes, path"
            },
            {
                "uri": "ude://tool-manifest",
                "name": "tool-manifest",
                "mimeType": "application/json",
                "description": "Direct tool-mode capability contract: transport, session, write policy, toolsets"
            },
            {
                "uri": "ude://selection",
                "name": "selection",
                "mimeType": "application/json",
                "description": "Current native selection (layer/object/material/camera/mask)"
            },
            {
                "uri": "ude://diff/{from}/{to}",
                "name": "frame-diff",
                "mimeType": "image/png",
                "description": "Difference between two cached frames: changed bbox and overlay"
            },
            {
                "uri": "ude://diagnostics/{revision}",
                "name": "diagnostics",
                "mimeType": "application/json",
                "description": "Document QA: validation errors, missing assets, warnings"
            },
            {
                "uri": "ude://perception/aspect/{name}",
                "name": "perception-aspect",
                "mimeType": "application/json",
                "description": "Aspect-sliced Jiangtun v1 observation (gaze|color|hierarchy|density|qa|motion|horizons), coordinate-free by default"
            },
            {
                "uri": "ude://perception/{revision}",
                "name": "perception",
                "mimeType": "application/json",
                "description": "Canonical Jiangtun perception snapshot for latest or a revision/observation version"
            },
            {
                "uri": "ude://perception/diff/{from}/{to}",
                "name": "perception-diff",
                "mimeType": "application/json",
                "description": "Append-only L1 perception delta between two observation versions"
            },
            {
                "uri": "ude://frame/{frame_id}",
                "name": "frame",
                "mimeType": "image/png",
                "description": "A cached preview frame; supports ?roi=selection|x,y,w,h&max=N"
            },
            {
                "uri": "design://doc",
                "name": "document",
                "mimeType": "application/json",
                "description": "Current in-memory document"
            },
            {
                "uri": "design://capabilities",
                "name": "capabilities",
                "mimeType": "application/json",
                "description": "Engine capabilities and limits"
            },
            {
                "uri": "design://fonts",
                "name": "fonts",
                "mimeType": "application/json",
                "description": "Font families installed in the operating system font directories"
            },
            {
                "uri": "design://jobs",
                "name": "jobs",
                "mimeType": "application/json",
                "description": "Export job list"
            },
            {
                "uri": "design://jobs/{id}",
                "name": "job",
                "mimeType": "application/json",
                "description": "One export job"
            }
        ]
    })
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == key).then_some(value)
    })
}

fn crop_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    x: u32,
    y: u32,
    crop_w: u32,
    crop_h: u32,
    max_side: u32,
) -> (Vec<u8>, u32, u32) {
    let x = x.min(width.saturating_sub(1));
    let y = y.min(height.saturating_sub(1));
    let crop_w = crop_w.min(width.saturating_sub(x)).max(1);
    let crop_h = crop_h.min(height.saturating_sub(y)).max(1);
    let mut out = Vec::with_capacity((crop_w * crop_h * 4) as usize);
    for row in 0..crop_h {
        let start = (((y + row) * width + x) * 4) as usize;
        out.extend_from_slice(&rgba[start..start + (crop_w * 4) as usize]);
    }
    let longest = crop_w.max(crop_h);
    if max_side > 0 && longest > max_side {
        let scale = max_side as f32 / longest as f32;
        let target_w = ((crop_w as f32 * scale).round() as u32).max(1);
        let target_h = ((crop_h as f32 * scale).round() as u32).max(1);
        let mut resized = Vec::with_capacity((target_w * target_h * 4) as usize);
        for ty in 0..target_h {
            let sy = (ty as f32 / target_h as f32 * crop_h as f32) as u32;
            for tx in 0..target_w {
                let sx = (tx as f32 / target_w as f32 * crop_w as f32) as u32;
                let index = ((sy * crop_w + sx) * 4) as usize;
                resized.extend_from_slice(&out[index..index + 4]);
            }
        }
        return (resized, target_w, target_h);
    }
    (out, crop_w, crop_h)
}

pub(crate) fn read_resource(session: &mut EngineService, params: &Value) -> Result<Value> {
    let uri = params
        .get("uri")
        .and_then(Value::as_str)
        .ok_or_else(|| UdeError::Unsupported("resources/read needs a uri".to_string()))?;
    if let Some(pair) = uri.strip_prefix("ude://diff/") {
        let (from, to) = pair.split_once('/').ok_or_else(|| {
            UdeError::Unsupported("diff needs ude://diff/{from}/{to}".to_string())
        })?;
        let a = session
            .frame_cached(from)
            .ok_or_else(|| UdeError::Unsupported(format!("unknown frame \"{from}\"")))?;
        let b = session
            .frame_cached(to)
            .ok_or_else(|| UdeError::Unsupported(format!("unknown frame \"{to}\"")))?;
        if a.width != b.width || a.height != b.height {
            return Err(UdeError::Unsupported(
                "diff frames have different sizes".to_string(),
            ));
        }
        let mut min_x = b.width;
        let mut min_y = b.height;
        let mut max_x = 0u32;
        let mut max_y = 0u32;
        let mut changed = 0u64;
        let mut max_delta = 0u8;
        let mut overlay = vec![0u8; b.rgba.len()];
        for y in 0..b.height {
            for x in 0..b.width {
                let index = ((y * b.width + x) * 4) as usize;
                let mut delta = 0u8;
                for channel in 0..4 {
                    let diff = a.rgba[index + channel].abs_diff(b.rgba[index + channel]);
                    delta = delta.max(diff);
                }
                if delta > 2 {
                    changed += 1;
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
                max_delta = max_delta.max(delta);
                if delta > 2 {
                    overlay[index] = 255;
                    overlay[index + 1] = 40;
                    overlay[index + 2] = 40;
                    overlay[index + 3] = 220;
                } else {
                    let luma = ((b.rgba[index] as u16
                        + b.rgba[index + 1] as u16
                        + b.rgba[index + 2] as u16)
                        / 3) as u8;
                    overlay[index] = luma;
                    overlay[index + 1] = luma;
                    overlay[index + 2] = luma;
                    overlay[index + 3] = 255;
                }
            }
        }
        let bbox = if changed == 0 {
            Value::Null
        } else {
            json!({ "x": min_x, "y": min_y, "w": max_x - min_x + 1, "h": max_y - min_y + 1 })
        };
        let bytes = encode_image(ImageFormat::Png, b.width, b.height, &overlay, None)?;
        return Ok(json!({
            "contents": [
                { "uri": uri, "mimeType": "application/json", "text": serde_json::to_string_pretty(&json!({
                    "from": from,
                    "to": to,
                    "changedPixels": changed,
                    "maxDelta": max_delta,
                    "bbox": bbox
                }))? },
                { "uri": uri, "mimeType": "image/png", "blob": STANDARD.encode(bytes) }
            ]
        }));
    }
    if let Some(frame_id) = uri.strip_prefix("ude://frame/") {
        let (frame_id, query) = frame_id.split_once('?').unwrap_or((frame_id, ""));
        let cached = session
            .frame_cached(frame_id)
            .ok_or_else(|| UdeError::Unsupported(format!("unknown frame \"{frame_id}\"")))?;
        let mut x = 0u32;
        let mut y = 0u32;
        let mut crop_w = cached.width;
        let mut crop_h = cached.height;
        if let Some(roi) = query_param(query, "roi") {
            if roi == "selection" {
                if let Some(bounds) = session.selection().get("bounds").and_then(Value::as_object) {
                    x = bounds
                        .get("x")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0)
                        .max(0.0) as u32;
                    y = bounds
                        .get("y")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0)
                        .max(0.0) as u32;
                    crop_w = bounds
                        .get("w")
                        .and_then(Value::as_f64)
                        .unwrap_or(cached.width as f64)
                        .max(1.0) as u32;
                    crop_h = bounds
                        .get("h")
                        .and_then(Value::as_f64)
                        .unwrap_or(cached.height as f64)
                        .max(1.0) as u32;
                }
            } else if roi != "full" {
                let parts: Vec<f64> = roi
                    .split(',')
                    .filter_map(|part| part.trim().parse().ok())
                    .collect();
                if parts.len() == 4 {
                    x = parts[0].max(0.0) as u32;
                    y = parts[1].max(0.0) as u32;
                    crop_w = parts[2].max(1.0) as u32;
                    crop_h = parts[3].max(1.0) as u32;
                }
            }
        }
        crop_w = crop_w.min(cached.width.saturating_sub(x)).max(1);
        crop_h = crop_h.min(cached.height.saturating_sub(y)).max(1);
        let max_side = query_param(query, "max")
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(0);
        let (out, out_w, out_h) = crop_rgba(
            &cached.rgba,
            cached.width,
            cached.height,
            x,
            y,
            crop_w,
            crop_h,
            max_side,
        );
        let bytes = if x == 0
            && y == 0
            && crop_w == cached.width
            && crop_h == cached.height
            && max_side == 0
        {
            cached.bytes.clone()
        } else {
            encode_image(ImageFormat::Png, out_w, out_h, &out, None)?
        };
        return Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "image/png",
                "blob": STANDARD.encode(bytes)
            }]
        }));
    }
    if let Some(pair) = uri.strip_prefix("ude://perception/diff/") {
        let (from_raw, to_raw) = pair.split_once('/').ok_or_else(|| {
            UdeError::Unsupported("perception diff needs ude://perception/diff/{from}/{to}".to_string())
        })?;
        let from = from_raw.parse::<u64>().map_err(|_| {
            UdeError::Unsupported(format!("invalid perception diff source version \"{from_raw}\""))
        })?;
        let to = to_raw.parse::<u64>().map_err(|_| {
            UdeError::Unsupported(format!("invalid perception diff target version \"{to_raw}\""))
        })?;
        let delta = session.perception_diff(from, to)?;
        return Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "application/json",
                "text": serde_json::to_string_pretty(&delta)?
            }]
        }));
    }
    if let Some(aspect) = uri.strip_prefix("ude://perception/aspect/") {
        let slice = session.perception_aspect_slice(aspect)?;
        return Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "application/json",
                "text": serde_json::to_string_pretty(&slice)?
            }]
        }));
    }
    if let Some(key) = uri.strip_prefix("ude://perception/") {
        if matches!(key, "gaze" | "color" | "hierarchy" | "density" | "qa" | "motion" | "horizons") {
            let slice = session.perception_aspect_slice(key)?;
            return Ok(json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "application/json",
                    "text": serde_json::to_string_pretty(&slice)?
                }]
            }));
        }
        let snapshot = if key == "latest" {
            session.perception_latest()
        } else {
            let id = key.parse::<u64>().map_err(|_| {
                UdeError::Unsupported(format!("invalid perception snapshot key \"{key}\""))
            })?;
            session.perception_snapshot(id)
        }
        .ok_or_else(|| UdeError::Unsupported(format!("unknown perception snapshot \"{key}\"")))?;
        return Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "application/json",
                "text": serde_json::to_string_pretty(snapshot)?
            }]
        }));
    }
    if uri.strip_prefix("ude://diagnostics/").is_some() {
        let document = session.require_doc()?;
        let qa = collect_doc_qa(&document, session.workspace().ok().as_deref());
        return Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "application/json",
                "text": serde_json::to_string_pretty(&json!({
                    "revision": session.revision(),
                    "dirty": session.revision() != session.last_render_revision(),
                    "qa": qa
                }))?
            }]
        }));
    }
    let recording_status = session.recorder_status();
    let recording_permission = session
        .workspace()
        .ok()
        .map(|workspace| ude_service::recording::recording_ai_allowed(&workspace));
    let text = match uri {
        "ude://skill-approvals" => serde_json::to_string_pretty(&json!({
            "ok": true,
            "approvals": load_skill_approvals(session)?
        }))?,
        "ude://recording-policy" => serde_json::to_string_pretty(&json!({
            "ok": true,
            "aiAllowed": recording_permission.as_ref().map(|(allowed, _)| *allowed).unwrap_or(false),
            "source": recording_permission.map(|(_, source)| source).unwrap_or_else(|| "workspace unavailable".to_string()),
            "hint": "set cache/recording-policy.json {\"aiAllowed\":true} or UDE_RECORDING_AI_ALLOWED=1"
        }))?,
        "ude://recording" => {
            serde_json::to_string_pretty(&recording_status.unwrap_or_else(|| {
                json!({
                    "ok": true,
                    "recording": false
                })
            }))?
        }
        "ude://session" => serde_json::to_string_pretty(&json!({
            "ok": true,
            "revision": session.revision(),
            "dirty": session.revision() != session.last_render_revision(),
            "hasDocument": session.doc().is_some(),
            "rendererReady": ude_service::render_runtime::renderer_ready(session),
            "lastRenderRevision": session.last_render_revision(),
            "selection": session.selection(),
            "recording": recording_status,
            "designMode": session.design_mode(),
            "planLock": session.plan_lock(),
            "manifestAccepted": session.manifest_accepted(),
            "manifestAcceptedRevision": session.manifest_accepted_revision(),
            "manifestHash": session.manifest_hash(),
            "cachedFrames": session.frame_keys()
        }))?,
        "ude://selection" => serde_json::to_string_pretty(&session.selection())?,
        "ude://tool-manifest" => serde_json::to_string_pretty(&tool_manifest(session))?,
        "design://doc" => {
            let document = session.require_doc()?;
            document.to_json()?
        }
        "design://capabilities" => serde_json::to_string_pretty(&json!({
            "name": "ude",
            "version": env!("CARGO_PKG_VERSION"),
            "schemaVersion": SCHEMA_VERSION,
            "toolset": active_toolset(),
            "toolsets": toolset_names(),
            "canvas": { "max": MAX_CANVAS },
            "layers": { "types": ["rect", "ellipse", "image", "text", "video", "particle", "path", "group", "precomp"], "max": MAX_LAYERS, "masks": ["rect", "ellipse", "path"] },
            "formats": { "image": ["png", "jpeg", "webp"], "video": ["mp4", "webm", "gif"], "psd": true },
            "blendModes": schemas::blend_enum(),
            "effects": ["dropShadow", "outerGlow", "innerShadow", "innerGlow", "colorOverlay", "stroke", "gradientOverlay", "patternOverlay", "bevel", "satin"],
            "filters": ["blur", "posterize", "duotone", "levels", "hueSaturation", "filmGrain", "sharpen", "motionBlur", "unsharp", "highPass", "curves", "vignette", "glass"],
            "history": { "undoLimit": 50, "autosave": true, "recovery": true },
        "timeline": { "keyframes": ["x", "y", "w", "h", "opacity", "rotation", "scale_x", "scale_y", "effects.<id>.<field>", "filters.<id>.<field>"], "audio": true },
            "fonts": ude_service::system_font_summary(),
            "jobs": { "async": true, "formats": ["png", "jpeg", "webp", "psd", "mp4", "webm", "gif"] }
        }))?,
        "design://fonts" => serde_json::to_string_pretty(&json!({
            "source": "os-font-dirs",
            "summary": ude_service::system_font_summary(),
            "families": ude_service::system_font_families()
        }))?,
        "design://jobs" => serde_json::to_string_pretty(&json!({
            "jobs": session.jobs().list()
        }))?,
        other if other.starts_with("design://jobs/") => {
            let id = other.trim_start_matches("design://jobs/");
            serde_json::to_string_pretty(
                &session
                    .jobs()
                    .get(id)
                    .ok_or_else(|| UdeError::Unsupported(format!("unknown job \"{id}\"")))?,
            )?
        }
        other => {
            return Err(UdeError::Unsupported(format!(
                "unknown resource \"{other}\""
            )));
        }
    };
    Ok(json!({
        "contents": [{ "uri": uri, "mimeType": "application/json", "text": text }]
    }))
}

