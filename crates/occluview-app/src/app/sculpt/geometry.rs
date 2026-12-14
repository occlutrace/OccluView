//! Surface hit testing, sculpt target resolution, and tool orientation for the sculpt cursor.

use super::super::SceneContext;
use super::stroke::{local_clip_plane, local_ray_hit_is_visible};
use crate::sculpt::sculpt_tool::uniform_scale_factor;
use crate::sculpt::sculpt_worker::SculptSurfaceQueryError;
use crate::viewer::viewport_ray;
use eframe::egui;
use glam::{Quat, Vec3};
use occluview_core::{SceneMeshId, ScenePickHit};

impl SceneContext<'_> {
    /// World-space hit on the sculpt target under one viewport pointer, with the worker's local
    /// normal when it answered. `None` when the camera, scene, target, ray, or pick source cannot
    /// resolve a hit; `Err` when the worker reports `Busy` or `Unavailable`.
    pub(super) fn sculpt_surface_query(
        &self,
        viewport_rect: egui::Rect,
        pointer: egui::Pos2,
    ) -> Result<Option<(ScenePickHit, Option<Vec3>)>, SculptSurfaceQueryError> {
        let resolve = || -> Option<Result<(ScenePickHit, Option<Vec3>), SculptSurfaceQueryError>> {
            let mut camera = self.render.camera?;
            let scene = self.document.scene.as_ref()?;
            let bounds = self.effective_scene_bbox(scene);
            camera.fit_clip_planes_to_bbox(bounds);
            let layer_id = self.sculpt_target_layer_id(scene)?;
            let entry = scene.meshes().iter().find(|entry| entry.id() == layer_id)?;
            let (ray_origin, direction) = viewport_ray(&camera, viewport_rect, pointer)?;
            let direction = direction.normalize_or_zero();
            if direction.length_squared() <= f32::EPSILON {
                return None;
            }
            let origin = ray_origin + direction * camera.near;
            let inverse = entry.transform.inverse();
            let local_origin = inverse.transform_point3(origin);
            let local_direction = inverse.transform_vector3(direction).normalize_or_zero();
            let worker = self.tools.sculpt.worker.as_ref().filter(|worker| {
                worker.layer_id == layer_id && worker.topology_id == entry.mesh.topology_id()
            });
            let local_per_world = worker.map_or_else(
                || Some(1.0 / uniform_scale_factor(&entry.transform)?),
                |w| Some(w.local_per_world),
            )?;
            let far_mm = (camera.far - camera.near) * local_per_world;
            let clip_plane = local_clip_plane(inverse, self.active_viewport_clip_plane(bounds));
            let in_visible_range = |point| {
                local_ray_hit_is_visible(point, local_origin, local_direction, far_mm, clip_plane)
            };
            // A pick without a worker needs the warmed BVH.
            if worker.is_none() && !entry.mesh.bvh_is_ready() {
                return None;
            }
            let (triangle_index, local_point, normal) = if let Some(worker) = worker {
                match worker.pick_local_surface(local_origin, local_direction, in_visible_range) {
                    Ok(Some((triangle, point, normal))) => (triangle, point, Some(normal)),
                    Ok(None) => return None,
                    Err(error) => return Some(Err(error)),
                }
            } else {
                let (triangle, point) =
                    entry
                        .mesh
                        .pick_ray_local(local_origin, local_direction, in_visible_range)?;
                (triangle, point, None)
            };
            let point = entry.transform.transform_point3(local_point);
            let distance = (point - origin).dot(direction);
            (distance.is_finite() && distance >= 0.0 && distance <= camera.far - camera.near)
                .then_some(Ok((
                    ScenePickHit {
                        layer_index: scene
                            .meshes()
                            .iter()
                            .position(|candidate| candidate.id() == layer_id)?,
                        layer_id,
                        triangle_index,
                        point,
                        distance,
                    },
                    normal,
                )))
        };
        resolve().transpose()
    }

    /// Id of the layer `sculpt_target` resolves for the open edit session.
    pub(super) fn sculpt_target_layer_id(
        &self,
        scene: &occluview_core::Scene,
    ) -> Option<SceneMeshId> {
        sculpt_target(scene, self.document.edit_mode.session_layer_id())
            .map(|(_, layer_id)| layer_id)
    }
}

