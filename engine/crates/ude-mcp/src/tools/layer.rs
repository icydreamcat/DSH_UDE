//! MCP tool family (moved from lib.rs).

use crate::EngineService;
use serde_json::{Value, json};
use ude_core::{ImageFit, ImageSpec, LayerKind, LayerSpec, ParticleSpec, PathSpec, Result, Transform, UdeError, VideoSpec};
use crate::{CommandApplied, EngineCommand, add_layer_result, add_shape_layer, blend_arg, bounds_arg, opacity_arg, optional_string, string_arg, text_result};

pub(crate) fn tool_layer_add(session: &mut EngineService, args: &Value) -> Result<Value> {
    add_shape_layer(session, args, LayerKind::Rect, "layer_add")
}

pub(crate) fn tool_ellipse_add(session: &mut EngineService, args: &Value) -> Result<Value> {
    add_shape_layer(session, args, LayerKind::Ellipse, "ellipse_add")
}

pub(crate) fn tool_particle_add(session: &mut EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_path_add(session: &mut EngineService, args: &Value) -> Result<Value> {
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
    spec.fill_opacity = args.get("fill_opacity").and_then(Value::as_f64)
        .map(|value| value as f32).unwrap_or(1.0);
    if !spec.fill_opacity.is_finite() || !(0.0..=1.0).contains(&spec.fill_opacity) {
        return Err(UdeError::InvalidDocument("fill_opacity must be in [0, 1]".to_string()));
    }
    spec.blend = blend_arg(args)?;
    add_layer_result(session, spec)
}

pub(crate) fn tool_image_add(session: &mut EngineService, args: &Value) -> Result<Value> {
    let (x, y, w, h) = bounds_arg(args, "image_add")?;
    let src = string_arg(args, "src", "image_add")?;
    let resolved = session.resolve_workspace_path(Some(&src), &src)?;
    if !resolved.is_file() {
        return Err(UdeError::InvalidDocument(format!(
            "image_add source file does not exist: {src}"
        )));
    }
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

pub(crate) fn tool_video_add(session: &mut EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_mask_set(session: &mut EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_transform_set(session: &mut EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_layer_update(session: &mut EngineService, args: &Value) -> Result<Value> {
    let update: ude_service::LayerUpdate = serde_json::from_value(args.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid layer_update: {error}")))?;
    match session.apply_command(EngineCommand::UpdateLayer { update })? {
        CommandApplied::LayerUpdated { layer } => Ok(text_result(json!({ "ok": true, "layer": layer }))),
        _ => unreachable!("update layer command result"),
    }
}

pub(crate) fn tool_layer_delete(session: &mut EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_layer_reorder(session: &mut EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_layer_duplicate(session: &mut EngineService, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "layer_duplicate")?;
    let new_id = optional_string(args, "new_id");
    match session.apply_command(EngineCommand::DuplicateLayer { layer_id, new_id })? {
        CommandApplied::Duplicated { layer } => Ok(text_result(json!({ "ok": true, "layer": layer }))),
        _ => unreachable!("duplicate command result"),
    }
}

pub(crate) fn tool_group_add(session: &mut EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_group_ungroup(session: &mut EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_precomp_add(session: &mut EngineService, args: &Value) -> Result<Value> {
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

pub(crate) fn tool_precomp_list(session: &EngineService) -> Result<Value> {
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

pub(crate) fn tool_precomp_ungroup(session: &mut EngineService, args: &Value) -> Result<Value> {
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
