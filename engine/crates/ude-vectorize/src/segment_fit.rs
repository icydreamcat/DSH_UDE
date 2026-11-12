//! L6: fitted segment contract.
//!
//! A segment is fitted once; both adjacent faces consume the same geometry
//! (one reversed).  This module pins the endpoints and makes reversal exact.

#[derive(Debug, Clone)]
pub struct FittedSegment {
    pub points: Vec<[f32; 2]>,
}

impl FittedSegment {
    pub fn reversed(&self) -> Vec<[f32; 2]> {
        let mut points = self.points.clone();
        points.reverse();
        points
    }
}

pub fn fit(points: &[(i32, i32)], epsilon: f32) -> FittedSegment {
    let raw: Vec<[f32; 2]> = points.iter().map(|p| [p.0 as f32, p.1 as f32]).collect();
    fit_f32(&raw, epsilon)
}

pub fn fit_f32(points: &[[f32; 2]], epsilon: f32) -> FittedSegment {
    let raw = points.to_vec();
    if raw.len() > 2 && raw.first() == raw.last() {
        // Closed rings must not be simplified as an open polyline: first and
        // last are the same point, so open RDP collapses the whole ring.
        return FittedSegment { points: raw };
    }
    let simplified = rdp(&raw, epsilon.max(0.1));
    FittedSegment { points: if simplified.len() >= 2 { simplified } else { raw } }
}

fn rdp(points: &[[f32; 2]], epsilon: f32) -> Vec<[f32; 2]> {
    if points.len() <= 2 { return points.to_vec(); }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 { continue; }
        let (a, b) = (points[start], points[end]);
        let dx = b[0] - a[0]; let dy = b[1] - a[1];
        let denom = (dx * dx + dy * dy).sqrt().max(0.0001);
        let mut best = 0.0; let mut index = start;
        for i in start + 1..end {
            let p = points[i];
            let d = ((dy * p[0] - dx * p[1] + b[0] * a[1] - b[1] * a[0]) / denom).abs();
            if d > best { best = d; index = i; }
        }
        if best > epsilon {
            keep[index] = true;
            stack.push((start, index));
            stack.push((index, end));
        }
    }
    points.iter().enumerate().filter_map(|(i, p)| keep[i].then_some(*p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_are_pinned() {
        let points = vec![(0, 0), (1, 0), (2, 0), (3, 1), (4, 5)];
        let fitted = fit(&points, 0.5);
        assert_eq!(fitted.points.first().copied(), Some([0.0, 0.0]));
        assert_eq!(fitted.points.last().copied(), Some([4.0, 5.0]));
    }

    #[test]
    fn reverse_is_exact() {
        let points = vec![(0, 0), (2, 1), (5, 0)];
        let fitted = fit(&points, 0.5);
        let reversed = fitted.reversed();
        for (a, b) in fitted.points.iter().zip(reversed.iter().rev()) {
            assert_eq!(a, b);
        }
    }

    #[test]
    fn rectangle_corners_survive() {
        let points = vec![(0, 0), (10, 0), (10, 10), (0, 10)];
        let fitted = fit(&points, 0.8);
        assert_eq!(fitted.points.len(), 4);
        assert_eq!(fitted.points[0], [0.0, 0.0]);
        assert_eq!(fitted.points[1], [10.0, 0.0]);
        assert_eq!(fitted.points[2], [10.0, 10.0]);
        assert_eq!(fitted.points[3], [0.0, 10.0]);
    }
}
