//! World-space ray picking against visible scene layers, returning the nearest triangle hit.

use glam::Vec3;

use crate::bbox::normalized_direction;

use super::{Scene, SceneMesh, SceneMeshId};

/// Triangle hit by a world-space ray; the point and distance are in millimeters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScenePickHit {
    /// Index of the hit layer in [`Scene::meshes`] at pick time.
    pub layer_index: usize,
    /// Stable layer identity, unchanged by reordering.
    pub layer_id: SceneMeshId,
    /// Zero-based triangle ordinal within the layer's mesh.
    pub triangle_index: usize,
    /// Hit position in world-space millimeters.
    pub point: Vec3,
    /// Positive distance from the ray origin to `point` along the normalized direction, in
    /// millimeters.
    pub distance: f32,
}

impl Scene {
    /// Nearest visible hit point along a world-space ray; the ray contract is
    /// [`Scene::pick_ray_hit`].
    #[must_use]
    pub fn pick_ray(&self, origin: Vec3, direction: Vec3) -> Option<Vec3> {
        self.pick_ray_hit(origin, direction).map(|hit| hit.point)
    }

    /// Nearest visible triangle with hit details; `direction` need not be unit, point-cloud layers
    /// are skipped, equal distances pick the lowest layer index, and `None` is an invalid ray or a
    /// miss.
    #[must_use]
    pub fn pick_ray_hit(&self, origin: Vec3, direction: Vec3) -> Option<ScenePickHit> {
        let direction = normalized_ray(origin, direction)?;
        self.meshes
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.visible && !entry.mesh.is_point_cloud())
            .filter_map(|(layer_index, entry)| pick_mesh_ray(layer_index, entry, origin, direction))
            .min_by(|left, right| left.distance.total_cmp(&right.distance))
    }

    /// Nearest visible triangle on the layer with `layer_id`, ignoring nearer layers; `None` when
    /// the id is unknown, the layer is hidden or a point cloud, the ray is invalid, or the ray
    /// misses.
    #[must_use]
    pub fn pick_layer_ray_hit(
        &self,
        origin: Vec3,
        direction: Vec3,
        layer_id: SceneMeshId,
    ) -> Option<ScenePickHit> {
        let direction = normalized_ray(origin, direction)?;
        let (layer_index, entry) = self
            .meshes
            .iter()
            .enumerate()
            .find(|(_, entry)| entry.id() == layer_id)?;
        if !entry.visible || entry.mesh.is_point_cloud() {
            return None;
        }
        pick_mesh_ray(layer_index, entry, origin, direction)
    }
}

fn normalized_ray(origin: Vec3, direction: Vec3) -> Option<Vec3> {
    if !origin.is_finite() {
        return None;
    }
    normalized_direction(direction)
}

fn pick_mesh_ray(
    layer_index: usize,
    entry: &SceneMesh,
    origin: Vec3,
    direction: Vec3,
) -> Option<ScenePickHit> {
    let inverse = entry.transform.inverse();
    let local_origin = inverse.transform_point3(origin);
    let local_direction = inverse.transform_vector3(direction);
    let (triangle_index, local_point) =
        entry
            .mesh
            .pick_ray_local(local_origin, local_direction, |_| true)?;
    let point = entry.transform.transform_point3(local_point);
    let distance = (point - origin).dot(direction);
    Some(ScenePickHit {
        layer_index,
        layer_id: entry.id(),
        triangle_index,
        point,
        distance,
    })
}
