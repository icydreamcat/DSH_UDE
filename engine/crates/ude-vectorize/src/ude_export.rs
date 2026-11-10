//! PS-style UDE export: exactly three vector layers.
//!
//! Precision is allocated by a global point budget and a pixel-space RDP
//! tolerance, not by a fixed point count.  Complex contours keep more points;
//! smooth/short ones collapse.  Normalized coordinate decimals follow canvas
//! size so quantization error stays below a fraction of a pixel.

use crate::{VectorObject, VectorScene, VectorStroke};
use serde_json::{json, Value};

/// Maximum total points across the three layers.  ~120k points keeps the
/// compact v4 document around 3-4 MB while retaining sub-pixel geometry.
pub const POINT_BUDGET: usize = 120_000;
const PIXEL_ERRORS: [f32; 9] = [0.15, 0.25, 0.4, 0.6, 0.85, 1.2, 1.7, 2.4, 3.2];

#[derive(Clone)]
struct Shape {
    points: Vec<[f32; 2]>,
    fill: Option<String>,
}

fn rdp(points: &[[f32; 2]], epsilon: f32) -> Vec<[f32; 2]> {
    if points.len() > 3 && points.first() == points.last() {
        return rdp_open(&points[..points.len() - 1], epsilon);
    }
    rdp_open(points, epsilon)
}

fn rdp_open(points: &[[f32; 2]], epsilon: f32) -> Vec<[f32; 2]> {
    if points.len() <= 3 { return points.to_vec(); }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 { continue; }
        let a = points[start];
        let b = points[end];
        let dx = b[0] - a[0]; let dy = b[1] - a[1];
        let denom = (dx * dx + dy * dy).sqrt().max(0.0001);
        let mut best = 0.0; let mut index = start;
        for i in start + 1..end {
            let p = points[i];
            let distance = ((dy * p[0] - dx * p[1] + b[0] * a[1] - b[1] * a[0]) / denom).abs();
            if distance > best { best = distance; index = i; }
        }
        if best > epsilon {
            keep[index] = true;
            stack.push((start, index));
            stack.push((index, end));
        }
    }
    points.iter().enumerate().filter_map(|(i, p)| keep[i].then_some(*p)).collect()
}

fn simplify_all(layers: &[Vec<Shape>], epsilon: f32) -> usize {
    layers.iter().map(|shapes| shapes.iter().map(|shape| rdp(&shape.points, epsilon).len()).sum::<usize>()).sum()
}

fn decimals_for(width: u32, height: u32) -> u32 {
    // 0.25 px normalized step; e.g. 1672 -> 4 decimals, 4096 -> 5.
    let max_side = width.max(height) as f32;
    let digits = (max_side / 0.25).log10().ceil() as i32;
    digits.clamp(3, 6) as u32
}

fn normalize(points: &[[f32; 2]], w: f32, h: f32, decimals: u32) -> Vec<[f32; 2]> {
    let scale = 10f32.powi(decimals as i32);
    points.iter().map(|p| {
        let q = |v: f32| ((v * scale).round() / scale).clamp(0.0, 1.0);
        [q(p[0] / w), q(p[1] / h)]
    }).collect()
}

fn subpath(shape: &Shape, epsilon: f32, w: f32, h: f32, decimals: u32) -> Value {
    let mut simplified = rdp(&shape.points, epsilon);
    if simplified.len() > 4096 {
        let step = ((simplified.len() + 4095) / 4096).max(1);
        simplified = simplified.iter().enumerate().filter(|(i, _)| i % step == 0 || *i + 1 == simplified.len()).map(|(_, p)| *p).collect();
    }
    json!({
        "points": normalize(&simplified, w, h, decimals),
        "curves": [],
        "fill": shape.fill,
        "stroke": null,
        "width": 0.0,
        "width_profile": []
    })
}

fn compound_layer(id: &str, shapes: &[Shape], epsilon: f32, w: f32, h: f32, decimals: u32) -> Value {
    let mut subpaths: Vec<Value> = shapes.iter().map(|shape| subpath(shape, epsilon, w, h, decimals)).collect();
    subpaths.retain(|subpath| subpath["points"].as_array().map(|points| points.len() >= 3).unwrap_or(false));
    let first = subpaths.first().cloned().unwrap_or_else(|| json!({
        "points": [[0.0, 0.0]], "curves": [], "fill": null, "stroke": null, "width": 0.0, "width_profile": []
    }));
    let rest: Vec<Value> = subpaths.into_iter().skip(1).collect();
    json!({
        "id": id, "name": id, "kind": "path", "visible": true,
        "x": 0.0, "y": 0.0, "w": w, "h": h,
        "path": {
            "points": first["points"],
            "subpaths": rest,
            "curves": [],
            "holes": [],
            "fill": first["fill"],
            "stroke": "#00000000",
            "width": 0.0,
            "closed": true,
            "fill_rule": "evenodd"
        }
    })
}

fn object_shapes(objects: &[&VectorObject]) -> Vec<Shape> {
    let mut out = Vec::new();
    for object in objects {
        out.push(Shape { points: object.outer.clone(), fill: Some(object.fill.clone()) });
        for hole in &object.holes {
            out.push(Shape { points: hole.clone(), fill: Some(object.fill.clone()) });
        }
    }
    out
}

