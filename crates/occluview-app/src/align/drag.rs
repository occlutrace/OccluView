//! Hand-drag and Ctrl-drag geometry for an orthographic viewport.

use eframe::egui;
use glam::{Affine3A, Quat, Vec3};

/// Largest turn one Ctrl-drag frame may apply, in radians.
///
/// Caps a coalesced pointer event after a stall.
pub(crate) const MAX_TILT_STEP_RAD: f32 = 0.18;

/// Which directions a hand drag is allowed to move in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DragConstraint {
    /// Move in any direction.
    #[default]
    Free,
    /// Move only along the world Z axis.
    ZOnly,
    /// Move only within the world XY plane.
    XyPlane,
}

impl DragConstraint {
    /// Catalog key rendering the localized constraint label.
    pub(crate) fn label_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Free => crate::i18n::message_id!("align-constraint-free"),
            Self::ZOnly => crate::i18n::message_id!("align-constraint-z"),
            Self::XyPlane => crate::i18n::message_id!("align-constraint-xy"),
        }
    }

    /// The glyph the panel shows.
    pub(crate) fn icon(self) -> crate::ui::icons::AppIcon {
        use crate::ui::icons::AppIcon;
        match self {
            Self::Free => AppIcon::MoveLayer,
            Self::ZOnly => AppIcon::MoveVertical,
            Self::XyPlane => AppIcon::MovePlane,
        }
    }

    /// Catalog key rendering the localized one-line hint.
    pub(crate) fn hint_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Free => crate::i18n::message_id!("align-constraint-free-hint"),
            Self::ZOnly => crate::i18n::message_id!("align-constraint-z-hint"),
            Self::XyPlane => crate::i18n::message_id!("align-constraint-xy-hint"),
        }
    }
}

/// Millimetres per viewport pixel for an orthographic camera.
///
/// Both inputs are floored, so a zero-height viewport or camera stays finite.
pub(crate) fn mm_per_pixel(orthographic_height: f32, viewport_height: f32) -> f32 {
    orthographic_height.max(f32::EPSILON) / viewport_height.max(1.0)
}

/// How short a constrained axis, or how flat a plane, may look and still be
/// dragged. Below it the scan would move over five times the cursor's travel,
/// most of it in depth, out of the operator's sight; an end-on axis stops, and
/// a plane seen edge-on keeps only the line it shares with the view plane.
const MIN_CONSTRAINT_FORESHORTENING: f32 = 0.2;

/// The motion inside a constraint that keeps the scan under the cursor.
///
/// `delta` is the cursor's travel across the view plane, in world units, and
/// `toward_viewer` is the view plane's normal. Along the constrained axis the
/// scan moves by whatever makes its picture travel as far along the axis as
/// the cursor did; within the constrained plane it moves by whatever makes its
/// picture travel exactly as the cursor did. An axis the view shows end-on is
/// left out rather than made up for in depth; a plane seen edge-on keeps the
/// line it shares with the view plane.
pub(crate) fn constrain_translation(
    delta: Vec3,
    constraint: DragConstraint,
    toward_viewer: Vec3,
) -> Vec3 {
    let normal = toward_viewer.normalize_or_zero();
    match constraint {
        DragConstraint::Free => delta,
        DragConstraint::ZOnly => {
            // The squared length of the Z axis as the view shows it.
            let shown = 1.0 - normal.z * normal.z;
            if shown < MIN_CONSTRAINT_FORESHORTENING * MIN_CONSTRAINT_FORESHORTENING {
                Vec3::ZERO
            } else {
                Vec3::new(0.0, 0.0, delta.z / shown)
            }
        }
        DragConstraint::XyPlane => {
            if normal.z.abs() < MIN_CONSTRAINT_FORESHORTENING {
                // Edge-on, the plane shows as one line: the one it shares with
                // the view plane.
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
///
/// `world_per_pixel` is the orthographic height over the viewport height. The
/// screen y axis points down and the camera's up axis points up, hence the
/// negation.
///
/// Non-finite input, a non-positive `world_per_pixel`, or an overflowing
/// product returns zero.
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

/// A grab this many radii from the scan's centre is not a point on the scan;
/// it is read as a grab at the centre.
pub(crate) const MAX_GRAB_RADII: f32 = 4.0;

/// What one Ctrl-drag step turns a scan in: the camera's axes and the scan as
/// it stands.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TurnFrame {
    /// Unit vector from the scene towards the viewer.
    pub(crate) toward_viewer: Vec3,
    /// The camera's right axis.
    pub(crate) camera_right: Vec3,
    /// The camera's up axis.
    pub(crate) camera_up: Vec3,
    /// The world point the scan turns about: its own centre, so it turns in
    /// place instead of swinging away from the scan it is being seated on.
    pub(crate) centre: Vec3,
    /// The scan's bounding radius, in world units: the radius of the ball.
    pub(crate) radius: f32,
}

impl TurnFrame {
    /// The camera's right, up and towards-the-viewer axes when they form a
    /// right-handed orthonormal basis and the centre and radius are usable.
    ///
    /// A partial or skewed basis would silently turn a two-axis gesture into
    /// one-axis motion or reverse it, so anything else turns nothing.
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

/// Point on the virtual trackball, in camera axes (right, up, toward viewer).
///
/// A sphere of `radius` joins a hyperbolic sheet at 45 degrees, keeping the surface continuous outside it.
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
///
/// Both vectors are in world units on the view plane.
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
    // The arc from the handle to its target, taken from the cross and dot
    // products directly: a slow drag turns the scan by well under a milliradian
    // a step, which a cosine alone cannot tell from no turn at all.
    let normal = handle.cross(target);
    let angle = normal.length().atan2(handle.dot(target));
    let world_axis = (right * normal.x + up * normal.y + toward * normal.z).normalize_or_zero();
    if !angle.is_finite() || angle <= 0.0 || world_axis.length_squared() <= f32::EPSILON {
        return Quat::IDENTITY;
    }
    Quat::from_axis_angle(world_axis, angle.min(MAX_TILT_STEP_RAD))
}

/// Turn a scan around a world-space pivot.
///
/// The returned step is a world-space transform, meant to be pre-multiplied onto
/// the layer's pose exactly like the translation step.
///
/// A non-finite pivot or rotation yields the identity rather than turning
/// around an arbitrary point.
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

