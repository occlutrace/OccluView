//! Stateless geometry for the cut disc: orientation, normal smoothing, radius scaling,
//! hit-testing and drags.

use eframe::egui::Pos2;
use glam::{Quat, Vec2, Vec3};

use crate::cut::cut_manipulator::{
    ArchFrame, CENTER_GRAB_RADIUS_PX, CutCursor, CutFrameInput, CutKeys, DiscDrag, DiscPose,
    MAX_DISC_RADIUS_MM, MIN_DISC_RADIUS_MM, RADIUS_WHEEL_STEP, RIM_GRAB_RADIUS_PX,
};

/// Lower zoom ratio where the follow-plane blend starts.
const FOLLOW_BLEND_START: f32 = 0.015;

/// Upper zoom ratio where the follow-plane blend completes.
const FOLLOW_BLEND_END: f32 = 0.12;

/// Cubic smoothstep constant subtracted from twice the linear blend.
const SMOOTHSTEP_CUBIC_OFFSET: f32 = 3.0;

pub(super) fn follow_plane_normal(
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
    let blend = linear * linear * (SMOOTHSTEP_CUBIC_OFFSET - 2.0 * linear);
    oriented_fallback
        .lerp(surface_driven, blend)
        .normalize_or(oriented_fallback)
}

fn local_arch_tangent(frame: ArchFrame, point: Vec3) -> Option<Vec3> {
    let spoke = local_arch_normal(frame, point)?;
    let occlusal_up = frame.axis0.cross(frame.axis1);
    let tangent = occlusal_up.cross(spoke).normalize_or_zero();
    (tangent.length_squared() > f32::EPSILON).then_some(tangent)
}

fn local_arch_normal(frame: ArchFrame, point: Vec3) -> Option<Vec3> {
    let offset = point - frame.centroid;
    let in_plane = frame.axis0 * offset.dot(frame.axis0) + frame.axis1 * offset.dot(frame.axis1);
    let normalized = in_plane.normalize_or_zero();
    (normalized.length_squared() > f32::EPSILON).then_some(normalized)
}