fn line_shapes(strokes: &[&VectorStroke]) -> Vec<Shape> {
    let mut out = Vec::new();
    for stroke in strokes {
        if stroke.outline.len() >= 3 {
            out.push(Shape { points: stroke.outline.clone(), fill: Some(stroke.color.clone()) });
        } else if stroke.points.len() >= 3 {
            out.push(Shape { points: stroke.points.clone(), fill: Some(stroke.color.clone()) });
        }
    }
    out
}

pub fn to_ude_document(scene: &VectorScene) -> Value {
    to_ude_document_with_budget(scene, POINT_BUDGET)
}

pub fn to_ude_document_with_budget(scene: &VectorScene, point_budget: usize) -> Value {
    let w = scene.width as f32;
    let h = scene.height as f32;
    let border = |object: &VectorObject| {
        object.bbox[0] <= 1.0 || object.bbox[1] <= 1.0
            || object.bbox[0] + object.bbox[2] >= w - 1.0
            || object.bbox[1] + object.bbox[3] >= h - 1.0
    };
    let background: Vec<&VectorObject> = scene.objects.iter().filter(|object| border(object)).collect();
    let subject: Vec<&VectorObject> = scene.objects.iter().filter(|object| !border(object)).collect();
    let strokes: Vec<&VectorStroke> = scene.strokes.iter().collect();
    let layers = [
        object_shapes(&background),
        object_shapes(&subject),
        line_shapes(&strokes),
    ];
    let epsilon = PIXEL_ERRORS.iter().copied()
        .find(|epsilon| simplify_all(&layers, *epsilon) <= point_budget.max(64))
        .unwrap_or(*PIXEL_ERRORS.last().unwrap());
    let decimals = decimals_for(scene.width, scene.height);
    json!({
        "schema_version": 4,
        "meta": {"title": "UDE vectorize", "author": "ude-vectorize"},
        "composition": {
            "id": "vectorize",
            "name": "Vectorize",
            "canvas": {"width": scene.width, "height": scene.height, "background": "#FFFFFF"},
            "layers": [
                compound_layer("background", &layers[0], epsilon, w, h, decimals),
                compound_layer("subject", &layers[1], epsilon, w, h, decimals),
                compound_layer("lines", &layers[2], epsilon, w, h, decimals)
            ]
        }
    })
}

pub fn to_udep(scene: &VectorScene, path: &std::path::Path, point_budget: usize) -> std::result::Result<(), String> {
    let document = to_ude_document_with_budget(scene, point_budget);
    let plan = json!({
        "name": "UDE vectorize",
        "width": scene.width,
        "height": scene.height,
        "frames": 1,
        "fps": "30/1",
        "background": "#FFFFFF",
        "shots": [{
            "id": "vector",
            "start_frame": 0,
            "end_frame": 1,
            "document": document
        }]
    });
    let project = ude_project::Project::from_plan(&plan).map_err(|error| error.to_string())?;
    project.write_to(path).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{to_svg, vectorize, VectorizeOptions};

    #[test]
    fn udedocument_is_exactly_three_compound_layers() {
        let mut image = image::RgbaImage::from_pixel(64, 64, image::Rgba([250, 250, 250, 255]));
        for x in 8..56 { for y in 30..33 { image.put_pixel(x, y, image::Rgba([20, 20, 20, 255])); } }
        let path = std::env::temp_dir().join(format!("ude-export-{}.png", std::process::id()));
        image.save(&path).expect("save");
        let scene = vectorize(&path, &VectorizeOptions { max_dimension: 64, min_area: 3, detail_edges: true, min_stroke_support: 0.0, ..Default::default() }).expect("vectorize");
        let _ = std::fs::remove_file(&path);
        let doc = to_ude_document(&scene);
        let layers = doc["composition"]["layers"].as_array().expect("layers");
        assert_eq!(layers.len(), 3);
        assert!(layers.iter().all(|layer| layer.get("children").is_none()));
        assert!(layers.iter().all(|layer| layer["path"]["subpaths"].is_array()));
        for layer in layers {
            assert!(layer["path"]["points"].as_array().expect("points").len() >= 3, "{} lost geometry", layer["id"]);
        }
        let _ = to_svg(&scene);
        let document: ude_core::document::Document = serde_json::from_value(doc.clone()).expect("UDE deserialize");
        document.validate().expect("UDE validate");
        let small = to_ude_document_with_budget(&scene, 64);
        let count = |value: &Value| -> usize {
            value["composition"]["layers"].as_array().unwrap().iter().map(|layer| {
                let path = &layer["path"];
                1 + path["points"].as_array().unwrap().len() + path["subpaths"].as_array().unwrap().iter().map(|subpath| subpath["points"].as_array().unwrap().len()).sum::<usize>()
            }).sum()
        };
        assert!(count(&small) <= count(&doc), "lower budget must not increase points");
        let small_doc: ude_core::document::Document = serde_json::from_value(small).expect("small UDE deserialize");
        small_doc.validate().expect("small UDE validate");
        let udep = std::env::temp_dir().join(format!("ude-export-{}.udep", std::process::id()));
        to_udep(&scene, &udep, 512).expect("write udep");
        let project = ude_project::Project::open(&udep).expect("open udep");
        let shot = project.shot("vector").expect("shot");
        let document: ude_core::document::Document = serde_json::from_value(shot["document"].clone()).expect("document");
        document.validate().expect("validate udep document");
        let _ = std::fs::remove_file(&udep);
    }
}
