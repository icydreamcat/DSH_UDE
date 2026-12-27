//! Thin UDE bridge over the standalone `jiangtun` perception crate plus
//! UDE-document-specific deterministic QA checks.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use serde_json::{Value, json};
use ude_core::{BlendMode, Document, Layer, LayerKind, Result, UdeError};

pub use jiangtun::{
    CanvasSpec, ClassicalPerceptionBackend, ColorFeeling, HierarchyFeeling, LayerBox,
    MountainAlignment, MountainExpectation, MountainStop, ObservationDecision, ObservationPolicy,
    ObservationStore, PERCEPTION_SCHEMA_VERSION, PerceptionDelta, PerceptionError, PerceptionPort,
    PerceptionSnapshot, RegionObservation, ScanpathTransition, compute_mountain_alignment,
    extract_perception_flags, extract_qa_flags, format_aspect_payload, mountain_hash,
    parse_hex_rgba, relative_luminance, round4,
};

/// Convert a [`jiangtun::PerceptionError`] into a [`UdeError`].
#[inline]
pub(crate) fn map_err(err: PerceptionError) -> UdeError {
    UdeError::InvalidDocument(err.0)
}

/// Validate and normalize perception aspect selectors into [`UdeError`].
pub fn parse_aspects(raw: Option<&Value>) -> Result<Vec<String>> {
    jiangtun::parse_aspects(raw).map_err(map_err)
}

/// Input frame and UDE document context bridged into [`jiangtun::PerceptionPort`].
pub struct PerceptionInput<'a> {
    pub document: &'a Document,
    pub doc_revision: u64,
    pub rgba: &'a [u8],
    pub width: u32,
    pub height: u32,
    pub mountain: Option<&'a MountainExpectation>,
}

fn layer_kind_label(kind: LayerKind) -> &'static str {
    match kind {
        LayerKind::Rect => "rect",
        LayerKind::Ellipse => "ellipse",
        LayerKind::Text => "text",
        LayerKind::Image => "image",
        LayerKind::Video => "video",
        LayerKind::Particle => "particle",
        LayerKind::Path => "path",
        LayerKind::Scene3d => "scene3d",
        LayerKind::Group => "group",
        LayerKind::Precomp => "precomp",
    }
}

fn collect_visible_leaves<'a>(layers: &'a [Layer], out: &mut Vec<&'a Layer>) {
    for layer in layers {
        if !layer.visible {
            continue;
        }
        if layer.kind == LayerKind::Group {
            collect_visible_leaves(&layer.children, out);
        } else {
            out.push(layer);
        }
    }
}

fn layer_to_perception_box(layer: &Layer, canvas_area: f32) -> Option<LayerBox> {
    if !layer.visible {
        return None;
    }
    if layer.kind != LayerKind::Group {
        return Some(LayerBox {
            id: layer.id.clone(),
            kind: layer_kind_label(layer.kind).to_string(),
            x: layer.x,
            y: layer.y,
            w: layer.w,
            h: layer.h,
            fill: layer.fill.clone(),
            is_media: matches!(layer.kind, LayerKind::Image | LayerKind::Scene3d),
        });
    }

    let mut leaves = Vec::new();
    collect_visible_leaves(&layer.children, &mut leaves);
    if leaves.is_empty() {
        return None;
    }

    let compute_union = |iter: &[&Layer]| -> Option<(f32, f32, f32, f32)> {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut any = false;
        for leaf in iter {
            if leaf.w <= 0.0 || leaf.h <= 0.0 {
                continue;
            }
            min_x = min_x.min(leaf.x);
            min_y = min_y.min(leaf.y);
            max_x = max_x.max(leaf.x + leaf.w);
            max_y = max_y.max(leaf.y + leaf.h);
            any = true;
        }
        any.then_some((min_x, min_y, (max_x - min_x).max(0.0), (max_y - min_y).max(0.0)))
    };

    // Prefer non-full-canvas leaves so a group containing a faint full-frame
    // glow or helper rect does not inflate its tight subject bounding box.
    let non_full: Vec<&Layer> = leaves
        .iter()
        .copied()
        .filter(|leaf| leaf.w > 0.0 && leaf.h > 0.0 && (leaf.w * leaf.h) < 0.92 * canvas_area)
        .collect();
    let (x, y, w, h) = if !non_full.is_empty() {
        compute_union(&non_full)?
    } else {
        compute_union(&leaves)?
    };

    let has_image = leaves.iter().any(|l| l.kind == LayerKind::Image);
    let has_scene3d = leaves.iter().any(|l| l.kind == LayerKind::Scene3d);
    let is_media = has_image || has_scene3d;
    let text_leaves: Vec<&Layer> = leaves
        .iter()
        .copied()
        .filter(|l| l.kind == LayerKind::Text)
        .collect();
    let kind = if has_image {
        "image"
    } else if has_scene3d {
        "scene3d"
    } else if !text_leaves.is_empty()
        && (text_leaves.len() * 10 >= leaves.len() * 3
            || text_leaves.iter().any(|l| l.h >= 40.0))
    {
        "text"
    } else {
        "group"
    };
    let fill = if leaves.len() == 1 {
        leaves[0].fill.clone()
    } else {
        None
    };

    Some(LayerBox {
        id: layer.id.clone(),
        kind: kind.to_string(),
        x,
        y,
        w,
        h,
        fill,
        is_media,
    })
}

