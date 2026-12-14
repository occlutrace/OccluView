use glam::{DVec3, Vec3};
use thiserror::Error;

/// Unit-length tolerance for [`SectionPlane::new`]: a normal must be longer than this and within this distance of unit length.
const UNIT_NORMAL_TOLERANCE: f32 = 1.0e-4;

/// Rejected section plane input.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum SectionError {
    /// A normal or distance component was not finite.
    #[error("section plane input was not finite")]
    NonFinite,
    /// Normal length differed from one by more than the tolerance.
    #[error("section plane normal was not unit length")]
    NonUnitNormal,
    /// Normal length at most the unit-normal tolerance; reported before [`SectionError::NonUnitNormal`].
    #[error("section plane normal was degenerate (near-zero length)")]
    DegenerateNormal,
}

/// A plane `normal · p = distance`, in any coordinate space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SectionPlane {
    /// Plane normal, unit length within the tolerance enforced by [`SectionPlane::new`].
    pub normal: Vec3,
    /// Signed offset along `normal`.
    pub distance: f32,
}

impl SectionPlane {
    /// Construct from a normal that is unit length within the accepted tolerance.
    ///
    /// # Errors
    ///
    /// Returns [`SectionError::NonFinite`] when `normal` or `distance` is not
    /// finite, [`SectionError::DegenerateNormal`] when the normal is at most the
    /// unit-normal tolerance long, and [`SectionError::NonUnitNormal`] when its
    /// length departs from one by more than that tolerance.
    pub fn new(normal: Vec3, distance: f32) -> Result<Self, SectionError> {
        validate_unit_normal(normal)?;
        if !distance.is_finite() {
            return Err(SectionError::NonFinite);
        }
        Ok(Self { normal, distance })
    }

    /// Signed offset of `point` along `normal`, computed in `f32`; positive on the normal-facing side.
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
    let length = normal.length();
    if length <= UNIT_NORMAL_TOLERANCE {
        return Err(SectionError::DegenerateNormal);
    }
    if (length - 1.0).abs() > UNIT_NORMAL_TOLERANCE {
        return Err(SectionError::NonUnitNormal);
    }
    Ok(())
}
