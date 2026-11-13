//! Render stage: serializes shared-edge faces.  No fitting.

use crate::bilateral_all::Output;
use crate::sample::SampledImage;
use ude_matte::region_graph::face_loop_paths;

pub fn to_svg(image: &SampledImage, out: &Output, colors: &[[u8;3]]) -> String {
    let w=image.width; let h=image.height;
    let mut svg=format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="black"/>"##);
    for face in &out.faces {
        let c=colors.get(face.region).copied().unwrap_or([120,120,120]);
        let mut d=String::new();
        for path in face_loop_paths(&out.graph, face) {
            for (i,s) in path.segments.iter().enumerate() {
                if i==0 { d.push_str(&format!("M{:.2},{:.2} ",s.p0[0],s.p0[1])); }
                d.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ",s.p1[0],s.p1[1],s.p2[0],s.p2[1],s.p3[0],s.p3[1]));
            }
            d.push('Z');
        }
        if !d.is_empty() {
            svg.push_str(&format!("<path d=\"{d}\" fill=\"#{:02x}{:02x}{:02x}\" fill-rule=\"evenodd\" stroke=\"none\"/>",c[0],c[1],c[2]));
        }
    }
    svg.push_str("</svg>"); svg
}
