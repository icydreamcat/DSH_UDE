//! Document evaluation, validation, and property helpers.

use super::*;

pub(crate) fn parse_effect_property(property: &str) -> Option<(&str, &str)> {
    let rest = property.strip_prefix("effects.")?;
    let (id, field) = rest.rsplit_once('.')?;
    if id.is_empty() || field.is_empty() {
        None
    } else {
        Some((id, field))
    }
}

pub(crate) fn apply_effect_value(layer: &mut Layer, property: &str, value: f32) -> Result<()> {
    let Some((id, field)) = parse_effect_property(property) else {
        return Ok(());
    };
    let entry = layer
        .effects
        .iter_mut()
        .find(|entry| entry.id() == Some(id))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown effect id \"{id}\"")))?;
    let mut json = serde_json::to_value(entry.effect())?;
    let slot = json
        .get_mut(field)
        .ok_or_else(|| UdeError::InvalidDocument(format!("effect has no field \"{field}\"")))?;
    if !slot.is_number() {
        return Err(UdeError::InvalidDocument(format!(
            "effect field \"{field}\" is not numeric"
        )));
    }
    *slot = serde_json::json!(value);
    let next: LayerEffect = serde_json::from_value(json)
        .map_err(|error| UdeError::InvalidDocument(format!("invalid effect: {error}")))?;
    next.validate()?;
    entry.set_effect(next);
    Ok(())
}

pub(crate) fn parse_filter_property(property: &str) -> Option<(&str, &str)> {
    let rest = property.strip_prefix("filters.")?;
    let (id, field) = rest.rsplit_once('.')?;
    if id.is_empty() || field.is_empty() {
        None
    } else {
        Some((id, field))
    }
}

pub(crate) fn apply_filter_value(filters: &mut [FilterEntry], property: &str, value: f32) -> Result<()> {
    let Some((id, field)) = parse_filter_property(property) else {
        return Ok(());
    };
    let entry = filters
        .iter_mut()
        .find(|entry| entry.id() == Some(id))
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown filter id \"{id}\"")))?;
    let mut json = serde_json::to_value(entry.filter())?;
    let slot = json
        .get_mut(field)
        .ok_or_else(|| UdeError::InvalidDocument(format!("filter has no field \"{field}\"")))?;
    if !slot.is_number() {
        return Err(UdeError::InvalidDocument(format!(
            "filter field \"{field}\" is not numeric"
        )));
    }
    *slot = serde_json::json!(value);
    let next: crate::filter::CanvasFilter = serde_json::from_value(json)
        .map_err(|error| UdeError::InvalidDocument(format!("invalid filter: {error}")))?;
    next.validate()?;
    entry.set_filter(next);
    Ok(())
}

pub(crate) fn validate_property(property: &str) -> Result<()> {
    const ALLOWED: [&str; 9] = [
        "x",
        "y",
        "w",
        "h",
        "opacity",
        "rotation",
        "scale_x",
        "scale_y",
        "path_progress",
    ];
    if ALLOWED.contains(&property)
        || parse_effect_property(property).is_some()
        || parse_filter_property(property).is_some()
    {
        Ok(())
    } else {
        Err(UdeError::InvalidDocument(format!(
            "unsupported keyframe property \"{property}\""
        )))
    }
}

pub(crate) fn collect_layers<'a>(layers: &'a [Layer], out: &mut Vec<&'a Layer>) {
    for layer in layers {
        out.push(layer);
        if !layer.children.is_empty() {
            collect_layers(&layer.children, out);
        }
    }
}

pub(crate) fn collect_renderable<'a>(layers: &'a [Layer], out: &mut Vec<&'a Layer>) {
    for layer in layers {
        if layer.visible {
            out.push(layer);
        }
    }
}

