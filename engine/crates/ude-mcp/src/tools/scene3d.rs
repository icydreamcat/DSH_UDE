//! MCP tool family (moved from lib.rs).

use crate::EngineService;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use ude_core::{Document, ImageFit, ImageSpec, LayerKind, LayerSpec, Result, UdeError};
use ude_encode::{ImageFormat, encode_image};
use ude_scene3d::{MaterialGraph, Scene3d};
use ude_service::{MaterialService, RenderKind, RenderRequest as ServiceRenderRequest, RenderService, RenderStage};
use ude_service::vulkan_runtime::{ensure_vulkan, vulkan_render};
use crate::{Session, add_layer_command, blend_arg, numeric_arg, opacity_arg, optional_string, string_arg, text_result};

pub(crate) fn tool_scene3d_layer_add(session: &mut EngineService, args: &Value) -> Result<Value> {
    let x = numeric_arg(args, "x", "scene3d_layer_add")?;
    let y = numeric_arg(args, "y", "scene3d_layer_add")?;
    let w = numeric_arg(args, "w", "scene3d_layer_add")?;
    let h = numeric_arg(args, "h", "scene3d_layer_add")?;
    if w <= 0.0 || h <= 0.0 {
        return Err(UdeError::InvalidDocument(
            "scene3d_layer_add size must be positive".to_string(),
        ));
    }
    let scene_value = args
        .get("scene")
        .ok_or_else(|| UdeError::InvalidDocument("scene3d_layer_add needs scene".to_string()))?;
    let scene: Scene3d = serde_json::from_value(scene_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid scene3d: {error}")))?;
    if scene.render.context == "video"
        && scene.render.mode != "raster"
        && scene.render.scope == "full"
        && !scene.render.allow_global_pathtrace
    {
        return Err(UdeError::InvalidDocument(
            "global ray tracing in a video needs allow_global_pathtrace=true; use scope=selected for per-part precision"
                .to_string(),
        ));
    }
    let mut spec = LayerSpec::new(LayerKind::Scene3d, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = args
        .get("name")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .or_else(|| Some("3D scene".to_string()));
    spec.scene3d = Some(scene.clone());
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    let (layer, layer_count) = add_layer_command(session, spec)?;
    Ok(text_result(json!({
        "ok": true,
        "layer": layer,
        "layerCount": layer_count,
        "native": true,
        "cameraKeyframes": scene.camera.keyframes.len(),
        "toolset": "design"
    })))
}

pub(crate) fn tool_material_preview(session: &mut EngineService, args: &Value) -> Result<Value> {
    let width = args.get("width").and_then(Value::as_u64).unwrap_or(720) as u32;
    let height = args.get("height").and_then(Value::as_u64).unwrap_or(720) as u32;
    if width == 0 || height == 0 || width > 2048 || height > 2048 {
        return Err(UdeError::InvalidDocument(
            "material_preview size must be in 1..=2048".to_string(),
        ));
    }
    let graph_value = args
        .get("graph")
        .ok_or_else(|| UdeError::InvalidDocument("material_preview needs graph".to_string()))?;
    let graph: MaterialGraph = serde_json::from_value(graph_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid material graph: {error}")))?;
    let workspace = session.workspace()?;
    let rgba = ude_service::MaterialService::preview(&graph, width, height, &workspace)?;
    let bytes = encode_image(ImageFormat::Png, width, height, &rgba, None)?;
    let path = session.resolve_workspace_path(
        args.get("path").and_then(Value::as_str),
        "cache/material-preview.png",
    )?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;
    let text = serde_json::to_string_pretty(&json!({
        "ok": true,
        "path": path.display().to_string(),
        "format": "png",
        "mimeType": "image/png",
        "bytes": bytes.len(),
        "width": width,
        "height": height,
        "nodes": graph.nodes.len()
    }))
    .unwrap_or_else(|_| "{}".to_string());
    Ok(json!({
        "content": [
            { "type": "text", "text": text },
            { "type": "image", "data": STANDARD.encode(&bytes), "mimeType": "image/png" }
        ],
        "isError": false
    }))
}

pub(crate) fn tool_material_layer_add(session: &mut EngineService, args: &Value) -> Result<Value> {
    let x = numeric_arg(args, "x", "material_layer_add")?;
    let y = numeric_arg(args, "y", "material_layer_add")?;
    let w = numeric_arg(args, "w", "material_layer_add")?;
    let h = numeric_arg(args, "h", "material_layer_add")?;
    if w <= 0.0 || h <= 0.0 || w > 2048.0 || h > 2048.0 {
        return Err(UdeError::InvalidDocument(
            "material_layer_add size must be in 1..=2048".to_string(),
        ));
    }
    let width = w.round() as u32;
    let height = h.round() as u32;
    let graph_value = args
        .get("graph")
        .ok_or_else(|| UdeError::InvalidDocument("material_layer_add needs graph".to_string()))?;
    let graph: MaterialGraph = serde_json::from_value(graph_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid material graph: {error}")))?;
    let id = args
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("material")
        .to_string();
    let safe_id: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let default_path = format!("cache/material-{safe_id}.png");
    let requested = args.get("path").and_then(Value::as_str);
    let relative = requested.unwrap_or(&default_path).to_string();
    let path = session.resolve_workspace_path(Some(&relative), &default_path)?;
    let rgba = ude_service::MaterialService::swatch(&graph, width, height, &session.workspace()?)?;
    let bytes = encode_image(ImageFormat::Png, width, height, &rgba, None)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;

    let mut spec = LayerSpec::new(LayerKind::Image, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = args
        .get("name")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .or_else(|| Some("Material layer".to_string()));
    spec.image = Some(ImageSpec {
        src: relative.replace('\\', "/"),
        fit: ImageFit::Stretch,
    });
    spec.material_graph = Some(graph);
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    let (layer, layer_count) = add_layer_command(session, spec)?;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "layer": layer,
        "layerCount": layer_count,
        "bytes": bytes.len(),
        "baked": true
    })))
}

pub(crate) fn tool_material_compare(session: &mut EngineService, args: &Value) -> Result<Value> {
    let width = args.get("width").and_then(Value::as_u64).unwrap_or(640) as u32;
    let height = args.get("height").and_then(Value::as_u64).unwrap_or(360) as u32;
    if width == 0 || height == 0 || width > 2048 || height > 2048 {
        return Err(UdeError::InvalidDocument(
            "material_compare size must be in 1..=2048".to_string(),
        ));
    }
    let scene_value = args
        .get("scene")
        .ok_or_else(|| UdeError::InvalidDocument("material_compare needs scene".to_string()))?;
    let scene: Scene3d = serde_json::from_value(scene_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid scene3d: {error}")))?;
    let prefix = args
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("cache/material-compare");
    let workspace = session.workspace()?;

    let started = std::time::Instant::now();
    ude_service::render_runtime::ensure_renderer(session)?;
    let renderer = session
        .renderer
        .as_ref()
        .ok_or_else(|| UdeError::Gpu("renderer was not initialised".to_string()))?;
    drop(renderer);
    ensure_vulkan(session, width, height)?;
    let vulkan_bridge = session
        .vulkan
        .as_ref()
        .ok_or_else(|| UdeError::Gpu("Vulkan backend was not initialised".to_string()))?;
    let renderer = session
        .renderer
        .as_ref()
        .ok_or_else(|| UdeError::Gpu("renderer was not initialised".to_string()))?;
    let compared = ude_service::MaterialService::compare_all(
        &scene,
        width,
        height,
        renderer,
        vulkan_bridge,
        &workspace,
    )?;
    let cpu = compared.cpu;
    let native = compared.wgpu;
    let vulkan = compared.vulkan;

    let mut paths = Vec::new();
    for (name, rgba) in [("cpu", &cpu), ("wgpu", &native), ("vulkan", &vulkan)] {
        let path = session.resolve_workspace_path(
            Some(&format!("{prefix}-{name}.png")),
            "cache/material-compare.png",
        )?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = encode_image(ImageFormat::Png, width, height, rgba, None)?;
        std::fs::write(&path, &bytes)?;
        paths.push(
            json!({ "backend": name, "path": path.display().to_string(), "bytes": bytes.len() }),
        );
    }

    let cpu_wgpu = json!({
        "identical": compared.cpu_wgpu.0 == 0.0,
        "mae": compared.cpu_wgpu.0,
        "rmse": compared.cpu_wgpu.1,
        "psnr": compared.cpu_wgpu.2
    });
    let cpu_vulkan = json!({
        "identical": compared.cpu_vulkan.0 == 0.0,
        "mae": compared.cpu_vulkan.0,
        "rmse": compared.cpu_vulkan.1,
        "psnr": compared.cpu_vulkan.2
    });
    let wgpu_vulkan = json!({
        "identical": compared.wgpu_vulkan.0 == 0.0,
        "mae": compared.wgpu_vulkan.0,
        "rmse": compared.wgpu_vulkan.1,
        "psnr": compared.wgpu_vulkan.2
    });
    let text = serde_json::to_string_pretty(&json!({
        "ok": true,
        "width": width,
        "height": height,
        "elapsedMs": started.elapsed().as_secs_f64() * 1000.0,
        "images": paths,
        "diff": {
            "cpuVsWgpu": cpu_wgpu,
            "cpuVsVulkan": cpu_vulkan,
            "wgpuVsVulkan": wgpu_vulkan
        },
        "note": "CPU is the reference; wgpu/Vulkan differences include sampling, denoise and tonemap."
    })).unwrap_or_else(|_| "{}".to_string());
    Ok(text_result(
        serde_json::from_str(&text).unwrap_or_else(|_| json!({})),
    ))
}

pub(crate) fn tool_scene3d_add(session: &mut EngineService, args: &Value) -> Result<Value> {
    let x = numeric_arg(args, "x", "scene3d_add")?;
    let y = numeric_arg(args, "y", "scene3d_add")?;
    let w = numeric_arg(args, "w", "scene3d_add")?;
    let h = numeric_arg(args, "h", "scene3d_add")?;
    if w <= 0.0 || h <= 0.0 || w > 4096.0 || h > 4096.0 {
        return Err(UdeError::InvalidDocument(
            "scene3d_add size must be in 1..=4096".to_string(),
        ));
    }
    let width = w.round() as u32;
    let height = h.round() as u32;
    let scene_value = args
        .get("scene")
        .ok_or_else(|| UdeError::InvalidDocument("scene3d_add needs scene".to_string()))?;
    let scene: Scene3d = serde_json::from_value(scene_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid scene3d: {error}")))?;
    if scene.render.context == "video" {
        return Err(UdeError::InvalidDocument(
            "scene3d_add is a static snapshot; use context=still".to_string(),
        ));
    }
    if scene.render.scope == "selected" && scene.render.selected_objects.is_empty() {
        return Err(UdeError::InvalidDocument(
            "scene3d scope=selected needs selected_objects".to_string(),
        ));
    }
    let (rgba, stats) = ude_service::SceneService::preview_with_port(
        &ude_scene3d::CpuScenePort,
        &scene,
        width,
        height,
    )
    .map_err(ude_core::UdeError::Unsupported)?;
    let bytes = encode_image(ImageFormat::Png, width, height, &rgba, None)?;
    let id = args
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("scene3d")
        .to_string();
    let safe_id: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let default_path = format!("cache/scene3d-{safe_id}.png");
    let requested = args.get("path").and_then(Value::as_str);
    let relative = requested.unwrap_or(&default_path).to_string();
    let path = session.resolve_workspace_path(Some(&relative), &default_path)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;

    let mut spec = LayerSpec::new(LayerKind::Image, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = args
        .get("name")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .or_else(|| Some("3D snapshot".to_string()));
    spec.image = Some(ImageSpec {
        src: relative.replace('\\', "/"),
        fit: ImageFit::Stretch,
    });
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    let (layer, layer_count) = add_layer_command(session, spec)?;
    Ok(text_result(json!({
        "ok": true,
        "path": path.display().to_string(),
        "layer": layer,
        "layerCount": layer_count,
        "snapshot": true,
        "mode": scene.render.mode,
        "stats": stats,
        "toolset": "design"
    })))
}

pub(crate) fn tool_scene3d_preview(session: &mut EngineService, args: &Value) -> Result<Value> {
    let width = args.get("width").and_then(Value::as_u64).unwrap_or(960) as u32;
    let height = args.get("height").and_then(Value::as_u64).unwrap_or(540) as u32;
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(UdeError::InvalidDocument(
            "scene3d_preview size must be in 1..=4096".to_string(),
        ));
    }
    let scene_value = args
        .get("scene")
        .ok_or_else(|| UdeError::InvalidDocument("scene3d_preview needs scene".to_string()))?;
    let scene: Scene3d = serde_json::from_value(scene_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid scene3d: {error}")))?;
    let backend = args
        .get("backend")
        .and_then(Value::as_str)
        .unwrap_or("cpu")
        .to_string();
    if !matches!(backend.as_str(), "cpu" | "wgpu" | "vulkan") {
        return Err(UdeError::InvalidDocument(
            "scene3d_preview backend must be cpu, wgpu or vulkan".to_string(),
        ));
    }
    let frame = args.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
    let scene = scene.at_frame(frame);
    if scene.render.scope == "selected" {
        if scene.render.selected_objects.is_empty() {
            return Err(UdeError::InvalidDocument(
                "scene3d scope=selected needs selected_objects".to_string(),
            ));
        }
        if scene
            .render
            .selected_objects
            .iter()
            .any(|index| *index >= scene.objects.len())
        {
            return Err(UdeError::InvalidDocument(
                "scene3d selected_objects contains an out-of-range index".to_string(),
            ));
        }
    }
    if scene.render.context == "video"
        && scene.render.mode != "raster"
        && scene.render.scope == "full"
        && !scene.render.allow_global_pathtrace
    {
        return Err(UdeError::InvalidDocument(
            "global ray tracing in a video needs allow_global_pathtrace=true; use scope=selected for per-part precision"
                .to_string(),
        ));
    }
    let path_traced = scene.render.mode == "pathtrace" || scene.render.mode == "gi";
    if path_traced && width as u64 * height as u64 > 2_200_000 {
        return Err(UdeError::InvalidDocument(
            "path-traced scene3d preview is capped at 1080p; use raytrace/raster for larger stills"
                .to_string(),
        ));
    }
    let (rgba, stats) = match backend.as_str() {
        "cpu" => {
            let (rgba, stats) = ude_service::SceneService::preview(&scene, width, height);
            (rgba, Some(stats))
        }
        "wgpu" => {
            let mut renderer = ude_service::render_runtime::take_renderer(session);
            if renderer.is_none() {
                renderer = Some(ude_service::render_runtime::new_renderer()?);
            }
            let workspace = session.workspace()?;
            let document = scene3d_document(&scene, width, height)?;
            let output = ude_service::render_runtime::render_document(
                session,
                &document,
                &ServiceRenderRequest { kind: RenderKind::Preview, scale: 1.0, stage: RenderStage::Final },
                &workspace,
            )?;
            ude_service::render_runtime::restore_renderer(session, renderer);
            (output.rgba, None)
        }
        "vulkan" => (render_scene3d_vulkan(session, &scene, width, height)?, None),
        _ => unreachable!(),
    };
    let bytes = encode_image(ImageFormat::Png, width, height, &rgba, None)?;
    let path = session.resolve_workspace_path(
        args.get("path").and_then(Value::as_str),
        "cache/scene3d.png",
    )?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;
    let text = serde_json::to_string_pretty(&json!({
        "ok": true,
        "path": path.display().to_string(),
        "format": "png",
        "mimeType": "image/png",
        "bytes": bytes.len(),
        "width": width,
        "height": height,
        "objects": scene.objects.len(),
        "frame": frame,
        "mode": scene.render.mode.clone(),
        "backend": backend,
        "samples": scene.render.effective_samples(),
        "bounces": scene.render.effective_bounces(),
        "context": scene.render.context.clone(),
        "quality": scene.render.quality.clone(),
        "scope": scene.render.scope.clone(),
        "selectedObjects": scene.render.selected_objects,
        "estimatedPrimaryRays": stats.as_ref().map(|value| value.primary_rays),
        "stats": stats,
        "toolset": "scene3d"
    }))
    .unwrap_or_else(|_| "{}".to_string());
    Ok(json!({
        "content": [
            { "type": "text", "text": text },
            { "type": "image", "data": STANDARD.encode(&bytes), "mimeType": "image/png" }
        ],
        "isError": false
    }))
}

fn scene3d_document(scene: &Scene3d, width: u32, height: u32) -> Result<Document> {
    let mut document = Document::new(width, height, "#00000000")?;
    let mut spec = LayerSpec::new(LayerKind::Scene3d, 0.0, 0.0, width as f32, height as f32);
    spec.id = Some("scene3d-preview".to_string());
    spec.name = Some("scene3d preview".to_string());
    spec.scene3d = Some(scene.clone());
    document.add_layer(spec)?;
    Ok(document)
}

fn render_scene3d_vulkan(
    session: &mut EngineService,
    scene: &Scene3d,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    let workspace = session.workspace()?;
    let resize = session
        .vulkan
        .as_ref()
        .map(|backend| backend.width != width || backend.height != height)
        .unwrap_or(true);
    if resize {
        session.vulkan = None;
        session.vulkan = Some(ude_service::vulkan_bridge::VulkanBridge::load(
            width, height, &workspace,
        )?);
    }
    session
        .vulkan
        .as_ref()
        .ok_or_else(|| UdeError::Gpu("Vulkan backend was not initialised".to_string()))?
        .render(scene)
}

pub(crate) fn tool_scene3d_vulkan_add(session: &mut EngineService, args: &Value) -> Result<Value> {
    let x = numeric_arg(args, "x", "scene3d_vulkan_add")?;
    let y = numeric_arg(args, "y", "scene3d_vulkan_add")?;
    let w = numeric_arg(args, "w", "scene3d_vulkan_add")?;
    let h = numeric_arg(args, "h", "scene3d_vulkan_add")?;
    if w <= 0.0 || h <= 0.0 || w > 4096.0 || h > 4096.0 {
        return Err(UdeError::InvalidDocument(
            "scene3d_vulkan_add size must be in 1..=4096".to_string(),
        ));
    }
    let width = w.round() as u32;
    let height = h.round() as u32;
    let scene_value = args
        .get("scene")
        .ok_or_else(|| UdeError::InvalidDocument("scene3d_vulkan_add needs scene".to_string()))?;
    let scene: Scene3d = serde_json::from_value(scene_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid scene3d: {error}")))?;
    if scene.render.context == "video" {
        return Err(UdeError::InvalidDocument(
            "scene3d_vulkan_add is a static snapshot; use context=still".to_string(),
        ));
    }
    let frame = args.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
    let scene = scene.at_frame(frame);
    let started = std::time::Instant::now();
    let (rgba, backend) = (vulkan_render(session, &scene, width, height)?, "vulkan");
    let bytes = encode_image(ImageFormat::Png, width, height, &rgba, None)?;
    let id = args
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("scene3d-vulkan")
        .to_string();
    let safe_id: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let default_path = format!("cache/scene3d-vulkan-{safe_id}.png");
    let requested = args.get("path").and_then(Value::as_str);
    let relative = requested.unwrap_or(&default_path).to_string();
    let path = session.resolve_workspace_path(Some(&relative), &default_path)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;

    let mut spec = LayerSpec::new(LayerKind::Image, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = args
        .get("name")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .or_else(|| Some("Vulkan 3D snapshot".to_string()));
    spec.image = Some(ImageSpec {
        src: relative.replace('\\', "/"),
        fit: ImageFit::Stretch,
    });
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    let (layer, layer_count) = add_layer_command(session, spec)?;
    Ok(text_result(json!({
        "ok": true,
        "backend": backend,
        "path": path.display().to_string(),
        "layer": layer,
        "layerCount": layer_count,
        "snapshot": true,
        "frame": frame,
        "elapsedMs": started.elapsed().as_secs_f64() * 1000.0,
        "toolset": "design"
    })))
}

pub(crate) fn tool_scene3d_vulkan_preview(session: &mut EngineService, args: &Value) -> Result<Value> {
    let width = args.get("width").and_then(Value::as_u64).unwrap_or(960) as u32;
    let height = args.get("height").and_then(Value::as_u64).unwrap_or(540) as u32;
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(UdeError::InvalidDocument(
            "scene3d_vulkan_preview size must be in 1..=4096".to_string(),
        ));
    }
    let scene_value = args.get("scene").ok_or_else(|| {
        UdeError::InvalidDocument("scene3d_vulkan_preview needs scene".to_string())
    })?;
    let scene: Scene3d = serde_json::from_value(scene_value.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid scene3d: {error}")))?;
    let frame = args.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
    let scene = scene.at_frame(frame);
    let started = std::time::Instant::now();
    let workspace = session.workspace()?;
    let resize = session
        .vulkan
        .as_ref()
        .map(|backend| backend.width != width || backend.height != height)
        .unwrap_or(true);
    if resize {
        session.vulkan = None;
        session.vulkan = Some(ude_service::vulkan_bridge::VulkanBridge::load(
            width, height, &workspace,
        )?);
    }
    let (rgba, backend) = (
        session
            .vulkan
            .as_ref()
            .ok_or_else(|| UdeError::Gpu("Vulkan backend was not initialised".to_string()))?
            .render(&scene)?,
        "vulkan",
    );
    let bytes = encode_image(ImageFormat::Png, width, height, &rgba, None)?;
    let path = session.resolve_workspace_path(
        args.get("path").and_then(Value::as_str),
        "cache/scene3d-vulkan.png",
    )?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &bytes)?;
    let text = serde_json::to_string_pretty(&json!({
        "ok": true,
        "backend": backend,
        "path": path.display().to_string(),
        "format": "png",
        "mimeType": "image/png",
        "bytes": bytes.len(),
        "width": width,
        "height": height,
        "objects": scene.objects.len(),
        "frame": frame,
        "elapsedMs": started.elapsed().as_secs_f64() * 1000.0,
        "context": "persistent for this project session"
    }))
    .unwrap_or_else(|_| "{}".to_string());
    Ok(json!({
        "content": [
            { "type": "text", "text": text },
            { "type": "image", "data": STANDARD.encode(&bytes), "mimeType": "image/png" }
        ],
        "isError": false
    }))
}
