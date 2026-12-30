//! Sculpt stroke helpers: localized brush rays, brush settings, and clip plane visibility.

use eframe::egui;
use glam::{Affine3A, Vec3};
use occluview_core::Camera;
use occluview_render::ClipPlane;

use crate::sculpt::kernel::BrushRayStep;
use crate::sculpt::tool::{SculptTip, SculptToolKind};
use crate::viewer::viewport_ray;

/// Number of homogeneous components in a clip plane.
const CLIP_PLANE_COEFFICIENTS: usize = 4;
/// Tolerance for comparing ray distance to the clip interval in millimeters.
const CLIP_DISTANCE_EPSILON: f32 = 1e-5;
/// Tolerance for comparing signed distances to the clip plane.
const CLIP_VISIBLE_SIDE_EPSILON: f64 = 1e-5;

pub(super) struct LocalBrushRayInput<'a> {
    pub(super) camera: &'a Camera,
    pub(super) viewport_rect: egui::Rect,
    pub(super) pointer: egui::Pos2,
    pub(super) world_to_local: Affine3A,
    pub(super) local_per_world: f32,
    pub(super) clip_plane: ClipPlane,
    pub(super) brush: BrushSettings,
}

pub(super) struct BrushSettings {
    pub(super) kind: SculptToolKind,
    pub(super) tip: SculptTip,
    pub(super) shift: bool,
    pub(super) command: bool,
    pub(super) radius_world_mm: f32,
    pub(super) strength: f32,
    pub(super) hold: bool,
}

/// Brush ray step in mesh-local millimeters, with the radius clamped to the tip range.
pub(super) fn local_brush_ray_step(input: LocalBrushRayInput<'_>) -> Option<BrushRayStep> {
    let LocalBrushRayInput {
        camera,
        viewport_rect,
        pointer,
        world_to_local,
        local_per_world,
        clip_plane,
        brush,
    } = input;
    let BrushSettings {
        kind,
        tip,
        shift,
        command,
        radius_world_mm,
        strength,
        hold,
    } = brush;
    if !camera.near.is_finite()
        || !camera.far.is_finite()
        || camera.far < camera.near
        || !radius_world_mm.is_finite()
        || radius_world_mm <= 0.0
        || !strength.is_finite()
    {
        return None;
    }
    let (world_origin, world_direction) = viewport_ray(camera, viewport_rect, pointer)?;
    let localized = localize_visible_ray(
        world_origin,
        world_direction,
        VisibleRayTransform {
            camera_near: camera.near,
            camera_far: camera.far,
            world_to_local,
            local_per_world,
        },
    )?;
    let local_origin = localized.origin;
    let local_direction = localized.direction;
    if !local_origin.is_finite()
        || !local_direction.is_finite()
        || local_direction.length_squared() <= f32::EPSILON
    {
        return None;
    }
    let clip_plane = local_clip_plane(world_to_local, clip_plane);
    let (radius_min, radius_max) = tip.radius_range_mm();
    let strength = kind.dab_strength(strength, shift);
    let camera_right = camera
        .view_direction()
        .cross(camera.view_up())
        .normalize_or_zero();
    let local_axis = world_to_local
        .transform_vector3(camera_right)
        .normalize_or_zero();
    let mode = kind.brush_mode(shift, command);
    Some(BrushRayStep {
        origin: local_origin.to_array(),
        direction: local_direction.to_array(),
        near_mm: localized.near_mm,
        far_mm: localized.far_mm,
        clip_plane,
        radius_mm: (radius_world_mm * local_per_world)
            .clamp(radius_min * local_per_world, radius_max * local_per_world),
        strength,
        mode,
        tip,
        axis: (tip == SculptTip::Knife
            && local_axis.is_finite()
            && local_axis.length_squared() > f32::EPSILON)
            .then_some(local_axis.to_array()),
        hold,
        preserve_skirt: command && mode != crate::sculpt::kernel::BrushMode::Relax,
        // The caller stamps the time of the input the ray comes from.
        at_ms: 0.0,
    })
}

/// Enabled section plane in mesh-local coordinates; `None` when disabled.
/// The world normal is transformed as a covector.
pub(super) fn local_clip_plane(
    world_to_local: Affine3A,
    clip_plane: ClipPlane,
) -> Option<[f64; CLIP_PLANE_COEFFICIENTS]> {
    (clip_plane.enabled != 0).then(|| {
        let normal = Vec3::from_array(clip_plane.normal);
        let local_to_world = world_to_local.inverse();
        let linear = local_to_world.matrix3;
        let local_normal = Vec3::new(
            normal.dot(linear.x_axis.into()),
            normal.dot(linear.y_axis.into()),
            normal.dot(linear.z_axis.into()),
        );
        let local_constant = normal.dot(local_to_world.translation.into()) - clip_plane.distance;
        [
            f64::from(local_normal.x),
            f64::from(local_normal.y),
            f64::from(local_normal.z),
            f64::from(local_constant),
        ]
    })
}

/// Whether `point` lies inside the visible ray interval and on the clip plane's visible side.
pub(super) fn local_ray_hit_is_visible(
    point: Vec3,
    origin: Vec3,
    direction: Vec3,
    far_mm: f32,
    clip_plane: Option<[f64; CLIP_PLANE_COEFFICIENTS]>,
) -> bool {
    let distance = (point - origin).dot(direction);
    point.is_finite()
        && distance.is_finite()
        && distance >= -CLIP_DISTANCE_EPSILON
        && distance <= far_mm + CLIP_DISTANCE_EPSILON
        && clip_plane.is_none_or(|[x, y, z, w]| {
            let visible_side =
                x * f64::from(point.x) + y * f64::from(point.y) + z * f64::from(point.z) + w;
            visible_side.is_finite() && visible_side >= -CLIP_VISIBLE_SIDE_EPSILON
        })
}

struct LocalizedVisibleRay {
    origin: Vec3,
    direction: Vec3,
    near_mm: f32,
    far_mm: f32,
}

struct VisibleRayTransform {
    camera_near: f32,
    camera_far: f32,
    world_to_local: Affine3A,
    local_per_world: f32,
}

/// Move the ray origin to the camera near plane, preserving the visible interval.
fn localize_visible_ray(
    world_origin: Vec3,
    world_direction: Vec3,
    transform: VisibleRayTransform,
) -> Option<LocalizedVisibleRay> {
    let VisibleRayTransform {
        camera_near,
        camera_far,
        world_to_local,
        local_per_world,
    } = transform;
    if !camera_near.is_finite()
        || !camera_far.is_finite()
        || camera_far < camera_near
        || !local_per_world.is_finite()
        || local_per_world <= 0.0
    {
        return None;
    }
    let world_direction = world_direction.normalize_or_zero();
    if !world_origin.is_finite()
        || !world_direction.is_finite()
        || world_direction.length_squared() <= f32::EPSILON
    {
        return None;
    }
    let near_origin = world_origin + world_direction * camera_near;
    let origin = world_to_local.transform_point3(near_origin);
    let direction = world_to_local
        .transform_vector3(world_direction)
        .normalize_or_zero();
    let far_mm = (camera_far - camera_near) * local_per_world;
    (origin.is_finite()
        && direction.is_finite()
        && direction.length_squared() > f32::EPSILON
        && far_mm.is_finite()
        && far_mm >= 0.0)
        .then_some(LocalizedVisibleRay {
            origin,
            direction,
            near_mm: 0.0,
            far_mm,
        })
}
