//! P1: gradient-aware region merge.
//!
//! Two adjacent regions are merged only if their combined pixels are still
//! well explained by one linear colour plane, and their mean colours are close.
//! This is stricter than a mean-colour diff and avoids merging two different
//! smooth gradients that happen to meet at similar averages.

use image::RgbaImage;

#[derive(Debug, Clone)]
pub struct GradientMergeOptions {
    pub max_mean_diff: f32,
    pub max_residual: f32,
}

impl Default for GradientMergeOptions {
    fn default() -> Self {
        Self { max_mean_diff: 120.0, max_residual: 12.0 }
    }
}

#[derive(Clone)]
struct Stats {
    n: f64,
    sx: f64, sy: f64, sxx: f64, sxy: f64, syy: f64,
    sc: [f64; 3], scx: [f64; 3], scy: [f64; 3], svv: [f64; 3],
}

impl Stats {
    fn new() -> Self {
        Self { n: 0.0, sx: 0.0, sy: 0.0, sxx: 0.0, sxy: 0.0, syy: 0.0, sc: [0.0; 3], scx: [0.0; 3], scy: [0.0; 3], svv: [0.0; 3] }
    }
    fn add(&mut self, x: f64, y: f64, c: [f64; 3]) {
        self.n += 1.0; self.sx += x; self.sy += y;
        self.sxx += x * x; self.sxy += x * y; self.syy += y * y;
        for k in 0..3 { self.sc[k] += c[k]; self.scx[k] += c[k] * x; self.scy[k] += c[k] * y; self.svv[k] += c[k] * c[k]; }
    }
    fn merge(&self, other: &Stats) -> Stats {
        let mut out = self.clone();
        out.n += other.n; out.sx += other.sx; out.sy += other.sy;
        out.sxx += other.sxx; out.sxy += other.sxy; out.syy += other.syy;
        for k in 0..3 { out.sc[k] += other.sc[k]; out.scx[k] += other.scx[k]; out.scy[k] += other.scy[k]; out.svv[k] += other.svv[k]; }
        out
    }
    fn mean(&self) -> [f64; 3] {
        if self.n == 0.0 { return [0.0; 3]; }
        [self.sc[0] / self.n, self.sc[1] / self.n, self.sc[2] / self.n]
    }
    fn residual(&self) -> f64 {
        if self.n < 4.0 { return f64::MAX; }
        let a = [[self.n, self.sx, self.sy], [self.sx, self.sxx, self.sxy], [self.sy, self.sxy, self.syy]];
        let mut total = 0.0;
        for k in 0..3 {
            let b = [self.sc[k], self.scx[k], self.scy[k]];
            let Some(p) = solve3(a, b) else { return f64::MAX; };
            let explained = p[0] * self.sc[k] + p[1] * self.scx[k] + p[2] * self.scy[k];
            total += (self.svv[k] - explained).max(0.0);
        }
        (total / self.n.max(1.0)).sqrt()
    }
}

fn solve3(a: [[f64; 3]; 3], b: [f64; 3]) -> Option<[f64; 3]> {
    let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
        - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
        + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
    if det.abs() < 1e-9 { return None; }
    let mut out = [0.0; 3];
    for col in 0..3 {
        let mut m = a;
        for row in 0..3 { m[row][col] = b[row]; }
        let d = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        out[col] = d / det;
    }
    Some(out)
}

pub fn merge(
    labels: &[usize],
    colors: &[(u8, u8, u8)],
    image: &RgbaImage,
    width: u32,
    height: u32,
    options: &GradientMergeOptions,
) -> (Vec<usize>, Vec<(u8, u8, u8)>, usize) {
    let w = width as usize;
    let mut stats: std::collections::HashMap<usize, Stats> = std::collections::HashMap::new();
    for y in 0..height as usize {
        for x in 0..w {
            let label = labels[y * w + x];
            if label == usize::MAX { continue; }
            let p = image.get_pixel(x as u32, y as u32);
            stats.entry(label).or_insert_with(Stats::new).add(x as f64, y as f64, [p[0] as f64, p[1] as f64, p[2] as f64]);
        }
    }
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for y in 0..height as usize {
        for x in 0..w {
            let a = labels[y * w + x];
            if a == usize::MAX { continue; }
            for (nx, ny) in [(x as i32 + 1, y as i32), (x as i32, y as i32 + 1)] {
                if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 { continue; }
                let b = labels[ny as usize * w + nx as usize];
                if b == usize::MAX || a == b { continue; }
                let key = (a.min(b), a.max(b));
                if seen.insert(key) { pairs.push(key); }
            }
        }
    }
    let mut parent: Vec<usize> = (0..colors.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i { parent[i] = parent[parent[i]]; i = parent[i]; }
        i
    }
    let mut merged = 0usize;
    loop {
        let mut changed = false;
        for &(a, b) in &pairs {
            let ra = find(&mut parent, a);
            let rb = find(&mut parent, b);
            if ra == rb { continue; }
            let (Some(sa), Some(sb)) = (stats.get(&ra), stats.get(&rb)) else { continue; };
            let ma = sa.mean(); let mb = sb.mean();
            let mean_diff = (ma[0] - mb[0]).abs() + (ma[1] - mb[1]).abs() + (ma[2] - mb[2]).abs();
            if mean_diff > options.max_mean_diff as f64 { continue; }
            let combined = sa.merge(sb);
            if combined.residual() > options.max_residual as f64 { continue; }
            parent[rb] = ra;
            stats.insert(ra, combined);
            merged += 1;
            changed = true;
        }
        if !changed { break; }
    }
    let mut remap = vec![usize::MAX; colors.len()];
    let mut new_colors = Vec::new();
    for label in 0..colors.len() {
        let root = find(&mut parent, label);
        if remap[root] == usize::MAX { remap[root] = new_colors.len(); new_colors.push(colors[label]); }
        remap[label] = remap[root];
    }
    let mut new_labels = labels.to_vec();
    for label in &mut new_labels { if *label != usize::MAX { *label = remap[*label]; } }
    (new_labels, new_colors, merged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn merges_two_halves_of_one_linear_gradient() {
        let mut image = RgbaImage::new(10, 4);
        for y in 0..4 { for x in 0..10 { image.put_pixel(x, y, Rgba([(20 + x * 20) as u8, 80, 160, 255])); } }
        let mut labels = vec![0usize; 40];
        for y in 0..4 { for x in 5..10 { labels[y * 10 + x] = 1; } }
        let colors = vec![(100u8, 80u8, 160u8), (160u8, 80u8, 160u8)];
        let (merged, new_colors, count) = merge(&labels, &colors, &image, 10, 4, &GradientMergeOptions::default());
        assert!(count >= 1, "gradient halves should merge");
        assert_eq!(new_colors.len(), 1);
        assert!(merged.iter().all(|label| *label == 0));
    }

    #[test]
    fn does_not_merge_two_distinct_flat_regions() {
        let mut image = RgbaImage::from_pixel(10, 4, Rgba([220, 30, 30, 255]));
        for y in 0..4 { for x in 5..10 { image.put_pixel(x, y, Rgba([30, 30, 220, 255])); } }
        let mut labels = vec![0usize; 40];
        for y in 0..4 { for x in 5..10 { labels[y * 10 + x] = 1; } }
        let colors = vec![(220u8, 30u8, 30u8), (30u8, 30u8, 220u8)];
        let (_, new_colors, count) = merge(&labels, &colors, &image, 10, 4, &GradientMergeOptions::default());
        assert_eq!(count, 0);
        assert_eq!(new_colors.len(), 2);
    }
}
