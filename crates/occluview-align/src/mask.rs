//! Per-vertex exclusion mask: one byte per vertex, nonzero excludes it from matching and statistics.

use glam::DVec3;
use rayon::prelude::{IndexedParallelIterator, ParallelIterator, ParallelSlice};

use crate::sample::vertex_at;
use crate::Rigid;

/// Mask value that excludes a vertex from matching and statistics.
pub const EXCLUDED: u8 = 1;

/// Mask value that includes a vertex in matching and statistics.
pub const INCLUDED: u8 = 0;

/// One brush dab applied by [`apply_brush`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskEdit {
    /// Brush center in the posed (world) frame, in millimeters; a non-finite value makes the dab a no-op.
    pub center: DVec3,
    /// Brush radius in millimeters; the dab does nothing unless it is finite and positive.
    pub radius_mm: f64,
    /// True clears exclusion for vertices at or inside the brush, false excludes them.
    pub erase: bool,
}

const VERTICES_PER_CHUNK: usize = 8_192;

/// Applies one dab in the posed frame; appends changed vertex indices to `touched` in
/// ascending order without clearing it and returns their count. The radius is inclusive;
/// vertices without a finite posed position or already at the target are skipped, and a
/// non-finite center or radius, or a radius at or below zero, changes nothing.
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

/// Set every vertex to `EXCLUDED` when `excluded` is true, `INCLUDED` otherwise.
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
