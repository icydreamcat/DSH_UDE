//! MCP tool family (moved from lib.rs).

use crate::*;

pub(crate) fn tool_layer_add(session: &mut Session, args: &Value) -> Result<Value> {
    add_shape_layer(session, args, LayerKind::Rect, "layer_add")
}

pub(crate) fn tool_ellipse_add(session: &mut Session, args: &Value) -> Result<Value> {
    add_shape_layer(session, args, LayerKind::Ellipse, "ellipse_add")
}

pub(crate) fn tool_particle_add(session: &mut Session, args: &Value) -> Result<Value> {
    let (x, y, w, h) = bounds_arg(args, "particle_add")?;
    let count = args.get("count").and_then(Value::as_u64).unwrap_or(1000) as u32;
    let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(7);
    let colors = args
        .get("colors")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_else(|| vec!["#FFFFFF".to_string()]);
    let particle = ParticleSpec {
        count,
        seed,
        colors,
        size_min: args.get("size_min").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        size_max: args.get("size_max").and_then(Value::as_f64).unwrap_or(4.0) as f32,
        speed_x: args.get("speed_x").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        speed_y: args.get("speed_y").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        speed_jitter: args
            .get("speed_jitter")
            .and_then(Value::as_f64)
            .unwrap_or(0.25) as f32,
        alpha_min: args
            .get("alpha_min")
            .and_then(Value::as_f64)
            .unwrap_or(0.25) as f32,
        alpha_max: args.get("alpha_max").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        wrap: args.get("wrap").and_then(Value::as_bool).unwrap_or(true),
    };
    let mut spec = LayerSpec::new(LayerKind::Particle, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = optional_string(args, "name");
    spec.particle = Some(particle);
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    add_layer_result(session, spec)
}

pub(crate) fn tool_path_add(session: &mut Session, args: &Value) -> Result<Value> {
    let (x, y, w, h) = bounds_arg(args, "path_add")?;
    let stroke = args
        .get("stroke")
        .and_then(Value::as_str)
        .unwrap_or("#00000000")
        .to_string();
    let fill = optional_string(args, "fill");
    let points = args
        .get("points")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_array)
                .filter_map(|pair| {
                    let px = pair.first()?.as_f64()? as f32;
                    let py = pair.get(1)?.as_f64()? as f32;
                    Some([px, py])
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let holes = args
        .get("holes")
        .and_then(Value::as_array)
        .map(|contours| {
            contours
                .iter()
                .filter_map(Value::as_array)
                .map(|points| {
                    points
                        .iter()
                        .filter_map(Value::as_array)
                        .filter_map(|pair| {
                            Some([
                                pair.first()?.as_f64()? as f32,
                                pair.get(1)?.as_f64()? as f32,
                            ])
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let curves = args
        .get("curves")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_array)
                .filter_map(|items| {
                    let mut curve = [0.0f32; 6];
                    if items.len() != 6 {
                        return None;
                    }
                    for (index, item) in items.iter().enumerate() {
                        curve[index] = item.as_f64()? as f32;
                    }
                    Some(curve)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let width_profile = args
        .get("width_profile")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_f64)
                .map(|value| value as f32)
                .collect()
        })
        .unwrap_or_default();
    let dash = args
        .get("dash")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_f64)
                .map(|value| value as f32)
                .collect()
        })
        .unwrap_or_default();
    let path = PathSpec {
        points,
        subpaths: Vec::new(),
        fill,
        holes,
        fill_rule: args
            .get("fill_rule")
            .and_then(Value::as_str)
            .unwrap_or("evenodd")
            .to_string(),
        stroke,
        width: args.get("width").and_then(Value::as_f64).unwrap_or(2.0) as f32,
        closed: args.get("closed").and_then(Value::as_bool).unwrap_or(false),
        progress: args.get("progress").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        curves,
        width_profile,
        dash,
    };
    let mut spec = LayerSpec::new(LayerKind::Path, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = optional_string(args, "name");
    spec.path = Some(path);
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    add_layer_result(session, spec)
}

pub(crate) fn tool_image_add(session: &mut Session, args: &Value) -> Result<Value> {
    let (x, y, w, h) = bounds_arg(args, "image_add")?;
    let src = string_arg(args, "src", "image_add")?;
    let fit = match args.get("fit") {
        None => ImageFit::Cover,
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|_| UdeError::InvalidDocument("unknown image fit".to_string()))?,
    };
    let mut spec = LayerSpec::new(LayerKind::Image, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = optional_string(args, "name");
    spec.image = Some(ImageSpec { src, fit });
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;

    add_layer_result(session, spec)
}

pub(crate) fn tool_video_add(session: &mut Session, args: &Value) -> Result<Value> {
    let (x, y, w, h) = bounds_arg(args, "video_add")?;
    let src = string_arg(args, "src", "video_add")?;
    let fit = match args.get("fit") {
        None => ImageFit::Cover,
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|_| UdeError::InvalidDocument("unknown video fit".to_string()))?,
    };
    let start_frame = args.get("start_frame").and_then(Value::as_u64).unwrap_or(0) as u32;
    let fps = optional_string(args, "fps");
    let mut spec = LayerSpec::new(LayerKind::Video, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = optional_string(args, "name");
    spec.video = Some(VideoSpec {
        src,
        fit,
        start_frame,
        fps,
    });
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;
    add_layer_result(session, spec)
}

pub(crate) fn tool_mask_set(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "mask_set")?;
    let mask = match args.get("mask") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            serde_json::from_value(value.clone())
                .map_err(|error| UdeError::InvalidDocument(format!("invalid mask: {error}")))?,
        ),
    };
    let frame = args
        .get("frame")
        .and_then(Value::as_u64)
        .map(|value| value as u32);
    match session.apply_command(EngineCommand::SetMask { layer_id, mask, frame })? {
        CommandApplied::MaskUpdated { layer } => Ok(text_result(json!({ "ok": true, "layer": layer }))),
        _ => unreachable!("mask command result"),
    }
}

pub(crate) fn tool_transform_set(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "transform_set")?;
    let transform = Transform {
        scale_x: args.get("scale_x").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        scale_y: args.get("scale_y").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        rotation: args.get("rotation").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        skew_x: args.get("skew_x").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        skew_y: args.get("skew_y").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        perspective_x: args
            .get("perspective_x")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32,
        perspective_y: args
            .get("perspective_y")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32,
        anchor_x: args.get("anchor_x").and_then(Value::as_f64).unwrap_or(0.5) as f32,
        anchor_y: args.get("anchor_y").and_then(Value::as_f64).unwrap_or(0.5) as f32,
    };
    match session.apply_command(EngineCommand::SetTransform { layer_id, transform })? {
        CommandApplied::Transformed { layer } => Ok(text_result(json!({ "ok": true, "layer": layer }))),
        _ => unreachable!("transform command result"),
    }
}

