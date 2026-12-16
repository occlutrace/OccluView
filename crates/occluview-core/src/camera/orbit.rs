//! Camera orbit gestures and view rotation.

use glam::{Quat, Vec2, Vec3};

use super::{Camera, orientation::wrap_angle_rad};

impl Camera {
    /// Orbit by yaw and pitch deltas in radians; non-finite components are ignored.
    pub fn orbit_by(&mut self, yaw_delta: f32, pitch_delta: f32) {
        let yaw_changes = yaw_delta.is_finite() && yaw_delta.abs() > 0.0;
        let pitch_changes = pitch_delta.is_finite() && pitch_delta.abs() > 0.0;
        if !yaw_changes && !pitch_changes {
            return;
        }
        let orientation_before = self.resolved_orientation();
        let mut yaw = self.yaw;
        let mut pitch = self.pitch;
        if yaw_delta.is_finite() {
            yaw = wrap_angle_rad(wrap_angle_sum(yaw, yaw_delta));
        }
        if pitch_delta.is_finite() {
            pitch = wrap_angle_rad(wrap_angle_sum(pitch, pitch_delta));
        }
        self.set_yaw_pitch(yaw, pitch);
        self.rotate_view_center_by_orientation_change(orientation_before);
    }

    /// Orbit about the viewport axes; positive `yaw_delta` moves the eye toward current right,
    /// positive `pitch_delta` toward current up.
    pub fn orbit_view_by(&mut self, yaw_delta: f32, pitch_delta: f32) {
        if !yaw_delta.is_finite() || !pitch_delta.is_finite() {
            return;
        }
        if yaw_delta.abs().to_bits() == 0 && pitch_delta.abs().to_bits() == 0 {
            return;
        }

        let Some((right, up, _forward)) = self.view_basis() else {
            return;
        };
        let offset = self.eye() - self.target;
        let radius = offset.length();
        if !radius.is_finite() || radius <= f32::EPSILON {
            return;
        }

        let pitch_rotation = Quat::from_axis_angle(right, -pitch_delta);
        let yaw_rotation = Quat::from_axis_angle(up, yaw_delta);
        let orientation = self.resolved_orientation();
        let next_orientation = (yaw_rotation * pitch_rotation * orientation).normalize();
        if !next_orientation.is_finite() || next_orientation.length_squared() <= f32::EPSILON {
            return;
        }

        self.rotate_view_center_around_pivot(yaw_rotation * pitch_rotation);
        self.orientation = Some(next_orientation);
        self.sync_yaw_pitch_from_orientation();
    }

    /// Arcball orbit between two NDC points (+Y up); points outside the unit disc map to the rim.
    pub fn orbit_trackball(&mut self, from_ndc: Vec2, to_ndc: Vec2) {
        if !from_ndc.is_finite() || !to_ndc.is_finite() {
            return;
        }

        let from = trackball_project(from_ndc);
        let to = trackball_project(to_ndc);
        if from.to_array().map(f32::to_bits) == to.to_array().map(f32::to_bits) {
            return;
        }
        let local_delta = Quat::from_rotation_arc(from, to);
        if !local_delta.is_finite() || local_delta.length_squared() <= f32::EPSILON {
            return;
        }

        let orientation = self.resolved_orientation();
        if !orientation.is_finite() || orientation.length_squared() <= f32::EPSILON {
            return;
        }
        let world_delta = orientation * local_delta * orientation.inverse();
        let next_orientation = (world_delta * orientation).normalize();
        if !next_orientation.is_finite() || next_orientation.length_squared() <= f32::EPSILON {
            return;
        }

        self.rotate_view_center_around_pivot(world_delta);
        self.orientation = Some(next_orientation);
        self.sync_yaw_pitch_from_orientation();
    }

    pub(super) fn rotate_view_center_by_orientation_change(&mut self, before: Quat) {
        let rotation = self.resolved_orientation() * before.inverse();
        self.rotate_view_center_around_pivot(rotation);
    }

    fn rotate_view_center_around_pivot(&mut self, rotation: Quat) {
        if !rotation.is_finite() || !self.target.is_finite() || !self.orbit_pivot.is_finite() {
            return;
        }
        let next = self.orbit_pivot + rotation * (self.target - self.orbit_pivot);
        if next.is_finite() {
            self.target = next;
        }
    }
}

fn wrap_angle_sum(angle: f32, delta: f32) -> f32 {
    let sum = angle + delta;
    if sum.is_finite() {
        return sum;
    }
    let wrapped = wrap_angle_rad(angle) + wrap_angle_rad(delta);
    if wrapped.is_finite() { wrapped } else { angle }
}

fn trackball_project(point: Vec2) -> Vec3 {
    let clamped = point.clamp(Vec2::splat(-1.35), Vec2::splat(1.35));
    let len_sq = clamped.length_squared();
    if len_sq <= 1.0 {
        Vec3::new(clamped.x, clamped.y, (1.0 - len_sq).sqrt()).normalize_or_zero()
    } else {
        Vec3::new(clamped.x, clamped.y, 0.0).normalize_or_zero()
    }
}
