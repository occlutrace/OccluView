//! Scene graph: placed mesh layers in insertion order plus scene-wide display
//! state.
//!
//! A [`SceneMesh`] pairs shared geometry with a placement transform, display
//! toggles, an optional overlay and import provenance. Cloning a [`Scene`]
//! shares the geometry `Arc` and copies the display state; [`SceneMeshId`]
//! values are unique per process and survive clone, removal and append.
//!
//! [`Scene::bbox`] unions the cached local boxes of visible layers through
//! their placement transforms. `background` is linear-sRGB RGBA.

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

use glam::{Affine3A, Vec3};

use crate::Aabb;

/// Ordered meshes plus scene-wide display state.
#[derive(Clone, Debug)]
pub struct Scene {
    meshes: Vec<SceneMesh>,
    /// Scene-wide background color, linear sRGB.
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
    /// Create an empty scene with the default background.
    #[inline]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Append `entry` and return its index.
    #[inline]
    pub fn add(&mut self, entry: SceneMesh) -> usize {
        let i = self.meshes.len();
        self.meshes.push(entry);
        i
    }

    /// Insert at `index`, clamping past-the-end values to an append; returns the final index.
    #[inline]
    pub fn insert(&mut self, index: usize, entry: SceneMesh) -> usize {
        let index = index.min(self.meshes.len());
        self.meshes.insert(index, entry);
        index
    }

    /// Move every mesh from `other` to the end of this scene; `other`'s background is dropped.
    #[inline]
    pub fn append_scene(&mut self, other: Scene) {
        self.meshes.extend(other.meshes);
    }

    /// Remove the mesh at `index`, or `None` when it is out of range.
    #[inline]
    pub fn remove(&mut self, index: usize) -> Option<SceneMesh> {
        if index < self.meshes.len() {
            Some(self.meshes.remove(index))
        } else {
            None
        }
    }

    /// Every mesh, in draw order.
    #[inline]
    #[must_use]
    pub fn meshes(&self) -> &[SceneMesh] {
        &self.meshes
    }

    /// Every mesh mutably, in draw order.
    #[inline]
    pub fn meshes_mut(&mut self) -> &mut [SceneMesh] {
        &mut self.meshes
    }

    /// Estimated CPU and GPU memory for the layers, including the layer vector and
    /// the wireframe index buffer of each non-empty triangle layer. Geometry and
    /// overlays shared between layers are counted for every layer, so the total
    /// over-counts shared data.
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

    /// Number of meshes whose `visible` flag is set.
    #[inline]
    #[must_use]
    pub fn visible_count(&self) -> usize {
        self.meshes.iter().filter(|m| m.visible).count()
    }

    /// Bounding box of all visible meshes, or [`Aabb::EMPTY`] when there are none.
    #[must_use]
    pub fn bbox(&self) -> Aabb {
        self.meshes
            .iter()
            .filter(|m| m.visible)
            .map(|entry| transform_bbox(entry.mesh.bbox_cached(), entry.transform))
            .fold(Aabb::EMPTY, Aabb::enclose_box)
    }
}

fn transform_bbox(bbox: Aabb, t: Affine3A) -> Aabb {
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

/// sRGB to linear, for the default scene background.
fn srgb_to_linear(srgb: [f32; 4]) -> [f32; 4] {
    let f = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    [f(srgb[0]), f(srgb[1]), f(srgb[2]), srgb[3]]
}