pub(crate) fn evaluate_layer_list(layers: &mut [Layer], frame: u32, duration: u32) -> Result<()> {
    for layer in layers {
        if !layer.timing.active_at(frame, duration) {
            layer.visible = false;
            continue;
        }
        layer.evaluated_frame = frame.saturating_sub(layer.timing.start_frame);
        let values: Vec<(String, f32)> = layer
            .keyframes
            .iter()
            .filter_map(|(property, track)| {
                if track.is_empty() {
                    None
                } else {
                    Some((property.clone(), sample_track(track, frame)))
                }
            })
            .collect();
        for (property, value) in values {
            match property.as_str() {
                "x" => layer.x = value,
                "y" => layer.y = value,
                "w" => layer.w = value,
                "h" => layer.h = value,
                "opacity" => layer.opacity = value.clamp(0.0, 1.0),
                "rotation" => layer.transform.rotation = value,
                "scale_x" => layer.transform.scale_x = value,
                "scale_y" => layer.transform.scale_y = value,
                "path_progress" => {
                    if let Some(path) = layer.path.as_mut() {
                        path.progress = value.clamp(0.0, 1.0);
                    }
                }
                path if path.starts_with("effects.") => {
                    apply_effect_value(layer, path, value).map_err(|error| {
                        UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
                    })?;
                }
                _ => {}
            }
        }
        if !layer.mask_keys.is_empty() {
            layer.mask = Some(sample_mask(&layer.mask_keys, frame));
        }
        evaluate_layer_list(&mut layer.children, frame, duration)?;
    }
    Ok(())
}

pub(crate) fn sample_mask(keys: &[MaskKeyframe], frame: u32) -> MaskSpec {
    let previous = keys.iter().rev().find(|key| key.frame <= frame);
    let next = keys.iter().find(|key| key.frame > frame);
    let Some(previous) = previous else {
        return keys.first().expect("mask keys not empty").mask.clone();
    };
    let Some(next) = next else {
        return previous.mask.clone();
    };
    let span = (next.frame - previous.frame) as f32;
    let t = if span > 0.0 {
        (frame - previous.frame) as f32 / span
    } else {
        0.0
    };
    interpolate_mask(&previous.mask, &next.mask, t)
}

pub(crate) fn interpolate_mask(a: &MaskSpec, b: &MaskSpec, t: f32) -> MaskSpec {
    match (a, b) {
        (
            MaskSpec::Path {
                points: pa,
                feather: fa,
                invert: ia,
                opacity: oa,
            },
            MaskSpec::Path {
                points: pb,
                feather: fb,
                invert: ib,
                opacity: ob,
            },
        ) if pa.len() == pb.len() => MaskSpec::Path {
            points: pa
                .iter()
                .zip(pb)
                .map(|(x, y)| [x[0] + (y[0] - x[0]) * t, x[1] + (y[1] - x[1]) * t])
                .collect(),
            feather: fa + (fb - fa) * t,
            invert: if t < 0.5 { *ia } else { *ib },
            opacity: oa + (ob - oa) * t,
        },
        (
            MaskSpec::Rect {
                x: ax,
                y: ay,
                w: aw,
                h: ah,
                corner_radius: ar,
                feather: af,
                invert: ai,
                opacity: ao,
            },
            MaskSpec::Rect {
                x: bx,
                y: by,
                w: bw,
                h: bh,
                corner_radius: br,
                feather: bf,
                invert: bi,
                opacity: bo,
            },
        ) => MaskSpec::Rect {
            x: ax + (bx - ax) * t,
            y: ay + (by - ay) * t,
            w: aw + (bw - aw) * t,
            h: ah + (bh - ah) * t,
            corner_radius: ar + (br - ar) * t,
            feather: af + (bf - af) * t,
            invert: if t < 0.5 { *ai } else { *bi },
            opacity: ao + (bo - ao) * t,
        },
        (
            MaskSpec::Ellipse {
                x: ax,
                y: ay,
                w: aw,
                h: ah,
                feather: af,
                invert: ai,
                opacity: ao,
            },
            MaskSpec::Ellipse {
                x: bx,
                y: by,
                w: bw,
                h: bh,
                feather: bf,
                invert: bi,
                opacity: bo,
            },
        ) => MaskSpec::Ellipse {
            x: ax + (bx - ax) * t,
            y: ay + (by - ay) * t,
            w: aw + (bw - aw) * t,
            h: ah + (bh - ah) * t,
            feather: af + (bf - af) * t,
            invert: if t < 0.5 { *ai } else { *bi },
            opacity: ao + (bo - ao) * t,
        },
        _ => a.clone(),
    }
}

