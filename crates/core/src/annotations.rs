//! Annotations: strokes the user draws over the texture to show Claude something ("a stripe
//! along this", "the logo here"). Kept with the livery, never in its export.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    pub id: u32,
    /// Texture points, in the order drawn.
    pub points: Vec<[f32; 2]>,
}

/// Id for a new annotation.
pub fn next_id(list: &[Annotation]) -> u32 {
    list.iter().map(|a| a.id).max().unwrap_or(0) + 1
}

/// The points of a stroke with those that add nothing (within `tolerance` texels of the line
/// through their neighbours) left out (Douglas-Peucker).
pub fn simplify(points: &[[f32; 2]], tolerance: f32) -> Vec<[f32; 2]> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (pa, pb) = (points[a], points[b]);
        let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
        let len = (dx * dx + dy * dy).sqrt();
        let (mut far, mut at) = (0.0f32, 0);
        for (i, p) in points.iter().enumerate().take(b).skip(a + 1) {
            let d = if len > 0.0 {
                ((p[0] - pa[0]) * dy - (p[1] - pa[1]) * dx).abs() / len
            } else {
                ((p[0] - pa[0]).powi(2) + (p[1] - pa[1]).powi(2)).sqrt()
            };
            if d > far {
                (far, at) = (d, i);
            }
        }
        if far > tolerance {
            keep[at] = true;
            stack.push((a, at));
            stack.push((at, b));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(p, k)| k.then_some(*p))
        .collect()
}

/// Length of a stroke, in texels.
pub fn length(points: &[[f32; 2]]) -> f32 {
    points
        .windows(2)
        .map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stroke_keeps_its_corners_only() {
        let mut pts: Vec<[f32; 2]> = (0..=50).map(|i| [i as f32, 0.2 * (i % 2) as f32]).collect();
        pts.extend((1..=30).map(|i| [50.0, i as f32]));
        let s = simplify(&pts, 1.0);
        assert_eq!(s, vec![[0.0, 0.0], [50.0, 0.0], [50.0, 30.0]]);
        assert_eq!(length(&s), 80.0);
        assert_eq!(next_id(&[]), 1);
    }
}
