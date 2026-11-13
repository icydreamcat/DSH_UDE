//! Render stage.  It only serializes bilateral face geometry.

use crate::bilateral::Face;
use ude_matte::region_graph::LabelMap;

pub fn to_svg(_map: &LabelMap, _faces: &[Face]) -> String {
    String::new()
}
