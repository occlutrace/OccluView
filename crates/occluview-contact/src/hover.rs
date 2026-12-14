//! Surface-value readouts: which side of touch a hover sits on, and the field
//! blend inside a triangle.

use crate::{field_texture::FIELD_FAR_SENTINEL_MM, PENETRATION_EPS_MM};

/// Which side of touch a reading lies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactReadingKind {
    /// Not deeper than the penetration epsilon: a gap, exact touch, or a
    /// shallower interference.
    Gap,
    /// Deeper than the penetration epsilon; `magnitude_mm` holds the
    /// normal-projected depth.
    Penetration,
}

/// A contact sample with its side and magnitude.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactReading {
    /// Side of touch the sample falls on.
    pub kind: ContactReadingKind,
    /// Magnitude of the signed field value, in millimeters; never negative.
    pub magnitude_mm: f64,
}

impl ContactReading {
    /// Reading at a signed field value in millimeters, or `None` when it is not
    /// finite.
    pub fn from_signed_mm(signed_mm: f32) -> Option<Self> {
        if !signed_mm.is_finite() {
            return None;
        }
        let magnitude_mm = f64::from(signed_mm.abs());
        if signed_mm < -PENETRATION_EPS_MM {
            Some(Self {
                kind: ContactReadingKind::Penetration,
                magnitude_mm,
            })
        } else {
            Some(Self {
                kind: ContactReadingKind::Gap,
                magnitude_mm,
            })
        }
    }
}

/// Signed field value in millimeters at a point inside a triangle, blended from
/// its corners, or `None` when a corner index or value is missing, no corner
/// with a non-zero weight was measured, or the weights sum to a non-positive
/// value. A zero or non-finite weight skips a corner only after its index and
/// value resolve; other weights need not be normalized, and a participating
/// unmeasured corner enters as [`FIELD_FAR_SENTINEL_MM`].
pub fn interpolate_field_at_triangle(
    values: &[f32],
    indices: &[u32],
    triangle: usize,
    barycentric: [f64; 3],
) -> Option<f32> {
    let start = triangle.checked_mul(3)?;
    let corners = indices.get(start..start.checked_add(3)?)?;
    let mut sum = 0.0_f64;
    let mut total = 0.0_f64;
    let mut measured = false;
    for (corner, weight) in corners.iter().zip(barycentric) {
        let vertex = usize::try_from(*corner).ok()?;
        let value = *values.get(vertex)?;
        if !weight.is_finite() || weight == 0.0 {
            continue;
        }
        let finite = if value.is_finite() {
            measured = true;
            value
        } else {
            FIELD_FAR_SENTINEL_MM
        };
        sum += weight * f64::from(finite);
        total += weight;
    }
    if !measured || total <= 0.0 {
        return None;
    }
    let blended = sum / total;
    if !blended.is_finite() {
        return None;
    }
    Some(to_f32(blended))
}

/// Whether a field value is unmeasured (infinite or NaN); the sentinel counts as measured.
pub fn is_no_contact(signed_mm: f32) -> bool {
    !signed_mm.is_finite()
}

#[allow(clippy::cast_possible_truncation)]
fn to_f32(value: f64) -> f32 {
    value as f32
}
