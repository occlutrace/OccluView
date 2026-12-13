//! Scene graph: placed meshes plus scene-wide display state. Loaders produce
//! meshes, the app composes the scene, the renderer consumes it.

mod id;
mod material;
mod mesh_entry;
mod picking;

#[cfg(test)]
mod tests;

pub use id::SceneMeshId;
pub use material::{DEFAULT_COLORED_MESH_TINT, DEFAULT_UNTEXTURED_MESH_TINT};
pub use mesh_entry::{OverlayKind, SceneMesh};
pub use picking::ScenePickHit;

use crate::Aabb;
use glam::{Affine3A, Vec3};
use material::srgb_to_linear;

#[derive(Clone, Debug)]
pub struct Scene {
    meshes: Vec<SceneMesh>,
    /// Scene-wide background colour, linear sRGB.
    pub background: [f32; 4],
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            meshes: Vec::new(),
            background: srgb_to_linear([0.039, 0.039, 0.039, 1.0]),
        }
    }
}

impl Scene {
    #[inline]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn add(&mut self, entry: SceneMesh) -> usize {
        let i = self.meshes.len();
        self.meshes.push(entry);
        i
    }

    /// Insert at `index`, clamping out-of-range values to append.
    #[inline]
    pub fn insert(&mut self, index: usize, entry: SceneMesh) -> usize {
        let index = index.min(self.meshes.len());
        self.meshes.insert(index, entry);
        index
    }

    /// Append every entry from `other`; this scene's order and settings are kept.
    #[inline]
    pub fn append_scene(&mut self, other: Scene) {
        self.meshes.extend(other.meshes);
    }

    #[inline]
    pub fn remove(&mut self, index: usize) -> Option<SceneMesh> {
        if index < self.meshes.len() {
            Some(self.meshes.remove(index))
        } else {
            None
        }
    }

    #[inline]
    #[must_use]
    pub fn meshes(&self) -> &[SceneMesh] {
        &self.meshes
    }

    #[inline]
    pub fn meshes_mut(&mut self) -> &mut [SceneMesh] {
        &mut self.meshes
    }

    /// Estimated memory for this scene's layers and rendering. A mesh shared by
    /// several layers is counted once per layer.
    #[must_use]
    pub fn estimated_memory_bytes(&self) -> u64 {
        let entries = self
            .meshes
            .capacity()
            .saturating_mul(size_of::<SceneMesh>());
        let entry_bytes = u64::try_from(entries).unwrap_or(u64::MAX);
        self.meshes.iter().fold(entry_bytes, |total, mesh| {
            total
                .saturating_add(mesh.estimated_memory_bytes())
                .saturating_add(mesh.mesh.estimated_gpu_memory_bytes(true))
        })
    }

    #[inline]
    #[must_use]
    pub fn visible_count(&self) -> usize {
        self.meshes.iter().filter(|m| m.visible).count()
    }
}

impl Scene {
    /// Bounding box of all visible meshes, transformed. Returns [`Aabb::EMPTY`]
    /// when there are none.
    #[must_use]
    pub fn bbox(&self) -> Aabb {
        self.meshes
            .iter()
            .filter(|m| m.visible)
            .map(|entry| transform_bbox(entry.mesh.bbox_cached(), entry.transform))
            .fold(Aabb::EMPTY, Aabb::enclose_box)
    }
}

/// The axis-aligned box enclosing `bbox`'s transformed corners. Rotation grows
/// the box, which is conservative and expected.
fn transform_bbox(bbox: Aabb, t: Affine3A) -> Aabb {
    // EMPTY corners are infinite, so keep it as the fold identity.
    if bbox.is_empty() {
        return Aabb::EMPTY;
    }
    let corners = [
        bbox.min,
        Vec3::new(bbox.min.x, bbox.min.y, bbox.max.z),
        Vec3::new(bbox.min.x, bbox.max.y, bbox.min.z),
        Vec3::new(bbox.min.x, bbox.max.y, bbox.max.z),
        Vec3::new(bbox.max.x, bbox.min.y, bbox.min.z),
        Vec3::new(bbox.max.x, bbox.min.y, bbox.max.z),
        Vec3::new(bbox.max.x, bbox.max.y, bbox.min.z),
        bbox.max,
    ];
    corners
        .into_iter()
        .map(|c| t.transform_point3(c))
        .fold(Aabb::EMPTY, Aabb::enclose_point)
}
