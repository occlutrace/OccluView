use glam::{DVec3, Vec3};
use thiserror::Error;

/// Tolerance for treating a normal as unit length.
const UNIT_NORMAL_TOLERANCE: f32 = 1.0e-4;

/// Errors raised while validating section inputs.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum SectionError {
    /// An input coordinate or offset was not finite.
    #[error("section plane input was not finite")]
    NonFinite,
    /// A normal expected to be unit length was not within tolerance.
    #[error("section plane normal was not unit length")]
    NonUnitNormal,
    /// A near-zero normal, reported by validation as
    /// [`SectionError::NonUnitNormal`].
    #[error("section plane normal was degenerate (near-zero length)")]
    DegenerateNormal,
}

/// A plane `normal · p = distance`, in any coordinate space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SectionPlane {
    /// Unit plane normal.
    pub normal: Vec3,
    /// Signed plane offset along the normal.
    pub distance: f32,
}

impl SectionPlane {
    /// Construct from an already unit-length `normal`.
    ///
    /// # Errors
    /// Returns [`SectionError::NonFinite`] if any input is not finite, or
    /// [`SectionError::NonUnitNormal`] if `normal` is not within tolerance of
    /// unit length.
    pub fn new(normal: Vec3, distance: f32) -> Result<Self, SectionError> {
        validate_unit_normal(normal)?;
        if !distance.is_finite() {
            return Err(SectionError::NonFinite);
        }
        Ok(Self { normal, distance })
    }

    /// Signed distance of a point to the plane; `>= 0` is the kept side.
    #[must_use]
    pub fn signed_distance(&self, point: Vec3) -> f32 {
        self.normal.dot(point) - self.distance
    }

    /// The plane normal promoted to `f64`.
    pub(super) fn normal_f64(&self) -> DVec3 {
        self.normal.as_dvec3()
    }
}

/// # Errors
/// Returns [`SectionError::NonFinite`] or [`SectionError::NonUnitNormal`].
pub(super) fn validate_unit_normal(normal: Vec3) -> Result<(), SectionError> {
    if !normal.is_finite() {
        return Err(SectionError::NonFinite);
    }
    if (normal.length() - 1.0).abs() > UNIT_NORMAL_TOLERANCE {
        return Err(SectionError::NonUnitNormal);
    }
    Ok(())
}
