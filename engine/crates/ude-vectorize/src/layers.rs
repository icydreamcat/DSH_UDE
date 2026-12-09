//! F1: layered masks (native ColorClusterFrontend analogue).
//!
//! A layer is a solid mask, no holes.  Layers are stored bottom-to-top; the
//! topmost covering layer wins when flattened into a dense LabelMap.

use crate::Result;

#[derive(Debug, Clone)]
pub struct Layer {
    pub label: usize,
    pub color: (u8, u8, u8),
    pub mask: Vec<bool>,
    pub bbox: [u32; 4],
    pub area: usize,
}

#[derive(Debug, Clone)]
pub struct LayeredSegmentation {
    pub width: u32,
    pub height: u32,
    /// Bottom-to-top paint order.
    pub layers: Vec<Layer>,
}

impl LayeredSegmentation {
    /// Wrap already-built layers, normalizing bottom-to-top order by area.
    pub fn from_layers(width: u32, height: u32, mut layers: Vec<Layer>) -> Self {
        layers.sort_by_key(|layer| std::cmp::Reverse(layer.area));
        Self { width, height, layers }
    }

    pub fn build(labels: &[usize], colors: &[(u8, u8, u8)], width: u32, height: u32) -> Result<Self> {
        let pixels = (width * height) as usize;
        if labels.len() != pixels {
            return Err("label length does not match canvas".to_string());
        }
        let mut groups: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
        for (index, label) in labels.iter().enumerate() {
            if *label != usize::MAX {
                groups.entry(*label).or_default().push(index);
            }
        }
        let mut layers = Vec::new();
        for (label, members) in groups {
            let mut mask = vec![false; pixels];
            let mut min_x = width; let mut min_y = height; let mut max_x = 0; let mut max_y = 0;
            for index in &members {
                mask[*index] = true;
                let x = (*index as u32) % width;
                let y = (*index as u32) / width;
                min_x = min_x.min(x); min_y = min_y.min(y);
                max_x = max_x.max(x); max_y = max_y.max(y);
            }
            layers.push(Layer {
                label,
                color: colors.get(label).copied().unwrap_or((0, 0, 0)),
                mask,
                bbox: [min_x, min_y, max_x - min_x + 1, max_y - min_y + 1],
                area: members.len(),
            });
        }
        // Bottom-to-top: larger background masks first, smaller foreground
        // masks later, so topmost wins in flatten().
        layers.sort_by_key(|layer| std::cmp::Reverse(layer.area));
        Ok(Self { width, height, layers })
    }

    /// Topmost label per pixel; OUTSIDE for uncovered pixels.
    pub fn flatten(&self) -> Vec<usize> {
        let mut labels = vec![usize::MAX; (self.width * self.height) as usize];
        for layer in &self.layers {
            for (index, inside) in layer.mask.iter().enumerate() {
                if *inside { labels[index] = layer.label; }
            }
        }
        labels
    }

    pub fn coverage(&self) -> usize {
        self.flatten().iter().filter(|label| **label != usize::MAX).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_color_layers_flatten_back_to_labels() {
        let labels = vec![0, 0, 1, 1];
        let colors = vec![(255, 0, 0), (0, 0, 255)];
        let layered = LayeredSegmentation::build(&labels, &colors, 2, 2).unwrap();
        assert_eq!(layered.layers.len(), 2);
        assert_eq!(layered.coverage(), 4);
        assert_eq!(layered.flatten(), labels);
    }

    #[test]
    fn nested_inner_layer_wins_topmost() {
        let mut labels = vec![0usize; 25];
        for y in 1..4 { for x in 1..4 { labels[y * 5 + x] = 1; } }
        let colors = vec![(255, 255, 255), (0, 0, 0)];
        let layered = LayeredSegmentation::build(&labels, &colors, 5, 5).unwrap();
        let flat = layered.flatten();
        assert_eq!(flat[12], 1, "center must be the topmost inner layer");
        assert_eq!(layered.coverage(), 25);
    }

    #[test]
    fn layers_are_sorted_bottom_to_top_by_area() {
        let layers = vec![
            Layer { label: 2, color: (0,0,255), mask: vec![false; 4], bbox: [0,0,1,1], area: 1 },
            Layer { label: 1, color: (255,0,0), mask: vec![false; 4], bbox: [0,0,1,1], area: 3 },
        ];
        let seg = LayeredSegmentation::from_layers(2, 2, layers);
        assert_eq!(seg.layers[0].area, 3);
        assert_eq!(seg.layers[1].area, 1);
    }
}

/// L2: a cut through the cluster tree, with real parent/children metadata.
#[derive(Debug, Clone)]
pub struct LayerMaskNode {
    pub node: usize,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub level: u32,
    pub color: (u8, u8, u8),
    pub mask: Vec<bool>,
    pub offset: [u32; 2],
    pub bbox: [u32; 4],
    pub area: usize,
}

#[derive(Debug, Clone)]
pub struct LayerMaskHierarchy {
    pub width: u32,
    pub height: u32,
    pub cut_level: u32,
    /// Bottom-to-top.
    pub layers: Vec<LayerMaskNode>,
    /// Per-pixel index into `layers`.
    pub label_map: Vec<usize>,
}

impl LayerMaskHierarchy {
    pub fn from_tree(tree: &crate::cluster_tree::ClusterTree, cut_level: u32) -> Self {
        let cut = tree.cut(cut_level);
        let mut groups: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
        for (index, node) in cut.iter().enumerate() {
            groups.entry(*node).or_default().push(index);
        }
        let mut layers = Vec::new();
        for (node, pixels) in groups {
            let mut mask = vec![false; cut.len()];
            let mut min_x = tree.width; let mut min_y = tree.height; let mut max_x = 0; let mut max_y = 0;
            for index in &pixels {
                mask[*index] = true;
                let x = (*index as u32) % tree.width;
                let y = (*index as u32) / tree.width;
                min_x = min_x.min(x); min_y = min_y.min(y);
                max_x = max_x.max(x); max_y = max_y.max(y);
            }
            let n = &tree.nodes[node];
            layers.push(LayerMaskNode {
                node,
                parent: n.parent,
                children: n.children.clone(),
                level: n.level,
                color: n.color,
                mask,
                offset: [min_x, min_y],
                bbox: [min_x, min_y, max_x - min_x + 1, max_y - min_y + 1],
                area: pixels.len(),
            });
        }
        layers.sort_by_key(|layer| std::cmp::Reverse(layer.area));
        let mut label_map = vec![usize::MAX; cut.len()];
        for (layer_index, layer) in layers.iter().enumerate() {
            for (index, inside) in layer.mask.iter().enumerate() {
                if *inside { label_map[index] = layer_index; }
            }
        }
        Self { width: tree.width, height: tree.height, cut_level, layers, label_map }
    }

