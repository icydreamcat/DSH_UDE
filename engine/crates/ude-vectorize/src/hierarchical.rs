//! F1b: native hierarchical color clustering.
//!
//! Deliberately small and dependency-free: region growing → union-find merge of
//! similar adjacent clusters → good_min_area absorption → solid layered masks.
//! This is the frontend contract, not the mosaic geometry.

use std::collections::{HashMap, HashSet};

use image::{GenericImageView, RgbaImage};

#[derive(Debug, Clone)]
pub struct ClusterOptions {
    pub tolerance: f32,
    pub merge_diff: f32,
    pub good_min_area: usize,
}

impl Default for ClusterOptions {
    fn default() -> Self {
        Self { tolerance: 18.0, merge_diff: 18.0, good_min_area: 12 }
    }
}

#[derive(Debug, Clone)]
struct Cluster {
    pixels: Vec<usize>,
    color: (u8, u8, u8),
}

fn cluster_color_diff(sums: &[[u64; 3]], area: &[usize], a: usize, b: usize) -> f32 {
    let ca = if area[a] == 0 { [0.0; 3] } else { [sums[a][0] as f32 / area[a] as f32, sums[a][1] as f32 / area[a] as f32, sums[a][2] as f32 / area[a] as f32] };
    let cb = if area[b] == 0 { [0.0; 3] } else { [sums[b][0] as f32 / area[b] as f32, sums[b][1] as f32 / area[b] as f32, sums[b][2] as f32 / area[b] as f32] };
    (ca[0] - cb[0]).abs() + (ca[1] - cb[1]).abs() + (ca[2] - cb[2]).abs()
}

/// Build the formal layered segmentation (bottom-to-top, solid masks).
pub fn cluster_segmentation(image: &RgbaImage, options: ClusterOptions) -> super::layers::LayeredSegmentation {
    let layers = cluster(image, options);
    super::layers::LayeredSegmentation::from_layers(image.width(), image.height(), layers)
}

