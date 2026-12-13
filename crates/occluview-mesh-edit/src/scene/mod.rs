//! Per-layer section contours for a `Scene`, in world space (`f64`).
//!
//! [`SceneSection::compute`] maps the world plane into each visible triangle
//! layer's local space and runs the section kernel; point clouds contribute none.
//! [`SectionCache`] keys on plane bits, layer ids, `geometry_id` and
//! transform bits, so camera motion reuses the result.

use crate::section::plane_section_f64;
pub use crate::section::{SectionPlane, SectionPolyline, SectionResult};
use glam::{Affine3A, DAffine3, DMat3, DVec3};
use occluview_core::{Scene, SceneMesh, SceneMeshId};
use std::sync::Arc;

/// Visible triangle layer; point clouds never contribute a contour.
fn contributes_contour(entry: &SceneMesh) -> bool {
    !entry.mesh.is_point_cloud() && entry.visible
}

/// The section contour of one scene layer, in world space (`f64`).
#[derive(Clone, Debug, PartialEq)]
pub struct LayerSection {
    /// Stable identity of the source layer.
    pub layer_id: SceneMeshId,
    /// World-space contour polylines for this layer.
    pub polylines: Vec<SectionPolyline>,
}

/// Section contours for every intersected, included layer of a scene.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneSection {
    /// Per-layer contours in scene draw order; layers with no contour omitted.
    pub per_layer: Vec<LayerSection>,
}

impl SceneSection {
    /// Compute world-space section contours for every included layer.
    ///
    /// Invisible and point-cloud layers, layers with a degenerate transform and
    /// layers whose contour is empty are omitted.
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

/// Collect a layer's vertex positions for the kernel.
fn layer_positions(entry: &SceneMesh) -> Vec<[f32; 3]> {
    entry.mesh.vertices().iter().map(|v| v.position).collect()
}

/// Map the world plane `n·x = d` into `transform`'s local space.
///
/// For `x = M·p + t` this solves `(Mᵀn)·p = d - n·t`, renormalizing the
/// normal by `|Mᵀn|`. Returns `None` for a zero-scale transform or a
/// non-finite local offset.
///
/// Computed in `f64`: at a 1e6 offset the `d - n·t` subtraction cancels
/// catastrophically in `f32` and shifts the local plane by about 0.1 unit.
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

/// Apply a layer transform to its contour polylines in `f64`.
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

/// The transform promoted to `DAffine3`.
fn to_daffine3(transform: &Affine3A) -> DAffine3 {
    let m = transform.matrix3;
    let matrix = DMat3::from_cols(
        m.x_axis.as_dvec3(),
        m.y_axis.as_dvec3(),
        m.z_axis.as_dvec3(),
    );
    DAffine3::from_mat3_translation(matrix, transform.translation.as_dvec3())
}

/// Key of the inputs `SceneSection::compute` consumes: the plane bits and,
/// per visible triangle layer, its id, `geometry_id` and transform bits.
///
/// Sound value key: recomputes on geometry, transform, visibility or plane
/// changes and reuses on material-only changes (which preserve `geometry_id`).
#[derive(Clone, PartialEq, Eq)]
struct SectionKey {
    plane: [u32; 4],
    layers: Vec<LayerFingerprint>,
}

/// Per-layer fingerprint: identity, geometry id, and transform.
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

/// The three matrix columns and the translation, as `f32` bits.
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

/// Memoizes the last computed [`SceneSection`] keyed on its content fingerprint.
#[derive(Default)]
pub struct SectionCache {
    cached: Option<(SectionKey, Arc<SceneSection>)>,
}

impl SectionCache {
    /// Construct an empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the cached section for these inputs, computing it on a miss.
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

    /// Drop any cached section (e.g. on scene clear).
    pub fn clear(&mut self) {
        self.cached = None;
    }
}

#[cfg(test)]
mod tests;
