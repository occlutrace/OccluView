//! Stateless geometry for the cut disc: follow orientation, normal smoothing,
//! radius scaling, hit-testing and drag transforms. Every function is pure; the
//! state machine lives in [`crate::cut::cut_manipulator`].

use crate::cut::cut_manipulator::{
    ArchFrame, CutCursor, CutFrameInput, DiscDrag, DiscPose, CENTER_GRAB_RADIUS_PX,
    MAX_DISC_RADIUS_MM, MIN_DISC_RADIUS_MM, RADIUS_WHEEL_STEP, RIM_GRAB_RADIUS_PX,
};
use eframe::egui::Pos2;
use glam::{Quat, Vec2, Vec3};

/// Blend range on the sine of the angle between normal and view; a range
/// avoids flipping the disc on a small cursor move.
const FOLLOW_BLEND_START: f32 = 0.015;
const FOLLOW_BLEND_END: f32 = 0.12;

/// Plane normal at `point`: the arch tangent, else the cross of normal and
/// view blended from `camera_right`.
pub(crate) fn follow_plane_normal(
    arch_frame: Option<ArchFrame>,
    point: Vec3,
    surface_normal: Vec3,
    view_dir: Vec3,
    camera_right: Vec3,
) -> Vec3 {
    if let Some(tangent) = arch_frame.and_then(|frame| local_arch_tangent(frame, point)) {
        return tangent;
    }
    let fallback = camera_right.normalize_or(Vec3::X);
    let n = surface_normal.normalize_or_zero();
    let v = view_dir.normalize_or_zero();
    let cross = n.cross(v);
    let length = cross.length();
    if length <= f32::EPSILON {
        return fallback;
    }
    let surface_driven = cross / length;
    let oriented_fallback = if surface_driven.dot(fallback) < 0.0 {
        -fallback
    } else {
        fallback
    };
    let linear =
        ((length - FOLLOW_BLEND_START) / (FOLLOW_BLEND_END - FOLLOW_BLEND_START)).clamp(0.0, 1.0);
    let blend = linear * linear * (3.0 - 2.0 * linear);
    oriented_fallback
        .lerp(surface_driven, blend)
        .normalize_or(oriented_fallback)
}

/// Along-the-arch tangent at `point`, or `None` when the spoke is undefined.
fn local_arch_tangent(frame: ArchFrame, point: Vec3) -> Option<Vec3> {
    let spoke = local_arch_normal(frame, point)?;
    let occlusal_up = frame.axis0.cross(frame.axis1);
    let tangent = occlusal_up.cross(spoke).normalize_or_zero();
    (tangent.length_squared() > f32::EPSILON).then_some(tangent)
}

/// Radial spoke at `point`, or `None` near the centroid or for a degenerate
/// frame.
fn local_arch_normal(frame: ArchFrame, point: Vec3) -> Option<Vec3> {
    let offset = point - frame.centroid;
    let in_plane = frame.axis0 * offset.dot(frame.axis0) + frame.axis1 * offset.dot(frame.axis1);
    let normalized = in_plane.normalize_or_zero();
    (normalized.length_squared() > f32::EPSILON).then_some(normalized)
}

/// Exponential smoothing toward `raw`; falls back to the sample when there is
/// no prior state.
pub(crate) fn smooth_normal(prev: Option<Vec3>, raw: Vec3, blend: f32) -> Vec3 {
    let mut raw = raw.normalize_or_zero();
    match prev {
        Some(prev) if prev.length_squared() > f32::EPSILON => {
            let prev = prev.normalize_or(raw);
            if prev.dot(raw) < 0.0 {
                raw = -raw;
            }
            prev.lerp(raw, blend).normalize_or(prev)
        }
        _ => raw,
    }
}

pub(crate) fn camera_keep_side(pose: &DiscPose, eye: Vec3) -> bool {
    pose.plane_normal.dot(eye - pose.center) >= 0.0
}

pub(crate) fn scale_radius(radius: f32, notches: f32) -> f32 {
    if !notches.is_finite() {
        return radius.clamp(MIN_DISC_RADIUS_MM, MAX_DISC_RADIUS_MM);
    }
    (radius * RADIUS_WHEEL_STEP.powf(notches)).clamp(MIN_DISC_RADIUS_MM, MAX_DISC_RADIUS_MM)
}

/// Classify a primary press into a drag. Ctrl tilts, an unmodified press on the
/// body translates, and the halo outside the rim pushes or pulls.
pub(crate) fn begin_drag(pose: &DiscPose, input: &CutFrameInput) -> Option<DiscDrag> {
    let center = input.disc_center_screen?;
    let pointer = input.pointer?;
    let distance = (pointer - center).length();
    let radius = input.disc_radius_screen.max(0.0);
    if input.ctrl {
        if distance <= radius + RIM_GRAB_RADIUS_PX {
            return Some(DiscDrag::Tilt {
                normal0: pose.plane_normal,
                pointer0: pointer,
            });
        }
        return None;
    }
    if distance <= radius.max(CENTER_GRAB_RADIUS_PX) {
        return Some(DiscDrag::Translate {
            center0: pose.center,
            ray_origin0: input.ray_origin,
        });
    }
    if distance <= radius + RIM_GRAB_RADIUS_PX {
        return Some(DiscDrag::PushPull {
            center0: pose.center,
            ray_origin0: input.ray_origin,
        });
    }
    None
}

