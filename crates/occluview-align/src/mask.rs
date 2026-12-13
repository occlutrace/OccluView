//! The per-vertex exclusion mask: bytes that keep vertices out of matching and deviation statistics.

use glam::DVec3;
use rayon::prelude::{IndexedParallelIterator, ParallelIterator, ParallelSlice};

use crate::sample::vertex_at;
use crate::Rigid;

/// Whether every corner of one triangle is inside the mesh and unmasked; returns the region tag, always 0.
pub fn eligible_region(
    soup: crate::Soup<'_>,
    corners: [u32; 3],
    _policy: crate::RegionPolicy,
) -> Option<u16> {
    corners
        .iter()
        .all(|&corner| {
            (corner as usize) < soup.vertex_count() && !soup.is_excluded(corner as usize)
        })
        .then_some(0)
}

/// Mask value that keeps a vertex out of matching and deviation statistics.
pub const EXCLUDED: u8 = 1;
/// Mask value that keeps a vertex in matching and deviation statistics.
pub const INCLUDED: u8 = 0;

/// One brush dab applied by [`apply_brush`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskEdit {
    /// Brush centre in the posed (world) frame.
    pub center: DVec3,
    /// Brush radius in millimetres.
    pub radius_mm: f64,
    /// True clears exclusion inside the brush, false sets it.
    pub erase: bool,
}

const VERTICES_PER_CHUNK: usize = 8_192;

/// Apply one dab in the posed frame, appending changed vertices to `touched` in ascending order; returns the number changed.
pub fn apply_brush(
    mask: &mut [u8],
    positions: &[f32],
    pose: Rigid,
    edit: &MaskEdit,
    touched: &mut Vec<u32>,
) -> usize {
    if !edit.center.is_finite() || !edit.radius_mm.is_finite() || edit.radius_mm <= 0.0 {
        return 0;
    }
    let target = if edit.erase { INCLUDED } else { EXCLUDED };
    let hits: Vec<Vec<u32>> = mask
        .par_chunks(VERTICES_PER_CHUNK)
        .enumerate()
        .map(|(chunk, slots)| {
            let base = chunk * VERTICES_PER_CHUNK;
            let mut local = Vec::new();
            for (offset, slot) in slots.iter().enumerate() {
                if *slot == target {
                    continue;
                }
                let vertex = base + offset;
                let Some(position) = vertex_at(positions, vertex) else {
                    continue;
                };
                let relative = (pose.apply(position) - edit.center) / edit.radius_mm;
                if relative.length_squared() <= 1.0 {
                    if let Ok(index) = u32::try_from(vertex) {
                        local.push(index);
                    }
                }
            }
            local
        })
        .collect();

    let mut changed = 0usize;
    for chunk in &hits {
        for index in chunk {
            let Some(slot) = mask.get_mut(*index as usize) else {
                continue;
            };
            *slot = target;
            touched.push(*index);
            changed += 1;
        }
    }
    changed
}

/// Set every vertex to `EXCLUDED` or `INCLUDED`.
pub fn set_all(mask: &mut [u8], excluded: bool) {
    let value = if excluded { EXCLUDED } else { INCLUDED };
    for slot in mask.iter_mut() {
        *slot = value;
    }
}

/// Swap excluded and included on every vertex.
pub fn invert(mask: &mut [u8]) {
    for slot in mask.iter_mut() {
        *slot = if *slot == INCLUDED {
            EXCLUDED
        } else {
            INCLUDED
        };
    }
}

#[cfg(test)]
#[path = "mask_tests.rs"]
mod tests;