/// Build solid layered masks from a raster, bottom-to-top by area.
pub fn cluster(image: &RgbaImage, options: ClusterOptions) -> Vec<super::layers::Layer> {
    let (width, height) = image.dimensions();
    let w = width as usize;
    let h = height as usize;
    let n = w * h;
    let mut labels = vec![usize::MAX; n];
    let mut clusters: Vec<Cluster> = Vec::new();
    let tolerance2 = options.tolerance.max(1.0).powi(2);

    for y in 0..height {
        for x in 0..width {
            let start = (y as usize) * w + x as usize;
            if labels[start] != usize::MAX { continue; }
            let label = clusters.len();
            labels[start] = label;
            let mut stack = vec![(x, y)];
            let mut pixels = Vec::new();
            let mut sum = [0u64; 3];
            while let Some((cx, cy)) = stack.pop() {
                let index = cy as usize * w + cx as usize;
                pixels.push(index);
                let p = image.get_pixel(cx, cy);
                sum[0] += p[0] as u64; sum[1] += p[1] as u64; sum[2] += p[2] as u64;
                let count = pixels.len().max(1) as i32;
                let mean = [(sum[0] as i32 / count), (sum[1] as i32 / count), (sum[2] as i32 / count)];
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as i32 + dx; let ny = cy as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                    let ni = ny as usize * w + nx as usize;
                    if labels[ni] != usize::MAX { continue; }
                    let q = image.get_pixel(nx as u32, ny as u32);
                    let dr = q[0] as i32 - mean[0]; let dg = q[1] as i32 - mean[1]; let db = q[2] as i32 - mean[2];
                    if (dr * dr + dg * dg + db * db) as f32 > tolerance2 { continue; }
                    labels[ni] = label;
                    stack.push((nx as u32, ny as u32));
                }
            }
            let count = pixels.len().max(1) as u64;
            clusters.push(Cluster {
                pixels,
                color: ((sum[0] / count) as u8, (sum[1] / count) as u8, (sum[2] / count) as u8),
            });
        }
    }

    // Union-find merge of adjacent clusters whose mean colors are close.
    let mut area: Vec<usize> = clusters.iter().map(|c| c.pixels.len()).collect();
    let mut sums: Vec<[u64; 3]> = clusters.iter().map(|c| [c.color.0 as u64 * c.pixels.len() as u64, c.color.1 as u64 * c.pixels.len() as u64, c.color.2 as u64 * c.pixels.len() as u64]).collect();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut seen = HashSet::new();
    for y in 0..h {
        for x in 0..w {
            let a = labels[y * w + x];
            if a == usize::MAX || clusters.get(a).is_none() { continue; }
            for (nx, ny) in [(x as i32 + 1, y as i32), (x as i32, y as i32 + 1)] {
                if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                let b = labels[ny as usize * w + nx as usize];
                if b == usize::MAX || b == a || clusters.get(b).is_none() { continue; }
                let key = (a.min(b), a.max(b));
                if seen.insert(key) { pairs.push(key); }
            }
        }
    }
    let mut parent: Vec<usize> = (0..clusters.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i { parent[i] = parent[parent[i]]; i = parent[i]; }
        i
    }
    loop {
        let mut changed = false;
        for &(a, b) in &pairs {
            let ra = find(&mut parent, a);
            let rb = find(&mut parent, b);
            if ra == rb { continue; }
            let distance = cluster_color_diff(&sums, &area, ra, rb);
            if distance > options.merge_diff { continue; }
            parent[rb] = ra;
            for k in 0..3 { sums[ra][k] += sums[rb][k]; }
            area[ra] += area[rb];
            changed = true;
        }
        if !changed { break; }
    }

    // good_min_area: absorb small roots into the most frequent neighbour root.
    let mut roots: HashMap<usize, Vec<usize>> = HashMap::new();
    for label in 0..clusters.len() {
        let root = find(&mut parent, label);
        roots.entry(root).or_default().push(label);
    }
    let mut root_area: HashMap<usize, usize> = HashMap::new();
    for (root, members) in &roots {
        root_area.insert(*root, members.iter().map(|m| area[*m]).sum());
    }
    let mut root_color: HashMap<usize, (u8, u8, u8)> = HashMap::new();
    for (root, members) in &roots {
        let mut sum = [0u64; 3];
        let mut count = 0u64;
        for member in members {
            sum[0] += sums[*member][0]; sum[1] += sums[*member][1]; sum[2] += sums[*member][2];
            count += area[*member] as u64;
        }
        if count > 0 { root_color.insert(*root, ((sum[0] / count) as u8, (sum[1] / count) as u8, (sum[2] / count) as u8)); }
    }
    for (root, members) in &roots {
        if root_area.get(root).copied().unwrap_or(0) >= options.good_min_area { continue; }
        let mut votes: HashMap<usize, usize> = HashMap::new();
        for member in members {
            for pixel in &clusters[*member].pixels {
                let x = (*pixel % w) as i32;
                let y = (*pixel / w) as i32;
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let nx = x + dx; let ny = y + dy;
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                    let other = find(&mut parent, labels[ny as usize * w + nx as usize]);
                    if other != *root { *votes.entry(other).or_default() += 1; }
                }
            }
        }
        if let Some((target, _)) = votes.into_iter().max_by_key(|(_, count)| *count) {
            parent[*root] = target;
        }
    }

    // Build final solid layers, bottom-to-top by area.
    let mut final_roots: HashMap<usize, Vec<usize>> = HashMap::new();
    for label in 0..clusters.len() {
        let root = find(&mut parent, label);
        final_roots.entry(root).or_default().push(label);
    }
    let mut layers = Vec::new();
    for (root, members) in final_roots {
        let mut mask = vec![false; n];
        let mut min_x = width; let mut min_y = height; let mut max_x = 0; let mut max_y = 0;
        let mut count = 0usize;
        let mut sum = [0u64; 3];
        for member in &members {
            for pixel in &clusters[*member].pixels {
                mask[*pixel] = true;
                let x = (*pixel as u32) % width;
                let y = (*pixel as u32) / width;
                min_x = min_x.min(x); min_y = min_y.min(y);
                max_x = max_x.max(x); max_y = max_y.max(y);
                count += 1;
                let p = image.get_pixel(x, y);
                sum[0] += p[0] as u64; sum[1] += p[1] as u64; sum[2] += p[2] as u64;
            }
        }
        let color = if count == 0 { (0, 0, 0) } else { ((sum[0] / count as u64) as u8, (sum[1] / count as u64) as u8, (sum[2] / count as u64) as u8) };
        layers.push(super::layers::Layer {
            label: root,
            color,
            mask,
            bbox: [min_x, min_y, max_x - min_x + 1, max_y - min_y + 1],
            area: count,
        });
    }
    layers.sort_by_key(|layer| std::cmp::Reverse(layer.area));
    layers
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn image_with(bands: &[(u32, u32, (u8, u8, u8))]) -> RgbaImage {
        let mut image = RgbaImage::from_pixel(64, 64, Rgba([255, 255, 255, 255]));
        for (x0, width, color) in bands {
            for y in 8..56 {
                for x in *x0..(*x0 + *width).min(64) {
                    image.put_pixel(x, y, Rgba([color.0, color.1, color.2, 255]));
                }
            }
        }
        image
    }

    #[test]
    fn clusters_three_color_bands() {
        let image = image_with(&[(4, 18, (220, 40, 40)), (24, 18, (40, 120, 220)), (46, 14, (40, 180, 80))]);
        let layers = cluster(&image, ClusterOptions { tolerance: 12.0, merge_diff: 12.0, good_min_area: 8 });
        assert!(layers.len() >= 3, "expected at least three color layers, got {}", layers.len());
        let covered = layers.iter().map(|layer| layer.mask.iter().filter(|v| **v).count()).max().unwrap_or(0);
        assert!(covered > 0);
    }

    #[test]
    fn merges_near_colors() {
        let image = image_with(&[(4, 26, (220, 40, 40)), (30, 26, (216, 44, 40))]);
        let layers = cluster(&image, ClusterOptions { tolerance: 8.0, merge_diff: 40.0, good_min_area: 4 });
        let foreground = layers.iter().filter(|layer| layer.color.0 > 180 && layer.color.1 < 100).count();
        assert_eq!(foreground, 1, "near-red bands should merge");
    }

    #[test]
    fn absorbs_small_patch() {
        let mut image = image_with(&[(4, 50, (200, 60, 60))]);
        for y in 28..31 { for x in 28..31 { image.put_pixel(x, y, Rgba([20, 20, 20, 255])); } }
        let layers = cluster(&image, ClusterOptions { tolerance: 8.0, merge_diff: 8.0, good_min_area: 12 });
        let dark = layers.iter().filter(|layer| layer.color.0 < 60).count();
        assert_eq!(dark, 0, "tiny dark patch should be absorbed");
    }
}
