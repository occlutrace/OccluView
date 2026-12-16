//! Geometric measurement and visualization of occlusal contacts.
//!
//! Inputs are triangle soups in world coordinates, in millimeters. Triangle winding sets the
//! opposing surface normal. Positive values are Euclidean gaps; negative values are local
//! normal-projected penetration depth; values within the sign tolerance are gaps.
//! [`NO_CONTACT_MM`] marks an unmeasured vertex.
//!
//! [`TIGHTNESS`] and [`CLINICAL`] map the signed field to color. Hover classification, render
//! opacity, and statistics use different thresholds, and no physical force is estimated.
#![forbid(unsafe_code)]

mod components;
mod field;
mod field_texture;
mod flatten;
mod hover;
mod law;
mod narrow;
mod oklab;
mod readout;
mod stats;

pub use field::{ContactDiagnostics, ContactField, ContactSettings, compute_contact_field};
pub use field_texture::{FIELD_FAR_SENTINEL_MM, FieldTexels, pack_field_texels};
pub use hover::{ContactReading, ContactReadingKind, interpolate_field_at_triangle, is_no_contact};
pub use law::{
    CLINICAL, ContactLaw, ContactScale, LOAD_MAX_MM, LOAD_MIN_MM, MAX_CONTACT_STOPS, StopTable,
    TIGHTNESS,
};
pub use readout::{ContactLengthUnit, format_contact_value, format_contact_value_in};
pub use stats::ContactStats;

/// No measurement; infinite so it is never mistaken for one.
pub const NO_CONTACT_MM: f32 = f32::INFINITY;

/// Default search radius and minimum penetration-search reach, in millimeters.
/// [`ContactSettings::search_radius_mm`] can extend it; scaled penetration stops cap
/// at this radius.
pub const SEARCH_RADIUS_MM: f64 = 0.6;

/// Below this magnitude, in millimeters, a signed value is a gap rather than penetration.
pub(crate) const PENETRATION_EPS_MM: f32 = 0.001;
