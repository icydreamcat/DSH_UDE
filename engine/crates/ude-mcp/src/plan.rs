//! Design plan compilation and document-to-plan export.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde_json::{Value, json};

use ude_core::{Document, ImageFit, ImageSpec, Keyframe, LayerKind, LayerSpec, LayerTiming, MAX_CANVAS, PathSpec, Result, TextAlign, TextSpec, UdeError, VideoSpec};
use ude_project::Project;
use crate::{bind_plan_assets, blend_arg, parse_easing, parse_image_fit, parse_layer_kind, parse_text_align, plan_arg, plan_f64, plan_opt_f64, plan_opt_str, plan_u32, replace_shot_src};

pub(crate) fn compile_design_plan(plan: &Value) -> Result<(Document, Vec<Value>)> {
    let width = plan.get("width").and_then(Value::as_u64).unwrap_or(1920);
    let height = plan.get("height").and_then(Value::as_u64).unwrap_or(1080);
    if width == 0 || height == 0 || width > MAX_CANVAS as u64 || height > MAX_CANVAS as u64 {
        return Err(UdeError::InvalidDocument(format!(
            "design plan: canvas {width}x{height} is outside 1..={MAX_CANVAS}"
        )));
    }
    let frames = plan
        .get("frames")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .max(1) as u32;
    let fps = plan
        .get("fps")
        .and_then(Value::as_str)
        .unwrap_or("30/1")
        .to_string();
    let background = plan
        .get("background")
        .and_then(Value::as_str)
        .unwrap_or("#080A0D");

    let shots = plan.get("shots").and_then(Value::as_array).ok_or_else(|| {
        UdeError::InvalidDocument("design plan: `shots` must be an array".to_string())
    })?;
    if shots.is_empty() {
        return Err(UdeError::InvalidDocument(
            "design plan: at least one shot is required".to_string(),
        ));
    }

    let mut doc = Document::new(width as u32, height as u32, background)?;
    doc.set_duration(frames, Some(fps.clone()))?;
    if let Some(name) = plan.get("name").and_then(Value::as_str) {
        doc.composition.name = name.to_string();
    }

    let mut warnings: Vec<Value> = Vec::new();
    let mut used_ids: HashSet<String> = HashSet::new();
    let mut asset_slots: HashMap<String, Vec<String>> = HashMap::new();
    let mut previous_end: Option<u32> = None;

    for (shot_index, shot) in shots.iter().enumerate() {
        let context = format!("design plan shot[{shot_index}]");
        let shot_id = shot
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("shot-{}", shot_index + 1));
        let start = shot.get("start_frame").and_then(Value::as_u64).unwrap_or(0) as u32;
        let end = shot
            .get("end_frame")
            .and_then(Value::as_u64)
            .unwrap_or(frames as u64) as u32;
        if start >= end || end > frames {
            return Err(UdeError::InvalidDocument(format!(
                "{context}: invalid timing {start}..{end} (frames={frames})"
            )));
        }
        if let Some(previous) = previous_end
            && start < previous
        {
            warnings.push(json!({
                "code": "shot_overlap",
                "shot": shot_id,
                "message": "shot starts before the previous shot ends"
            }));
        }
        previous_end = Some(end);

        if let Some(bg) = shot.get("background").and_then(Value::as_str) {
            let id = format!("{shot_id}-background");
            if !used_ids.insert(id.clone()) {
                return Err(UdeError::InvalidDocument(format!(
                    "{context}: duplicate layer id `{id}`"
                )));
            }
            let mut spec = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, width as f32, height as f32);
            spec.id = Some(id);
            spec.name = Some(format!("{shot_id} background"));
            spec.fill = Some(bg.to_string());
            spec.timing = LayerTiming {
                start_frame: start,
                end_frame: Some(end),
            };
            doc.add_layer(spec)?;
        }

        let elements = shot
            .get("elements")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for (element_index, element) in elements.iter().enumerate() {
            let element_context = format!("{context}.elements[{element_index}]");
            let kind_name = element
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("rect");
            let kind = parse_layer_kind(kind_name, &element_context)?;
            let id = element
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("{shot_id}-el-{}", element_index + 1));
            if !used_ids.insert(id.clone()) {
                return Err(UdeError::InvalidDocument(format!(
                    "{element_context}: duplicate layer id `{id}`"
                )));
            }

            let x = plan_f64(element, "x", &element_context)? as f32;
            let y = plan_f64(element, "y", &element_context)? as f32;
            let w = plan_f64(element, "w", &element_context)? as f32;
            let h = plan_f64(element, "h", &element_context)? as f32;
            if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
                return Err(UdeError::InvalidDocument(format!(
                    "{element_context}: width and height must be positive"
                )));
            }
            let mut spec = LayerSpec::new(kind, x, y, w, h);
            spec.id = Some(id.clone());
            spec.name = plan_opt_str(element, "name").or_else(|| Some(id.clone()));
            spec.opacity = plan_opt_f64(element, "opacity").unwrap_or(1.0) as f32;
            spec.blend = blend_arg(element)?;

            let element_start = element
                .get("start_frame")
                .and_then(Value::as_u64)
                .map(|value| value as u32)
                .unwrap_or(start);
            let element_end = element
                .get("end_frame")
                .and_then(Value::as_u64)
                .map(|value| value as u32)
                .unwrap_or(end);
            if element_start >= element_end || element_end > frames {
                return Err(UdeError::InvalidDocument(format!(
                    "{element_context}: invalid timing {element_start}..{element_end}"
                )));
            }
            spec.timing = LayerTiming {
                start_frame: element_start,
                end_frame: Some(element_end),
            };

            if x < 0.0 || y < 0.0 || x + w > width as f32 || y + h > height as f32 {
                warnings.push(json!({
                    "code": "out_of_canvas",
                    "layer": id,
                    "message": "layer extends outside the canvas"
                }));
            }

            match kind {
                LayerKind::Text => {
                    let text = element
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let size = plan_opt_f64(element, "size").unwrap_or(48.0) as f32;
                    let color = element
                        .get("color")
                        .and_then(Value::as_str)
                        .unwrap_or("#F2EFE6")
                        .to_string();
                    let font = element
                        .get("font")
                        .and_then(Value::as_str)
                        .unwrap_or("sans-serif")
                        .to_string();
                    let weight = element
                        .get("weight")
                        .and_then(Value::as_u64)
                        .unwrap_or(400)
                        .clamp(100, 900) as u16;
                    let line_height = plan_opt_f64(element, "line_height").unwrap_or(1.2) as f32;
                    spec.text = Some(TextSpec {
                        text,
                        size,
                        font,
                        weight,
                        color,
                        italic: element
                            .get("italic")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        vertical: element
                            .get("vertical")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        align: parse_text_align(element),
                        line_height,
                        runs: Vec::new(),
                    });
                }
                LayerKind::Image | LayerKind::Video => {
                    let src = element
                        .get("src")
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            UdeError::InvalidDocument(format!(
                                "{element_context}: `{kind_name}` requires `src`"
                            ))
                        })?
                        .to_string();
                    let reuse = element
                        .get("reuse")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if let Some(previous) = asset_slots.get(&src)
                        && !reuse
                    {
                        return Err(UdeError::InvalidDocument(format!(
                            "asset_reuse: `{src}` is already bound to {previous:?}; set `reuse: true` only if intentional"
                        )));
                    }
                    asset_slots.entry(src.clone()).or_default().push(id.clone());
                    if kind == LayerKind::Image {
                        spec.image = Some(ImageSpec {
                            src,
                            fit: parse_image_fit(element),
                        });
                    } else {
                        let start_frame = element
                            .get("video_start_frame")
                            .and_then(Value::as_u64)
                            .unwrap_or(0) as u32;
                        spec.video = Some(VideoSpec {
                            src,
                            fit: parse_image_fit(element),
                            start_frame,
                            fps: plan_opt_str(element, "fps"),
                        });
                    }
                }
                _ => {
                    spec.fill = Some(
                        element
                            .get("fill")
                            .and_then(Value::as_str)
                            .unwrap_or("#F2EFE6")
                            .to_string(),
                    );
                }
            }

            if let Some(keyframes) = element.get("keyframes").and_then(Value::as_object) {
                for (property, values) in keyframes {
                    let values = values.as_array().ok_or_else(|| {
                        UdeError::InvalidDocument(format!(
                            "{element_context}: keyframes.{property} must be an array"
                        ))
                    })?;
                    let mut track = Vec::new();
                    for (index, keyframe) in values.iter().enumerate() {
                        let frame = plan_u32(
                            keyframe,
                            "frame",
                            &format!("{element_context}.keyframes.{property}[{index}]"),
                        )?;
                        let value = plan_f64(
                            keyframe,
                            "value",
                            &format!("{element_context}.keyframes.{property}[{index}]"),
                        )? as f32;
                        track.push(Keyframe {
                            frame,
                            value,
                            easing: parse_easing(keyframe.get("easing")),
                        });
                    }
                    spec.keyframes.insert(property.clone(), track);
                }
            }

            doc.add_layer(spec)?;
        }
    }

    Ok((doc, warnings))
}

