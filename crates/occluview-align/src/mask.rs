//! The per-vertex exclusion mask: bytes that keep vertices out of matching
//! and out of the deviation statistics.
//!
//! `positions` are in the mesh's own frame. `MaskEdit::center` is in the posed
//! frame, and `pose` maps mesh coordinates into that frame. When the mask and
//! `positions` differ in length, only vertices present in both are touched.

use glam::DVec3;
use rayon::prelude::{IndexedParallelIterator, ParallelIterator, ParallelSlice};

use crate::sample::vertex_at;
use crate::Rigid;

/// Registration eligibility of one triangle: all three corners must be inside
/// the mesh and unmasked. Returns `Some(0)` when eligible; the value is a
/// region tag and is currently always 0.
///
/// `RegionPolicy` is not applied: `ReferenceRoi` and `AllEligible` select the
/// same triangles.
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

/// The mask byte meaning "excluded from matching".
pub const EXCLUDED: u8 = 1;
/// The mask byte meaning "included in matching".
pub const INCLUDED: u8 = 0;

/// One brush dab in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskEdit {
    /// Brush centre in the posed (world) frame.
    pub center: DVec3,
    /// Brush radius in millimetres.
    pub radius_mm: f64,
    /// Erase instead of paint.
    pub erase: bool,
}

/// Vertices per parallel chunk.
const VERTICES_PER_CHUNK: usize = 8_192;

/// Apply one dab, appending the changed vertex indices to `touched` in
/// ascending order. Returns the number of mask bytes changed.
///
/// Vertices are transformed by `pose` before the radius test, so `edit` is
/// in the posed frame. A non-finite or non-positive brush changes nothing.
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

/// Set every byte to `EXCLUDED` or `INCLUDED`: the "fit nowhere" and
/// "fit everywhere" commands.
pub fn set_all(mask: &mut [u8], excluded: bool) {
    let value = if excluded { EXCLUDED } else { INCLUDED };
    for slot in mask.iter_mut() {
        *slot = value;
    }
}

/// Flip every mask byte.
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