pub(super) fn smooth_normal(prev: Option<Vec3>, raw: Vec3, blend: f32) -> Vec3 {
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

/// Whether the camera eye lies on the positive side of the disc plane.
pub fn camera_keep_side(pose: &DiscPose, eye: Vec3) -> bool {
    pose.plane_normal.dot(eye - pose.center) >= 0.0
}

pub(super) fn scale_radius(radius: f32, notches: f32) -> f32 {
    if !notches.is_finite() {
        return radius.clamp(MIN_DISC_RADIUS_MM, MAX_DISC_RADIUS_MM);
    }
    (radius * RADIUS_WHEEL_STEP.powf(notches)).clamp(MIN_DISC_RADIUS_MM, MAX_DISC_RADIUS_MM)
}

/// Classify a press: Ctrl tilts, the body translates, the rim halo pushes or pulls.
pub(super) fn begin_drag(pose: &DiscPose, input: &CutFrameInput) -> Option<DiscDrag> {
    let center = input.disc_center_screen?;
    let pointer = input.pointer?;
    if !input.disc_radius_screen.is_finite() {
        return None;
    }
    let distance = (pointer - center).length();
    let radius = input.disc_radius_screen.max(0.0);
    if input.keys.ctrl() {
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

pub(super) fn hover_cursor(pose: &DiscPose, input: &CutFrameInput) -> CutCursor {
    let probe = CutFrameInput {
        keys: input.keys.without(CutKeys::CTRL),
        ..*input
    };
    if begin_drag(pose, &probe).is_some()
        || (input.keys.ctrl() && begin_drag(pose, input).is_some())
    {
        CutCursor::Grab
    } else {
        CutCursor::Default
    }
}

pub(super) fn apply_drag(pose: &mut DiscPose, drag: DiscDrag, input: &CutFrameInput) {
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
            if !input.disc_radius_screen.is_finite() {
                return;
            }
            if let (Some(pointer), Some(center)) = (input.pointer, input.disc_center_screen)
                && pointer.is_finite()
                && pointer != pointer0
            {
                let rotation = arcball_rotation(
                    center,
                    pointer0,
                    pointer,
                    ArcballView {
                        radius_px: input.disc_radius_screen.max(1.0),
                        right: input.camera_right,
                        up: input.camera_up,
                        view_dir: input.view_dir,
                    },
                );
                if let Some(normal) = (rotation * normal0).try_normalize()
                    && normal.is_finite()
                {
                    pose.plane_normal = normal;
                }
            }
        }
    }
}

fn translate_in_plane(
    center0: Vec3,
    ray_origin0: Vec3,
    ray_origin_now: Vec3,
    view_dir: Vec3,
) -> Vec3 {
    if !center0.is_finite()
        || !ray_origin0.is_finite()
        || !ray_origin_now.is_finite()
        || !view_dir.is_finite()
    {
        return center0;
    }
    let delta = ray_origin_now - ray_origin0;
    let view = view_dir.normalize_or_zero();
    if view.length_squared() <= f32::EPSILON {
        return center0;
    }
    let planar = delta - view * delta.dot(view);
    let moved = center0 + planar;
    if moved.is_finite() { moved } else { center0 }
}

fn push_pull(center0: Vec3, plane_normal: Vec3, ray_origin0: Vec3, ray_origin_now: Vec3) -> Vec3 {
    let normal = plane_normal.normalize_or_zero();
    let along = (ray_origin_now - ray_origin0).dot(normal);
    let moved = center0 + normal * along;
    if moved.is_finite() { moved } else { center0 }
}

#[derive(Clone, Copy)]
struct ArcballView {
    radius_px: f32,
    right: Vec3,
    up: Vec3,
    view_dir: Vec3,
}

fn arcball_rotation(center: Pos2, pointer0: Pos2, pointer1: Pos2, view: ArcballView) -> Quat {
    if !center.is_finite()
        || !pointer0.is_finite()
        || !pointer1.is_finite()
        || !view.radius_px.is_finite()
        || view.radius_px <= f32::EPSILON
        || !view.right.is_finite()
        || !view.up.is_finite()
        || !view.view_dir.is_finite()
    {
        return Quat::IDENTITY;
    }
    let s0 = arcball_sphere_vec(center, pointer0, &view);
    let s1 = arcball_sphere_vec(center, pointer1, &view);
    if s0.length_squared() <= f32::EPSILON || s1.length_squared() <= f32::EPSILON {
        return Quat::IDENTITY;
    }
    let rotation = Quat::from_rotation_arc(s0.normalize(), s1.normalize());
    if rotation.is_finite() {
        rotation
    } else {
        Quat::IDENTITY
    }
}

fn arcball_sphere_vec(center: Pos2, pointer: Pos2, view: &ArcballView) -> Vec3 {
    let dx = (pointer.x - center.x) / view.radius_px;
    let dy = -(pointer.y - center.y) / view.radius_px;
    let planar_sq = dx * dx + dy * dy;
    let (sx, sy, sz) = if planar_sq <= 1.0 {
        (dx, dy, (1.0 - planar_sq).sqrt())
    } else {
        let inv = 1.0 / planar_sq.sqrt();
        (dx * inv, dy * inv, 0.0)
    };
    view.right.normalize_or_zero() * sx + view.up.normalize_or_zero() * sy
        - view.view_dir.normalize_or_zero() * sz
}

/// Closest parameter on the segment `a` to `b` to `point` and squared pixel distance; a
/// degenerate segment yields `t = 0`.
fn closest_param_on_segment(point: Pos2, a: Pos2, b: Pos2) -> (f32, f32) {
    occluview_geometry::closest_param_on_segment_2d(
        Vec2::new(point.x, point.y),
        Vec2::new(a.x, a.y),
        Vec2::new(b.x, b.y),
    )
}

pub(super) fn snap_to_contour<I>(
    click: Pos2,
    segments: I,
    project: impl Fn(Vec3) -> Pos2,
    radius_px: f32,
) -> Option<Vec3>
where
    I: IntoIterator<Item = (Vec3, Vec3)>,
{
    if !click.is_finite() || !radius_px.is_finite() || radius_px < 0.0 {
        return None;
    }
    let radius_sq = radius_px * radius_px;
    let mut best: Option<(f32, Vec3)> = None;
    for (world_a, world_b) in segments {
        if !world_a.is_finite() || !world_b.is_finite() {
            continue;
        }
        let (t, dist_sq) = closest_param_on_segment(click, project(world_a), project(world_b));
        let snapped = world_a.lerp(world_b, t);
        if snapped.is_finite()
            && dist_sq <= radius_sq
            && best.is_none_or(|(best_dist, _)| dist_sq < best_dist)
        {
            best = Some((dist_sq, snapped));
        }
    }
    best.map(|(_, world)| world)
}

#[cfg(test)]
mod tests;
