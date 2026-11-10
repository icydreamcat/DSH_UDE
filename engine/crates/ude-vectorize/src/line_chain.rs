//! Line piece chaining at skeleton junctions.
//!
//! Skeleton tracing stops at every degree != 2 pixel, producing many short
//! strokes.  This module joins pieces whose endpoints meet and whose tangents
//! continue in roughly the same direction.

#[derive(Debug, Clone)]
pub struct LinePiece {
    pub points: Vec<[f32; 2]>,
    pub widths: Vec<f32>,
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn tangent(points: &[[f32; 2]], at_end: bool) -> Option<[f32; 2]> {
    if points.len() < 2 { return None; }
    let (a, b) = if at_end {
        (points[points.len() - 2], points[points.len() - 1])
    } else {
        (points[1], points[0])
    };
    let dx = b[0] - a[0]; let dy = b[1] - a[1];
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.0001 { None } else { Some([dx / len, dy / len]) }
}

/// Join pieces at shared/near endpoints when the tangent continues.
pub fn chain(pieces: Vec<LinePiece>, max_gap: f32, min_cos: f32) -> Vec<LinePiece> {
    let mut used = vec![false; pieces.len()];
    let mut out = Vec::new();
    for seed in 0..pieces.len() {
        if used[seed] { continue; }
        used[seed] = true;
        let mut points = pieces[seed].points.clone();
        let mut widths = pieces[seed].widths.clone();
        loop {
            if points.len() > 5000 { break; }
            let last = *points.last().unwrap_or(&[0.0, 0.0]);
            let dir = tangent(&points, true);
            let mut best: Option<(usize, bool, f32)> = None;
            for (index, piece) in pieces.iter().enumerate() {
                if used[index] || piece.points.len() < 2 { continue; }
                for at_start in [true, false] {
                    let endpoint = if at_start { piece.points[0] } else { *piece.points.last().unwrap() };
                    let gap = dist(last, endpoint);
                    if gap > max_gap { continue; }
                    let Some(other_dir) = tangent(&piece.points, !at_start).map(|d| [-d[0], -d[1]]) else { continue; };
                    let Some(dir) = dir else { continue; };
                    let cos = dir[0] * other_dir[0] + dir[1] * other_dir[1];
                    if cos < min_cos { continue; }
                    if best.map(|(_, _, c)| cos > c).unwrap_or(true) { best = Some((index, at_start, cos)); }
                }
            }
            let Some((index, at_start, _)) = best else { break; };
            used[index] = true;
            let piece = &pieces[index];
            let mut new_points = piece.points.clone();
            let mut new_widths = piece.widths.clone();
            if at_start {
                new_points.reverse();
                new_widths.reverse();
            }
            for (i, point) in new_points.into_iter().enumerate() {
                if i == 0 && dist(last, point) < 1.5 { }
                points.push(point);
                widths.push(new_widths.get(i).copied().unwrap_or(1.0));
            }
        }
        out.push(LinePiece { points, widths });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_collinear_pieces() {
        let pieces = vec![
            LinePiece { points: vec![[0.0, 0.0], [5.0, 0.0], [10.0, 0.0]], widths: vec![1.0; 3] },
            LinePiece { points: vec![[10.0, 0.0], [15.0, 0.0], [20.0, 0.0]], widths: vec![2.0; 3] },
        ];
        let out = chain(pieces, 1.5, 0.5);
        assert_eq!(out.len(), 1);
        assert!(out[0].points.len() >= 5);
    }

    #[test]
    fn does_not_join_perpendicular_pieces() {
        let pieces = vec![
            LinePiece { points: vec![[0.0, 0.0], [10.0, 0.0]], widths: vec![1.0; 2] },
            LinePiece { points: vec![[10.0, 0.0], [10.0, 10.0]], widths: vec![1.0; 2] },
        ];
        let out = chain(pieces, 1.5, 0.5);
        assert_eq!(out.len(), 2);
    }
}
