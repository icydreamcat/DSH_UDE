//! Geometry, text layout and image metric helpers.

use serde_json::{Value, json};

use ude_core::{Layer, LayerKind, LayerSpec, PathSpec, Result, TextAlign, TextRun, TextSpec, UdeError};
use ude_scene3d::MaterialSpec;

use crate::{EngineService, add_layer_result, blend_arg, bounds_arg, opacity_arg, optional_string, string_arg};

pub(crate) fn add_shape_layer(
    session: &mut EngineService,
    args: &Value,
    kind: LayerKind,
    tool_name: &str,
) -> Result<Value> {
    let (x, y, w, h) = bounds_arg(args, tool_name)?;
    let fill = string_arg(args, "fill", tool_name)?;
    let material = args
        .get("material")
        .map(|value| serde_json::from_value::<MaterialSpec>(value.clone()))
        .transpose()
        .map_err(|error| UdeError::InvalidDocument(format!("invalid material: {error}")))?;
    let mut spec = LayerSpec::new(kind, x, y, w, h);
    spec.id = optional_string(args, "id");
    spec.name = optional_string(args, "name");
    spec.fill = Some(fill);
    spec.material = material;
    spec.corner_radius = if kind == LayerKind::Rect {
        args.get("corner_radius")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32
    } else {
        0.0
    };
    spec.opacity = opacity_arg(args)?;
    spec.blend = blend_arg(args)?;

    add_layer_result(session, spec)
}

pub(crate) fn styled_text_spec(
    base: &TextSpec,
    run: Option<&TextRun>,
    content: String,
    align: TextAlign,
) -> TextSpec {
    TextSpec {
        text: content,
        size: run.and_then(|r| r.size).unwrap_or(base.size),
        font: run
            .and_then(|r| r.font.clone())
            .unwrap_or_else(|| base.font.clone()),
        weight: run.and_then(|r| r.weight).unwrap_or(base.weight),
        color: run
            .and_then(|r| r.color.clone())
            .unwrap_or_else(|| base.color.clone()),
        italic: run.and_then(|r| r.italic).unwrap_or(base.italic),
        vertical: base.vertical,
        align,
        line_height: base.line_height,
        runs: Vec::new(),
    }
}

pub(crate) fn remap_line_runs(base: &TextSpec, line_start: usize, line_end: usize) -> Vec<TextRun> {
    base.runs
        .iter()
        .filter_map(|run| {
            let start = run.start.max(line_start);
            let end = run.end.min(line_end);
            (start < end).then(|| TextRun {
                start: start - line_start,
                end: end - line_start,
                font: run.font.clone(),
                size: run.size,
                weight: run.weight,
                color: run.color.clone(),
                italic: run.italic,
            })
        })
        .collect()
}

pub(crate) fn layer_mut_by_id<'a>(layers: &'a mut [Layer], id: &str) -> Option<&'a mut Layer> {
    for layer in layers {
        if layer.id == id {
            return Some(layer);
        }
        if let Some(found) = layer_mut_by_id(&mut layer.children, id) {
            return Some(found);
        }
    }
    None
}

pub(crate) fn text_path_polyline(layer: &Layer) -> Vec<(f32, f32)> {
    let Some(path) = &layer.path else {
        return Vec::new();
    };
    let to_doc = |p: [f32; 2]| (layer.x + p[0] * layer.w, layer.y + p[1] * layer.h);
    let mut points: Vec<(f32, f32)> = Vec::new();
    if path.curves.is_empty() {
        points.extend(path.points.iter().map(|p| to_doc(*p)));
    } else if let Some(start) = path.points.first() {
        let mut current = to_doc(*start);
        points.push(current);
        for curve in &path.curves {
            let c1 = to_doc([curve[0], curve[1]]);
            let c2 = to_doc([curve[2], curve[3]]);
            let end = to_doc([curve[4], curve[5]]);
            for step in 1..=24 {
                let t = step as f32 / 24.0;
                let inv = 1.0 - t;
                points.push((
                    inv * inv * inv * current.0
                        + 3.0 * inv * inv * t * c1.0
                        + 3.0 * inv * t * t * c2.0
                        + t * t * t * end.0,
                    inv * inv * inv * current.1
                        + 3.0 * inv * inv * t * c1.1
                        + 3.0 * inv * t * t * c2.1
                        + t * t * t * end.1,
                ));
            }
            current = end;
        }
    }
    if path.closed && points.len() > 2 {
        points.push(points[0]);
    }
    points
}

pub(crate) fn sample_polyline(points: &[(f32, f32)], distance: f32) -> Option<((f32, f32), f32)> {
    if points.len() < 2 {
        return None;
    }
    let mut remaining = distance.max(0.0);
    for pair in points.windows(2) {
        let dx = pair[1].0 - pair[0].0;
        let dy = pair[1].1 - pair[0].1;
        let length = (dx * dx + dy * dy).sqrt();
        if length <= 0.0001 {
            continue;
        }
        if remaining <= length {
            let t = remaining / length;
            return Some((
                (pair[0].0 + dx * t, pair[0].1 + dy * t),
                dy.atan2(dx).to_degrees(),
            ));
        }
        remaining -= length;
    }
    points.last().map(|point| {
        let previous = points[points.len() - 2];
        (
            *point,
            (point.1 - previous.1)
                .atan2(point.0 - previous.0)
                .to_degrees(),
        )
    })
}

pub(crate) fn image_metrics(a: &[u8], b: &[u8]) -> Value {
    let length = a.len().min(b.len());
    if length == 0 {
        return json!({ "identical": false, "mae": null, "psnr": null });
    }
    let mut sum = 0.0f64;
    let mut squared = 0.0f64;
    let mut count = 0u64;
    for index in 0..length {
        if index % 4 == 3 {
            continue;
        }
        let delta = a[index] as f64 - b[index] as f64;
        sum += delta.abs();
        squared += delta * delta;
        count += 1;
    }
    let mae = sum / count.max(1) as f64;
    let mse = squared / count.max(1) as f64;
    let psnr = if mse <= 1e-9 {
        99.0
    } else {
        10.0 * (255.0f64 * 255.0 / mse).log10()
    };
    json!({
        "identical": mae == 0.0,
        "mae": mae,
        "rmse": mse.sqrt(),
        "psnr": psnr
    })
}

