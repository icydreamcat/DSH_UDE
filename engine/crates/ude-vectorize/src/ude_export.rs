//! Export a VectorScene as a UDE Document with three editable groups:
//! background, subject and lines.

use crate::{VectorObject, VectorScene, VectorStroke};
use serde_json::{json, Value};

fn normalize(points: &[[f32; 2]], bbox: [f32; 4]) -> Vec<[f32; 2]> {
    let w = bbox[2].max(0.001);
    let h = bbox[3].max(0.001);
    let max = 4096usize;
    let step = ((points.len() + max - 1) / max).max(1);
    points.iter().enumerate().filter(|(i, _)| i % step == 0 || *i + 1 == points.len())
        .map(|(_, p)| [((p[0] - bbox[0]) / w).clamp(0.0, 1.0), ((p[1] - bbox[1]) / h).clamp(0.0, 1.0)])
        .collect()
}

fn normalize_curves(curves: &[[f32; 6]], bbox: [f32; 4]) -> Vec<[f32; 6]> {
    let w = bbox[2].max(0.001);
    let h = bbox[3].max(0.001);
    let step = ((curves.len() + 1023) / 1024).max(1);
    curves.iter().enumerate().filter(|(i, _)| i % step == 0)
        .map(|(_, c)| [((c[0] - bbox[0]) / w).clamp(0.0, 1.0), ((c[1] - bbox[1]) / h).clamp(0.0, 1.0),
                       ((c[2] - bbox[0]) / w).clamp(0.0, 1.0), ((c[3] - bbox[1]) / h).clamp(0.0, 1.0),
                       ((c[4] - bbox[0]) / w).clamp(0.0, 1.0), ((c[5] - bbox[1]) / h).clamp(0.0, 1.0)])
        .collect()
}

fn width_profile(widths: &[f32], average: f32) -> Vec<f32> {
    if widths.len() < 2 { return Vec::new(); }
    let step = ((widths.len() / 64).max(1)) as usize;
    let mut values: Vec<f32> = widths.iter().step_by(step).take(64)
        .map(|w| (w / average.max(0.01)).clamp(0.1, 8.0)).collect();
    if values.len() < 2 { values.push(values[0]); }
    values
}

fn object_layer(object: &VectorObject, index: usize) -> Value {
    let bbox = object.bbox;
    let points = normalize(&object.outer, bbox);
    let curves = normalize_curves(&object.outer_curves, bbox);
    let holes: Vec<Vec<[f32; 2]>> = object.holes.iter().map(|hole| normalize(hole, bbox)).collect();
    json!({
        "id": format!("vec-obj-{index:05}"),
        "name": object.object_id,
        "kind": "path",
        "x": bbox[0], "y": bbox[1], "w": bbox[2].max(0.001), "h": bbox[3].max(0.001),
        "visible": true,
        "path": {
            "points": points,
            "curves": curves,
            "holes": holes,
            "fill": object.fill,
            "stroke": "#00000000",
            "width": 0.0,
            "closed": true,
            "fill_rule": "nonzero"
        }
    })
}

fn stroke_layer(stroke: &VectorStroke, index: usize) -> Value {
    let bbox = stroke.bbox;
    let points = normalize(&stroke.points, bbox);
    let curves = normalize_curves(&stroke.curves, bbox);
    let profile = width_profile(&stroke.widths, stroke.width);
    json!({
        "id": format!("vec-line-{index:05}"),
        "name": stroke.stroke_id,
        "kind": "path",
        "x": bbox[0], "y": bbox[1], "w": bbox[2].max(0.001), "h": bbox[3].max(0.001),
        "visible": true,
        "path": {
            "points": points,
            "curves": curves,
            "fill": null,
            "stroke": stroke.color,
            "width": stroke.width.max(0.1),
            "width_profile": profile,
            "closed": false,
            "progress": 1.0
        }
    })
}

pub fn to_ude_document(scene: &VectorScene) -> Value {
    let border = |object: &VectorObject| {
        object.bbox[0] <= 1.0 || object.bbox[1] <= 1.0
            || object.bbox[0] + object.bbox[2] >= scene.width as f32 - 1.0
            || object.bbox[1] + object.bbox[3] >= scene.height as f32 - 1.0
    };
    let background: Vec<Value> = scene.objects.iter().filter(|object| border(object))
        .enumerate().map(|(i, object)| object_layer(object, i)).collect();
    let subject: Vec<Value> = scene.objects.iter().filter(|object| !border(object))
        .enumerate().map(|(i, object)| object_layer(object, 10000 + i)).collect();
    let lines: Vec<Value> = scene.strokes.iter().enumerate()
        .map(|(i, stroke)| stroke_layer(stroke, i)).collect();
    let group = |id: &str, name: &str, children: Vec<Value>| json!({
        "id": id, "name": name, "kind": "group", "visible": true,
        "x": 0.0, "y": 0.0, "w": scene.width as f32, "h": scene.height as f32,
        "children": children
    });
    json!({
        "schema_version": 1,
        "meta": {"title": "UDE vectorize", "author": "ude-vectorize"},
        "composition": {
            "id": "vectorize",
            "name": "Vectorize",
            "canvas": {"width": scene.width, "height": scene.height, "background": "#FFFFFF"},
            "layers": [
                group("background", "background", background),
                group("subject", "subject", subject),
                group("lines", "lines", lines)
            ]
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{to_svg, vectorize, VectorizeOptions};

    #[test]
    fn udedocument_has_three_editable_groups() {
        let mut image = image::RgbaImage::from_pixel(64, 64, image::Rgba([250, 250, 250, 255]));
        for x in 8..56 { for y in 30..33 { image.put_pixel(x, y, image::Rgba([20, 20, 20, 255])); } }
        let path = std::env::temp_dir().join(format!("ude-export-{}.png", std::process::id()));
        image.save(&path).expect("save");
        let scene = vectorize(&path, &VectorizeOptions { max_dimension: 64, min_area: 3, detail_edges: true, min_stroke_support: 0.0, ..Default::default() }).expect("vectorize");
        let _ = std::fs::remove_file(&path);
        let doc = to_ude_document(&scene);
        let layers = doc["composition"]["layers"].as_array().expect("layers");
        assert_eq!(layers.len(), 3);
        assert_eq!(layers[0]["name"], "background");
        assert_eq!(layers[1]["name"], "subject");
        assert_eq!(layers[2]["name"], "lines");
        assert!(!layers[2]["children"].as_array().expect("line children").is_empty());
        let _ = to_svg(&scene);
        let document: ude_core::document::Document = serde_json::from_value(doc.clone()).expect("UDE document deserialize");
        document.validate().expect("UDE document validate");
    }
}
