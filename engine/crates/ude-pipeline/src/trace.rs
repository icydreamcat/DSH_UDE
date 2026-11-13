//! Stage artifacts: one slice per pipeline stage.

use std::path::Path;
use image::{Rgba, RgbaImage};
use crate::bilateral_all::Output;
use crate::sample::SampledImage;
use crate::wand_multi::WandLabels;
use ude_matte::region_graph::{face_loop_paths, LabelMap};

fn save_rgb(image: &SampledImage, path: &Path) {
    let mut out = RgbaImage::new(image.width, image.height);
    for (i,p) in out.pixels_mut().enumerate() {
        let c = image.rgb[i];
        *p = Rgba([c[0],c[1],c[2],255]);
    }
    out.save(path).unwrap();
}

pub fn sample(image: &SampledImage, dir: &Path) {
    save_rgb(image, &dir.join("01_sample.png"));
    let mut palette_img = RgbaImage::new(image.width, image.height);
    for (i,p) in palette_img.pixels_mut().enumerate() {
        let c = image.palette[image.indices[i] as usize];
        *p = Rgba([c[0],c[1],c[2],255]);
    }
    palette_img.save(dir.join("01b_indexed.png")).unwrap();
}

pub fn wand(image: &SampledImage, wand: &WandLabels, dir: &Path) {
    let mut out = RgbaImage::new(image.width, image.height);
    for (i,p) in out.pixels_mut().enumerate() {
        let c = wand.colors.get(wand.labels[i]).copied().unwrap_or([0,0,0]);
        *p = Rgba([c[0],c[1],c[2],255]);
    }
    out.save(dir.join("02_wand_labels.png")).unwrap();
}

pub fn graph(map: &LabelMap, colors: &[[u8;3]], dir: &Path) {
    let mut out = RgbaImage::new(map.width, map.height);
    for (i,p) in out.pixels_mut().enumerate() {
        let l = map.labels[i];
        let c = colors.get(l).copied().unwrap_or([0,0,0]);
        *p = Rgba([c[0],c[1],c[2],255]);
    }
    out.save(dir.join("03_graph.png")).unwrap();
}

pub fn bilateral(out: &Output, colors: &[[u8;3]], dir: &Path) {
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}"><rect width="100%" height="100%" fill="black"/>"##,
        out.graph_width(), out.graph_height(), out.graph_width(), out.graph_height());
    for face in &out.faces {
        let c = colors.get(face.region).copied().unwrap_or([120,120,120]);
        let mut d = String::new();
        for path in face_loop_paths(&out.graph, face) {
            for (i,s) in path.segments.iter().enumerate() {
                if i == 0 { d.push_str(&format!("M{:.2},{:.2} ", s.p0[0], s.p0[1])); }
                d.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ", s.p1[0],s.p1[1],s.p2[0],s.p2[1],s.p3[0],s.p3[1]));
            }
            d.push('Z');
        }
        if !d.is_empty() {
            svg.push_str(&format!("<path d=\"{d}\" fill=\"#{:02x}{:02x}{:02x}\" fill-rule=\"evenodd\"/>", c[0],c[1],c[2]));
        }
    }
    svg.push_str("</svg>");
    std::fs::write(dir.join("04_bilateral.svg"), svg).unwrap();
}

pub fn render(svg: &str, dir: &Path) {
    std::fs::write(dir.join("05_render.svg"), svg).unwrap();
}
