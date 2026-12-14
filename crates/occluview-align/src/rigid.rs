//! The rigid pose shared by registration and deviation, stored in f64.

use glam::{Affine3A, DMat3, DQuat, DVec3, Mat3, Vec3};

/// Largest accepted axis length error and pairwise axis dot-product magnitude.
const ORTHONORMAL_TOLERANCE: f32 = 1e-3;

/// A rotation followed by a translation in millimeters; no scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rigid {
    /// Rotation quaternion; unit for finite nonzero input to `Rigid::new` and for `IDENTITY`.
    pub rotation: DQuat,
    /// In millimeters.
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

    /// Build a pose from a quaternion and a translation in millimeters.
    /// The quaternion is normalized; a zero or non-finite one is not rejected here.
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

    /// Rotate a direction, leaving translation out.
    #[must_use]
    pub fn apply_normal(&self, normal: DVec3) -> DVec3 {
        self.rotation * normal
    }

    /// `self` applied after `other`.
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

    /// True when every rotation and translation component is finite.
    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.translation.is_finite()
            && self.rotation.x.is_finite()
            && self.rotation.y.is_finite()
            && self.rotation.z.is_finite()
            && self.rotation.w.is_finite()
    }

    /// Convert to a single-precision `Affine3A`; rotation renormalized in f32, translation cast.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn to_affine(&self) -> Affine3A {
        let rotation = glam::Quat::from_xyzw(
            self.rotation.x as f32,
            self.rotation.y as f32,
            self.rotation.z as f32,
            self.rotation.w as f32,
        )
        .normalize();
        Affine3A::from_rotation_translation(rotation, self.translation.as_vec3())
    }

    /// Read a pose back from a scene transform.
    /// Returns `None` for a mirror, a non-orthonormal basis, or a non-finite value.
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
mod tests {
    use super::Rigid;
    use glam::{Affine3A, DQuat, DVec3, Mat3, Vec3};

    fn sample() -> Rigid {
        Rigid::new(
            DQuat::from_axis_angle(DVec3::new(0.3, -0.5, 0.8).normalize(), 0.73),
            DVec3::new(1.5, -2.25, 3.125),
        )
    }

    #[test]
    fn applying_the_inverse_returns_the_original_point() {
        let pose = sample();
        let point = DVec3::new(0.31, 0.42, -0.53);
        let back = pose.inverse().apply(pose.apply(point));
        assert!(
            (back - point).length() < 1e-12,
            "round trip drifted: {back:?}"
        );
    }

    #[test]
    fn composing_with_the_inverse_is_the_identity() {
        let pose = sample();
        let identity = pose.compose(&pose.inverse());
        let point = DVec3::new(-4.0, 7.0, 0.5);
        assert!((identity.apply(point) - point).length() < 1e-12);
    }

    #[test]
    fn compose_matches_sequential_application() {
        let first = sample();
        let second = Rigid::new(
            DQuat::from_axis_angle(DVec3::X, -0.4),
            DVec3::new(-1.0, 2.0, 0.0),
        );
        let point = DVec3::new(2.0, -3.0, 4.0);
        let composed = second.compose(&first).apply(point);
        let stepwise = second.apply(first.apply(point));
        assert!((composed - stepwise).length() < 1e-12);
    }

    #[test]
    fn a_normal_is_rotated_but_not_translated() {
        let pose = sample();
        let normal = DVec3::new(0.0, 0.0, 1.0);
        let rotated = pose.apply_normal(normal);
        assert!((rotated.length() - 1.0).abs() < 1e-12);
        assert!((rotated - (pose.apply(normal) - pose.apply(DVec3::ZERO))).length() < 1e-12);
    }

    #[test]
    fn affine_round_trip_survives_f32_precision() {
        let pose = sample();
        let back = Rigid::from_affine(&pose.to_affine());
        assert!(
            back.is_some(),
            "a rigid pose must convert back from its affine"
        );
        if let Some(back) = back {
            let point = DVec3::new(5.0, -6.0, 7.0);
            assert!((back.apply(point) - pose.apply(point)).length() < 1e-4);
        }
    }

    #[test]
    fn from_affine_rejects_a_scaled_transform() {
        let scaled = glam::Affine3A::from_scale(glam::Vec3::splat(2.0));
        assert!(Rigid::from_affine(&scaled).is_none());
    }

    #[test]
    fn from_affine_rejects_a_mirror_and_a_non_orthogonal_basis() {
        let mirror = Affine3A::from_mat3(Mat3::from_diagonal(Vec3::new(-1.0, 1.0, 1.0)));
        assert!(
            Rigid::from_affine(&mirror).is_none(),
            "a mirror is not a rigid pose"
        );
        let angle = 0.01_f32;
        let sheared = Affine3A::from_mat3(Mat3::from_cols(
            Vec3::X,
            Vec3::new(angle.sin(), angle.cos(), 0.0),
            Vec3::Z,
        ));
        assert!(
            Rigid::from_affine(&sheared).is_none(),
            "axes 10 mrad apart are not orthogonal"
        );
    }

    #[test]
    fn from_affine_rejects_a_non_finite_translation() {
        let broken = Affine3A::from_translation(Vec3::new(f32::NAN, 0.0, 0.0));
        assert!(Rigid::from_affine(&broken).is_none());
    }

    #[test]
    fn a_non_finite_pose_is_reported() {
        let broken = Rigid::new(DQuat::IDENTITY, DVec3::new(f64::NAN, 0.0, 0.0));
        assert!(!broken.is_finite());
    }

    #[test]
    fn a_non_finite_rotation_component_is_reported() {
        for component in 0..4 {
            for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                let mut values = [0.0; 4];
                values[component] = bad;
                let broken = Rigid {
                    rotation: DQuat::from_array(values),
                    translation: DVec3::ZERO,
                };
                assert!(!broken.is_finite());
            }
        }
    }
}
