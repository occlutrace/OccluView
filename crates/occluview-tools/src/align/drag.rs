//! Hand-drag and Ctrl-drag geometry for an orthographic viewport.

use eframe::egui;
use glam::{Affine3A, Quat, Vec2, Vec3};

use crate::i18n::MessageId;
use crate::ui::icons::AppIcon;

/// Maximum tilt angle per drag step in radians.
const MAX_TILT_STEP_RAD: f32 = 0.18;

/// Number of camera axes in a turn frame.
const TURN_AXIS_COUNT: usize = 3;

/// Minimum handedness of the camera axes for a turn gesture.
const MIN_TURN_HANDEDNESS: f32 = 0.99;

/// Minimum grab radius in millimeters for a turn gesture.
const MIN_TURN_RADIUS_MM: f32 = 1e-3;

/// How hand drags are restricted to world axes or planes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DragConstraint {
    /// Move without a constraint.
    #[default]
    Free,
    /// Move only along the world Z axis.
    ZOnly,
    /// Move only within the world XY plane.
    XyPlane,
}

impl DragConstraint {
    pub(in crate::align) fn label_key(self) -> MessageId {
        match self {
            Self::Free => crate::i18n::message_id!("align-constraint-free"),
            Self::ZOnly => crate::i18n::message_id!("align-constraint-z"),
            Self::XyPlane => crate::i18n::message_id!("align-constraint-xy"),
        }
    }

    pub(in crate::align) fn icon(self) -> AppIcon {
        match self {
            Self::Free => AppIcon::MoveLayer,
            Self::ZOnly => AppIcon::MoveVertical,
            Self::XyPlane => AppIcon::MovePlane,
        }
    }

    pub(in crate::align) fn hint_key(self) -> MessageId {
        match self {
            Self::Free => crate::i18n::message_id!("align-constraint-free-hint"),
            Self::ZOnly => crate::i18n::message_id!("align-constraint-z-hint"),
            Self::XyPlane => crate::i18n::message_id!("align-constraint-xy-hint"),
        }
    }
}

/// Millimeters per screen point for an orthographic viewport height.
pub fn mm_per_pixel(orthographic_height: f32, viewport_height: f32) -> f32 {
    orthographic_height.max(f32::EPSILON) / viewport_height.max(1.0)
}

/// Below this, Z-only drag stops and the XY plane slides along the view intersection.
const MIN_CONSTRAINT_FORESHORTENING: f32 = 0.2;

/// World translation in millimeters for cursor motion along `constraint`; `delta` is
/// view-plane travel and `toward_viewer` its normal.
pub fn constrain_translation(delta: Vec3, constraint: DragConstraint, toward_viewer: Vec3) -> Vec3 {
    if !delta.is_finite() || !toward_viewer.is_finite() {
        return Vec3::ZERO;
    }
    let normal = toward_viewer.normalize_or_zero();
    if normal.length_squared() <= f32::EPSILON {
        return Vec3::ZERO;
    }
    let moved = match constraint {
        DragConstraint::Free => delta,
        DragConstraint::ZOnly => {
            let shown = 1.0 - normal.z * normal.z;
            if shown < MIN_CONSTRAINT_FORESHORTENING * MIN_CONSTRAINT_FORESHORTENING {
                Vec3::ZERO
            } else {
                Vec3::new(0.0, 0.0, delta.z / shown)
            }
        }
        DragConstraint::XyPlane => {
            if normal.z.abs() < MIN_CONSTRAINT_FORESHORTENING {
                let shared = Vec3::Z.cross(normal).normalize_or_zero();
                shared * delta.dot(shared)
            } else {
                let in_plane = delta - normal * (delta.z / normal.z);
                Vec3::new(in_plane.x, in_plane.y, 0.0)
            }
        }
    };
    if moved.is_finite() { moved } else { Vec3::ZERO }
}

/// World translation in millimeters for a screen drag; zero on bad input.
pub fn screen_delta_to_world(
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
    if delta.is_finite() { delta } else { Vec3::ZERO }
}

/// Grab radius multiplier for a turn-ball gesture; a domain value, not a layout step.
const MAX_GRAB_RADII: f32 = 4.0_f32;

/// Camera axes and scan bounds for one Ctrl-drag step; lengths in millimeters.
#[derive(Clone, Copy, Debug)]
pub struct TurnFrame {
    /// Unit vector from the model toward the camera.
    pub toward_viewer: Vec3,
    /// Unit camera right axis in world space.
    pub camera_right: Vec3,
    /// Unit camera up axis in world space.
    pub camera_up: Vec3,
    /// Turn pivot in world millimeters.
    pub centre: Vec3,
    /// Turn ball radius in millimeters.
    pub radius: f32,
}

impl TurnFrame {
    /// Unit camera axes; `None` on non-finite fields, handedness below 0.99, or
    /// `radius` at most 1e-3 mm.
    fn axes(self) -> Option<[Vec3; TURN_AXIS_COUNT]> {
        let right = self.camera_right.normalize_or_zero();
        let up = self.camera_up.normalize_or_zero();
        let toward = self.toward_viewer.normalize_or_zero();
        let handedness = right.cross(up).dot(toward);
        (handedness.is_finite()
            && handedness >= MIN_TURN_HANDEDNESS
            && self.centre.is_finite()
            && self.radius.is_finite()
            && self.radius > MIN_TURN_RADIUS_MM)
            .then_some([right, up, toward])
    }
}

fn ball_point(offset: Vec2, radius: f32) -> Vec3 {
    let reach = offset.length();
    let height = if reach < radius * std::f32::consts::FRAC_1_SQRT_2 {
        (radius * radius - reach * reach).sqrt()
    } else {
        radius * radius / (2.0 * reach)
    };
    offset.extend(height)
}

/// Rotation moving the grabbed point by `travel`, capped at `MAX_TILT_STEP_RAD`; identity
/// on an unusable frame or non-finite `travel`.
pub fn turn_following_grab(grabbed: Vec3, travel: Vec3, frame: TurnFrame) -> Quat {
    let Some([right, up, toward]) = frame.axes() else {
        return Quat::IDENTITY;
    };
    if !travel.is_finite() {
        return Quat::IDENTITY;
    }
    let arm = grabbed - frame.centre;
    let mut from = Vec2::new(arm.dot(right), arm.dot(up));
    if !from.is_finite() || from.length() > frame.radius * MAX_GRAB_RADII {
        from = Vec2::ZERO;
    }
    let to = from + Vec2::new(travel.dot(right), travel.dot(up));
    let handle = ball_point(from, frame.radius);
    let target = ball_point(to, frame.radius);
    let normal = handle.cross(target);
    let angle = normal.length().atan2(handle.dot(target));
    let world_axis = (right * normal.x + up * normal.y + toward * normal.z).normalize_or_zero();
    if !angle.is_finite() || angle <= 0.0 || world_axis.length_squared() <= f32::EPSILON {
        return Quat::IDENTITY;
    }
    Quat::from_axis_angle(world_axis, angle.min(MAX_TILT_STEP_RAD))
}

/// Affine rotation about `pivot`; identity on non-finite input.
pub fn rotation_about_pivot(turn: Quat, pivot: Vec3) -> Affine3A {
    if !pivot.is_finite() || !turn.is_finite() {
        return Affine3A::IDENTITY;
    }
    let turn = turn.normalize();
    if !turn.is_finite() {
        return Affine3A::IDENTITY;
    }
    Affine3A::from_translation(pivot)
        * Affine3A::from_quat(turn)
        * Affine3A::from_translation(-pivot)
}

#[cfg(test)]
mod tests;
