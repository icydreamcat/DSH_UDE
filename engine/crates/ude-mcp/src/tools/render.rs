//! MCP tool family (moved from lib.rs).

use crate::EngineService;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use ude_core::{Result, UdeError};
use ude_encode::{ImageFormat, encode_image};
use ude_encode::psd::{PsdLayerInput, write_psd};
use ude_service::render_frames::render_hard_frames;
use ude_service::{RenderKind, RenderRequest as ServiceRenderRequest};
use crate::{CachedFrame, audio_inputs, fps_to_f32, frame_cache_key, run_ffmpeg, text_result, tool_result_bytes};

fn finish_async_export(
    queue: &ude_service::session::JobQueue,
    id: &str,
    cancelled: &std::sync::atomic::AtomicBool,
    result: Result<usize>,
) {
    match result {
        Ok(bytes) => {
            if cancelled.load(Ordering::SeqCst) {
                queue.update(id, "cancelled", 0.0, 0, None);
            } else {
                queue.update(id, "succeeded", 1.0, bytes, None);
            }
        }
        Err(error) => {
            if cancelled.load(Ordering::SeqCst) {
                queue.update(id, "cancelled", 0.0, 0, None);
            } else {
                queue.update(id, "failed", 0.0, 0, Some(error.to_string()));
            }
        }
    }
}

fn inline_images(args: &Value) -> bool {
    args.get("inline_image").and_then(Value::as_bool).unwrap_or_else(|| {
        !matches!(std::env::var("UDE_MCP_INLINE_IMAGE").ok().as_deref(), Some("0") | Some("false"))
    })
}

fn content_with_image(text: String, bytes: &[u8], mime: &str, inline: bool) -> Value {
    let content = if inline {
        json!([
            { "type": "text", "text": text },
            { "type": "image", "data": STANDARD.encode(bytes), "mimeType": mime }
        ])
    } else {
        json!([{ "type": "text", "text": text }])
    };
    json!({ "content": content, "isError": false })
}

pub(crate) fn tool_render_preview(session: &mut EngineService, args: &Value) -> Result<Value> {
    let document = session.require_doc()?.clone();
    let frame = args.get("frame").and_then(Value::as_u64).map(|v| v as u32);
    let document = match frame {
        Some(frame) => document.evaluate(frame)?,
        None => document,
    };
    let scale = args.get("scale").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let overlay = args.get("overlay").and_then(Value::as_bool).unwrap_or(false);
    let format_name = args.get("format").and_then(Value::as_str).unwrap_or("png");
    let format = ImageFormat::parse(format_name).ok_or_else(|| {
        UdeError::Unsupported(format!(
            "unsupported image format \"{format_name}\"; use png, jpeg or webp"
        ))
    })?;
    let quality = args
        .get("quality")
        .and_then(Value::as_u64)
        .map(|value| value.clamp(1, 100) as u8);
    let workspace = session.workspace()?;
    let default_path = format!("cache/preview.{}", format.extension());
    let requested = args.get("path").and_then(Value::as_str);
    let path = session.resolve_workspace_path(requested, &default_path)?;
    let frame_revision = session.revision();
    let frame_id = format!(
        "f{}_{}_{}x{}_s{:.2}_{}",
        frame_revision,
        frame.map_or("live".to_string(), |f| f.to_string()),
        document.canvas().width,
        document.canvas().height,
        scale,
        format_name
    );
    let frame_id = if overlay { format!("{frame_id}_ov") } else { frame_id };

    if let Some(cached) = session.frame_cached(&frame_id) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, &cached.bytes)?;
        session.set_last_render_revision(frame_revision);
        let text = serde_json::to_string_pretty(&json!({
            "ok": true,
            "path": path.display().to_string(),
            "format": format_name,
            "mimeType": cached.mime_type,
            "bytes": cached.bytes.len(),
            "frame": frame,
            "frameId": frame_id,
            "revision": frame_revision,
            "cached": true,
            "overlay": overlay,
            "overlayLayers": [],
            "report": cached.report
        }))
        .unwrap_or_else(|_| "{}".to_string());
        return Ok(content_with_image(text, &cached.bytes, &cached.mime_type, inline_images(args)));
    }

    let output = session.render_document(
        &document,
        &ServiceRenderRequest {
            kind: RenderKind::Preview,
            scale,
            stage: ude_service::RenderStage::Review,
        },
        &workspace,
    )?;
    let mut rgba = output.rgba.clone();
    let overlay_layers = if overlay {
        ude_service::review_overlay::draw_review_overlay(&mut rgba, output.width, output.height, &document, scale)
    } else {
        Vec::new()
    };
    let bytes = encode_image(format, output.width, output.height, &rgba, quality)?;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;

    let report = serde_json::to_value(&output.report)?;
    session.insert_frame(
        frame_id.clone(),
        CachedFrame {
            bytes: bytes.clone(),
            mime_type: format.mime().to_string(),
            report: report.clone(),
            rgba: rgba.clone(),
            width: output.width,
            height: output.height,
        },
    );
    session.set_last_render_revision(frame_revision);
    if session.frame_count() > 16 {
        if let Some(oldest) = session.oldest_frame() {
            session.remove_frame(&oldest);
        }
    }
    let text = serde_json::to_string_pretty(&json!({
        "ok": true,
        "path": path.display().to_string(),
        "format": format_name,
        "mimeType": format.mime(),
        "bytes": bytes.len(),
        "frame": frame,
        "frameId": frame_id,
        "revision": frame_revision,
        "cached": false,
        "overlay": overlay,
        "overlayLayers": overlay_layers,
        "report": report
    }))
    .unwrap_or_else(|_| "{}".to_string());

    Ok(content_with_image(text, &bytes, format.mime(), inline_images(args)))
}