pub(crate) fn hover_cursor(pose: &DiscPose, input: &CutFrameInput) -> CutCursor {
    let probe = CutFrameInput {
        ctrl: false,
        ..*input
    };
    if begin_drag(pose, &probe).is_some() || (input.ctrl && begin_drag(pose, input).is_some()) {
        CutCursor::Grab
    } else {
        CutCursor::Default
    }
}

pub(crate) fn apply_drag(pose: &mut DiscPose, drag: DiscDrag, input: &CutFrameInput) {
    match drag {
        DiscDrag::Translate {
            center0,
            ray_origin0,
        } => {
            pose.center =
                translate_in_plane(center0, ray_origin0, input.ray_origin, input.view_dir);
        }
        DiscDrag::PushPull {
            center0,
            ray_origin0,
        } => {
            pose.center = push_pull(center0, pose.plane_normal, ray_origin0, input.ray_origin);
        }
        DiscDrag::Tilt { normal0, pointer0 } => {
            if let (Some(pointer), Some(center)) = (input.pointer, input.disc_center_screen) {
                let rotation = arcball_rotation(
                    center,
                    pointer0,
                    pointer,
                    input.disc_radius_screen.max(1.0),
                    input.camera_right,
                    input.camera_up,
                    input.view_dir,
                );
                pose.plane_normal = (rotation * normal0).normalize_or(normal0);
            }
        }
    }
}

/// Move the disc in the screen plane, keeping orientation and along-normal
/// offset.
pub(crate) fn translate_in_plane(
    center0: Vec3,
    ray_origin0: Vec3,
    ray_origin_now: Vec3,
    view_dir: Vec3,
) -> Vec3 {
    let delta = ray_origin_now - ray_origin0;
    let view = view_dir.normalize_or_zero();
    let planar = delta - view * delta.dot(view);
    center0 + planar
}

/// Slide the center along the plane normal by the pointer motion's normal
/// component.
pub(crate) fn push_pull(
    center0: Vec3,
    plane_normal: Vec3,
    ray_origin0: Vec3,
    ray_origin_now: Vec3,
) -> Vec3 {
    let normal = plane_normal.normalize_or_zero();
    let along = (ray_origin_now - ray_origin0).dot(normal);
    center0 + normal * along
}

/// Rotation carrying the press point to the current point on a screen-space
/// sphere of the disc's radius.
#[allow(clippy::too_many_arguments)]
pub(crate) fn arcball_rotation(
    center: Pos2,
    pointer0: Pos2,
    pointer1: Pos2,
    radius_px: f32,
    camera_right: Vec3,
    camera_up: Vec3,
    view_dir: Vec3,
) -> Quat {
    let s0 = arcball_sphere_vec(
        center,
        pointer0,
        radius_px,
        camera_right,
        camera_up,
        view_dir,
    );
    let s1 = arcball_sphere_vec(
        center,
        pointer1,
        radius_px,
        camera_right,
        camera_up,
        view_dir,
    );
    if s0.length_squared() <= f32::EPSILON || s1.length_squared() <= f32::EPSILON {
        return Quat::IDENTITY;
    }
    Quat::from_rotation_arc(s0.normalize(), s1.normalize())
}

/// Sphere vector in world space; the out-of-screen axis points at the camera.
#[allow(clippy::too_many_arguments)]
fn arcball_sphere_vec(
    center: Pos2,
    pointer: Pos2,
    radius_px: f32,
    camera_right: Vec3,
    camera_up: Vec3,
    view_dir: Vec3,
) -> Vec3 {
    let dx = (pointer.x - center.x) / radius_px;
    let dy = -(pointer.y - center.y) / radius_px;
    let planar_sq = dx * dx + dy * dy;
    let (sx, sy, sz) = if planar_sq <= 1.0 {
        (dx, dy, (1.0 - planar_sq).sqrt())
    } else {
        let inv = 1.0 / planar_sq.sqrt();
        (dx * inv, dy * inv, 0.0)
    };
    camera_right.normalize_or_zero() * sx + camera_up.normalize_or_zero() * sy
        - view_dir.normalize_or_zero() * sz
}

/// Closest parameter on `a`–`b` to `point` and squared pixel distance. A
/// degenerate segment yields `t = 0`.
pub(crate) fn closest_param_on_segment(point: Pos2, a: Pos2, b: Pos2) -> (f32, f32) {
    occluview_geometry::closest_param_on_segment_2d(
        Vec2::new(point.x, point.y),
        Vec2::new(a.x, a.y),
        Vec2::new(b.x, b.y),
    )
}

/// Snap `click` to the nearest point on a projected segment within `radius_px`
/// panel pixels, interpolated in world space.
pub(crate) fn snap_to_contour<I>(
    click: Pos2,
    segments: I,
    project: impl Fn(Vec3) -> Pos2,
    radius_px: f32,
) -> Option<Vec3>
where
    I: IntoIterator<Item = (Vec3, Vec3)>,
{
    let radius_sq = radius_px * radius_px;
    let mut best: Option<(f32, Vec3)> = None;
    for (world_a, world_b) in segments {
        let (t, dist_sq) = closest_param_on_segment(click, project(world_a), project(world_b));
        if dist_sq <= radius_sq && best.is_none_or(|(best_dist, _)| dist_sq < best_dist) {
            best = Some((dist_sq, world_a.lerp(world_b, t)));
        }
    }
    best.map(|(_, world)| world)
}

#[cfg(test)]
#[path = "cut_geometry_tests.rs"]
mod tests;