/// Rotates `base` about `surface_normal` so its `+Y` axis follows `requested_axis` projected into
/// the tangent plane. Returns `base` for a degenerate input.
pub(super) fn orient_tool_axis(base: Quat, surface_normal: Vec3, requested_axis: Vec3) -> Quat {
    let target =
        (requested_axis - surface_normal * requested_axis.dot(surface_normal)).normalize_or_zero();
    let current = (base * Vec3::Y).normalize_or_zero();
    if !target.is_finite()
        || target.length_squared() <= f32::EPSILON
        || current.length_squared() <= f32::EPSILON
    {
        return base;
    }
    let angle = surface_normal
        .dot(current.cross(target))
        .atan2(current.dot(target));
    Quat::from_axis_angle(surface_normal, angle) * base
}

/// World-space normal of the picked triangle, from the worker's local normal when it answered.
/// Returns `None` for a stale hit or a degenerate triangle or transform; the result is flipped to
/// face the camera.
pub(super) fn sculpt_face_normal(
    scene: &occluview_core::Scene,
    hit: &ScenePickHit,
    camera: &occluview_core::Camera,
    worker_local_normal: Option<Vec3>,
) -> Option<Vec3> {
    let entry = scene.meshes().get(hit.layer_index)?;
    if entry.id() != hit.layer_id {
        return None;
    }
    let local = worker_local_normal.unwrap_or_else(|| {
        let base = hit.triangle_index.saturating_mul(3);
        let Some(indices) = entry.mesh.indices().get(base..base.saturating_add(3)) else {
            return Vec3::ZERO;
        };
        let vertex = |index: u32| {
            entry
                .mesh
                .vertices()
                .get(usize::try_from(index).ok()?)
                .map(|vertex| Vec3::from_array(vertex.position))
        };
        let (Some(a), Some(b), Some(c)) =
            (vertex(indices[0]), vertex(indices[1]), vertex(indices[2]))
        else {
            return Vec3::ZERO;
        };
        (b - a).cross(c - a).normalize_or_zero()
    });
    if !local.is_finite() || local.length_squared() <= f32::EPSILON {
        return None;
    }
    let determinant = entry.transform.matrix3.determinant();
    if !determinant.is_finite() || determinant.abs() <= f32::EPSILON {
        return None;
    }
    let normal = entry
        .transform
        .matrix3
        .inverse()
        .transpose()
        .mul_vec3(local)
        .normalize_or_zero();
    if !normal.is_finite() || normal.length_squared() <= f32::EPSILON {
        return None;
    }
    let toward_camera = (camera.eye() - hit.point).normalize_or_zero();
    if toward_camera.length_squared() > f32::EPSILON && normal.dot(toward_camera) < 0.0 {
        Some(-normal)
    } else {
        Some(normal)
    }
}

/// Index and id of the layer a brush may edit. With no preferred layer, the first visible triangle
/// mesh wins; a preferred layer that is missing, hidden, a point cloud, or empty yields `None`
/// rather than a fallback.
pub(super) fn sculpt_target(
    scene: &occluview_core::Scene,
    preferred: Option<SceneMeshId>,
) -> Option<(usize, SceneMeshId)> {
    scene
        .meshes()
        .iter()
        .enumerate()
        .find(|(_, entry)| {
            preferred.is_none_or(|layer_id| entry.id() == layer_id) && is_sculptable(entry)
        })
        .map(|(index, entry)| (index, entry.id()))
}

pub(super) fn is_sculptable(entry: &occluview_core::SceneMesh) -> bool {
    entry.visible && !entry.mesh.is_point_cloud() && entry.mesh.triangle_count() > 0
}
