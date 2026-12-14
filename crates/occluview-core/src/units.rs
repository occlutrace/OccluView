//! Units of measure.
//!
//! OccluView geometry is in millimeters. Most APIs take plain `f32` values whose
//! unit is stated in the parameter doc or constant name; [`Millimeters`] carries
//! the unit for reported sizes.
//!
//! The import records a [`UnitInterpretation`]: the declared unit, the scale
//! applied to reach millimeters, and how firmly the unit is known.
//! `occluview-formats` chooses the initial policy from the format kind with the
//! scale at `1.0`; for an ambiguous glTF import the operator can confirm meters
//! or millimeters, which rescales every piece of that source in the scene.

use core::fmt;
use core::ops::{Add, Sub};

/// A length in millimeters. Add and subtract only; no `Mul`.
#[derive(Copy, Clone, Debug, PartialEq, PartialOrd, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(transparent)]
pub struct Millimeters(pub(crate) f32);

impl Millimeters {
    /// Zero length, the identity for addition.
    pub const ZERO: Self = Self(0.0);

    /// Construct from a value already in millimeters.
    #[inline]
    #[must_use]
    pub const fn new(mm: f32) -> Self {
        Self(mm)
    }

    /// Convert a length in meters to millimeters.
    #[inline]
    #[must_use]
    pub fn from_meters(m: f32) -> Self {
        Self(m * 1000.0)
    }

    /// Convert a length in inches to millimeters.
    #[inline]
    #[must_use]
    pub fn from_inches(inch: f32) -> Self {
        Self(inch * 25.4)
    }

    /// Return the stored length in millimeters.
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

/// The unit a source format declares, or fails to declare.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SourceUnit {
    /// The format declares millimeters.
    Millimeters,
    /// The format declares meters.
    Meters,
    /// The format declares no unit (STL, OBJ, PLY, OFF).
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

    /// Lowercase English name for operator-facing text.
    const fn name(self) -> &'static str {
        match self {
            SourceUnit::Millimeters => "millimeters",
            SourceUnit::Meters => "meters",
            SourceUnit::Unitless => "no unit",
        }
    }
}

/// How firmly the source unit is established.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum UnitConfidence {
    /// The source declares a unit the reader trusts; no format reader reports
    /// this state.
    Certain,
    /// Unitless format; coordinates are treated as millimeters.
    AssumedMillimeters,
    /// glTF declares meters but a file may already use millimeters; nothing is
    /// scaled.
    Ambiguous,
    /// Operator-selected interpretation: provenance, not verification.
    ConfirmedByOperator,
}

/// Per-layer import units: the declared unit, the applied factor, and how it was established.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct UnitInterpretation {
    /// Unit the file states, or `Unitless` when it states none.
    pub declared: SourceUnit,
    /// Scale applied to file coordinates to reach millimeters; `1.0` means no
    /// conversion. The constructors set `1.0`; operator confirmation sets `1.0`
    /// for millimeters or `1000.0` for meters.
    pub scale_to_mm: f32,
    /// How the declared unit was established.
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

    /// glTF coordinates are kept as-is and flagged ambiguous.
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
mod tests {
    use super::*;

    #[test]
    fn new_returns_the_value_it_was_given() {
        assert_eq!(Millimeters::new(12.5).as_mm(), 12.5);
    }

    #[test]
    fn one_meter_is_one_thousand_millimeters() {
        assert!((Millimeters::from_meters(1.0).as_mm() - 1000.0).abs() < 1e-3);
    }

    #[test]
    fn one_inch_is_twenty_five_point_four_millimeters() {
        assert!((Millimeters::from_inches(1.0).as_mm() - 25.4).abs() < 1e-3);
    }

    #[test]
    fn add_and_sub_combine_lengths() {
        let a = Millimeters::new(10.0);
        let b = Millimeters::new(3.0);
        assert_eq!((a + b).as_mm(), 13.0);
        assert_eq!((a - b).as_mm(), 7.0);
    }

    #[test]
    fn zero_is_the_additive_identity() {
        assert_eq!(Millimeters::ZERO.as_mm(), 0.0);
        assert_eq!((Millimeters::new(7.5) + Millimeters::ZERO).as_mm(), 7.5);
    }

    #[test]
    fn display_is_millimetric() {
        assert_eq!(format!("{}", Millimeters::new(0.5)), "0.500 mm");
    }

    #[test]
    fn assumed_millimeters_reports_unitless_unscaled() {
        let policy = UnitInterpretation::assumed_millimeters();
        assert_eq!(policy.declared, SourceUnit::Unitless);
        assert_eq!(policy.scale_to_mm, 1.0);
        assert_eq!(policy.confidence, UnitConfidence::AssumedMillimeters);
    }

    #[test]
    fn assumed_millimeters_display_names_the_unitless_assumption() {
        assert_eq!(
            format!("{}", UnitInterpretation::assumed_millimeters()),
            "millimeters (assumed; unitless format)"
        );
    }

    #[test]
    fn ambiguous_gltf_keeps_coordinates_and_says_so() {
        let policy = UnitInterpretation::ambiguous_gltf();
        assert_eq!(policy.declared, SourceUnit::Meters);
        assert_eq!(policy.scale_to_mm, 1.0);
        assert_eq!(policy.confidence, UnitConfidence::Ambiguous);
        assert!(format!("{policy}").starts_with("ambiguous:"));
    }

    #[test]
    fn ambiguous_display_names_the_declared_unit_in_lowercase() {
        let policy = UnitInterpretation {
            declared: SourceUnit::Meters,
            scale_to_mm: 1.0,
            confidence: UnitConfidence::Ambiguous,
        };
        assert_eq!(
            format!("{policy}"),
            "ambiguous: declares meters, coordinates kept as-is"
        );
    }

    #[test]
    fn certain_meters_display_states_the_scale() {
        let policy = UnitInterpretation {
            declared: SourceUnit::Meters,
            scale_to_mm: 1000.0,
            confidence: UnitConfidence::Certain,
        };
        assert_eq!(format!("{policy}"), "meters (x1000 to mm)");
    }

    #[test]
    fn source_unit_scale_table() {
        assert_eq!(SourceUnit::Millimeters.millimeters_per_unit(), Some(1.0));
        assert_eq!(SourceUnit::Meters.millimeters_per_unit(), Some(1000.0));
        assert_eq!(SourceUnit::Unitless.millimeters_per_unit(), None);
    }

    #[test]
    fn operator_confirmed_display_states_the_applied_scale() {
        let meters = UnitInterpretation {
            declared: SourceUnit::Meters,
            scale_to_mm: 1000.0,
            confidence: UnitConfidence::ConfirmedByOperator,
        };
        let millimeters = UnitInterpretation {
            declared: SourceUnit::Meters,
            scale_to_mm: 1.0,
            confidence: UnitConfidence::ConfirmedByOperator,
        };

        assert_eq!(format!("{meters}"), "operator confirmed (x1000 to mm)");
        assert_eq!(format!("{millimeters}"), "operator confirmed (x1 to mm)");
    }
}
