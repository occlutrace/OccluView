use super::{Scene, SceneMesh, SceneMeshId};
use glam::Vec3;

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
    /// Nearest visible triangle along a world-space ray.
    #[must_use]
    pub fn pick_ray(&self, origin: Vec3, direction: Vec3) -> Option<Vec3> {
        self.pick_ray_hit(origin, direction).map(|hit| hit.point)
    }

    /// Nearest visible triangle along a world-space ray, with hit details.
    ///
    /// Returns `None` for a non-finite origin or direction, a zero-length direction, or no visible triangle.
    #[must_use]
    pub fn pick_ray_hit(&self, origin: Vec3, direction: Vec3) -> Option<ScenePickHit> {
        self.pick_ray_hit_with(origin, direction, |_| true)
    }

    /// Pick a visible triangle on one layer, ignoring every other layer, so a nearer scan cannot steal the placement.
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
        let direction = direction.normalize_or_zero();
        if !origin.is_finite() || direction.length_squared() <= f32::EPSILON {
            return None;
        }
        let (layer_index, entry) = self
            .meshes
            .iter()
            .enumerate()
            .find(|(_, entry)| entry.id() == layer_id)?;
        if !entry.visible || entry.mesh.is_point_cloud() {
            return None;
        }
        pick_mesh_ray(layer_index, entry, origin, direction, &|_| true)
    }

    fn pick_ray_hit_with<K>(&self, origin: Vec3, direction: Vec3, keep: K) -> Option<ScenePickHit>
    where
        K: Fn(Vec3) -> bool,
    {
        let direction = direction.normalize_or_zero();
        if !origin.is_finite() || direction.length_squared() <= f32::EPSILON {
            return None;
        }

        self.meshes
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.visible && !entry.mesh.is_point_cloud())
            .filter_map(|(layer_index, entry)| {
                pick_mesh_ray(layer_index, entry, origin, direction, &keep)
            })
            .min_by(|left, right| left.distance.total_cmp(&right.distance))
    }
}

fn pick_mesh_ray<K>(
    layer_index: usize,
    entry: &SceneMesh,
    origin: Vec3,
    direction: Vec3,
    keep: &K,
) -> Option<ScenePickHit>
where
    K: Fn(Vec3) -> bool,
{
    let inverse = entry.transform.inverse();
    let local_origin = inverse.transform_point3(origin);
    let local_direction = inverse.transform_vector3(direction);
    let transform = entry.transform;
    let (triangle_index, local_point) =
        entry
            .mesh
            .pick_ray_local(local_origin, local_direction, |local| {
                keep(transform.transform_point3(local))
            })?;
    let point = transform.transform_point3(local_point);
    let distance = (point - origin).dot(direction);
    Some(ScenePickHit {
        layer_index,
        layer_id: entry.id(),
        triangle_index,
        point,
        distance,
    })
}
