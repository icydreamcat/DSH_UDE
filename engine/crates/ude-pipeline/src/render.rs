//! Render stage: serialize bilateral face geometry.  It does not fit.

use crate::bilateral::Face;
use crate::sample::SampledImage;

pub fn to_svg(image: &SampledImage, faces: &[Face]) -> String {
    let w=image.width; let h=image.height;
    let mut svg=format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="black"/>"##);
    for face in faces {
        if face.points.len()<3 { continue; }
        let c=face.color;
        svg.push_str(&format!("<polygon points=\"{}\" fill=\"#{:02x}{:02x}{:02x}\" stroke=\"none\"/>",
            face.points.iter().map(|p| format!("{:.2},{:.2}",p[0],p[1])).collect::<Vec<_>>().join(" "),c[0],c[1],c[2]));
    }
    svg.push_str("</svg>");
    svg
}