pub(crate) fn tool_layer_update(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "layer_update")?;
    let document = session.require_doc_mut()?;
    let index = document
        .layers()
        .iter()
        .position(|layer| layer.id == layer_id)
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
    let old = document.layers()[index].clone();
    let mut next = old.clone();

    if let Some(font) = args.get("font").and_then(Value::as_str) {
        if !ude_gpu::has_font_family(font) {
            return Err(UdeError::InvalidDocument(format!(
                "font \"{font}\" is not installed on this machine; query design://fonts"
            )));
        }
    }
    if let Some(name) = args.get("name").and_then(Value::as_str) {
        if name.trim().is_empty() {
            return Err(UdeError::InvalidDocument("layer name is empty".to_string()));
        }
        next.name = name.to_string();
    }
    if let Some(visible) = args.get("visible").and_then(Value::as_bool) {
        next.visible = visible;
    }
    if let Some(opacity) = args.get("opacity").and_then(Value::as_f64) {
        next.opacity = opacity as f32;
    }
    if let Some(blend) = args.get("blend") {
        next.blend = serde_json::from_value(blend.clone())
            .map_err(|_| UdeError::InvalidDocument("unknown blend mode".to_string()))?;
    }
    for key in ["x", "y", "w", "h"] {
        if let Some(value) = args.get(key).and_then(Value::as_f64) {
            match key {
                "x" => next.x = value as f32,
                "y" => next.y = value as f32,
                "w" => next.w = value as f32,
                "h" => next.h = value as f32,
                _ => unreachable!(),
            }
        }
    }
    if let Some(radius) = args.get("corner_radius").and_then(Value::as_f64) {
        next.corner_radius = radius as f32;
    }
    if let Some(fill) = args.get("fill").and_then(Value::as_str) {
        next.fill = Some(fill.to_string());
    }
    if let Some(transform) = args.get("transform") {
        next.transform = serde_json::from_value(transform.clone())
            .map_err(|error| UdeError::InvalidDocument(format!("invalid transform: {error}")))?;
    }
    if let Some(mask) = args.get("mask") {
        next.mask = if mask.is_null() {
            None
        } else {
            Some(
                serde_json::from_value(mask.clone())
                    .map_err(|error| UdeError::InvalidDocument(format!("invalid mask: {error}")))?,
            )
        };
    }

    if let Some(particle) = args.get("particle") {
        let spec = next.particle.as_mut().ok_or_else(|| {
            UdeError::InvalidDocument("particle fields require a particle layer".to_string())
        })?;
        let mut value = serde_json::to_value(&*spec)?;
        merge_object(&mut value, particle)?;
        *spec = serde_json::from_value(value)
            .map_err(|error| UdeError::InvalidDocument(format!("invalid particle: {error}")))?;
    }
    if let Some(path) = args.get("path") {
        let spec = next.path.as_mut().ok_or_else(|| {
            UdeError::InvalidDocument("path fields require a path layer".to_string())
        })?;
        let mut value = serde_json::to_value(&*spec)?;
        merge_object(&mut value, path)?;
        *spec = serde_json::from_value(value)
            .map_err(|error| UdeError::InvalidDocument(format!("invalid path: {error}")))?;
    }
    if let Some(progress) = args.get("path_progress").and_then(Value::as_f64) {
        let spec = next.path.as_mut().ok_or_else(|| {
            UdeError::InvalidDocument("path_progress requires a path layer".to_string())
        })?;
        spec.progress = progress as f32;
    }

    let text_keys = [
        "text",
        "size",
        "font",
        "weight",
        "color",
        "italic",
        "vertical",
        "align",
        "line_height",
        "runs",
    ];
    if text_keys.iter().any(|key| args.get(*key).is_some()) {
        let spec = next.text.as_mut().ok_or_else(|| {
            UdeError::InvalidDocument("text fields require a text layer".to_string())
        })?;
        let mut value = serde_json::to_value(&*spec)?;
        let mut patch = serde_json::Map::new();
        for key in text_keys {
            if let Some(item) = args.get(key) {
                patch.insert(key.to_string(), item.clone());
            }
        }
        merge_object(&mut value, &Value::Object(patch))?;
        *spec = serde_json::from_value(value)
            .map_err(|error| UdeError::InvalidDocument(format!("invalid text: {error}")))?;
    }

    if args.get("src").is_some()
        || args.get("fit").is_some()
        || args.get("video_start_frame").is_some()
        || args.get("video_fps").is_some()
    {
        if let Some(spec) = next.image.as_mut() {
            let mut value = serde_json::to_value(&*spec)?;
            let mut patch = serde_json::Map::new();
            for key in ["src", "fit"] {
                if let Some(item) = args.get(key) {
                    patch.insert(key.to_string(), item.clone());
                }
            }
            merge_object(&mut value, &Value::Object(patch))?;
            *spec = serde_json::from_value(value)
                .map_err(|error| UdeError::InvalidDocument(format!("invalid image: {error}")))?;
        } else if let Some(spec) = next.video.as_mut() {
            let mut value = serde_json::to_value(&*spec)?;
            let mut patch = serde_json::Map::new();
            for key in ["src", "fit"] {
                if let Some(item) = args.get(key) {
                    patch.insert(key.to_string(), item.clone());
                }
            }
            if let Some(item) = args.get("video_start_frame") {
                patch.insert("start_frame".to_string(), item.clone());
            }
            if let Some(item) = args.get("video_fps") {
                patch.insert("fps".to_string(), item.clone());
            }
            merge_object(&mut value, &Value::Object(patch))?;
            *spec = serde_json::from_value(value)
                .map_err(|error| UdeError::InvalidDocument(format!("invalid video: {error}")))?;
        } else {
            return Err(UdeError::InvalidDocument(
                "src/fit require an image or video layer".to_string(),
            ));
        }
    }

    document.layers_mut()[index] = next;
    if let Err(error) = document.validate() {
        document.layers_mut()[index] = old;
        return Err(error);
    }
    let layer = document.layers()[index].clone();
    Ok(text_result(json!({ "ok": true, "layer": layer })))
}