pub(crate) fn tool_render_export(session: &mut EngineService, args: &Value) -> Result<Value> {
    let document = session.require_doc()?.clone();
    let frame = args.get("frame").and_then(Value::as_u64).map(|v| v as u32);
    let document = match frame {
        Some(frame) => document.evaluate(frame)?,
        None => document,
    };
    let format_name = args.get("format").and_then(Value::as_str).unwrap_or("png");
    let scale = args.get("scale").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let quality = args
        .get("quality")
        .and_then(Value::as_u64)
        .map(|value| value.clamp(1, 100) as u8);
    let include_hidden = args
        .get("include_hidden")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let requested_async = args.get("async").and_then(Value::as_bool).unwrap_or(false);
    if requested_async {
        let document = session.require_doc()?.clone();
        let workspace = session.workspace()?;
        let is_psd = format_name.eq_ignore_ascii_case("psd");
        let default_path = if is_psd {
            "cache/export.psd".to_string()
        } else {
            let format = ImageFormat::parse(format_name).ok_or_else(|| {
                UdeError::Unsupported(format!(
                    "unsupported export format \"{format_name}\"; use png, jpeg, webp or psd"
                ))
            })?;
            format!("cache/export.{}", format.extension())
        };
        let path = session
            .resolve_workspace_path(args.get("path").and_then(Value::as_str), &default_path)?;
        let mut worker_args = args.clone();
        worker_args["async"] = Value::Bool(false);
        let queue = session.jobs().clone();
        let (id, cancelled, _children) = queue.create(format_name, &path.display().to_string())?;
        let job_id = id.clone();
        let format_owned = format_name.to_string();
        let path_return = path.display().to_string();
        let format_return = format_owned.clone();
        std::thread::spawn(move || {
            queue.update(&id, "running", 0.05, 0, None);
            if cancelled.load(Ordering::SeqCst) {
                queue.update(&id, "cancelled", 0.0, 0, None);
                return;
            }
            if !is_psd {
                let result = (|| -> Result<Vec<u8>> {
                    let format = ImageFormat::parse(&format_owned).ok_or_else(|| {
                        UdeError::Unsupported(format!("unsupported export format \"{format_owned}\""))
                    })?;
                    let request = ServiceRenderRequest {
                        kind: RenderKind::Export,
                        scale: 1.0,
                        stage: ude_service::RenderStage::Final,
                    };
                    let output = ude_service::render_runtime::export_with_cancel(
                        &document,
                        &request,
                        &workspace,
                        &cancelled,
                    )?;
                    if cancelled.load(Ordering::SeqCst) {
                        return Err(UdeError::Unsupported("cancelled".into()));
                    }
                    let bytes = encode_image(format, output.width, output.height, &output.rgba, quality)?;
                    if let Some(parent) = path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::write(&path, &bytes)?;
                    Ok(bytes)
                })();
                finish_async_export(&queue, &id, &cancelled, result.map(|bytes| bytes.len()));
                return;
            }
            let result = (|| -> Result<Value> {
                let mut worker = EngineService::with_workspace(workspace);
                worker.apply_command(crate::EngineCommand::ReplaceDocument { doc: Some(document) })?;
                ude_service::render_runtime::ensure_renderer(&mut worker)?;
                tool_render_export(&mut worker, &worker_args)
            })();
            finish_async_export(&queue, &id, &cancelled, result.map(|value| tool_result_bytes(&value)));
        });
        return Ok(text_result(json!({
            "ok": true,
            "async": true,
            "jobId": job_id,
            "state": "queued",
            "format": format_return,
            "path": path_return
        })));
    }
    let workspace = session.workspace()?;
    let is_psd = format_name.eq_ignore_ascii_case("psd");
    let default_path = if is_psd {
        "cache/export.psd".to_string()
    } else {
        let format = ImageFormat::parse(format_name).ok_or_else(|| {
            UdeError::Unsupported(format!(
                "unsupported export format \"{format_name}\"; use png, jpeg, webp or psd"
            ))
        })?;
        format!("cache/export.{}", format.extension())
    };
    let requested = args.get("path").and_then(Value::as_str);
    let path = session.resolve_workspace_path(requested, &default_path)?;

    if is_psd {
        if (scale - 1.0).abs() > f32::EPSILON {
            return Err(UdeError::Unsupported(
                "PSD export uses document scale 1.0; pass scale 1".to_string(),
            ));
        }
        let composite = session.render_document(
            &document,
            &ServiceRenderRequest {
                kind: RenderKind::Export,
                scale: 1.0,
                stage: ude_service::RenderStage::Final,
            },
            &workspace,
        )?;
        let mut layers = Vec::new();
        let mut skipped_hidden = 0usize;
        let mut skipped_empty = 0usize;
        for layer in document.renderable_layers() {
            if !layer.visible && !include_hidden {
                skipped_hidden += 1;
                continue;
            }
            let Some(rendered) = session.render_layer(&document, layer, &workspace)? else {
                skipped_empty += 1;
                continue;
            };
            layers.push(PsdLayerInput {
                name: layer.name.clone(),
                x: rendered.x as i32,
                y: rendered.y as i32,
                width: rendered.width,
                height: rendered.height,
                rgba: rendered.rgba,
                opacity: layer.opacity,
                visible: layer.visible,
                blend: layer.blend,
            });
        }
        let canvas_w = document.canvas().width;
        let canvas_h = document.canvas().height;
        let expected = canvas_w as usize * canvas_h as usize * 4;
        let mut rebuilt = false;
        let composite_rgba = if composite.rgba.len() == expected {
            composite.rgba.clone()
        } else {
            // Some preview paths return a downscaled/single-channel buffer.
            // Rebuild the merged preview from the baked layer RGBA instead of
            // failing PSD export.
            rebuilt = true;
            let mut merged = vec![0u8; expected];
            for layer in &layers {
                let x_start = i64::from(layer.x).max(0) as usize;
                let y_start = i64::from(layer.y).max(0) as usize;
                let src_x = (-i64::from(layer.x)).max(0) as usize;
                let src_y = (-i64::from(layer.y)).max(0) as usize;
                for row in src_y..layer.height as usize {
                    let Some(dy) = y_start.checked_add(row - src_y) else { break };
                    if dy >= canvas_h as usize { break; }
                    for col in src_x..layer.width as usize {
                        let Some(dx) = x_start.checked_add(col - src_x) else { break };
                        if dx >= canvas_w as usize { break; }
                        let src = (row * layer.width as usize + col) * 4;
                        if src + 3 >= layer.rgba.len() { break; }
                        let dst = (dy * canvas_w as usize + dx) * 4;
                        let a = layer.rgba[src + 3] as f32 / 255.0;
                        for c in 0..3 {
                            merged[dst + c] = ((layer.rgba[src + c] as f32 * a) + (merged[dst + c] as f32 * (1.0 - a))).round() as u8;
                        }
                        merged[dst + 3] = ((a + merged[dst + 3] as f32 / 255.0 * (1.0 - a)) * 255.0).round().min(255.0) as u8;
                    }
                }
            }
            merged
        };
        let bytes = write_psd(canvas_w, canvas_h, &layers, &composite_rgba)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, &bytes)?;

        let mut limitations = vec!["effects_baked", "text_rasterized", "no_adjustment_layers"];
        if skipped_hidden > 0 {
            limitations.push("hidden_layers_skipped");
        }
        if skipped_empty > 0 {
            limitations.push("transparent_layers_skipped");
        }
        if rebuilt {
            limitations.push("composite_rebuilt_from_layers");
        }
        let report = serde_json::to_value(&composite.report)?;
        return Ok(text_result(json!({
            "ok": true,
            "path": path.display().to_string(),
            "format": "psd",
            "bytes": bytes.len(),
            "report": report,
            "psd": {
                "layerCount": layers.len(),
                "merged": true,
                "limitations": limitations
            }
        })));
    }

    let format = ImageFormat::parse(format_name).ok_or_else(|| {
        UdeError::Unsupported(format!(
            "unsupported export format \"{format_name}\"; use png, jpeg, webp or psd"
        ))
    })?;
    let output = session.render_document(
        &document,
        &ServiceRenderRequest {
            kind: RenderKind::Preview,
            scale,
            stage: ude_service::RenderStage::Final,
        },
        &workspace,
    )?;
    let bytes = encode_image(format, output.width, output.height, &output.rgba, quality)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;
    let report = serde_json::to_value(&output.report)?;
    let text = serde_json::to_string_pretty(&json!({
        "ok": true,
        "path": path.display().to_string(),
        "format": format_name,
        "bytes": bytes.len(),
        "report": report
    }))
    .unwrap_or_else(|_| "{}".to_string());
    Ok(content_with_image(text, &bytes, format.mime(), inline_images(args)))
}