pub(crate) fn parse_fps(fps: &str) -> Result<(u32, u32)> {
    let (numerator, denominator) = fps
        .split_once('/')
        .ok_or_else(|| UdeError::InvalidDocument("fps must look like \"30/1\"".to_string()))?;
    let numerator = numerator
        .parse::<u32>()
        .map_err(|_| UdeError::InvalidDocument("invalid fps numerator".to_string()))?;
    let denominator = denominator
        .parse::<u32>()
        .map_err(|_| UdeError::InvalidDocument("invalid fps denominator".to_string()))?;
    if numerator == 0 || denominator == 0 {
        return Err(UdeError::InvalidDocument(
            "fps numerator/denominator must be positive".to_string(),
        ));
    }
    Ok((numerator, denominator))
}

pub(crate) fn validate_track(property: &str, track: &[Keyframe], frames: u32) -> Result<()> {
    validate_property(property)?;
    let mut previous = None;
    for keyframe in track {
        if keyframe.frame >= frames {
            return Err(UdeError::InvalidDocument(format!(
                "keyframe frame {} is outside duration {frames}",
                keyframe.frame
            )));
        }
        if previous == Some(keyframe.frame) {
            return Err(UdeError::InvalidDocument(format!(
                "duplicate keyframe frame {}",
                keyframe.frame
            )));
        }
        if !keyframe.value.is_finite() {
            return Err(UdeError::InvalidDocument(
                "keyframe value must be finite".to_string(),
            ));
        }
        if let Easing::Bezier(points) = keyframe.easing
            && points.iter().any(|value| !value.is_finite())
        {
            return Err(UdeError::InvalidDocument(
                "bezier controls must be finite".to_string(),
            ));
        }
        previous = Some(keyframe.frame);
    }
    Ok(())
}

pub(crate) fn sample_track(track: &[Keyframe], frame: u32) -> f32 {
    if track.is_empty() {
        return 0.0;
    }
    if frame <= track[0].frame {
        return track[0].value;
    }
    if frame >= track[track.len() - 1].frame {
        return track[track.len() - 1].value;
    }
    for pair in track.windows(2) {
        let [left, right] = pair else {
            continue;
        };
        if frame < left.frame || frame > right.frame {
            continue;
        }
        if matches!(left.easing, Easing::Hold) {
            return left.value;
        }
        let span = (right.frame - left.frame) as f32;
        let t = ((frame - left.frame) as f32 / span).clamp(0.0, 1.0);
        let t = ease(&left.easing, t);
        return left.value + (right.value - left.value) * t;
    }
    track[track.len() - 1].value
}

pub(crate) fn ease(easing: &Easing, t: f32) -> f32 {
    match easing {
        Easing::Linear => t,
        Easing::Hold => 0.0,
        Easing::EaseIn => t * t,
        Easing::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
        Easing::EaseInOut => t * t * (3.0 - 2.0 * t),
        Easing::Bezier(points) => {
            let [x1, y1, x2, y2] = *points;
            let mut low = 0.0;
            let mut high = 1.0;
            let mut guess = t;
            for _ in 0..20 {
                let x = cubic(guess, x1, x2);
                if (x - t).abs() < 0.0001 {
                    break;
                }
                if x < t {
                    low = guess;
                } else {
                    high = guess;
                }
                guess = (low + high) / 2.0;
            }
            cubic(guess, y1, y2)
        }
    }
}

pub(crate) fn cubic(t: f32, p1: f32, p2: f32) -> f32 {
    let inv = 1.0 - t;
    3.0 * inv * inv * t * p1 + 3.0 * inv * t * t * p2 + t * t * t
}

