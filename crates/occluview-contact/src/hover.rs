//! Surface-value readouts: the side of touch and the field blend inside a triangle.

use crate::narrow::to_f32;
use crate::{field_texture::FIELD_FAR_SENTINEL_MM, PENETRATION_EPS_MM};

/// Which side of touch a reading lies on; a value within the epsilon counts as `Gap`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactReadingKind {
    /// Within the penetration epsilon of touch, including slight overlap.
    Gap,
    /// Deeper than the penetration epsilon; `magnitude_mm` holds the depth.
    Penetration,
}

/// A contact sample with its side and magnitude.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactReading {
    /// Side of touch the sample lies on.
    pub kind: ContactReadingKind,
    /// Unsigned distance from touch, in millimeters.
    pub magnitude_mm: f64,
}

impl ContactReading {
    /// Reading at a signed field value in millimeters; `None` when not finite.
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

/// Field value at a point inside a triangle, blended from its corners.
/// `None` when a corner is missing or no weighted corner was measured.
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
