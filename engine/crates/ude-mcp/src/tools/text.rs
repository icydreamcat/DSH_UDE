//! MCP tool family (moved from lib.rs).

use crate::EngineService;
use serde_json::{Value, json};
use ude_core::{LayerKind, LayerSpec, Result, TextAlign, TextRun, TextSpec, UdeError};
use crate::{CommandApplied, EngineCommand, LayerPlacement, Session, add_layer_command, add_layer_result, blend_arg, bounds_arg, numeric_arg, opacity_arg, optional_string, remap_line_runs, sample_polyline, string_arg, styled_text_spec, text_path_polyline, text_result};

pub(crate) fn tool_text_add(session: &mut EngineService, args: &Value) -> Result<Value> {
    let (x, y, w, h) = bounds_arg(args, "text_add")?;
    let text = string_arg(args, "text", "text_add")?;
    let size = numeric_arg(args, "size", "text_add")?;
    let color = string_arg(args, "color", "text_add")?;
    let font = args
        .get("font")
        .and_then(Value::as_str)
        .unwrap_or("sans-serif")
        .to_string();
    if !ude_service::has_font_family(&font) {
        return Err(UdeError::InvalidDocument(format!(
            "font \"{font}\" is not installed on this machine; query design://fonts"
        )));
    }
    let weight = args
        .get("weight")
        .and_then(Value::as_u64)
        .unwrap_or(400)
        .clamp(100, 900) as u16;
    let line_height = args
        .get("line_height")
        .and_then(Value::as_f64)
        .unwrap_or(1.2) as f32;
    let italic = args.get("italic").and_then(Value::as_bool).unwrap_or(false);
    let vertical = args
        .get("vertical")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let runs: Vec<TextRun> = args
        .get("runs")
        .map(|value| {
            serde_json::from_value(value.clone())
                .map_err(|error| UdeError::InvalidDocument(format!("invalid text runs: {error}")))
        })
        .transpose()?
        .unwrap_or_default();
    for run in &runs {
        if let Some(font) = &run.font {
            if !ude_service::has_font_family(font) {
                return Err(UdeError::InvalidDocument(format!(
                    "font \"{font}\" is not installed on this machine; query design://fonts"
                )));
            }
        }
    }
    let align = match args.get("align").and_then(Value::as_str).unwrap_or("left") {
        "left" => TextAlign::Left,
        "center" => TextAlign::Center,
        "right" => TextAlign::Right,
        other => {
            return Err(UdeError::InvalidDocument(format!(
                "unknown text align \"{other}\""
            )));
        }
    };

    let mut spec = LayerSpec::new(LayerKind::Text, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = optional_string(args, "name");
    spec.text = Some(TextSpec {
        text,
        size,
        font,
        weight,
        color,
        italic,
        vertical,
        align,
        line_height,
        runs,
    });
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;

    add_layer_result(session, spec)
}

pub(crate) fn tool_text_split(session: &mut EngineService, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "text_split")?;
    let mode = args.get("mode").and_then(Value::as_str).unwrap_or("chars");
    let group = args.get("group").and_then(Value::as_bool).unwrap_or(false);
    let id_prefix = optional_string(args, "id_prefix").unwrap_or_else(|| format!("{layer_id}-g"));
    let document = session.require_doc()?;
    let original = document
        .layers()
        .iter()
        .find(|layer| layer.id == layer_id)
        .cloned()
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
    if original.kind != LayerKind::Text {
        return Err(UdeError::InvalidDocument(
            "text_split needs a text layer".to_string(),
        ));
    }
    let text = original
        .text
        .as_ref()
        .ok_or_else(|| UdeError::InvalidDocument("text layer has no text content".to_string()))?;
    let advance = args
        .get("advance")
        .and_then(Value::as_f64)
        .map(|value| value as f32)
        .unwrap_or_else(|| {
            let cjk = text.text.chars().any(|ch| !ch.is_ascii());
            text.size * if cjk { 0.95 } else { 0.6 }
        });
    if !advance.is_finite() || advance <= 0.0 {
        return Err(UdeError::InvalidDocument(
            "advance must be positive".to_string(),
        ));
    }

    let mut children = Vec::new();
    let mut child_ids = Vec::new();
    let line_step = text.size * text.line_height;
    if mode == "lines" {
        let mut line_start = 0usize;
        for (index, line) in text.text.split('\n').enumerate() {
            let line_end = line_start + line.len();
            let mut spec = LayerSpec::new(
                LayerKind::Text,
                original.x,
                original.y + index as f32 * line_step,
                original.w,
                line_step,
            );
            spec.id = Some(format!("{id_prefix}{index}"));
            spec.name = Some(format!("{} line {index}", original.name));
            let mut child = styled_text_spec(text, None, line.to_string(), text.align);
            child.runs = remap_line_runs(text, line_start, line_end);
            spec.text = Some(child);
            line_start = line_end + 1;
            spec.opacity = original.opacity;
            spec.blend = original.blend;
            spec.timing = original.timing.clone();
            spec.effects = original.effects.clone();
            spec.mask = original.mask.clone();
            children.push(spec);
        }
    } else {
        let mut x = original.x;
        let mut y = original.y;
        let mut byte = 0usize;
        for (index, ch) in text.text.chars().enumerate() {
            let char_start = byte;
            byte += ch.len_utf8();
            if ch == '\n' {
                x = original.x;
                y += line_step;
                continue;
            }
            if !ch.is_whitespace() {
                let run = text
                    .runs
                    .iter()
                    .find(|run| run.start <= char_start && char_start < run.end);
                let mut spec = LayerSpec::new(LayerKind::Text, x, y, advance, line_step);
                spec.id = Some(format!("{id_prefix}{index}"));
                spec.name = Some(format!("{} glyph {index}", original.name));
                spec.text = Some(styled_text_spec(text, run, ch.to_string(), TextAlign::Left));
                spec.opacity = original.opacity;
                spec.blend = original.blend;
                spec.timing = original.timing.clone();
                if !group {
                    spec.effects = original.effects.clone();
                    spec.mask = original.mask.clone();
                }
                child_ids.push(format!("{id_prefix}{index}"));
                children.push(spec);
            }
            x += advance;
        }
    }
    if children.is_empty() {
        return Err(UdeError::InvalidDocument(
            "text_split produced no visible layers".to_string(),
        ));
    }
    let child_count = children.len();
    for child in children {
        add_layer_command(session, child)?;
    }
    let output_group = if group {
        let group_id = format!("{id_prefix}-group");
        let group = match ude_service::command::apply_command(session, EngineCommand::GroupLayers {
            layer_ids: child_ids.clone(),
            id: Some(group_id),
            name: Some(format!("{} group", original.name)),
        })? {
            CommandApplied::Grouped { group } => group,
            _ => unreachable!("text group command result"),
        };
        let index = session
            .require_doc()?
            .layers()
            .iter()
            .position(|layer| layer.id == layer_id);
        ude_service::command::apply_command(session, EngineCommand::DeleteLayer { layer_id })?;
        if let Some(index) = index {
            ude_service::command::apply_command(session, EngineCommand::ReorderLayer { layer_id: group.id.clone(), index })?;
        }
        Some(group)
    } else {
        ude_service::command::apply_command(session, EngineCommand::DeleteLayer { layer_id })?;
        None
    };
    Ok(text_result(json!({
        "ok": true,
        "group": output_group,
        "children": child_ids,
        "count": child_count,
        "layerCount": session.require_doc()?.layers().len()
    })))
}

