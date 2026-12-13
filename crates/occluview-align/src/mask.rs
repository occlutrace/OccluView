//! The per-vertex exclusion mask: bytes that keep vertices out of matching and out
//! of the deviation statistics. `positions` are in the mesh frame; `MaskEdit::center`
//! is in the posed frame. When lengths differ, only shared vertices are touched.

use glam::DVec3;
use rayon::prelude::{IndexedParallelIterator, ParallelIterator, ParallelSlice};

use crate::sample::vertex_at;
use crate::Rigid;

/// Whether every corner of one triangle is inside the mesh and unmasked.
/// Returns the region tag, always 0; `RegionPolicy` is not applied.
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

pub const EXCLUDED: u8 = 1;
pub const INCLUDED: u8 = 0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskEdit {
    /// Brush centre in the posed (world) frame.
    pub center: DVec3,
    /// Brush radius in millimetres.
    pub radius_mm: f64,
    pub erase: bool,
}

const VERTICES_PER_CHUNK: usize = 8_192;

/// Apply one dab in the posed frame, appending changed vertices to `touched` in
/// ascending order. Returns the number of bytes changed; an invalid brush changes nothing.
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

/// Set every byte to `EXCLUDED` or `INCLUDED`.
pub fn set_all(mask: &mut [u8], excluded: bool) {
    let value = if excluded { EXCLUDED } else { INCLUDED };
    for slot in mask.iter_mut() {
        *slot = value;
    }
}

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