pub(crate) fn validate_content(
    kind: LayerKind,
    fill: Option<&str>,
    text: Option<&TextSpec>,
    image: Option<&ImageSpec>,
    video: Option<&VideoSpec>,
    particle: Option<&ParticleSpec>,
    path: Option<&PathSpec>,
    scene3d: Option<&ude_scene3d::Scene3d>,
) -> Result<()> {
    match kind {
        LayerKind::Rect | LayerKind::Ellipse => {
            let fill = fill.ok_or_else(|| {
                UdeError::InvalidDocument("rect/ellipse layer needs a fill colour".to_string())
            })?;
            parse_hex(fill)?;
            if text.is_some() || image.is_some() || video.is_some() {
                return Err(UdeError::InvalidDocument(
                    "rect/ellipse layer must not carry text/image/video content".to_string(),
                ));
            }
        }
        LayerKind::Text => {
            let text = text.ok_or_else(|| {
                UdeError::InvalidDocument("text layer needs text content".to_string())
            })?;
            if text.text.trim().is_empty() {
                return Err(UdeError::InvalidDocument("text is empty".to_string()));
            }
            if !text.size.is_finite() || text.size <= 0.0 {
                return Err(UdeError::InvalidDocument(
                    "text size must be positive".to_string(),
                ));
            }
            if text.font.trim().is_empty() {
                return Err(UdeError::InvalidDocument("text font is empty".to_string()));
            }
            if !text.line_height.is_finite() || text.line_height <= 0.0 {
                return Err(UdeError::InvalidDocument(
                    "text line_height must be positive".to_string(),
                ));
            }
            parse_hex(&text.color)?;
            let mut previous_end = 0;
            for run in &text.runs {
                run.validate(&text.text)?;
                if run.start < previous_end {
                    return Err(UdeError::InvalidDocument(
                        "text runs must be sorted and non-overlapping".to_string(),
                    ));
                }
                previous_end = run.end;
            }
            if fill.is_some() || image.is_some() || video.is_some() {
                return Err(UdeError::InvalidDocument(
                    "text layer must not carry fill/image/video content".to_string(),
                ));
            }
        }
        LayerKind::Image => {
            let image = image.ok_or_else(|| {
                UdeError::InvalidDocument("image layer needs image content".to_string())
            })?;
            if image.src.trim().is_empty() {
                return Err(UdeError::InvalidDocument("image src is empty".to_string()));
            }
            if fill.is_some() || text.is_some() || video.is_some() {
                return Err(UdeError::InvalidDocument(
                    "image layer must not carry fill/text/video content".to_string(),
                ));
            }
        }
        LayerKind::Video => {
            let video = video.ok_or_else(|| {
                UdeError::InvalidDocument("video layer needs video content".to_string())
            })?;
            if video.src.trim().is_empty() {
                return Err(UdeError::InvalidDocument("video src is empty".to_string()));
            }
            if fill.is_some() || text.is_some() || image.is_some() {
                return Err(UdeError::InvalidDocument(
                    "video layer must not carry fill/text/image content".to_string(),
                ));
            }
        }
        LayerKind::Particle => {
            let particle = particle.ok_or_else(|| {
                UdeError::InvalidDocument("particle layer needs particle content".to_string())
            })?;
            particle.validate()?;
            if fill.is_some() || text.is_some() || image.is_some() || video.is_some() {
                return Err(UdeError::InvalidDocument(
                    "particle layer must not carry fill/text/image/video content".to_string(),
                ));
            }
        }
        LayerKind::Path => {
            let path = path.ok_or_else(|| {
                UdeError::InvalidDocument("path layer needs path content".to_string())
            })?;
            path.validate()?;
            if fill.is_some()
                || text.is_some()
                || image.is_some()
                || video.is_some()
                || particle.is_some()
            {
                return Err(UdeError::InvalidDocument(
                    "path layer must not carry fill/text/image/video/particle content".to_string(),
                ));
            }
        }
        LayerKind::Scene3d => {
            let _scene = scene3d.ok_or_else(|| {
                UdeError::InvalidDocument("scene3d layer needs scene content".to_string())
            })?;
            if fill.is_some()
                || text.is_some()
                || image.is_some()
                || video.is_some()
                || particle.is_some()
                || path.is_some()
            {
                return Err(UdeError::InvalidDocument(
                    "scene3d layer must not carry fill/text/image/video/particle/path content"
                        .to_string(),
                ));
            }
        }
        LayerKind::Precomp => {
            if fill.is_some()
                || text.is_some()
                || image.is_some()
                || video.is_some()
                || particle.is_some()
                || path.is_some()
            {
                return Err(UdeError::InvalidDocument(
                    "precomp layer must not carry fill/text/image/video content".to_string(),
                ));
            }
        }
        LayerKind::Group => {
            if fill.is_some()
                || text.is_some()
                || image.is_some()
                || video.is_some()
                || particle.is_some()
                || path.is_some()
            {
                return Err(UdeError::InvalidDocument(
                    "group layer must not carry fill/text/image/video content".to_string(),
                ));
            }
        }
    }
    Ok(())
}