pub(crate) fn tool_layer_delete(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "layer_delete")?;
    match session.apply_command(EngineCommand::DeleteLayer { layer_id })? {
        CommandApplied::Deleted { layer_id, layer_count } => Ok(text_result(json!({
            "ok": true,
            "deleted": layer_id,
            "layerCount": layer_count
        }))),
        _ => unreachable!("delete command result"),
    }
}

pub(crate) fn tool_layer_reorder(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "layer_reorder")?;
    let index =
        args.get("index").and_then(Value::as_u64).ok_or_else(|| {
            UdeError::InvalidDocument("layer_reorder needs integer index".to_string())
        })? as usize;
    match session.apply_command(EngineCommand::ReorderLayer { layer_id, index })? {
        CommandApplied::Reordered { layer_ids } => Ok(text_result(json!({
            "ok": true,
            "layerIds": layer_ids
        }))),
        _ => unreachable!("reorder command result"),
    }
}

pub(crate) fn tool_layer_duplicate(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "layer_duplicate")?;
    let new_id = optional_string(args, "new_id");
    match session.apply_command(EngineCommand::DuplicateLayer { layer_id, new_id })? {
        CommandApplied::Duplicated { layer } => Ok(text_result(json!({ "ok": true, "layer": layer }))),
        _ => unreachable!("duplicate command result"),
    }
}

