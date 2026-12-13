//! Surface-value readouts: which side of touch a hover sits on, and the field
//! blend at a point inside a triangle.

use crate::{field_texture::FIELD_FAR_SENTINEL_MM, PENETRATION_EPS_MM};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactReadingKind {
    Gap,
    Penetration,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactReading {
    pub kind: ContactReadingKind,
    /// Unsigned distance from touch, in millimetres.
    pub magnitude_mm: f64,
}

impl ContactReading {
    /// Reading at a signed field value, or `None` when it is not finite.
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
            // Sub-micron interference reads as touch, matching the field's dead-band.
            Some(Self {
                kind: ContactReadingKind::Gap,
                magnitude_mm,
            })
        }
    }
}

/// Field value at a point inside a triangle, or `None` when no corner was measured.
///
/// `barycentric` is in triangle index order and need not be normalised. An
/// unmeasured corner contributes `FIELD_FAR_SENTINEL_MM`.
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

/// Whether a field value is unmeasured (infinite or NaN). The packed
/// `FIELD_FAR_SENTINEL_MM` stand-in counts as measured.
pub fn is_no_contact(signed_mm: f32) -> bool {
    !signed_mm.is_finite()
}

#[allow(clippy::cast_possible_truncation)]
fn to_f32(value: f64) -> f32 {
    value as f32
}
