//! L1: cluster hierarchy.
//!
//! Leaves are initial region-growing patches.  Every union creates a new parent
//! node, so parent/children and merge level survive instead of collapsing into
//! a flat label map.

use image::RgbaImage;

#[derive(Debug, Clone)]
pub struct ClusterNode {
    pub id: usize,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// 0 for leaves; merge cost (color distance) for internal nodes.
    pub level: u32,
    pub color: (u8, u8, u8),
    pub area: usize,
}

#[derive(Debug, Clone)]
pub struct ClusterTree {
    pub width: u32,
    pub height: u32,
    pub nodes: Vec<ClusterNode>,
    pub roots: Vec<usize>,
    /// Leaf node id per pixel.
    pub leaf_labels: Vec<usize>,
}

impl ClusterTree {
    pub fn build(image: &RgbaImage, tolerance: f32) -> Self {
        let (width, height) = image.dimensions();
        let w = width as usize;
        let h = height as usize;
        let n = w * h;
        let mut leaf_labels = vec![usize::MAX; n];
        let mut pixels: Vec<Vec<usize>> = Vec::new();
        let tolerance2 = tolerance.max(1.0).powi(2);

        for y in 0..height {
            for x in 0..width {
                let start = y as usize * w + x as usize;
                if leaf_labels[start] != usize::MAX { continue; }
                let label = pixels.len();
                leaf_labels[start] = label;
                let mut stack = vec![(x, y)];
                let mut members = Vec::new();
                let mut sum = [0u64; 3];
                while let Some((cx, cy)) = stack.pop() {
                    let index = cy as usize * w + cx as usize;
                    members.push(index);
                    let p = image.get_pixel(cx, cy);
                    sum[0] += p[0] as u64; sum[1] += p[1] as u64; sum[2] += p[2] as u64;
                    let count = members.len().max(1) as i32;
                    let mean = [(sum[0] as i32 / count), (sum[1] as i32 / count), (sum[2] as i32 / count)];
                    for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                        let nx = cx as i32 + dx; let ny = cy as i32 + dy;
                        if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                        let ni = ny as usize * w + nx as usize;
                        if leaf_labels[ni] != usize::MAX { continue; }
                        let q = image.get_pixel(nx as u32, ny as u32);
                        let dr = q[0] as i32 - mean[0]; let dg = q[1] as i32 - mean[1]; let db = q[2] as i32 - mean[2];
                        if (dr * dr + dg * dg + db * db) as f32 > tolerance2 { continue; }
                        leaf_labels[ni] = label;
                        stack.push((nx as u32, ny as u32));
                    }
                }
                pixels.push(members);
            }
        }

        let mut nodes: Vec<ClusterNode> = pixels.iter().enumerate().map(|(id, members)| {
            let mut sum = [0u64; 3];
            for index in members {
                let p = image.get_pixel((*index % w) as u32, (*index / w) as u32);
                sum[0] += p[0] as u64; sum[1] += p[1] as u64; sum[2] += p[2] as u64;
            }
            let count = members.len().max(1) as u64;
            ClusterNode {
                id,
                parent: None,
                children: Vec::new(),
                level: 0,
                color: ((sum[0] / count) as u8, (sum[1] / count) as u8, (sum[2] / count) as u8),
                area: members.len(),
            }
        }).collect();

        let mut pairs: Vec<(usize, usize, u32)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for y in 0..h {
            for x in 0..w {
                let a = leaf_labels[y * w + x];
                for (nx, ny) in [(x as i32 + 1, y as i32), (x as i32, y as i32 + 1)] {
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                    let b = leaf_labels[ny as usize * w + nx as usize];
                    if a == b { continue; }
                    let key = (a.min(b), a.max(b));
                    if !seen.insert(key) { continue; }
                    let ca = nodes[a].color; let cb = nodes[b].color;
                    let cost = (ca.0 as i32 - cb.0 as i32).abs() + (ca.1 as i32 - cb.1 as i32).abs() + (ca.2 as i32 - cb.2 as i32).abs();
                    pairs.push((key.0, key.1, cost as u32));
                }
            }
        }
        pairs.sort_by_key(|(_, _, cost)| *cost);

        let mut parent: Vec<usize> = (0..pixels.len()).collect();
        let mut node_of_root: Vec<usize> = (0..pixels.len()).collect();
        fn find(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i { parent[i] = parent[parent[i]]; i = parent[i]; }
            i
        }
        for (a, b, cost) in pairs {
            let ra = find(&mut parent, a);
            let rb = find(&mut parent, b);
            if ra == rb { continue; }
            let left = node_of_root[ra];
            let right = node_of_root[rb];
            let id = nodes.len();
            let area = nodes[left].area + nodes[right].area;
            let color = (
                ((nodes[left].color.0 as usize * nodes[left].area + nodes[right].color.0 as usize * nodes[right].area) / area.max(1)) as u8,
                ((nodes[left].color.1 as usize * nodes[left].area + nodes[right].color.1 as usize * nodes[right].area) / area.max(1)) as u8,
                ((nodes[left].color.2 as usize * nodes[left].area + nodes[right].color.2 as usize * nodes[right].area) / area.max(1)) as u8,
            );
            nodes.push(ClusterNode { id, parent: None, children: vec![left, right], level: cost, color, area });
            nodes[left].parent = Some(id);
            nodes[right].parent = Some(id);
            parent[rb] = ra;
            node_of_root[ra] = id;
        }
        let roots: Vec<usize> = nodes.iter().filter(|node| node.parent.is_none()).map(|node| node.id).collect();
        Self { width, height, nodes, roots, leaf_labels }
    }

    /// Assign each pixel to the highest ancestor whose merge level is <= level.
    pub fn cut(&self, level: u32) -> Vec<usize> {
        // Parent ids are always created after children, so descending id order
        // resolves every parent before its children.  This is O(nodes), not
        // O(pixels × tree depth).
        let mut resolved: Vec<usize> = (0..self.nodes.len()).collect();
        for id in (0..self.nodes.len()).rev() {
            if let Some(parent) = self.nodes[id].parent {
                if self.nodes[parent].level <= level {
                    resolved[id] = resolved[parent];
                }
            }
        }
        self.leaf_labels.iter().map(|leaf| resolved[*leaf]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn merge_creates_parent_and_cut_levels() {
        let mut image = RgbaImage::from_pixel(2, 1, Rgba([255, 0, 0, 255]));
        image.put_pixel(1, 0, Rgba([0, 0, 255, 255]));
        let tree = ClusterTree::build(&image, 8.0);
        assert_eq!(tree.nodes.len(), 3, "two leaves + one merge parent");
        let root = tree.roots[0];
        assert_eq!(tree.nodes[root].children.len(), 2);
        assert_eq!(tree.nodes[root].level, 510);
        assert_eq!(tree.cut(0).iter().collect::<std::collections::HashSet<_>>().len(), 2);
        assert_eq!(tree.cut(1000).iter().collect::<std::collections::HashSet<_>>().len(), 1);
    }

    #[test]
    fn leaves_cover_every_pixel() {
        let image = RgbaImage::from_pixel(5, 5, Rgba([10, 20, 30, 255]));
        let tree = ClusterTree::build(&image, 8.0);
        assert_eq!(tree.leaf_labels.len(), 25);
        assert!(tree.leaf_labels.iter().all(|label| *label != usize::MAX));
    }
}