fn extract_perception_layers(doc: &Document) -> Vec<LayerBox> {
    let canvas_w = doc.composition.canvas.width as f32;
    let canvas_h = doc.composition.canvas.height as f32;
    let canvas_area = (canvas_w * canvas_h).max(1.0);

    let top_visible: Vec<&Layer> = doc
        .composition
        .layers
        .iter()
        .filter(|l| l.visible)
        .collect();

    // If the entire canvas sits inside a single wrapper group, unwrap one level
    // so its direct subject groups/layers are evaluated individually.
    let subjects: Vec<&Layer> = if top_visible.len() == 1 && top_visible[0].kind == LayerKind::Group
    {
        let child_visible: Vec<&Layer> = top_visible[0]
            .children
            .iter()
            .filter(|c| c.visible)
            .collect();
        let wrapper_full = (top_visible[0].w * top_visible[0].h) >= 0.92 * canvas_area;
        if wrapper_full && child_visible.len() > 1 {
            child_visible
        } else {
            top_visible
        }
    } else {
        top_visible
    };

    subjects
        .into_iter()
        .filter_map(|layer| layer_to_perception_box(layer, canvas_area))
        .collect()
}

/// Bridge a UDE [`Document`] and rendered RGBA buffer into [`PerceptionPort::observe`].
pub fn observe_document(
    backend: &dyn PerceptionPort,
    input: &PerceptionInput<'_>,
) -> Result<PerceptionSnapshot> {
    let canvas = CanvasSpec {
        width: input.document.composition.canvas.width,
        height: input.document.composition.canvas.height,
        background: input.document.composition.canvas.background.clone(),
    };
    let layers = extract_perception_layers(input.document);

    let j_input = jiangtun::PerceptionInput {
        canvas,
        layers: &layers,
        doc_revision: input.doc_revision,
        rgba: input.rgba,
        width: input.width,
        height: input.height,
        mountain: input.mountain,
    };
    backend.observe(&j_input).map_err(map_err)
}

fn is_safe_relative_path(relative: &str) -> bool {
    let p = Path::new(relative);
    if relative.trim().is_empty() || p.is_absolute() {
        return false;
    }
    !p.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    })
}

