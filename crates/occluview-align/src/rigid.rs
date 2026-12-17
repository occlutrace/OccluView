//! The rigid pose shared by registration and deviation, stored in f64.

use glam::{Affine3A, DMat3, DQuat, DVec3, Mat3, Quat, Vec3};

const ORTHONORMAL_TOLERANCE: f32 = 1e-3;

/// A rotation followed by a translation in millimeters; no scale.
/// Constructors normalize `rotation`; direct field writes are assumed unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rigid {
    /// Rotation quaternion.
    pub rotation: DQuat,
    /// Translation in millimeters.
    pub translation: DVec3,
}

impl Default for Rigid {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Rigid {
    /// Zero rotation and zero translation.
    pub const IDENTITY: Self = Self {
        rotation: DQuat::IDENTITY,
        translation: DVec3::ZERO,
    };

    /// Build a pose from a quaternion and a translation in millimeters; the quaternion is
    /// normalized.
    #[must_use]
    pub fn new(rotation: DQuat, translation: DVec3) -> Self {
        Self {
            rotation: rotation.normalize(),
            translation,
        }
    }

    /// Transform a point into the target frame.
    #[must_use]
    pub fn apply(&self, point: DVec3) -> DVec3 {
        self.rotation * point + self.translation
    }

    /// Rotate a direction without translating.
    #[must_use]
    pub fn apply_normal(&self, normal: DVec3) -> DVec3 {
        self.rotation * normal
    }

    /// Apply `self` after `other`.
    #[must_use]
    pub fn compose(&self, other: &Self) -> Self {
        Self::new(
            self.rotation * other.rotation,
            self.rotation * other.translation + self.translation,
        )
    }

    /// Pose that undoes this one.
    #[must_use]
    pub fn inverse(&self) -> Self {
        let rotation = self.rotation.conjugate();
        Self::new(rotation, -(rotation * self.translation))
    }

    /// True when every component is finite.
    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.translation.is_finite()
            && self.rotation.x.is_finite()
            && self.rotation.y.is_finite()
            && self.rotation.z.is_finite()
            && self.rotation.w.is_finite()
    }

    /// Convert to single-precision `Affine3A`; rotation renormalized in f32.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "pose components narrow to f32 for the scene affine"
    )]
    pub fn to_affine(&self) -> Affine3A {
        let rotation = Quat::from_xyzw(
            self.rotation.x as f32,
            self.rotation.y as f32,
            self.rotation.z as f32,
            self.rotation.w as f32,
        )
        .normalize();
        Affine3A::from_rotation_translation(rotation, self.translation.as_vec3())
    }

    /// Read a pose back from a scene transform; `None` for a mirror, non-orthonormal basis or
    /// non-finite value.
    #[must_use]
    pub fn from_affine(transform: &Affine3A) -> Option<Self> {
        let basis: Mat3 = transform.matrix3.into();
        let columns = [basis.x_axis, basis.y_axis, basis.z_axis];
        for column in columns {
            if !column.is_finite() || (column.length() - 1.0).abs() > ORTHONORMAL_TOLERANCE {
                return None;
            }
        }
        for (left, right) in [(0, 1), (1, 2), (0, 2)] {
            if columns[left].dot(columns[right]).abs() > ORTHONORMAL_TOLERANCE {
                return None;
            }
        }
        if basis.determinant() <= 0.0 {
            return None;
        }
        let translation: Vec3 = transform.translation.into();
        if !translation.is_finite() {
            return None;
        }
        let rotation = DMat3::from_cols(
            columns[0].as_dvec3(),
            columns[1].as_dvec3(),
            columns[2].as_dvec3(),
        );
        Some(Self::new(
            DQuat::from_mat3(&rotation),
            translation.as_dvec3(),
        ))
    }
}

#[cfg(test)]
mod tests;
