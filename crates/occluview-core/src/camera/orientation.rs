//! Camera orientation helpers: yaw/pitch and quaternion conversion, view basis, and eye position.

use glam::{Quat, Vec3};

use super::Camera;

impl Camera {
    /// Unit vector from the eye toward the target; zero when they coincide.
    #[must_use]
    pub fn view_direction(self) -> Vec3 {
        (self.target - self.eye()).normalize_or_zero()
    }

    /// Unit up vector of the current view; world Y when the orientation is degenerate.
    #[must_use]
    pub fn view_up(self) -> Vec3 {
        self.view_basis()
            .map_or(Vec3::Y, |(_right, up, _forward)| up)
    }

    pub(super) fn view_basis(self) -> Option<(Vec3, Vec3, Vec3)> {
        let rotation = self.resolved_orientation();
        if !rotation.is_finite() || rotation.length_squared() <= f32::EPSILON {
            return None;
        }
        let right = (rotation * Vec3::X).normalize_or_zero();
        let forward = (rotation * Vec3::NEG_Z).normalize_or_zero();
        let up = (rotation * Vec3::Y).normalize_or_zero();
        if right.length_squared() <= f32::EPSILON
            || up.length_squared() <= f32::EPSILON
            || forward.length_squared() <= f32::EPSILON
        {
            return None;
        }
        Some((right, up, forward))
    }

    pub(super) fn resolved_orientation(self) -> Quat {
        self.orientation
            .unwrap_or_else(|| orientation_from_yaw_pitch(self.yaw, self.pitch))
    }

    pub(super) fn set_yaw_pitch(&mut self, yaw: f32, pitch: f32) {
        self.yaw = yaw;
        self.pitch = pitch;
        self.orientation = Some(orientation_from_yaw_pitch(yaw, pitch));
    }

    pub(super) fn sync_yaw_pitch_from_orientation(&mut self) {
        let eye_dir = (self.resolved_orientation() * Vec3::Z).normalize_or_zero();
        if eye_dir.length_squared() <= f32::EPSILON {
            return;
        }
        let up = self.resolved_orientation() * Vec3::Y;
        let (yaw, pitch) = yaw_pitch_from_direction_near(eye_dir, up, self.pitch);
        self.yaw = yaw;
        self.pitch = pitch;
    }

    /// Eye position `distance` millimeters from `target`, opposite the view direction.
    #[must_use]
    pub fn eye(self) -> Vec3 {
        let dir = (self.resolved_orientation() * Vec3::Z).normalize_or_zero();
        self.target + dir * self.distance
    }
}

/// Cosine below which an up vector says nothing about which side of vertical the view is on.
const UP_MATCH_TOLERANCE: f32 = 1e-3;

pub(super) fn wrap_angle_rad(angle: f32) -> f32 {
    (angle + core::f32::consts::PI).rem_euclid(core::f32::consts::TAU) - core::f32::consts::PI
}

fn orientation_from_yaw_pitch(yaw: f32, pitch: f32) -> Quat {
    Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-pitch)
}

/// Of the two yaw/pitch pairs that look along `dir`, the one whose up vector is closer to
/// `up`; on a quarter roll, where neither is, the one nearer `reference_pitch`.
fn yaw_pitch_from_direction_near(dir: Vec3, up: Vec3, reference_pitch: f32) -> (f32, f32) {
    let yaw = wrap_angle_rad(dir.x.atan2(dir.z));
    let pitch = dir.y.clamp(-1.0, 1.0).asin();
    let upright = (yaw, pitch);
    let inverted = (
        wrap_angle_rad(yaw + core::f32::consts::PI),
        wrap_angle_rad(core::f32::consts::PI - pitch),
    );
    let lean = (orientation_from_yaw_pitch(upright.0, upright.1) * Vec3::Y).dot(up);
    let use_inverted = if lean.abs() > UP_MATCH_TOLERANCE {
        lean < 0.0
    } else {
        angular_distance(inverted.1, reference_pitch) < angular_distance(upright.1, reference_pitch)
    };
    if use_inverted { inverted } else { upright }
}

fn angular_distance(a: f32, b: f32) -> f32 {
    wrap_angle_rad(a - b).abs()
}
