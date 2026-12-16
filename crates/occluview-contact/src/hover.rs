//! Surface value readouts and triangle blending.

use crate::narrow::to_f32;
use crate::{PENETRATION_EPS_MM, field_texture::FIELD_FAR_SENTINEL_MM};

/// Side of touch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactReadingKind {
    /// Gap or shallow penetration.
    Gap,
    /// Deeper than the penetration epsilon.
    Penetration,
}

/// A contact sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactReading {
    /// Gap or penetration.
    pub kind: ContactReadingKind,
    /// Absolute value in millimeters.
    pub magnitude_mm: f64,
}

impl ContactReading {
    /// Reading for a signed value in mm; `None` if not finite.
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

/// Blends corner values at a triangle point, in millimeters; `None` on missing
/// input, no measured corner, or an invalid blend.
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
    let narrowed = to_f32(blended);
    narrowed.is_finite().then_some(narrowed)
}

/// Whether `signed_mm` is non-finite (unmeasured); the finite far sentinel counts as measured.
pub fn is_no_contact(signed_mm: f32) -> bool {
    !signed_mm.is_finite()
}
