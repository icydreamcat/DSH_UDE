//! MCP adapter for deterministic visual perception observation (`perception_observe`).

use serde_json::Value;
use ude_core::{Result, UdeError};
use ude_encode::{ImageFormat, encode_image};
use ude_service::{
    MountainExpectation, RenderKind, RenderRequest as ServiceRenderRequest, RenderStage,
    parse_aspects,
};

use crate::{CachedFrame, EngineService, text_result};

pub(crate) fn tool_perception_observe(session: &mut EngineService, args: &Value) -> Result<Value> {
    let document = session.require_doc()?.clone();
    let scale = (args.get("scale").and_then(Value::as_f64).unwrap_or(0.5) as f32).clamp(0.1, 1.0);
    let mode = args.get("mode").and_then(Value::as_str).unwrap_or("auto");
    let aspects = parse_aspects(args.get("aspects"))?;
    let debug = args.get("debug").and_then(Value::as_bool).unwrap_or(false);

    let (resolved_frame_id, rgba, width, height) =
        if let Some(frame_id) = args.get("frame_id").and_then(Value::as_str) {
            let cached = session
                .frame_cached(frame_id)
                .ok_or_else(|| UdeError::Unsupported(format!("unknown frame \"{frame_id}\"")))?;
            (frame_id.to_string(), cached.rgba, cached.width, cached.height)
        } else {
            let frame_revision = session.revision();
            let frame_id = format!(
                "f{}_live_{}x{}_s{:.2}_png",
                frame_revision,
                document.canvas().width,
                document.canvas().height,
                scale
            );
            if let Some(cached) = session.frame_cached(&frame_id) {
                (frame_id, cached.rgba, cached.width, cached.height)
            } else {
                let workspace = session.workspace()?;
                let output = session.render_document(
                    &document,
                    &ServiceRenderRequest {
                        kind: RenderKind::Preview,
                        scale,
                        stage: RenderStage::Review,
                    },
                    &workspace,
                )?;
                let bytes = encode_image(ImageFormat::Png, output.width, output.height, &output.rgba, None)?;
                let report = serde_json::to_value(&output.report)?;
                session.insert_frame(
                    frame_id.clone(),
                    CachedFrame {
                        bytes,
                        mime_type: ImageFormat::Png.mime().to_string(),
                        report,
                        rgba: output.rgba.clone(),
                        width: output.width,
                        height: output.height,
                    },
                );
                session.set_last_render_revision(frame_revision);
                if session.frame_count() > 16
                    && let Some(oldest) = session.oldest_frame()
                {
                    session.remove_frame(&oldest);
                }
                (frame_id, output.rgba, output.width, output.height)
            }
        };

    let mountain = match args.get("mountain") {
        Some(value) if !value.is_null() => Some(
            MountainExpectation::from_value(value).map_err(|e| UdeError::InvalidDocument(e.0))?,
        ),
        _ => document
            .extensions
            .get("ude.mountain")
            .filter(|value| !value.is_null())
            .map(|value| {
                MountainExpectation::from_value(value).map_err(|e| UdeError::InvalidDocument(e.0))
            })
            .transpose()?,
    };

    let (decision, mut payload) = session.observe_aspects(
        &rgba,
        width,
        height,
        mountain.as_ref(),
        mode,
        &aspects,
        debug,
    )?;
    let map = payload
        .as_object_mut()
        .ok_or_else(|| UdeError::InvalidDocument("perception payload must serialize to object".to_string()))?;

    // Hard L0-L2 image & coordinate lock: only unlock frame handles on L3 or explicit debug.
    if decision.level == "L3" || debug {
        map.insert("frameId".to_string(), Value::String(resolved_frame_id.clone()));
        let base_uri = format!("ude://frame/{resolved_frame_id}");
        let mut observe = vec![Value::String(base_uri.clone())];
        if let Some([rx, ry, rw, rh]) = decision.roi_hint {
            let px = ((rx * width as f32).round().max(0.0) as u32).min(width.saturating_sub(1));
            let py = ((ry * height as f32).round().max(0.0) as u32).min(height.saturating_sub(1));
            let pw = ((rw * width as f32).round().max(1.0) as u32)
                .min(width.saturating_sub(px))
                .max(1);
            let ph = ((rh * height as f32).round().max(1.0) as u32)
                .min(height.saturating_sub(py))
                .max(1);
            observe.push(Value::String(format!("{base_uri}?roi={px},{py},{pw},{ph}")));
        }
        map.insert("observe".to_string(), Value::Array(observe));
    }

    Ok(text_result(payload))
}