pub(crate) fn tool_group_add(session: &mut Session, args: &Value) -> Result<Value> {
    let ids: Vec<String> = args
        .get("layer_ids")
        .and_then(Value::as_array)
        .ok_or_else(|| UdeError::InvalidDocument("group_add needs layer_ids".to_string()))?
        .iter()
        .filter_map(Value::as_str)
        .map(ToString::to_string)
        .collect();
    let id = optional_string(args, "id");
    let name = optional_string(args, "name");
    match session.apply_command(EngineCommand::GroupLayers { layer_ids: ids, id, name })? {
        CommandApplied::Grouped { group } => Ok(text_result(json!({ "ok": true, "group": group }))),
        _ => unreachable!("group command result"),
    }
}

pub(crate) fn tool_group_ungroup(session: &mut Session, args: &Value) -> Result<Value> {
    let group_id = string_arg(args, "group_id", "group_ungroup")?;
    match session.apply_command(EngineCommand::Ungroup { group_id })? {
        CommandApplied::Ungrouped { moved, layer_ids } => Ok(text_result(json!({
            "ok": true,
            "moved": moved,
            "layerIds": layer_ids
        }))),
        _ => unreachable!("ungroup command result"),
    }
}

pub(crate) fn tool_precomp_add(session: &mut Session, args: &Value) -> Result<Value> {
    let group_id = string_arg(args, "group_id", "precomp_add")?;
    match session.apply_command(EngineCommand::PrecompFromGroup { group_id })? {
        CommandApplied::Precomp { layer, precomp_count } => Ok(text_result(json!({
            "ok": true,
            "layer": layer,
            "precompId": layer.precomp_id,
            "precompCount": precomp_count
        }))),
        _ => unreachable!("precomp command result"),
    }
}

pub(crate) fn tool_precomp_list(session: &Session) -> Result<Value> {
    let document = session.require_doc()?;
    let precomps: Vec<Value> = document
        .precomps
        .iter()
        .map(|(id, composition)| {
            json!({
                "id": id,
                "name": composition.name,
                "canvas": composition.canvas,
                "duration": composition.duration,
                "layerCount": composition.layers.len()
            })
        })
        .collect();
    Ok(text_result(json!({ "ok": true, "precomps": precomps })))
}

pub(crate) fn tool_precomp_ungroup(session: &mut Session, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "precomp_ungroup")?;
    match session.apply_command(EngineCommand::GroupFromPrecomp { layer_id: layer_id.clone() })? {
        CommandApplied::PrecompUngrouped { moved } => Ok(text_result(json!({
            "ok": true,
            "groupLayerId": layer_id,
            "moved": moved
        }))),
        _ => unreachable!("precomp ungroup command result"),
    }
}
