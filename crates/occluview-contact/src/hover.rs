//! Reading a value off the surface: what a hover reports, and how the readout
//! is spelled.
//!
//! Readings are spelled with a unit: micrometres below 0.9995 mm and
//! millimetres at or above it, or inches when the operator chose them. The
//! value under the pointer is the barycentric blend of the triangle's corners,
//! the same field the shader looks its colour up from, so the number and the
//! pixels agree.

use crate::{field_texture::FIELD_FAR_SENTINEL_MM, PENETRATION_EPS_MM};

/// Which side of touch a reading sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactReadingKind {
    /// The surfaces are apart; there is no load here.
    Gap,
    /// The surfaces overlap; this is where the bite presses.
    Penetration,
}

/// One hover reading: which side of touch, and how far from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactReading {
    /// Gap or penetration.
    pub kind: ContactReadingKind,
    /// Distance from touch, in millimetres, always unsigned.
    pub magnitude_mm: f64,
}

impl ContactReading {
    /// The reading at a signed field value, or `None` when the value is not finite
    /// (no surface found, or a corrupt buffer).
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
            // A sub-micron interference reads as touch, the same dead-band the
            // field applies, so the readout and the pixels agree.
            Some(Self {
                kind: ContactReadingKind::Gap,
                magnitude_mm,
            })
        }
    }
}

/// The signed field value at a point inside a triangle, or `None` when nothing
/// there was measured.
///
/// `barycentric` are the three corner weights from the ray hit, in triangle
/// index order; the blend divides by the weight sum, so normalisation is not
/// required. An unmeasured corner enters the blend as `FIELD_FAR_SENTINEL_MM`
/// instead of infinity, so one missing corner cannot produce a NaN. A triangle
/// with no measured corner returns `None`.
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

/// Whether a value is unmeasured: infinite or NaN.
///
/// `NO_CONTACT_MM` is the field's spelling. `FIELD_FAR_SENTINEL_MM` (0.5) is the
/// packed stand-in and is not reported as unmeasured here.
pub fn is_no_contact(signed_mm: f32) -> bool {
    !signed_mm.is_finite()
}

/// A blended value narrowed back to the field's own precision.
#[allow(clippy::cast_possible_truncation)]
fn to_f32(value: f64) -> f32 {
    value as f32
}
