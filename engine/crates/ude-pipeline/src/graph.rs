//! Region graph stage.  Only the kept shared-edge graph is constructed here.

use ude_matte::region_graph::LabelMap;

pub fn build(labels: &[usize], width: u32, height: u32) -> LabelMap {
    LabelMap::new(width, height, labels.to_vec()).padded(1)
}
