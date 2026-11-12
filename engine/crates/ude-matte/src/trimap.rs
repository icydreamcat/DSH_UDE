//! Adobe-style trimap from an initial selection.
//!
//! Select and Mask does not ask for a huge foreground polygon.  It starts from
//! a selection boundary and builds a narrow unknown band around it:
//!   erode(selection) -> foreground
//!   dilate(selection) outside -> background
//!   band between -> unknown

use crate::TrimapValue;

fn erode(mask: &[bool], width: usize, height: usize, radius: usize) -> Vec<bool> {
    if radius == 0 { return mask.to_vec(); }
    let mut out = vec![false; mask.len()];
    for y in 0..height {
        for x in 0..width {
            let mut keep = true;
            'window: for dy in -(radius as isize)..=(radius as isize) {
                for dx in -(radius as isize)..=(radius as isize) {
                    let nx = x as isize + dx; let ny = y as isize + dy;
                    if nx < 0 || ny < 0 || nx >= width as isize || ny >= height as isize { keep = false; break 'window; }
                    if !mask[ny as usize * width + nx as usize] { keep = false; break 'window; }
                }
            }
            out[y * width + x] = keep;
        }
    }
    out
}

fn dilate(mask: &[bool], width: usize, height: usize, radius: usize) -> Vec<bool> {
    if radius == 0 { return mask.to_vec(); }
    let mut out = vec![false; mask.len()];
    for y in 0..height {
        for x in 0..width {
            let mut hit = false;
            'window: for dy in -(radius as isize)..=(radius as isize) {
                for dx in -(radius as isize)..=(radius as isize) {
                    let nx = x as isize + dx; let ny = y as isize + dy;
                    if nx < 0 || ny < 0 || nx >= width as isize || ny >= height as isize { continue; }
                    if mask[ny as usize * width + nx as usize] { hit = true; break 'window; }
                }
            }
            out[y * width + x] = hit;
        }
    }
    out
}

/// Build a trimap around an initial selection.  `band` is the unknown-band
/// radius in pixels.  This is the structural input for Refine-Edge-style matte.
pub fn trimap_from_mask(mask: &[bool], width: usize, height: usize, band: usize) -> Vec<TrimapValue> {
    assert_eq!(mask.len(), width * height);
    let inner = erode(mask, width, height, band);
    let outer = dilate(mask, width, height, band);
    let mut trimap = vec![TrimapValue::Unknown; mask.len()];
    for i in 0..mask.len() {
        if inner[i] {
            trimap[i] = TrimapValue::Foreground;
        } else if !outer[i] {
            trimap[i] = TrimapValue::Background;
        }
    }
    trimap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_band_becomes_unknown() {
        let width = 24; let height = 24;
        let mut mask = vec![false; width * height];
        for y in 6..18 { for x in 6..18 { mask[y * width + x] = true; } }
        let trimap = trimap_from_mask(&mask, width, height, 2);
        assert_eq!(trimap[12 * width + 12], TrimapValue::Foreground);
        assert_eq!(trimap[0], TrimapValue::Background);
        assert_eq!(trimap[6 * width + 12], TrimapValue::Unknown);
    }

    #[test]
    fn thin_selection_keeps_a_foreground_core() {
        let width = 20; let height = 20;
        let mut mask = vec![false; width * height];
        for y in 8..12 { for x in 2..18 { mask[y * width + x] = true; } }
        let trimap = trimap_from_mask(&mask, width, height, 1);
        assert!(trimap.iter().any(|v| *v == TrimapValue::Foreground));
        assert!(trimap.iter().any(|v| *v == TrimapValue::Unknown));
        assert!(trimap.iter().any(|v| *v == TrimapValue::Background));
    }
}