pub(crate) fn tool_text_on_path(session: &mut EngineService, args: &Value) -> Result<Value> {
    let layer_id = string_arg(args, "layer_id", "text_on_path")?;
    let path_id = string_arg(args, "path_id", "text_on_path")?;
    let document = session.require_doc()?;
    let original = document
        .layers()
        .iter()
        .find(|layer| layer.id == layer_id)
        .cloned()
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown text layer \"{layer_id}\"")))?;
    let path_layer = document
        .layers()
        .iter()
        .find(|layer| layer.id == path_id)
        .cloned()
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown path layer \"{path_id}\"")))?;
    if original.kind != LayerKind::Text {
        return Err(UdeError::InvalidDocument(
            "text_on_path needs a text layer".to_string(),
        ));
    }
    if path_layer.kind != LayerKind::Path {
        return Err(UdeError::InvalidDocument(
            "text_on_path needs a path layer".to_string(),
        ));
    }
    let path_points = text_path_polyline(&path_layer);
    if path_points.len() < 2 {
        return Err(UdeError::InvalidDocument(
            "text_on_path needs a non-empty path".to_string(),
        ));
    }
    let text = original
        .text
        .as_ref()
        .ok_or_else(|| UdeError::InvalidDocument("text layer has no text content".to_string()))?;
    let chars: Vec<char> = text.text.chars().filter(|ch| *ch != '\n').collect();
    if chars.is_empty() {
        return Err(UdeError::InvalidDocument(
            "text_on_path needs text content".to_string(),
        ));
    }
    let visible_text: String = chars.iter().collect();
    let advances: Vec<f32> = if let Some(fixed) = args.get("advance").and_then(Value::as_f64) {
        vec![fixed as f32; chars.len()]
    } else {
        let mut measured =
            ude_service::measure_text_advances(&text.font, text.size, text.weight, &visible_text);
        measured.resize(chars.len(), text.size * 0.6);
        measured
    };
    let total_advance: f32 = advances.iter().copied().filter(|w| w.is_finite()).sum();
    if total_advance <= 0.0 {
        return Err(UdeError::InvalidDocument(
            "text_on_path measured zero width".to_string(),
        ));
    }
    let unit_advance = total_advance / chars.len() as f32;
    let offset = args.get("offset").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let align = args.get("align").and_then(Value::as_str).unwrap_or("start");
    let group = args.get("group").and_then(Value::as_bool).unwrap_or(true);
    let id_prefix =
        optional_string(args, "id_prefix").unwrap_or_else(|| format!("{layer_id}-on-path"));
    let split_args = json!({
        "layer_id": layer_id,
        "mode": "chars",
        "advance": unit_advance,
        "group": group,
        "id_prefix": id_prefix,
    });
    let split = tool_text_split(session, &split_args)?;
    let split_text = split["content"][0]["text"]
        .as_str()
        .ok_or_else(|| UdeError::InvalidDocument("text_split returned no text".to_string()))?;
    let split: Value = serde_json::from_str(split_text)?;
    let children: Vec<String> = split["children"]
        .as_array()
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    let path_length: f32 = path_points
        .windows(2)
        .map(|pair| ((pair[1].0 - pair[0].0).powi(2) + (pair[1].1 - pair[0].1).powi(2)).sqrt())
        .sum();
    let visible_indices: Vec<usize> = chars
        .iter()
        .enumerate()
        .filter(|(_, ch)| !ch.is_whitespace())
        .map(|(index, _)| index)
        .collect();
    let text_length = total_advance;
    let mut start = match align {
        "center" => (path_length - text_length) * 0.5,
        "end" => path_length - text_length,
        _ => 0.0,
    };
    start += offset * path_length;
    let line_height = text.size * text.line_height;
    let mut placements = Vec::new();
    for (index, child_id) in children.iter().enumerate() {
        let char_index = visible_indices.get(index).copied().unwrap_or(index);
        let width = advances.get(char_index).copied().unwrap_or(unit_advance);
        let before: f32 = advances.iter().take(char_index).copied().sum();
        let distance = start + before + width * 0.5;
        if let Some(((px, py), angle)) = sample_polyline(&path_points, distance) {
            placements.push(LayerPlacement {
                layer_id: child_id.clone(),
                x: px - width * 0.5,
                y: py - line_height * 0.5,
                w: width,
                h: line_height,
                rotation: angle,
                anchor_x: 0.5,
                anchor_y: 0.5,
            });
        }
    }
    match ude_service::command::apply_command(session, EngineCommand::PlaceLayers { placements })? {
        CommandApplied::LayersPlaced { .. } => {}
        _ => unreachable!("place layers command result"),
    }
    let document = session.require_doc()?;
    let group = document
        .layers()
        .iter()
        .find(|layer| layer.id == format!("{id_prefix}-group"))
        .cloned();
    Ok(text_result(json!({
        "ok": true,
        "group": group,
        "children": children,
        "count": children.len(),
        "pathLength": path_length,
        "layerCount": document.layers().len()
    })))
}

pub(crate) fn tool_text_reflow(session: &mut EngineService, args: &Value) -> Result<Value> {
    let group_id = string_arg(args, "group_id", "text_reflow")?;
    let advance = numeric_arg(args, "advance", "text_reflow")?;
    match ude_service::command::apply_command(session, EngineCommand::ReflowText { group_id: group_id.clone(), advance })? {
        CommandApplied::TextReflowed { count, layer_count } => Ok(text_result(json!({
            "ok": true,
            "group": group_id,
            "count": count,
            "layerCount": layer_count
        }))),
        _ => unreachable!("reflow command result"),
    }
}