pub(crate) fn tool_proxy_export(session: &mut EngineService, args: &Value) -> Result<Value> {
    let mut proxy = args.clone();
    proxy["proxy"] = Value::Bool(true);
    if proxy.get("format").is_none() {
        proxy["format"] = Value::String("mp4".to_string());
    }
    tool_video_export(session, &proxy)
}

pub(crate) fn tool_video_export(session: &mut EngineService, args: &Value) -> Result<Value> {
    let document = session.require_doc()?.clone();
    let format = args.get("format").and_then(Value::as_str).unwrap_or("mp4");
    let extension = match format {
        "mp4" => "mp4",
        "webm" => "webm",
        "gif" => "gif",
        other => {
            return Err(UdeError::Unsupported(format!(
                "unsupported video format \"{other}\"; use mp4, webm or gif"
            )));
        }
    };
    let format = format.to_string();
    let proxy = args.get("proxy").and_then(Value::as_bool).unwrap_or(false);
    let hard_cancel = args
        .get("hardCancel")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let scale = args
        .get("scale")
        .and_then(Value::as_f64)
        .unwrap_or(if proxy { 0.5 } else { 1.0 }) as f32;
    let mut workers = args
        .get("workers")
        .and_then(Value::as_u64)
        .unwrap_or(2)
        .clamp(1, 8) as usize;
    if hard_cancel {
        workers = 1;
    }
    let cache_enabled = args.get("cache").and_then(Value::as_bool).unwrap_or(true);
    let workspace = session.workspace()?;
    let default_path = if proxy {
        format!("cache/proxy.{extension}")
    } else {
        format!("cache/export.{extension}")
    };
    let path =
        session.resolve_workspace_path(args.get("path").and_then(Value::as_str), &default_path)?;
    let fps = args
        .get("fps")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .unwrap_or_else(|| document.composition.duration.fps.clone());
    let fps_value = fps_to_f32(&fps)?;
    let frames = document.composition.duration.frames;
    if frames < 1 {
        return Err(UdeError::InvalidDocument(
            "composition has no frames".to_string(),
        ));
    }
    let audio = if format == "gif" {
        Vec::new()
    } else {
        audio_inputs(&document, &workspace, fps_value)?
    };
    let cache_key = if cache_enabled {
        Some(frame_cache_key(&document, scale)?)
    } else {
        None
    };
    let queue = session.jobs().clone();
    let (id, cancelled, children) = queue.create(&format, &path.display().to_string())?;
    let job_id = id.clone();
    let format_label = format.clone();
    let path_label = path.display().to_string();
    let frames_dir = match &cache_key {
        Some(key) => workspace.join("cache").join("frames").join(key),
        None => workspace.join("cache").join("jobs").join(&id),
    };
    std::fs::create_dir_all(&frames_dir)?;
    let cache_label = cache_key.clone();
    let proxy_key = cache_label.clone();
    let frames_label = frames_dir.display().to_string();
    let audio_label = !audio.is_empty();
    let manifest_dir = workspace.join("cache").join("jobs").join(&job_id);
    std::fs::create_dir_all(&manifest_dir)?;
    let manifest = json!({
        "id": job_id.clone(),
        "kind": "video",
        "format": format_label.clone(),
        "path": path_label.clone(),
        "frames": frames,
        "fps": fps.clone(),
        "scale": scale,
        "workers": workers,
        "proxy": proxy,
        "hardCancel": hard_cancel,
        "args": args,
        "document": serde_json::to_value(&document)?
    });
    std::fs::write(
        manifest_dir.join("job.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;
    let doc_path = manifest_dir.join("doc.json");
    std::fs::write(&doc_path, serde_json::to_string(&document)?)?;
    std::thread::spawn(move || {
        queue.update(&id, "running", 0.02, 0, None);
        let result = (|| -> Result<usize> {
            if hard_cancel {
                render_hard_frames(
                    &doc_path,
                    &frames_dir,
                    frames,
                    scale,
                    &workspace,
                    &cancelled,
                    &children,
                    cache_enabled,
                    &queue,
                    &id,
                )?;
            } else {
                let next_frame = AtomicUsize::new(0);
                let rendered = AtomicUsize::new(0);
                let failure: Mutex<Option<String>> = Mutex::new(None);
                std::thread::scope(|scope| {
                    for _ in 0..workers {
                        scope.spawn(|| {
                            let renderer = match ude_service::render_runtime::new_renderer() {
                                Ok(renderer) => renderer,
                                Err(error) => {
                                    *failure.lock().expect("failure lock") =
                                        Some(error.to_string());
                                    return;
                                }
                            };
                            loop {
                                if cancelled.load(Ordering::SeqCst)
                                    || failure.lock().expect("failure lock").is_some()
                                {
                                    return;
                                }
                                let frame = next_frame.fetch_add(1, Ordering::SeqCst);
                                if frame >= frames as usize {
                                    return;
                                }
                                let frame = frame as u32;
                                let frame_path = frames_dir.join(format!("frame-{frame:06}.png"));
                                if !frame_path.exists() {
                                    let doc = match document.evaluate(frame) {
                                        Ok(doc) => doc,
                                        Err(error) => {
                                            *failure.lock().expect("failure lock") =
                                                Some(error.to_string());
                                            return;
                                        }
                                    };
                                    let output = match ude_service::render_runtime::render_with_cancel_on(
                                        &renderer,
                                        &doc,
                                        &ServiceRenderRequest {
                                            kind: RenderKind::Preview,
                                            scale,
                                            stage: ude_service::RenderStage::Review,
                                        },
                                        &workspace,
                                        &cancelled,
                                    ) {
                                        Ok(output) => output,
                                        Err(error) => {
                                            *failure.lock().expect("failure lock") =
                                                Some(error.to_string());
                                            return;
                                        }
                                    };
                                    let bytes = match encode_image(
                                        ImageFormat::Png,
                                        output.width,
                                        output.height,
                                        &output.rgba,
                                        None,
                                    ) {
                                        Ok(bytes) => bytes,
                                        Err(error) => {
                                            *failure.lock().expect("failure lock") =
                                                Some(error.to_string());
                                            return;
                                        }
                                    };
                                    if let Err(error) = std::fs::write(&frame_path, bytes) {
                                        *failure.lock().expect("failure lock") =
                                            Some(error.to_string());
                                        return;
                                    }
                                }
                                let count = rendered.fetch_add(1, Ordering::SeqCst) + 1;
                                let progress = 0.02 + 0.78 * (count as f32 / frames as f32);
                                queue.update(&id, "running", progress, 0, None);
                            }
                        });
                    }
                });
                if let Some(error) = failure.into_inner().expect("failure lock") {
                    return Err(UdeError::Encode(error));
                }
            }
            if cancelled.load(Ordering::SeqCst) {
                return Err(UdeError::Unsupported("cancelled".to_string()));
            }
            queue.update(&id, "running", 0.85, 0, None);
            run_ffmpeg(
                &workspace,
                &format,
                fps_value,
                &frames_dir,
                &path,
                &audio,
                &cancelled,
            )?;
            let bytes = std::fs::metadata(&path)
                .map(|meta| meta.len() as usize)
                .unwrap_or(0);
            if proxy {
                let manifest = json!({
                    "kind": "video-proxy",
                    "format": format,
                    "path": path.display().to_string(),
                    "sourceFrames": frames,
                    "fps": fps_value,
                    "scale": scale,
                    "cacheKey": proxy_key,
                    "bytes": bytes
                });
                match serde_json::to_string_pretty(&manifest) {
                    Ok(text) => {
                        let manifest_path = path.with_extension("proxy.json");
                        if let Err(error) = std::fs::write(&manifest_path, text) {
                            eprintln!("ude-mcp: proxy manifest {} failed: {error}", manifest_path.display());
                        }
                    }
                    Err(error) => eprintln!("ude-mcp: proxy manifest serialize failed: {error}"),
                }
            }
            if !cache_enabled
                && let Err(error) = std::fs::remove_dir_all(&frames_dir)
            {
                eprintln!("ude-mcp: frame cache cleanup {} failed: {error}", frames_dir.display());
            }
            Ok(bytes)
        })();
        match result {
            Ok(bytes) => {
                if cancelled.load(Ordering::SeqCst) {
                    queue.update(&id, "cancelled", 0.0, 0, None);
                } else {
                    queue.update(&id, "succeeded", 1.0, bytes, None);
                }
            }
            Err(error) => {
                if cancelled.load(Ordering::SeqCst) {
                    queue.update(&id, "cancelled", 0.0, 0, None);
                } else {
                    queue.update(&id, "failed", 0.0, 0, Some(error.to_string()));
                }
            }
        }
    });
    Ok(text_result(json!({
        "ok": true,
        "async": true,
        "jobId": job_id,
        "state": "queued",
        "format": format_label,
        "frames": frames,
        "fps": fps,
        "workers": workers,
        "proxy": proxy,
        "hardCancel": hard_cancel,
        "cache": cache_enabled,
        "cacheKey": cache_label,
        "framesDir": frames_label,
        "audio": audio_label,
        "path": path_label
    })))
}

pub(crate) fn tool_review_contact_sheet(session: &mut EngineService, args: &Value) -> Result<Value> {
    let images = args.get("images").and_then(Value::as_array)
        .ok_or_else(|| UdeError::InvalidDocument("review_contact_sheet needs images[]".into()))?;
    if !(2..=9).contains(&images.len()) {
        return Err(UdeError::InvalidDocument("review_contact_sheet needs 2..=9 images".into()));
    }
    let mut cells = Vec::new();
    let mut labels = Vec::new();
    for (index, item) in images.iter().enumerate() {
        let requested = item.get("path").and_then(Value::as_str)
            .ok_or_else(|| UdeError::InvalidDocument("contact sheet image needs path".into()))?;
        let path = session.resolve_workspace_path(Some(requested), requested)?;
        let image = image::open(&path)
            .map_err(|error| UdeError::InvalidDocument(format!("image {requested}: {error}")))?
            .to_rgba8();
        let label = item.get("label").and_then(Value::as_str).map(str::to_string)
            .unwrap_or_else(|| format!("#{}", index + 1));
        labels.push(label.clone());
        cells.push((label, image));
    }
    let columns = args.get("columns").and_then(Value::as_u64).unwrap_or(2) as u32;
    let padding = args.get("padding").and_then(Value::as_u64).unwrap_or(16) as u32;
    let sheet_path = session.resolve_workspace_path(
        args.get("path").and_then(Value::as_str),
        "cache/contact-sheet.png",
    )?;
    let sheet = ude_service::review_overlay::build_contact_sheet(&cells, columns, padding);
    if let Some(parent) = sheet_path.parent() { std::fs::create_dir_all(parent)?; }
    sheet.save(&sheet_path).map_err(|error| UdeError::InvalidDocument(format!("contact sheet save: {error}")))?;
    let text = serde_json::to_string_pretty(&json!({
        "ok": true, "path": sheet_path.display().to_string(),
        "width": sheet.width(), "height": sheet.height(),
        "count": cells.len(), "cells": labels,
    })).unwrap_or_else(|_| "{}".to_string());
    let bytes = std::fs::read(&sheet_path)?;
    Ok(content_with_image(text, &bytes, "image/png", inline_images(args)))
}
