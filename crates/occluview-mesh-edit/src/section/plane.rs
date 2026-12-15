use glam::{DVec3, Vec3};
use thiserror::Error;

/// Accepted absolute deviation of `normal.length()` from one.
const UNIT_NORMAL_TOLERANCE: f32 = 1.0e-4;

/// Rejected section plane input.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum SectionError {
    /// Input was not finite.
    #[error("section plane input was not finite")]
    NonFinite,
    /// Normal length differs from one by more than `1.0e-4`.
    #[error("section plane normal was not unit length")]
    NonUnitNormal,
    /// Zero-length normal; [`SectionPlane::new`] returns [`SectionError::NonUnitNormal`] instead.
    #[error("section plane normal was degenerate (near-zero length)")]
    DegenerateNormal,
}

/// A plane `normal · p = distance`, in any coordinate space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SectionPlane {
    /// Plane normal with length within `1.0e-4` of one; stored as given, not normalized.
    pub normal: Vec3,
    /// Signed offset along `normal`.
    pub distance: f32,
}

impl SectionPlane {
    /// Construct from `normal` within `1.0e-4` of unit length and a finite `distance`.
    /// # Errors
    /// [`SectionError::NonFinite`] when an input is not finite; [`SectionError::NonUnitNormal`]
    /// when `normal.length()` differs from one by more than `1.0e-4`.
    pub fn new(normal: Vec3, distance: f32) -> Result<Self, SectionError> {
        validate_unit_normal(normal)?;
        if !distance.is_finite() {
            return Err(SectionError::NonFinite);
        }
        Ok(Self { normal, distance })
    }

    /// Signed offset `normal · point - distance`; `>= 0` on the normal side.
    #[must_use]
    pub fn signed_distance(&self, point: Vec3) -> f32 {
        self.normal.dot(point) - self.distance
    }

    pub(super) fn normal_f64(&self) -> DVec3 {
        self.normal.as_dvec3()
    }
}

fn validate_unit_normal(normal: Vec3) -> Result<(), SectionError> {
    if !normal.is_finite() {
        return Err(SectionError::NonFinite);
    }
    if (normal.length() - 1.0).abs() > UNIT_NORMAL_TOLERANCE {
        return Err(SectionError::NonUnitNormal);
    }
    Ok(())
}