fn contrast_ratio(l1: f32, l2: f32) -> f32 {
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn is_opaque_occluder(layer: &Layer) -> bool {
    if !layer.visible
        || layer.opacity < 0.85
        || layer.fill_opacity < 0.85
        || layer.blend != BlendMode::Normal
        || layer.mask.is_some()
    {
        return false;
    }
    matches!(layer.kind, LayerKind::Image | LayerKind::Scene3d)
        || (matches!(layer.kind, LayerKind::Rect | LayerKind::Ellipse)
            && layer
                .fill
                .as_deref()
                .and_then(|f| parse_hex_rgba(f).ok())
                .is_some_and(|rgba| rgba[3] >= 217))
}

fn rect_intersection_area(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> f32 {
    let x0 = a.0.max(b.0);
    let y0 = a.1.max(b.1);
    let x1 = (a.0 + a.2).min(b.0 + b.2);
    let y1 = (a.1 + a.3).min(b.1 + b.3);
    (x1 - x0).max(0.0) * (y1 - y0).max(0.0)
}

/// Union-covered fraction of `target` by a list of axis-aligned rectangles,
/// sampled on a deterministic 10x10 grid inside `target` (exact enough for QA
/// and avoids double-counting overlapping occluders).
fn covered_fraction(target: (f32, f32, f32, f32), occluders: &[(f32, f32, f32, f32)]) -> f32 {
    if target.2 <= 0.0 || target.3 <= 0.0 || occluders.is_empty() {
        return 0.0;
    }
    const N: usize = 10;
    let mut covered = 0usize;
    let total = N * N;
    for sy in 0..N {
        let py = target.1 + ((sy as f32 + 0.5) / N as f32) * target.3;
        for sx in 0..N {
            let px = target.0 + ((sx as f32 + 0.5) / N as f32) * target.2;
            if occluders
                .iter()
                .any(|o| px >= o.0 && px <= o.0 + o.2 && py >= o.1 && py <= o.1 + o.3)
            {
                covered += 1;
            }
        }
    }
    covered as f32 / total as f32
}

/// Collect deterministic structural and visual QA issues for `doc`.
pub fn collect_deterministic_qa(doc: &Document, workspace: Option<&Path>) -> Value {
    let mut errors: Vec<Value> = Vec::new();
    let mut warnings: Vec<Value> = Vec::new();

    let canvas_w = doc.composition.canvas.width as f32;
    let canvas_h = doc.composition.canvas.height as f32;
    let bg_hex = doc.composition.canvas.background.as_str();

    // Asset checks: missing_asset and asset_shared.
    let mut asset_uses: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for layer in doc.flatten_layers() {
        let src = layer
            .image
            .as_ref()
            .map(|i| i.src.as_str())
            .or_else(|| layer.video.as_ref().map(|v| v.src.as_str()));
        if let Some(src) = src {
            asset_uses
                .entry(src.to_string())
                .or_default()
                .push(layer.id.clone());
            if !is_safe_relative_path(src) {
                errors.push(json!({
                    "code": "missing_asset",
                    "severity": "high",
                    "layerId": layer.id,
                    "src": src,
                    "message": format!("unsafe asset path \"{src}\"")
                }));
            } else if let Some(ws) = workspace
                && !ws.join(src).is_file()
            {
                errors.push(json!({
                    "code": "missing_asset",
                    "severity": "high",
                    "layerId": layer.id,
                    "src": src,
                    "message": format!("missing asset file \"{src}\"")
                }));
            }
        }
    }
    for (src, ids) in &asset_uses {
        if ids.len() > 1 {
            warnings.push(json!({
                "code": "asset_shared",
                "severity": "low",
                "src": src,
                "layers": ids,
                "message": format!("asset \"{src}\" is shared across {} layers", ids.len())
            }));
        }
    }

    // Track registered document assets too (safe relative path + existence).
    let mut seen_asset_paths: BTreeSet<&str> = asset_uses.keys().map(String::as_str).collect();
    for asset in &doc.assets {
        if !seen_asset_paths.insert(asset.relative_path.as_str()) {
            continue;
        }
        if !is_safe_relative_path(&asset.relative_path) {
            errors.push(json!({
                "code": "missing_asset",
                "severity": "high",
                "assetId": asset.id,
                "src": asset.relative_path,
                "message": format!("unsafe asset path \"{}\"", asset.relative_path)
            }));
        } else if let Some(ws) = workspace
            && !ws.join(&asset.relative_path).is_file()
        {
            errors.push(json!({
                "code": "missing_asset",
                "severity": "high",
                "assetId": asset.id,
                "src": asset.relative_path,
                "message": format!("missing asset file \"{}\"", asset.relative_path)
            }));
        }
    }

    let layers = doc.renderable_layers();
    for (idx, layer) in layers.iter().enumerate() {
        let rect = (layer.x, layer.y, layer.w, layer.h);

        // empty_layer_geometry
        let empty_box = layer.w <= 0.0 || layer.h <= 0.0;
        let empty_path = layer
            .path
            .as_ref()
            .is_some_and(|p| p.points.len() < 2 && p.curves.is_empty());
        let empty_text = layer
            .text
            .as_ref()
            .is_some_and(|t| t.text.trim().is_empty());
        if empty_box || empty_path || empty_text {
            warnings.push(json!({
                "code": "empty_layer_geometry",
                "severity": "medium",
                "layerId": layer.id,
                "message": format!("layer \"{}\" has empty geometry or content", layer.id)
            }));
        }

        // out_of_canvas / text_clipped
        let out_of_bounds = layer.x < 0.0
            || layer.y < 0.0
            || layer.x + layer.w > canvas_w
            || layer.y + layer.h > canvas_h;
        if out_of_bounds && !empty_box {
            if layer.kind == LayerKind::Text {
                warnings.push(json!({
                    "code": "text_clipped",
                    "severity": "high",
                    "layerId": layer.id,
                    "message": format!("text layer \"{}\" extends outside canvas bounds", layer.id)
                }));
            } else {
                warnings.push(json!({
                    "code": "out_of_canvas",
                    "severity": "medium",
                    "layerId": layer.id,
                    "message": format!("layer \"{}\" extends outside canvas bounds", layer.id)
                }));
            }
        }

        // occluded_layer by strictly higher z-order visible opaque layers.
        // Skip 1-2px decorative hairline/grid rules to prevent false !OCC floods.
        if !empty_box && layer.w > 2.0 && layer.h > 2.0 {
            let occluders: Vec<(f32, f32, f32, f32)> = layers[idx + 1..]
                .iter()
                .filter(|upper| is_opaque_occluder(upper))
                .map(|upper| (upper.x, upper.y, upper.w, upper.h))
                .filter(|o| rect_intersection_area(rect, *o) > 0.0)
                .collect();
            let frac = covered_fraction(rect, &occluders);
            if frac >= 0.50 {
                let severity = if layer.kind == LayerKind::Text {
                    "high"
                } else {
                    "medium"
                };
                warnings.push(json!({
                    "code": "occluded_layer",
                    "severity": severity,
                    "layerId": layer.id,
                    "coverage": round4(frac),
                    "message": format!(
                        "layer \"{}\" is {:.0}% occluded by higher opaque layers",
                        layer.id,
                        frac * 100.0
                    )
                }));
            }
        }

        // tiny_text and low_contrast_text
        if layer.kind == LayerKind::Text
            && let Some(text) = &layer.text
        {
            if text.size < 10.0 {
                warnings.push(json!({
                    "code": "tiny_text",
                    "severity": "medium",
                    "layerId": layer.id,
                    "size": text.size,
                    "message": format!("text layer \"{}\" size {} is below 10px", layer.id, text.size)
                }));
            }

            if let Some(fg_lum) = relative_luminance(&text.color) {
                let mut under_hex = bg_hex;
                for lower in layers[..idx].iter().rev() {
                    if !is_opaque_occluder(lower) {
                        continue;
                    }
                    let lrect = (lower.x, lower.y, lower.w, lower.h);
                    if rect_intersection_area(rect, lrect) > 0.0
                        && let Some(fill) = lower.fill.as_deref()
                    {
                        under_hex = fill;
                        break;
                    }
                }
                if let Some(bg_lum) = relative_luminance(under_hex) {
                    let ratio = contrast_ratio(fg_lum, bg_lum);
                    if ratio < 2.5 {
                        warnings.push(json!({
                            "code": "low_contrast_text",
                            "severity": "medium",
                            "layerId": layer.id,
                            "contrastRatio": round4(ratio),
                            "message": format!(
                                "text layer \"{}\" has low contrast ratio {:.2} against {}",
                                layer.id, ratio, under_hex
                            )
                        }));
                    }
                }
            }
        }
    }

    let high_warnings = warnings
        .iter()
        .filter(|w| w.get("severity").and_then(Value::as_str) == Some("high"))
        .count();
    let critical_count = errors.len() + high_warnings;
    let ok = errors.is_empty();

    json!({
        "ok": ok,
        "criticalCount": critical_count,
        "errors": errors,
        "warnings": warnings,
        "summary": {
            "width": doc.composition.canvas.width,
            "height": doc.composition.canvas.height,
            "frames": doc.composition.duration.frames,
            "fps": doc.composition.duration.fps,
            "layerCount": doc.flatten_layers().len(),
            "assets": doc.assets.len(),
            "name": doc.composition.name,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ude_core::{LayerSpec, PathSpec, TextSpec};

    fn blank_rgba(w: u32, h: u32, r: u8, g: u8, b: u8) -> Vec<u8> {
        let mut buf = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            buf.extend_from_slice(&[r, g, b, 255]);
        }
        buf
    }

    fn fill_rect(buf: &mut [u8], w: u32, h: u32, x0: u32, y0: u32, rw: u32, rh: u32, rgb: [u8; 3]) {
        for y in y0..(y0 + rh).min(h) {
            for x in x0..(x0 + rw).min(w) {
                let i = ((y * w + x) * 4) as usize;
                buf[i] = rgb[0];
                buf[i + 1] = rgb[1];
                buf[i + 2] = rgb[2];
                buf[i + 3] = 255;
            }
        }
    }

    fn rect_layer(id: &str, x: f32, y: f32, w: f32, h: f32, fill: &str) -> LayerSpec {
        let mut s = LayerSpec::new(LayerKind::Rect, x, y, w, h);
        s.id = Some(id.to_string());
        s.fill = Some(fill.to_string());
        s
    }

    fn text_layer(
        id: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text: &str,
        size: f32,
        color: &str,
    ) -> LayerSpec {
        let mut s = LayerSpec::new(LayerKind::Text, x, y, w, h);
        s.id = Some(id.to_string());
        s.text = Some(TextSpec {
            text: text.to_string(),
            size,
            font: "sans-serif".to_string(),
            weight: 400,
            color: color.to_string(),
            italic: false,
            vertical: false,
            align: ude_core::TextAlign::Left,
            line_height: 1.2,
            runs: Vec::new(),
        });
        s
    }

    #[test]
    fn deterministic_qa_detects_issues_and_passes_clean_doc() {
        // Clean doc -> criticalCount == 0.
        let mut clean = Document::new(200, 100, "#101010").unwrap();
        clean
            .add_layer(text_layer(
                "title", 10.0, 10.0, 120.0, 30.0, "Hello", 20.0, "#FFFFFF",
            ))
            .unwrap();
        let clean_qa = collect_deterministic_qa(&clean, None);
        assert_eq!(clean_qa["ok"], true);
        assert_eq!(clean_qa["criticalCount"], 0);

        // Problematic doc with clipped text, occluded text, tiny text, low contrast, empty geometry.
        let mut bad = Document::new(200, 100, "#FFFFFF").unwrap();
        bad.add_layer(text_layer(
            "clipped", 180.0, 10.0, 80.0, 20.0, "Clip", 16.0, "#000000",
        ))
        .unwrap();
        bad.add_layer(text_layer(
            "occluded", 10.0, 10.0, 60.0, 20.0, "Hide", 16.0, "#000000",
        ))
        .unwrap();
        bad.add_layer(rect_layer("cover", 10.0, 10.0, 60.0, 20.0, "#222222"))
            .unwrap();
        bad.add_layer(text_layer(
            "tiny_low", 10.0, 60.0, 80.0, 15.0, "Faint", 8.0, "#EEEEEE",
        ))
        .unwrap();
        let mut empty_path = LayerSpec::new(LayerKind::Path, 0.0, 0.0, 10.0, 10.0);
        empty_path.id = Some("bad_path".to_string());
        empty_path.path = Some(PathSpec {
            points: vec![[0.5, 0.5], [0.6, 0.6]],
            subpaths: Vec::new(),
            fill: None,
            holes: Vec::new(),
            fill_rule: "evenodd".to_string(),
            stroke: "#000000".to_string(),
            width: 2.0,
            closed: false,
            progress: 1.0,
            curves: Vec::new(),
            width_profile: Vec::new(),
            dash: Vec::new(),
        });
        bad.add_layer(empty_path).unwrap();
        // Simulate an empty path geometry arriving from deserialized/mutated state.
        bad.layers_mut()
            .last_mut()
            .unwrap()
            .path
            .as_mut()
            .unwrap()
            .points
            .truncate(1);

        let qa = collect_deterministic_qa(&bad, None);
        let codes: Vec<&str> = qa["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|w| w.get("code").and_then(Value::as_str))
            .collect();
        assert!(codes.contains(&"text_clipped"));
        assert!(codes.contains(&"occluded_layer"));
        assert!(codes.contains(&"tiny_text"));
        assert!(codes.contains(&"low_contrast_text"));
        assert!(codes.contains(&"empty_layer_geometry"));
        assert!(qa["criticalCount"].as_u64().unwrap() >= 2);
    }

    #[test]
    fn observe_document_bridges_ude_layers_to_jiangtun() {
        let (w, h) = (128u32, 64u32);
        let mut doc = Document::new(w, h, "#101010").unwrap();
        doc.add_layer(rect_layer("hero", 12.0, 12.0, 40.0, 40.0, "#F0F0F0"))
            .unwrap();
        doc.add_layer(rect_layer("sub", 76.0, 12.0, 40.0, 40.0, "#2A2A2A"))
            .unwrap();

        let mut rgba = blank_rgba(w, h, 0x10, 0x10, 0x10);
        fill_rect(&mut rgba, w, h, 12, 12, 40, 40, [0xF0, 0xF0, 0xF0]);
        fill_rect(&mut rgba, w, h, 76, 12, 40, 40, [0x2A, 0x2A, 0x2A]);

        let backend = ClassicalPerceptionBackend;
        let snap = observe_document(
            &backend,
            &PerceptionInput {
                document: &doc,
                doc_revision: 1,
                rgba: &rgba,
                width: w,
                height: h,
                mountain: None,
            },
        )
        .expect("observe_document should succeed");

        assert_eq!(snap.scanpath.first().map(String::as_str), Some("hero"));
        let hero = snap.regions.iter().find(|r| r.id == "hero").expect("hero region");
        assert!(hero.weight_pct > 0 && hero.weight_pct <= 100);
        assert_eq!(hero.driver, "L");
    }

    #[test]
    fn observe_document_extracts_tight_group_bboxes_and_skips_bg_group() {
        let (w, h) = (120u32, 180u32);
        let mut doc = Document::new(w, h, "#0C1526").unwrap();

        doc.add_layer(rect_layer("bg-fill", 0.0, 0.0, w as f32, h as f32, "#0C1526"))
            .unwrap();
        doc.group_layers(&["bg-fill".to_string()], Some("abyss-pearl-ground".to_string()), None)
            .unwrap();

        doc.add_layer(rect_layer("hero-img", 24.0, 14.0, 72.0, 96.0, "#F0D0C0"))
            .unwrap();
        doc.group_layers(&["hero-img".to_string()], Some("haruka-hero".to_string()), None)
            .unwrap();

        let mut title_txt = rect_layer("title-cn", 8.0, 82.0, 78.0, 52.0, "#EAE0D0");
        title_txt.kind = LayerKind::Rect;
        doc.add_layer(title_txt).unwrap();
        doc.group_layers(&["title-cn".to_string()], Some("title-lockup".to_string()), None)
            .unwrap();

        doc.add_layer(rect_layer("seal-dot", 76.0, 118.0, 34.0, 30.0, "#E04A38"))
            .unwrap();
        doc.group_layers(&["seal-dot".to_string()], Some("koi-tide-emblem".to_string()), None)
            .unwrap();

        let mut specs_txt = rect_layer("specs-line", 8.0, 148.0, 62.0, 22.0, "#D8E0EA");
        specs_txt.kind = LayerKind::Rect;
        doc.add_layer(specs_txt).unwrap();
        doc.group_layers(&["specs-line".to_string()], Some("tactical-reading".to_string()), None)
            .unwrap();

        let mut rgba = blank_rgba(w, h, 0x0C, 0x15, 0x26);
        fill_rect(&mut rgba, w, h, 24, 14, 72, 96, [0xF0, 0xD0, 0xC0]);
        fill_rect(&mut rgba, w, h, 8, 82, 78, 52, [0xEA, 0xE0, 0xD0]);
        fill_rect(&mut rgba, w, h, 76, 118, 34, 30, [0xE0, 0x4A, 0x38]);
        fill_rect(&mut rgba, w, h, 8, 148, 62, 22, [0xD8, 0xE0, 0xEA]);

        let backend = ClassicalPerceptionBackend;
        let snap = observe_document(
            &backend,
            &PerceptionInput {
                document: &doc,
                doc_revision: 1,
                rgba: &rgba,
                width: w,
                height: h,
                mountain: None,
            },
        )
        .expect("observe_document should extract grouped subjects");

        let ids: Vec<&str> = snap.regions.iter().map(|r| r.id.as_str()).collect();
        assert!(!ids.contains(&"abyss-pearl-ground"), "bg group should be skipped: {ids:?}");
        for expected in ["haruka-hero", "title-lockup", "koi-tide-emblem", "tactical-reading"] {
            assert!(ids.contains(&expected), "missing {expected} in {ids:?}");
        }
        assert!(!snap.scanpath.is_empty());
        let seal = snap.regions.iter().find(|r| r.id == "koi-tide-emblem").unwrap();
        assert!(seal.bbox[2] < 0.40 && seal.bbox[3] < 0.30, "expected tight seal bbox, got {:?}", seal.bbox);
    }
}
