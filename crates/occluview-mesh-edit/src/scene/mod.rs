//! Plane sections of a `Scene`, in world space (`f64`).
//!
//! Each visible triangle mesh contributes one [`LayerSection`]: the world plane is
//! pulled back into the layer's local space, the mesh is cut there, and the
//! polylines are mapped back to world space. Point clouds and hidden layers
//! contribute nothing. [`SectionCache`] memoizes the last result by plane bits,
//! contributing layer ids, geometry ids and transforms; material changes such as
//! tint reuse the cached entry.

use crate::section::plane_section_f64;
pub use crate::section::{SectionPlane, SectionPolyline, SectionResult};
use glam::{Affine3A, DAffine3, DMat3, DVec3};
use occluview_core::{Scene, SceneMesh, SceneMeshId};
use std::sync::Arc;

fn contributes_contour(entry: &SceneMesh) -> bool {
    !entry.mesh.is_point_cloud() && entry.visible
}

/// The section contour of one scene layer, in world space (`f64`).
#[derive(Clone, Debug, PartialEq)]
pub struct LayerSection {
    /// Scene layer that produced these contours.
    pub layer_id: SceneMeshId,
    /// Contours in world space (`f64`), one entry per connected section curve.
    pub polylines: Vec<SectionPolyline>,
}

/// Per-layer section contours for a scene, in world space (`f64`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneSection {
    /// Contours per contributing layer; point clouds and hidden layers are omitted.
    pub per_layer: Vec<LayerSection>,
}

impl SceneSection {
    /// Compute world-space contours for every visible triangle mesh layer.
    #[must_use]
    pub fn compute(scene: &Scene, plane: SectionPlane) -> Self {
        let mut per_layer = Vec::new();
        for entry in scene.meshes() {
            if !contributes_contour(entry) {
                continue;
            }
            let Some(local) = world_plane_to_local(plane, &entry.transform) else {
                continue;
            };
            let positions = layer_positions(entry);
            let result = plane_section_f64(&positions, entry.mesh.indices(), local.0, local.1);
            if result.polylines.is_empty() {
                continue;
            }
            per_layer.push(LayerSection {
                layer_id: entry.id(),
                polylines: to_world(result.polylines, &entry.transform),
            });
        }
        Self { per_layer }
    }
}

fn layer_positions(entry: &SceneMesh) -> Vec<[f32; 3]> {
    entry.mesh.vertices().iter().map(|v| v.position).collect()
}

/// Map the world plane `n·x = d` into `transform`'s local space; `None` if degenerate.
fn world_plane_to_local(plane: SectionPlane, transform: &Affine3A) -> Option<(DVec3, f64)> {
    let normal = plane.normal.as_dvec3();
    let m = transform.matrix3;
    let matrix = DMat3::from_cols(
        m.x_axis.as_dvec3(),
        m.y_axis.as_dvec3(),
        m.z_axis.as_dvec3(),
    );
    let local_normal = matrix.transpose() * normal;
    let local_distance = f64::from(plane.distance) - normal.dot(transform.translation.as_dvec3());
    let length = local_normal.length();
    if !length.is_finite() || length <= 0.0 {
        return None;
    }
    let offset = local_distance / length;
    offset
        .is_finite()
        .then_some((local_normal / length, offset))
}

fn to_world(polylines: Vec<SectionPolyline>, transform: &Affine3A) -> Vec<SectionPolyline> {
    let affine = to_daffine3(transform);
    polylines
        .into_iter()
        .map(|mut line| {
            for point in &mut line.points {
                *point = affine.transform_point3(*point);
            }
            line
        })
        .collect()
}

fn to_daffine3(transform: &Affine3A) -> DAffine3 {
    let m = transform.matrix3;
    let matrix = DMat3::from_cols(
        m.x_axis.as_dvec3(),
        m.y_axis.as_dvec3(),
        m.z_axis.as_dvec3(),
    );
    DAffine3::from_mat3_translation(matrix, transform.translation.as_dvec3())
}

#[derive(Clone, PartialEq, Eq)]
struct SectionKey {
    plane: [u32; 4],
    layers: Vec<LayerFingerprint>,
}

#[derive(Clone, PartialEq, Eq)]
struct LayerFingerprint {
    id: u64,
    geometry: u64,
    transform: [u32; 12],
}

fn section_key(scene: &Scene, plane: SectionPlane) -> SectionKey {
    let plane = [
        plane.normal.x.to_bits(),
        plane.normal.y.to_bits(),
        plane.normal.z.to_bits(),
        plane.distance.to_bits(),
    ];
    let layers = scene
        .meshes()
        .iter()
        .filter(|entry| contributes_contour(entry))
        .map(|entry| LayerFingerprint {
            id: entry.id().get(),
            geometry: entry.mesh.geometry_id(),
            transform: affine_bits(&entry.transform),
        })
        .collect();
    SectionKey { plane, layers }
}

fn affine_bits(transform: &Affine3A) -> [u32; 12] {
    let m = transform.matrix3;
    let cols = [
        m.x_axis.to_array(),
        m.y_axis.to_array(),
        m.z_axis.to_array(),
        transform.translation.to_array(),
    ];
    let mut bits = [0u32; 12];
    for (col, chunk) in cols.iter().zip(bits.as_chunks_mut::<3>().0.iter_mut()) {
        for (value, slot) in col.iter().zip(chunk) {
            *slot = value.to_bits();
        }
    }
    bits
}

/// Memoizes the last [`SceneSection`] by input fingerprint.
#[derive(Default)]
pub struct SectionCache {
    cached: Option<(SectionKey, Arc<SceneSection>)>,
}

impl SectionCache {
    /// Creates an empty cache with nothing cached.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the cached section when the scene and plane fingerprint match,
    /// otherwise computes and caches a new one.
    pub fn get_or_compute(&mut self, scene: &Scene, plane: SectionPlane) -> Arc<SceneSection> {
        let key = section_key(scene, plane);
        if let Some((cached_key, cached)) = &self.cached {
            if *cached_key == key {
                return Arc::clone(cached);
            }
        }
        let section = Arc::new(SceneSection::compute(scene, plane));
        self.cached = Some((key, Arc::clone(&section)));
        section
    }

    /// Drops the cached section.
    pub fn clear(&mut self) {
        self.cached = None;
    }
}

#[cfg(test)]
mod tests;
