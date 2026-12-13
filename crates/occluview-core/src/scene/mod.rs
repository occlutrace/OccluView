//! The scene graph. [`Scene`] holds the placed meshes plus scene-wide display
//! state; loaders produce meshes, the app composes the scene, the renderer
//! consumes it. The dental case is two meshes, upper and lower arch.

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

/// A scene: positioned, styled meshes plus a scene-wide background colour.
/// Lighting is the renderer's, not scene state.
#[derive(Clone, Debug)]
pub struct Scene {
    meshes: Vec<SceneMesh>,
    /// Scene-wide background colour, linear sRGB. Defaults to `#0a0a0a` sRGB.
    pub background: [f32; 4],
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            meshes: Vec::new(),
            // #0a0a0a in sRGB, converted to linear below.
            background: srgb_to_linear([0.039, 0.039, 0.039, 1.0]),
        }
    }
}

impl Scene {
    /// Construct an empty scene with the default background.
    #[inline]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a mesh entry; returns its index in the scene.
    #[inline]
    pub fn add(&mut self, entry: SceneMesh) -> usize {
        let i = self.meshes.len();
        self.meshes.push(entry);
        i
    }

    /// Insert a mesh entry at `index`, clamping out-of-range inserts to append.
    #[inline]
    pub fn insert(&mut self, index: usize, entry: SceneMesh) -> usize {
        let index = index.min(self.meshes.len());
        self.meshes.insert(index, entry);
        index
    }

    /// Append every mesh entry from `other`, preserving this scene's existing
    /// order and scene-wide settings.
    #[inline]
    pub fn append_scene(&mut self, other: Scene) {
        self.meshes.extend(other.meshes);
    }

    /// Remove a mesh entry by index, returning it if it existed.
    #[inline]
    pub fn remove(&mut self, index: usize) -> Option<SceneMesh> {
        if index < self.meshes.len() {
            Some(self.meshes.remove(index))
        } else {
            None
        }
    }

    /// All mesh entries.
    #[inline]
    #[must_use]
    pub fn meshes(&self) -> &[SceneMesh] {
        &self.meshes
    }

    /// All mesh entries, mutable.
    #[inline]
    pub fn meshes_mut(&mut self) -> &mut [SceneMesh] {
        &mut self.meshes
    }

    /// Estimate memory reserved for this scene's layers and rendering.
    ///
    /// A shared mesh referenced by multiple layers is counted for every layer.
    /// The estimate includes CPU storage, lazy picking trees, GPU buffers and
    /// textures, and the optional wireframe buffer for every triangle layer.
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

    /// Number of visible meshes.
    #[inline]
    #[must_use]
    pub fn visible_count(&self) -> usize {
        self.meshes.iter().filter(|m| m.visible).count()
    }
}

impl Scene {
    /// The aggregate axis-aligned bounding box of all visible meshes, each
    /// transformed by its `SceneMesh::transform`. Returns [`Aabb::EMPTY`] if
    /// there are no visible meshes.
    ///
    /// Uses each mesh's cached bbox; a mesh with a cold cache pays one vertex
    /// walk on first use.
    #[must_use]
    pub fn bbox(&self) -> Aabb {
        self.meshes
            .iter()
            .filter(|m| m.visible)
            .map(|entry| transform_bbox(entry.mesh.bbox_cached(), entry.transform))
            .fold(Aabb::EMPTY, Aabb::enclose_box)
    }
}

/// Transform an [`Aabb`] by an [`Affine3A`] and return the axis-aligned box
/// enclosing the 8 transformed corners. Rotation may grow the box (AABB of an
/// OBB), which is expected and conservative for framing.
fn transform_bbox(bbox: Aabb, t: Affine3A) -> Aabb {
    // EMPTY corners are infinite; keep it as the fold identity.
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
