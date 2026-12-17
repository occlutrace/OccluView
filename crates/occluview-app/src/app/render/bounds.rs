//! Visible-scene and transformed-layer bounds for camera and section framing.

use glam::{Affine3A, Vec3};
use occluview_core::{Aabb, Scene};

use crate::app::SceneContext;

/// Conservative box around all eight transformed corners; empty stays empty.
fn transformed_bbox(local: Aabb, transform: Affine3A) -> Aabb {
    if local.is_empty() {
        return Aabb::EMPTY;
    }
    let corners = [
        local.min,
        Vec3::new(local.min.x, local.min.y, local.max.z),
        Vec3::new(local.min.x, local.max.y, local.min.z),
        Vec3::new(local.min.x, local.max.y, local.max.z),
        Vec3::new(local.max.x, local.min.y, local.min.z),
        Vec3::new(local.max.x, local.min.y, local.max.z),
        Vec3::new(local.max.x, local.max.y, local.min.z),
        local.max,
    ];
    corners
        .into_iter()
        .map(|corner| transform.transform_point3(corner))
        .fold(Aabb::EMPTY, Aabb::enclose_point)
}

impl SceneContext<'_> {
    /// Visible-layer bounds, using the sculpt worker's shadow geometry for its layer when
    /// available.
    pub(in crate::app) fn effective_scene_bbox(&self, scene: &Scene) -> Aabb {
        let Some(worker) = self.tools.sculpt.worker.as_ref() else {
            return scene.bbox();
        };
        let shadow_handle = worker.shadow();
        let Some(shadow) = shadow_handle.try_read().ok() else {
            return scene.bbox();
        };
        let sculpted_local = Aabb::enclose_points(
            shadow
                .iter()
                .map(|vertex| Vec3::from_array(vertex.position)),
        );
        if sculpted_local.is_empty()
            || !sculpted_local.min.is_finite()
            || !sculpted_local.max.is_finite()
        {
            return scene.bbox();
        }
        scene
            .meshes()
            .iter()
            .filter(|entry| entry.visible)
            .map(|entry| {
                let local = if entry.id() == worker.layer_id {
                    sculpted_local
                } else {
                    entry.mesh.bbox()
                };
                transformed_bbox(local, entry.transform)
            })
            .fold(Aabb::EMPTY, Aabb::enclose_box)
    }
}

#[cfg(test)]
mod tests;