pub(crate) fn project_result<T>(value: ude_project::Result<T>) -> Result<T> {
    value.map_err(|error| UdeError::InvalidDocument(error.to_string()))
}

pub(crate) fn sync_project_asset_paths(
    path: &Path,
    project: &Project,
    assets: &[ude_project::AssetRecord],
    old_paths: &HashMap<String, String>,
) -> Result<usize> {
    let mut patched = 0usize;
    for summary in project.shots.clone() {
        let mut shot = project_result(project.shot(&summary.id))?;
        let mut changed = bind_plan_assets(&mut shot, assets);
        for (old_path, new_path) in old_paths {
            changed += replace_shot_src(&mut shot, old_path, new_path);
        }
        if changed > 0 {
            project_result(Project::patch_shot(path, &summary.id, shot))?;
            patched += 1;
        }
    }
    Ok(patched)
}

pub(crate) fn document_to_plan(document: &Document) -> Result<(Value, Vec<String>)> {
    let mut warnings = Vec::new();
    let mut elements = Vec::new();
    for layer in document.layers() {
        if !layer.visible {
            continue;
        }
        let mut element = json!({
            "id": layer.id,
            "name": layer.name,
            "x": layer.x,
            "y": layer.y,
            "w": layer.w,
            "h": layer.h,
            "opacity": layer.opacity,
            "start_frame": layer.timing.start_frame,
            "end_frame": layer.timing.end_or(document.composition.duration.frames),
        });
        match layer.kind {
            LayerKind::Rect | LayerKind::Ellipse => {
                element["kind"] = json!(if layer.kind == LayerKind::Rect {
                    "rect"
                } else {
                    "ellipse"
                });
                element["fill"] =
                    json!(layer.fill.clone().unwrap_or_else(|| "#FFFFFF".to_string()));
            }
            LayerKind::Text => {
                let Some(text) = &layer.text else {
                    warnings.push(format!(
                        "text layer `{}` has no TextSpec; skipped",
                        layer.id
                    ));
                    continue;
                };
                element["kind"] = json!("text");
                element["text"] = json!(text.text);
                element["size"] = json!(text.size);
                element["color"] = json!(text.color);
                element["font"] = json!(text.font);
                element["weight"] = json!(text.weight);
                element["align"] = serde_json::to_value(text.align)?;
                element["line_height"] = json!(text.line_height);
            }
            LayerKind::Image => {
                let Some(image) = &layer.image else {
                    warnings.push(format!(
                        "image layer `{}` has no ImageSpec; skipped",
                        layer.id
                    ));
                    continue;
                };
                element["kind"] = json!("image");
                element["src"] = json!(image.src);
                element["fit"] = serde_json::to_value(image.fit)?;
            }
            LayerKind::Video => {
                let Some(video) = &layer.video else {
                    warnings.push(format!(
                        "video layer `{}` has no VideoSpec; skipped",
                        layer.id
                    ));
                    continue;
                };
                element["kind"] = json!("video");
                element["src"] = json!(video.src);
                element["fit"] = serde_json::to_value(video.fit)?;
                element["video_start_frame"] = json!(video.start_frame);
                element["fps"] = json!(video.fps);
            }
            LayerKind::Particle => {
                element["kind"] = json!("particle");
                element["particle"] = serde_json::to_value(layer.particle.clone())?;
            }
            LayerKind::Path => {
                element["kind"] = json!("path");
                element["path"] = serde_json::to_value(layer.path.clone())?;
            }
            LayerKind::Scene3d => {
                element["kind"] = json!("scene3d");
                element["scene"] = json!(layer.scene3d);
            }
            LayerKind::Group | LayerKind::Precomp => {
                warnings.push(format!(
                    "layer `{}` is {:?}; plan preview flattens/skips it, Document snapshot still preserves it",
                    layer.id, layer.kind
                ));
                continue;
            }
        }
        if !layer.effects.is_empty() {
            warnings.push(format!(
                "layer `{}` has {} effect(s); plan preview omits them, Document snapshot preserves them",
                layer.id,
                layer.effects.len()
            ));
        }
        if layer.mask.is_some() {
            warnings.push(format!(
                "layer `{}` has a mask; plan preview omits it, Document snapshot preserves it",
                layer.id
            ));
        }
        if !layer.keyframes.is_empty() {
            warnings.push(format!(
                "layer `{}` has keyframes; plan preview omits them, Document snapshot preserves them",
                layer.id
            ));
        }
        if layer.transform.rotation != 0.0
            || layer.transform.scale_x != 1.0
            || layer.transform.scale_y != 1.0
        {
            warnings.push(format!(
                "layer `{}` has transform; plan preview omits it, Document snapshot preserves it",
                layer.id
            ));
        }
        elements.push(element);
    }

    let shot = json!({
        "id": "comp",
        "start_frame": 0,
        "end_frame": document.composition.duration.frames,
        "elements": elements,
        "document": serde_json::to_value(document)?
    });
    let plan = json!({
        "name": document.composition.name,
        "width": document.composition.canvas.width,
        "height": document.composition.canvas.height,
        "frames": document.composition.duration.frames,
        "fps": document.composition.duration.fps,
        "background": document.composition.canvas.background,
        "shots": [shot]
    });
    Ok((plan, warnings))
}

