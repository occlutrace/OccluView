//! Cached flat arrays and painted vertices for align and overlay jobs.
//!
//! Caches are keyed by geometry identity (and pose for world positions), never
//! by layer id. A sculpt mints a fresh geometry id so these caches can tell the
//! surface moved under them.

use std::sync::Arc;

use glam::{Affine3A, Vec3};
use occluview_core::{Mesh, SceneMesh, Vertex};
use rayon::prelude::{IndexedParallelIterator, ParallelIterator, ParallelSlice, ParallelSliceMut};

/// Number of arrays cached per kind; two layers each in local and world coordinates.
const SLOTS: usize = 4;

/// A cheap identity for a transform, so a cached array is reused only while the
/// layer really has not moved.
pub(crate) fn transform_key(transform: Affine3A) -> u64 {
    let mut key = 0u64;
    for value in transform.to_cols_array() {
        key = key
            .rotate_left(7)
            .wrapping_add(u64::from(value.to_bits()))
            .wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    key
}

/// One remembered array and what it was built from.
type Slot<K, T> = Vec<(K, Arc<T>)>;

/// Flat position and index arrays for the align worker, cached by the geometry
/// and pose they were built from.
#[derive(Default)]
pub(crate) struct AlignGeometry {
    /// Positions in a layer's own local frame, keyed by geometry identity.
    local: Slot<u64, Vec<f32>>,
    /// Positions posed into world, keyed by geometry identity and pose.
    world: Slot<(u64, u64), Vec<f32>>,
    /// Triangle indices, keyed by geometry identity.
    indices: Slot<u64, Vec<u32>>,
}

impl AlignGeometry {
    /// A layer's vertex positions in its own local frame.
    pub(crate) fn local_positions(&mut self, entry: &SceneMesh) -> Arc<Vec<f32>> {
        let key = entry.mesh.geometry_id();
        remember_keyed(&mut self.local, key, || {
            entry
                .mesh
                .vertices()
                .iter()
                .flat_map(|vertex| vertex.position)
                .collect()
        })
    }

    /// A layer's vertex positions posed into world.
    pub(crate) fn world_positions(&mut self, entry: &SceneMesh) -> Arc<Vec<f32>> {
        let key = (entry.mesh.geometry_id(), transform_key(entry.transform));
        remember_keyed(&mut self.world, key, || {
            entry
                .mesh
                .vertices()
                .iter()
                .flat_map(|vertex| {
                    entry
                        .transform
                        .transform_point3(Vec3::from_array(vertex.position))
                        .to_array()
                })
                .collect()
        })
    }

    /// A layer's triangle indices.
    pub(crate) fn indices(&mut self, entry: &SceneMesh) -> Arc<Vec<u32>> {
        let key = entry.mesh.geometry_id();
        remember_keyed(&mut self.indices, key, || entry.mesh.indices().to_vec())
    }

    /// Drop every cached array.
    pub(crate) fn clear(&mut self) {
        self.local.clear();
        self.world.clear();
        self.indices.clear();
    }
}

/// Return the array already cached under `key`, or build and remember it.
///
/// Most-recently-used first: the oldest entry is dropped once `SLOTS` is reached.
fn remember_keyed<K: PartialEq + Copy, T, F: FnOnce() -> T>(
    slots: &mut Slot<K, T>,
    key: K,
    make: F,
) -> Arc<T> {
    if let Some(at) = slots.iter().position(|(cached, _)| *cached == key) {
        let hit = slots.remove(at);
        let shared = Arc::clone(&hit.1);
        slots.insert(0, hit);
        return shared;
    }
    let fresh = Arc::new(make());
    slots.insert(0, (key, Arc::clone(&fresh)));
    slots.truncate(SLOTS);
    fresh
}

/// One layer's vertices, held with whatever colours are currently on it.
#[derive(Default)]
struct PaintedSlot {
    /// Which geometry the positions, normals, and UVs below came from.
    geometry: Option<u64>,
    /// The layer's vertices, with the overlay colour written over each.
    vertices: Vec<Vertex>,
}

/// Whole-vertex arrays for overlay uploads, reused across re-colours.
///
/// Two slots cover both meshes of an alignment.
#[derive(Default)]
pub(crate) struct PaintedVertexCache {
    slots: [PaintedSlot; 2],
}

impl PaintedVertexCache {
    /// The slot holding `mesh`, made ready to carry `count` colours.
    ///
    /// Prefers the slot that already holds this geometry, then an empty slot,
    /// then slot 0 (evicting its contents).
    fn slot_for(&mut self, mesh: &Mesh, count: usize) -> &mut PaintedSlot {
        let id = mesh.geometry_id();
        let at = self
            .slots
            .iter()
            .position(|slot| slot.geometry == Some(id))
            .or_else(|| self.slots.iter().position(|slot| slot.geometry.is_none()))
            .unwrap_or(0);
        let slot = &mut self.slots[at];
        if slot.geometry != Some(id) || slot.vertices.len() != count {
            slot.vertices.clear();
            slot.vertices.extend_from_slice(mesh.vertices());
            slot.geometry = Some(id);
        }
        slot
    }

    /// The layer's vertices carrying `colors`, or `None` if the map does not
    /// describe this mesh.
    pub(crate) fn repaint(&mut self, mesh: &Mesh, colors: &[[u8; 4]]) -> Option<&[Vertex]> {
        // Chunk size large enough that per-element iterator overhead disappears.
        const CHUNK: usize = 16_384;

        if mesh.vertices().len() != colors.len() {
            return None;
        }
        let slot = self.slot_for(mesh, colors.len());
        slot.vertices
            .par_chunks_mut(CHUNK)
            .zip(colors.par_chunks(CHUNK))
            .for_each(|(vertices, colors)| {
                for (vertex, color) in vertices.iter_mut().zip(colors) {
                    vertex.color = *color;
                }
            });
        Some(&slot.vertices)
    }

    /// Rewrite only the vertices in `touched`, reusing the cached array; returns `None` if the map or an index is invalid.
    pub(crate) fn patch(
        &mut self,
        mesh: &Mesh,
        colors: &[[u8; 4]],
        touched: &[u32],
    ) -> Option<&[Vertex]> {
        if mesh.vertices().len() != colors.len() {
            return None;
        }
        if touched
            .iter()
            .any(|index| usize::try_from(*index).map_or(true, |at| at >= mesh.vertices().len()))
        {
            return None;
        }
        let slot = self.slot_for(mesh, colors.len());
        for index in touched {
            let at = *index as usize;
            let (Some(vertex), Some(color)) = (slot.vertices.get_mut(at), colors.get(at)) else {
                return None;
            };
            vertex.color = *color;
        }
        Some(&slot.vertices)
    }

    /// Whether this mesh already has a slot ready to be patched. A patch onto a
    /// slot that has to be rebuilt first is not a saving, so the caller repaints
    /// instead.
    pub(crate) fn has_slot_for(&self, mesh: &Mesh, count: usize) -> bool {
        let id = mesh.geometry_id();
        self.slots
            .iter()
            .any(|slot| slot.geometry == Some(id) && slot.vertices.len() == count)
    }

    /// Drop the arrays when the overlay is removed.
    pub(crate) fn clear(&mut self) {
        self.slots = Default::default();
    }
}

#[cfg(test)]
#[path = "geometry_cache_tests.rs"]
mod tests;

