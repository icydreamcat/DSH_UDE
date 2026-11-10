//! PS-style UDE export: exactly three vector layers.
//!
//! Each layer is a single compound path.  Individual contours carry their own
//! paint through `VectorSubpath`, so a layer stays one editable layer instead
//! of exploding into hundreds of child layers.

use crate::{VectorObject, VectorScene, VectorStroke};
use serde_json::{json, Value};

const MAX_POINTS: usize = 256;

fn normalize(points: &[[f32; 2]], w: f32, h: f32) -> Vec<[f32; 2]> {
    let step = ((points.len() + MAX_POINTS - 1) / MAX_POINTS).max(1);
    points.iter().enumerate().filter(|(i, _)| i % step == 0 || *i + 1 == points.len())
        .map(|(_, p)| {
            let q = |v: f32| ((v * 100000.0).round() / 100000.0).clamp(0.0, 1.0);
            [q(p[0] / w), q(p[1] / h)]
        })
        .collect()
}

fn subpath(points: &[[f32; 2]], fill: Option<&str>, w: f32, h: f32) -> Value {
    json!({
        "points": normalize(points, w, h),
        "curves": [],
        "fill": fill,
        "stroke": null,
        "width": 0.0,
        "width_profile": []
    })
}

fn compound_layer(id: &str, mut subpaths: Vec<Value>, w: f32, h: f32) -> Value {
    subpaths.retain(|subpath| subpath["points"].as_array().map(|points| points.len() >= 3).unwrap_or(false));
    let first = subpaths.first().cloned().unwrap_or_else(|| json!({
        "points": [[0.0, 0.0]], "curves": [], "fill": null, "stroke": null, "width": 0.0, "width_profile": []
    }));
    let rest: Vec<Value> = subpaths.into_iter().skip(1).collect();
    let base_fill = first["fill"].clone();
    json!({
        "id": id,
        "name": id,
        "kind": "path",
        "visible": true,
        "x": 0.0, "y": 0.0, "w": w, "h": h,
        "path": {
            "points": first["points"],
            "subpaths": rest,
            "curves": [],
            "holes": [],
            "fill": base_fill,
            "stroke": "#00000000",
            "width": 0.0,
            "closed": true,
            "fill_rule": "evenodd"
        }
    })
}

fn object_subpaths(objects: &[&VectorObject], w: f32, h: f32) -> Vec<Value> {
    let mut out = Vec::new();
    for object in objects {
        out.push(subpath(&object.outer, Some(&object.fill), w, h));
        for hole in &object.holes {
            out.push(subpath(hole, Some(&object.fill), w, h));
        }
    }
    out
}

fn line_subpaths(strokes: &[&VectorStroke], w: f32, h: f32) -> Vec<Value> {
    let mut out = Vec::new();
    for stroke in strokes {
        if stroke.outline.len() >= 3 {
            out.push(subpath(&stroke.outline, Some(&stroke.color), w, h));
        } else if stroke.points.len() >= 3 {
            out.push(subpath(&stroke.points, Some(&stroke.color), w, h));
        }
    }
    out
}

pub fn to_ude_document(scene: &VectorScene) -> Value {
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
    json!({
        "schema_version": 4,
        "meta": {"title": "UDE vectorize", "author": "ude-vectorize"},
        "composition": {
            "id": "vectorize",
            "name": "Vectorize",
            "canvas": {"width": scene.width, "height": scene.height, "background": "#FFFFFF"},
            "layers": [
                compound_layer("background", object_subpaths(&background, w, h), w, h),
                compound_layer("subject", object_subpaths(&subject, w, h), w, h),
                compound_layer("lines", line_subpaths(&strokes, w, h), w, h)
            ]
        }
    })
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
        let _ = to_svg(&scene);
        let document: ude_core::document::Document = serde_json::from_value(doc.clone()).expect("UDE deserialize");
        document.validate().expect("UDE validate");
    }
}
