//! Render stage: closed bilateral loops only.

use crate::bilateral_all::Output;
use crate::sample::SampledImage;

pub fn to_svg(image: &SampledImage, out: &Output, colors: &[[u8;3]]) -> String {
    let w=image.width; let h=image.height;
    let mut svg=format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="black"/>"##);
    for face in &out.faces {
        let c=colors.get(face.region).copied().unwrap_or([120,120,120]);
        let mut d=String::new();
        for lp in &face.loops {
            if lp.len()<3 { continue; }
            d.push_str(&format!("M{:.2},{:.2} ",lp[0][0],lp[0][1]));
            for p in &lp[1..] { d.push_str(&format!("L{:.2},{:.2} ",p[0],p[1])); }
            d.push('Z');
        }
        if !d.is_empty() {
            svg.push_str(&format!("<path d=\"{d}\" fill=\"#{:02x}{:02x}{:02x}\" fill-rule=\"evenodd\" stroke=\"none\"/>",c[0],c[1],c[2]));
        }
    }
    svg.push_str("</svg>"); svg
}
