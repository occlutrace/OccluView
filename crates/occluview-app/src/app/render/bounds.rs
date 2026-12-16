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
mod tests {
    use glam::{Affine3A, Vec3};
    use occluview_core::Aabb;

    use super::transformed_bbox;

    /// Translation along x used by the empty-box test.
    const TEST_TRANSLATION_X: f32 = 5.0;
    /// Tolerance for comparing rotated box bounds.
    const BOUNDS_TOLERANCE: f32 = 1e-6;

    #[test]
    fn an_empty_box_stays_empty() {
        assert_eq!(
            transformed_bbox(
                Aabb::EMPTY,
                Affine3A::from_translation(Vec3::new(TEST_TRANSLATION_X, -2.0, 0.5))
            ),
            Aabb::EMPTY
        );
    }

    #[test]
    fn a_diagonal_rotation_expands_the_box_to_hold_every_corner() {
        let unit = Aabb::from_min_max(Vec3::splat(-1.0), Vec3::splat(1.0));

        let rotated =
            transformed_bbox(unit, Affine3A::from_rotation_z(std::f32::consts::FRAC_PI_4));

        let reach = 2.0_f32.sqrt();
        let tolerance = BOUNDS_TOLERANCE;
        for (actual, expected) in [
            (rotated.min.x, -reach),
            (rotated.max.x, reach),
            (rotated.min.y, -reach),
            (rotated.max.y, reach),
            (rotated.min.z, -1.0),
            (rotated.max.z, 1.0),
        ] {
            assert!(
                (actual - expected).abs() <= tolerance,
                "expected {expected}, got {actual}"
            );
        }
    }
}
