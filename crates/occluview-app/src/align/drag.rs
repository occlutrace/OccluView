//! Hand-drag and Ctrl-drag geometry for an orthographic viewport.

use eframe::egui;
use glam::{Affine3A, Quat, Vec3};

/// Largest turn one Ctrl-drag frame may apply, in radians.
pub(crate) const MAX_TILT_STEP_RAD: f32 = 0.18;

/// Which directions a hand drag is allowed to move in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DragConstraint {
    #[default]
    Free,
    ZOnly,
    XyPlane,
}

impl DragConstraint {
    pub(crate) fn label_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Free => crate::i18n::message_id!("align-constraint-free"),
            Self::ZOnly => crate::i18n::message_id!("align-constraint-z"),
            Self::XyPlane => crate::i18n::message_id!("align-constraint-xy"),
        }
    }

    pub(crate) fn icon(self) -> crate::ui::icons::AppIcon {
        use crate::ui::icons::AppIcon;
        match self {
            Self::Free => AppIcon::MoveLayer,
            Self::ZOnly => AppIcon::MoveVertical,
            Self::XyPlane => AppIcon::MovePlane,
        }
    }

    pub(crate) fn hint_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Free => crate::i18n::message_id!("align-constraint-free-hint"),
            Self::ZOnly => crate::i18n::message_id!("align-constraint-z-hint"),
            Self::XyPlane => crate::i18n::message_id!("align-constraint-xy-hint"),
        }
    }
}

/// Millimetres per viewport pixel for an orthographic camera; inputs are floored.
pub(crate) fn mm_per_pixel(orthographic_height: f32, viewport_height: f32) -> f32 {
    orthographic_height.max(f32::EPSILON) / viewport_height.max(1.0)
}

/// How short a constrained axis, or how flat a plane, may look and still be dragged.
/// Below it an end-on axis stops and an edge-on plane keeps its shared line.
const MIN_CONSTRAINT_FORESHORTENING: f32 = 0.2;

/// The motion inside a constraint that keeps the scan under the cursor.
/// `delta` is cursor travel across the view plane and `toward_viewer` its normal.
pub(crate) fn constrain_translation(
    delta: Vec3,
    constraint: DragConstraint,
    toward_viewer: Vec3,
) -> Vec3 {
    let normal = toward_viewer.normalize_or_zero();
    match constraint {
        DragConstraint::Free => delta,
        DragConstraint::ZOnly => {
            // Squared length of the Z axis as the view shows it.
            let shown = 1.0 - normal.z * normal.z;
            if shown < MIN_CONSTRAINT_FORESHORTENING * MIN_CONSTRAINT_FORESHORTENING {
                Vec3::ZERO
            } else {
                Vec3::new(0.0, 0.0, delta.z / shown)
            }
        }
        DragConstraint::XyPlane => {
            if normal.z.abs() < MIN_CONSTRAINT_FORESHORTENING {
                // Edge-on, the plane shows as the line it shares with the view plane.
                let shared = Vec3::Z.cross(normal).normalize_or_zero();
                shared * delta.dot(shared)
            } else {
                let in_plane = delta - normal * (delta.z / normal.z);
                Vec3::new(in_plane.x, in_plane.y, 0.0)
            }
        }
    }
}

/// Convert a screen drag into a world translation across the view plane.
/// Returns zero for non-finite input, non-positive `world_per_pixel`, or an
/// overflowing product.
pub(crate) fn screen_delta_to_world(
    delta_px: egui::Vec2,
    camera_right: Vec3,
    camera_up: Vec3,
    world_per_pixel: f32,
) -> Vec3 {
    if !delta_px.is_finite()
        || !camera_right.is_finite()
        || !camera_up.is_finite()
        || !world_per_pixel.is_finite()
        || world_per_pixel <= 0.0
    {
        return Vec3::ZERO;
    }
    let delta =
        camera_right * (delta_px.x * world_per_pixel) - camera_up * (delta_px.y * world_per_pixel);
    if delta.is_finite() {
        delta
    } else {
        Vec3::ZERO
    }
}

/// A grab beyond this many radii from the centre is read as a centre grab.
pub(crate) const MAX_GRAB_RADII: f32 = 4.0;

/// The camera axes and the scan as it stands, for one Ctrl-drag step.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TurnFrame {
    pub(crate) toward_viewer: Vec3,
    pub(crate) camera_right: Vec3,
    pub(crate) camera_up: Vec3,
    /// The world point the scan turns about.
    pub(crate) centre: Vec3,
    pub(crate) radius: f32,
}

impl TurnFrame {
    /// The camera axes as a right-handed orthonormal basis, or `None` when they are not.
    fn axes(self) -> Option<[Vec3; 3]> {
        let right = self.camera_right.normalize_or_zero();
        let up = self.camera_up.normalize_or_zero();
        let toward = self.toward_viewer.normalize_or_zero();
        let handedness = right.cross(up).dot(toward);
        (handedness.is_finite()
            && handedness >= 0.99
            && self.centre.is_finite()
            && self.radius.is_finite()
            && self.radius > 1e-3)
            .then_some([right, up, toward])
    }
}

/// Point on the virtual trackball, in camera axes.
fn ball_point(offset: glam::Vec2, radius: f32) -> Vec3 {
    let reach = offset.length();
    let height = if reach < radius * std::f32::consts::FRAC_1_SQRT_2 {
        (radius * radius - reach * reach).sqrt()
    } else {
        radius * radius / (2.0 * reach)
    };
    offset.extend(height)
}

/// Rotation that moves the grabbed point by `travel`, capped at `MAX_TILT_STEP_RAD`.
pub(crate) fn turn_following_grab(grabbed: Vec3, travel: Vec3, frame: TurnFrame) -> Quat {
    let Some([right, up, toward]) = frame.axes() else {
        return Quat::IDENTITY;
    };
    if !travel.is_finite() {
        return Quat::IDENTITY;
    }
    let arm = grabbed - frame.centre;
    let mut from = glam::Vec2::new(arm.dot(right), arm.dot(up));
    // A point of the scan cannot be far outside its own bounding sphere.
    if !from.is_finite() || from.length() > frame.radius * MAX_GRAB_RADII {
        from = glam::Vec2::ZERO;
    }
    let to = from + glam::Vec2::new(travel.dot(right), travel.dot(up));
    let handle = ball_point(from, frame.radius);
    let target = ball_point(to, frame.radius);
    // Cross and dot give the arc; a slow drag's angle is below cosine resolution.
    let normal = handle.cross(target);
    let angle = normal.length().atan2(handle.dot(target));
    let world_axis = (right * normal.x + up * normal.y + toward * normal.z).normalize_or_zero();
    if !angle.is_finite() || angle <= 0.0 || world_axis.length_squared() <= f32::EPSILON {
        return Quat::IDENTITY;
    }
    Quat::from_axis_angle(world_axis, angle.min(MAX_TILT_STEP_RAD))
}

/// Turn a scan around a world-space pivot; identity for non-finite input.
pub(crate) fn rotation_about_pivot(turn: Quat, pivot: Vec3) -> Affine3A {
    if !pivot.is_finite() || !turn.is_finite() {
        return Affine3A::IDENTITY;
    }
    Affine3A::from_translation(pivot)
        * Affine3A::from_quat(turn)
        * Affine3A::from_translation(-pivot)
}

#[cfg(test)]
#[path = "drag_tests.rs"]
mod tests;

