//! Surface-value readouts: which side of touch a reading lies on and the field blend inside a triangle.

use crate::narrow::to_f32;
use crate::{field_texture::FIELD_FAR_SENTINEL_MM, PENETRATION_EPS_MM};

/// Side of touch for a reading; every gap and any penetration no deeper than the penetration epsilon count as `Gap`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactReadingKind {
    /// Every gap and penetration no deeper than the penetration epsilon.
    Gap,
    /// Deeper than the penetration epsilon; `magnitude_mm` holds the depth.
    Penetration,
}

/// A contact sample with its side and magnitude.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactReading {
    /// Side of touch.
    pub kind: ContactReadingKind,
    /// Absolute signed-field value, in millimeters: the Euclidean gap or the normal-projected penetration depth.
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

/// Signed field value in millimeters at a point in `triangle` of `indices`, blended linearly from its corners; `None` when the triangle or a corner index or value is missing, no non-zero-weight corner was measured, weights sum non-positive, or the blend is not finite.
/// A zero or non-finite weight skips a corner only after its index and value resolve; other weights need not sum to one, and a participating unmeasured corner enters as [`FIELD_FAR_SENTINEL_MM`].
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

/// Whether a field value is unmeasured; the sentinel counts as measured.
pub fn is_no_contact(signed_mm: f32) -> bool {
    !signed_mm.is_finite()
}