    pub fn colors(&self) -> Vec<(u8, u8, u8)> {
        self.layers.iter().map(|layer| layer.color).collect()
    }

    pub fn coverage(&self) -> usize {
        self.label_map.iter().filter(|label| **label != usize::MAX).count()
    }

    pub fn flatten(&self) -> Vec<usize> {
        self.label_map.clone()
    }
}

#[cfg(test)]
mod layer_mask_tests {
    use super::*;

    #[test]
    fn tree_cut_zero_keeps_two_layers_and_cut_high_merges() {
        use image::{Rgba, RgbaImage};
        let mut image = RgbaImage::from_pixel(2, 1, Rgba([255, 0, 0, 255]));
        image.put_pixel(1, 0, Rgba([0, 0, 255, 255]));
        let tree = crate::cluster_tree::ClusterTree::build(&image, 8.0);
        let leaves = LayerMaskHierarchy::from_tree(&tree, 0);
        assert_eq!(leaves.layers.len(), 2);
        assert_eq!(leaves.coverage(), 2);
        assert!(leaves.layers.iter().all(|layer| layer.mask.iter().filter(|v| **v).count() > 0));
        let merged = LayerMaskHierarchy::from_tree(&tree, 1000);
        assert_eq!(merged.layers.len(), 1);
        assert_eq!(merged.coverage(), 2);
    }
}

/// L3: dense raster partition derived from a LayerMaskHierarchy.
#[derive(Debug, Clone)]
pub struct TreeLabelMap {
    pub width: u32,
    pub height: u32,
    pub labels: Vec<usize>,
    pub colors: Vec<(u8, u8, u8)>,
    /// Cluster-tree node id that produced each pixel's layer.
    pub provenance: Vec<usize>,
}

impl LayerMaskHierarchy {
    pub fn to_label_map(&self) -> TreeLabelMap {
        let mut provenance = vec![usize::MAX; self.label_map.len()];
        for (_layer_index, layer) in self.layers.iter().enumerate() {
            for (index, inside) in layer.mask.iter().enumerate() {
                if *inside { provenance[index] = layer.node; }
            }
        }
        TreeLabelMap {
            width: self.width,
            height: self.height,
            labels: self.label_map.clone(),
            colors: self.colors(),
            provenance,
        }
    }
}

#[cfg(test)]
mod tree_label_map_tests {
    use super::*;

    #[test]
    fn label_map_has_colors_and_provenance_for_every_pixel() {
        use image::{Rgba, RgbaImage};
        let mut image = RgbaImage::from_pixel(2, 1, Rgba([255, 0, 0, 255]));
        image.put_pixel(1, 0, Rgba([0, 0, 255, 255]));
        let tree = crate::cluster_tree::ClusterTree::build(&image, 8.0);
        let hierarchy = LayerMaskHierarchy::from_tree(&tree, 0);
        let map = hierarchy.to_label_map();
        assert_eq!(map.labels.len(), 2);
        assert_eq!(map.colors.len(), hierarchy.layers.len());
        assert!(map.labels.iter().all(|label| *label != usize::MAX));
        assert!(map.provenance.iter().all(|node| *node != usize::MAX));
        assert_eq!(map.width, 2);
        assert_eq!(map.height, 1);
    }
}
