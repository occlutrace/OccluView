//! Contact antagonist selection: candidate layers ordered by world-box center distance.

use glam::Vec3;
use occluview_core::{Scene, SceneMesh, SceneMeshId};

use crate::align::geometry_cache::transform_key;

use super::state::ContactPair;
use super::worker::ContactJobKeys;

/// Number of vertex indices in one triangle.
const TRIANGLE_VERTICES: usize = 3;

/// Visible triangle meshes other than a triangle `layer`, nearest by world-box center distance.
pub fn antagonist_candidates(scene: &Scene, layer: SceneMeshId) -> Vec<SceneMeshId> {
    let Some(subject) = scene.meshes().iter().find(|entry| entry.id() == layer) else {
        return Vec::new();
    };
    if subject.mesh.is_point_cloud() || subject.mesh.indices().len() < TRIANGLE_VERTICES {
        return Vec::new();
    }
    let subject_centre = world_center(subject);
    if !subject_centre.is_finite() {
        return Vec::new();
    }
    let mut candidates: Vec<(f32, SceneMeshId)> = scene
        .meshes()
        .iter()
        .filter(|entry| entry.id() != layer)
        .filter(|entry| entry.visible && !entry.mesh.is_point_cloud())
        .filter(|entry| !entry.mesh.bbox().is_empty())
        .filter(|entry| entry.mesh.indices().len() >= TRIANGLE_VERTICES)
        .filter_map(|entry| {
            let center = world_center(entry);
            center
                .is_finite()
                .then_some((center.distance_squared(subject_centre), entry.id()))
        })
        .collect();
    candidates.sort_by(|left, right| {
        left.0
            .total_cmp(&right.0)
            .then_with(|| left.1.cmp(&right.1))
    });
    candidates.into_iter().map(|(_, id)| id).collect()
}

/// Nearest candidate layer to measure `layer` against, if any.
pub fn antagonist_for(scene: &Scene, layer: SceneMeshId) -> Option<SceneMeshId> {
    antagonist_candidates(scene, layer).into_iter().next()
}

/// Center of the world box enclosing the transformed local box corners.
fn world_center(entry: &SceneMesh) -> Vec3 {
    let bbox = entry.mesh.bbox();
    if bbox.is_empty() {
        return Vec3::ZERO;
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
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for corner in corners {
        let world = entry.transform.transform_point3(corner);
        min = min.min(world);
        max = max.max(world);
    }
    // The plain sum overflows for a finite box near the top of the f32 range.
    Vec3::new(
        min.x.midpoint(max.x),
        min.y.midpoint(max.y),
        min.z.midpoint(max.z),
    )
}

/// Whether `layer` is a visible non-point mesh with a finite transform and at
/// least one triangle.
pub fn is_measurable_surface(scene: &Scene, layer: SceneMeshId) -> bool {
    scene
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer)
        .is_some_and(|entry| {
            entry.visible
                && entry.transform.is_finite()
                && !entry.mesh.is_point_cloud()
                && entry.mesh.indices().len() >= TRIANGLE_VERTICES
        })
}

/// Whether `layer` is a visible triangle mesh with a visible antagonist.
pub fn can_read_contacts(scene: &Scene, layer: SceneMeshId) -> bool {
    is_measurable_surface(scene, layer) && antagonist_for(scene, layer).is_some()
}

/// Identity of a measurement from its pair, geometry, poses, and flatten flag.
pub fn contact_job_keys(
    scene: &Scene,
    pair: ContactPair,
    flatten_patches: bool,
) -> Option<ContactJobKeys> {
    let entry = |id: SceneMeshId| scene.meshes().iter().find(|entry| entry.id() == id);
    let subject = entry(pair.subject)?;
    let antagonist = entry(pair.antagonist)?;
    if !subject.transform.is_finite() || !antagonist.transform.is_finite() {
        return None;
    }
    Some(ContactJobKeys {
        subject: (subject.mesh.geometry_id(), transform_key(subject.transform)),
        antagonist: (
            antagonist.mesh.geometry_id(),
            transform_key(antagonist.transform),
        ),
        flatten_patches,
    })
}

#[cfg(test)]
mod tests;
