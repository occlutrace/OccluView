use glam::Vec3;
use occluview_core::{Scene, SceneMesh, SceneMeshId};

use crate::align::align_geometry::transform_key;
use crate::contact::worker::ContactJobKeys;

use super::state::ContactPair;

/// Every layer a reading on `layer` could run against, nearest first.
/// Ties order by id. Only visible triangle meshes are candidates.
pub(crate) fn antagonist_candidates(scene: &Scene, layer: SceneMeshId) -> Vec<SceneMeshId> {
    let Some(subject) = scene.meshes().iter().find(|entry| entry.id() == layer) else {
        return Vec::new();
    };
    if subject.mesh.is_point_cloud() {
        return Vec::new();
    }
    let subject_centre = world_center(subject);
    let mut candidates: Vec<(f32, SceneMeshId)> = scene
        .meshes()
        .iter()
        .filter(|entry| entry.id() != layer)
        .filter(|entry| entry.visible && !entry.mesh.is_point_cloud())
        .filter(|entry| !entry.mesh.bbox_cached().is_empty())
        .filter(|entry| entry.mesh.indices().len() >= 3)
        .map(|entry| {
            (
                world_center(entry).distance_squared(subject_centre),
                entry.id(),
            )
        })
        .collect();
    // Ties go to the lower id rather than to scene order, so the same scene
    // always produces the same list.
    candidates.sort_by(|left, right| {
        left.0
            .total_cmp(&right.0)
            .then_with(|| left.1.cmp(&right.1))
    });
    candidates.into_iter().map(|(_, id)| id).collect()
}

/// Choose the nearest visible triangle mesh as the antagonist.
pub(crate) fn antagonist_for(scene: &Scene, layer: SceneMeshId) -> Option<SceneMeshId> {
    antagonist_candidates(scene, layer).into_iter().next()
}

/// Compute the centre of a layer's transformed bounding box.
fn world_center(entry: &SceneMesh) -> Vec3 {
    let bbox = entry.mesh.bbox_cached();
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
    (min + max) * 0.5
}

/// Whether `layer` has a visible triangle-mesh antagonist.
pub(crate) fn can_read_contacts(scene: &Scene, layer: SceneMeshId) -> bool {
    let Some(entry) = scene.meshes().iter().find(|entry| entry.id() == layer) else {
        return false;
    };
    entry.visible
        && !entry.mesh.is_point_cloud()
        && entry.mesh.indices().len() >= 3
        && antagonist_for(scene, layer).is_some()
}

/// Build the identity of a measurement from its pair, geometry, poses, and rule.
pub(crate) fn contact_job_keys(
    scene: &Scene,
    pair: ContactPair,
    flatten_patches: bool,
) -> Option<ContactJobKeys> {
    let entry = |id: SceneMeshId| scene.meshes().iter().find(|entry| entry.id() == id);
    let subject = entry(pair.subject)?;
    let antagonist = entry(pair.antagonist)?;
    Some(ContactJobKeys {
        subject: (subject.mesh.geometry_id(), transform_key(subject.transform)),
        antagonist: (
            antagonist.mesh.geometry_id(),
            transform_key(antagonist.transform),
        ),
        flatten_patches,
    })
}
