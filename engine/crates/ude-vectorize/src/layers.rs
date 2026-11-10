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
