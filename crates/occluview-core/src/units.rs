//! Units of measure and per-layer import provenance: [`Millimeters`] for reported
//! sizes, [`SourceUnit`] for a declared unit or its absence, and [`UnitConfidence`]
//! and [`UnitInterpretation`] for how a unit and its scale to millimeters are recorded.

use core::fmt;
use core::ops::{Add, Sub};

/// A length in millimeters. Add and subtract only; no `Mul`.
#[derive(Copy, Clone, Debug, PartialEq, PartialOrd, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(transparent)]
pub struct Millimeters(f32);

impl Millimeters {
    /// Zero millimeters; adding it leaves a length unchanged.
    pub const ZERO: Self = Self(0.0);

    /// Wrap a length already in millimeters.
    #[inline]
    #[must_use]
    pub const fn new(mm: f32) -> Self {
        Self(mm)
    }

    /// Convert meters to millimeters.
    #[inline]
    #[must_use]
    pub fn from_meters(m: f32) -> Self {
        Self(m * 1000.0)
    }

    /// Convert inches to millimeters.
    #[inline]
    #[must_use]
    pub fn from_inches(inch: f32) -> Self {
        Self(inch * 25.4)
    }

    /// The stored length in millimeters.
    #[inline]
    #[must_use]
    pub const fn as_mm(self) -> f32 {
        self.0
    }
}

impl Add for Millimeters {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0)
    }
}

impl Sub for Millimeters {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 - rhs.0)
    }
}

impl fmt::Display for Millimeters {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.3} mm", self.0)
    }
}

/// The unit a source format declares, or its absence.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SourceUnit {
    /// Coordinates measured in millimeters.
    Millimeters,
    /// Coordinates measured in meters.
    Meters,
    /// No declared unit; readers without a unit declaration report this variant.
    Unitless,
}

impl SourceUnit {
    /// Millimeters per declared unit; `None` when the format declares no unit.
    #[must_use]
    pub const fn millimeters_per_unit(self) -> Option<f32> {
        match self {
            SourceUnit::Millimeters => Some(1.0),
            SourceUnit::Meters => Some(1000.0),
            SourceUnit::Unitless => None,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            SourceUnit::Millimeters => "millimeters",
            SourceUnit::Meters => "meters",
            SourceUnit::Unitless => "no unit",
        }
    }
}

/// How the source unit and its scale were established.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum UnitConfidence {
    /// The source declares its unit explicitly; no reader reports this variant.
    Certain,
    /// Unitless coordinates treated as millimeters without scaling.
    AssumedMillimeters,
    /// glTF declares meters but may already be millimeters; nothing is scaled.
    Ambiguous,
    /// Operator-selected: provenance, not verification.
    ConfirmedByOperator,
}

/// Per-layer import units: declared unit, scale factor to millimeters, and confidence.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct UnitInterpretation {
    /// Unit the file declares, or [`SourceUnit::Unitless`] when absent.
    pub declared: SourceUnit,
    /// File coordinates to millimeters; `1.0` means no conversion.
    pub scale_to_mm: f32,
    /// How the declared unit and scale were established.
    pub confidence: UnitConfidence,
}

impl UnitInterpretation {
    /// Treat unitless coordinates as millimeters without scaling.
    #[inline]
    #[must_use]
    pub const fn assumed_millimeters() -> Self {
        Self {
            declared: SourceUnit::Unitless,
            scale_to_mm: 1.0,
            confidence: UnitConfidence::AssumedMillimeters,
        }
    }

    /// glTF coordinates kept as-is, flagged ambiguous.
    #[inline]
    #[must_use]
    pub const fn ambiguous_gltf() -> Self {
        Self {
            declared: SourceUnit::Meters,
            scale_to_mm: 1.0,
            confidence: UnitConfidence::Ambiguous,
        }
    }
}

impl fmt::Display for UnitInterpretation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.declared, self.confidence) {
            (SourceUnit::Millimeters, UnitConfidence::Certain) => write!(f, "millimeters"),
            (_, UnitConfidence::AssumedMillimeters) => {
                write!(f, "millimeters (assumed; unitless format)")
            }
            (_, UnitConfidence::Ambiguous) => write!(
                f,
                "ambiguous: declares {}, coordinates kept as-is",
                self.declared.name()
            ),
            (_, UnitConfidence::ConfirmedByOperator) => {
                write!(f, "operator confirmed (x{} to mm)", self.scale_to_mm)
            }
            (declared, UnitConfidence::Certain) => {
                write!(f, "{} (x{} to mm)", declared.name(), self.scale_to_mm)
            }
        }
    }
}

#[cfg(test)]
mod tests;
