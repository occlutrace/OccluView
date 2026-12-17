//! Geometry caches: flat vertex arrays, triangle indices and painted vertex buffers,
//! keyed by geometry or pose.

use std::sync::Arc;

use glam::{Affine3A, Vec3};
use rayon::prelude::{IndexedParallelIterator, ParallelIterator, ParallelSlice, ParallelSliceMut};

use occluview_core::{Mesh, SceneMesh, Vertex};

use crate::ui::palette::RGBA_CHANNELS;

const SLOTS: usize = 4;

/// Bits rotated between transform columns in the cache key hash.
const KEY_ROTATE_BITS: u32 = 7;

/// Multiplier that mixes each affine column into the geometry cache key.
const KEY_HASH_MULTIPLIER: u64 = 0x9E37_79B9_7F4A_7C15;

/// Stable hash key for an affine transform's columns.
pub fn transform_key(transform: Affine3A) -> u64 {
    let mut key = 0u64;
    for value in transform.to_cols_array() {
        key = key
            .rotate_left(KEY_ROTATE_BITS)
            .wrapping_add(u64::from(value.to_bits()))
            .wrapping_mul(KEY_HASH_MULTIPLIER);
    }
    key
}

type Entries<K, T> = Vec<(K, Arc<T>)>;

/// Per-geometry caches of flat vertex positions and triangle indices.
#[derive(Default)]
pub struct AlignGeometry {
    local: Entries<u64, Vec<f32>>,
    world: Entries<(u64, u64), Vec<f32>>,
    indices: Entries<u64, Vec<u32>>,
}

impl AlignGeometry {
    /// Vertex positions as flat xyz triples in layer-local millimeters.
    pub fn local_positions(&mut self, entry: &SceneMesh) -> Arc<Vec<f32>> {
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

    /// Vertex positions as flat xyz triples in world millimeters at the mesh pose.
    pub fn world_positions(&mut self, entry: &SceneMesh) -> Arc<Vec<f32>> {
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

    /// Triangle indices for the mesh geometry.
    pub fn indices(&mut self, entry: &SceneMesh) -> Arc<Vec<u32>> {
        let key = entry.mesh.geometry_id();
        remember_keyed(&mut self.indices, key, || entry.mesh.indices().to_vec())
    }

    /// Drop every cached array.
    pub fn clear(&mut self) {
        self.local.clear();
        self.world.clear();
        self.indices.clear();
    }
}

/// Return the array cached under `key`, or build it; drops the least recently used past `SLOTS`.
fn remember_keyed<K: PartialEq + Copy, T, F: FnOnce() -> T>(
    entries: &mut Entries<K, T>,
    key: K,
    make: F,
) -> Arc<T> {
    if let Some(at) = entries.iter().position(|(cached, _)| *cached == key) {
        let hit = entries.remove(at);
        let shared = Arc::clone(&hit.1);
        entries.insert(0, hit);
        return shared;
    }
    let fresh = Arc::new(make());
    entries.insert(0, (key, Arc::clone(&fresh)));
    entries.truncate(SLOTS);
    fresh
}

#[derive(Default)]
struct PaintedSlot {
    geometry: Option<u64>,
    vertices: Vec<Vertex>,
}

/// Painted copies of two meshes, so both scans of a pair can hold a mark overlay.
#[derive(Default)]
pub struct PaintedVertexCache {
    slots: [PaintedSlot; 2],
}

impl PaintedVertexCache {
    /// Slot holding `mesh`. Prefers this geometry, then an empty slot, then 0.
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

    /// Vertices carrying `colors`; `None` if the map does not describe this mesh.
    pub fn repaint(&mut self, mesh: &Mesh, colors: &[[u8; RGBA_CHANNELS]]) -> Option<&[Vertex]> {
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

    /// Rewrite only the vertices in `touched`; `None` if the map or an index is invalid.
    pub fn patch(
        &mut self,
        mesh: &Mesh,
        colors: &[[u8; RGBA_CHANNELS]],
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

    /// Whether a painted slot already holds this mesh at `count` vertices.
    pub fn has_slot_for(&self, mesh: &Mesh, count: usize) -> bool {
        let id = mesh.geometry_id();
        self.slots
            .iter()
            .any(|slot| slot.geometry == Some(id) && slot.vertices.len() == count)
    }

    /// Drop all painted slots.
    pub fn clear(&mut self) {
        self.slots = Default::default();
    }
}

#[cfg(test)]
mod tests;
