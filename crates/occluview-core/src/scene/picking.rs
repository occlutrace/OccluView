use glam::Vec3;

use super::{Scene, SceneMesh, SceneMeshId};

/// Triangle hit by a world-space ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScenePickHit {
    /// Position of the hit mesh in the scene's mesh list.
    pub layer_index: usize,
    /// Stable identity that lets stale edit operations be rejected.
    pub layer_id: SceneMeshId,
    /// Index of the hit triangle within the layer's mesh.
    pub triangle_index: usize,
    /// Hit position in world space.
    pub point: Vec3,
    /// Positive ray distance from the origin to `point`.
    pub distance: f32,
}

impl Scene {
    /// Hit point on the nearest visible triangle along a world-space ray.
    #[must_use]
    pub fn pick_ray(&self, origin: Vec3, direction: Vec3) -> Option<Vec3> {
        self.pick_ray_hit(origin, direction).map(|hit| hit.point)
    }

    /// Nearest visible triangle along a world-space ray, with hit details.
    ///
    /// Returns `None` for a non-finite origin or direction, a zero-length
    /// direction, or no visible triangle.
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

    /// Pick a visible triangle on one layer, ignoring every other layer, so a
    /// nearer scan cannot steal the placement.
    ///
    /// Returns `None` for an unknown layer id, a hidden or point-cloud layer, a
    /// non-finite origin or direction, or a zero-length direction.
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

/// Unit ray direction, or `None` for a non-finite origin or a zero or non-finite direction.
fn normalized_ray(origin: Vec3, direction: Vec3) -> Option<Vec3> {
    let direction = direction.normalize_or_zero();
    if !origin.is_finite() || direction.length_squared() <= f32::EPSILON {
        return None;
    }
    Some(direction)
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
