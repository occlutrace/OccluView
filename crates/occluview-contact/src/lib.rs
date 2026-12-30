//! Geometric measurement and visualization of occlusal contacts.
#![doc = include_str!("../README.md")]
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
mod winding;

pub use field::{ContactDiagnostics, ContactField, ContactSettings, compute_contact_field};
pub use field_texture::{FIELD_FAR_SENTINEL_MM, FieldTexels, pack_field_texels};
pub use hover::{ContactReading, ContactReadingKind, interpolate_field_at_triangle, is_no_contact};
pub use law::{
    CLINICAL, ContactLaw, ContactScale, LOAD_MAX_MM, LOAD_MIN_MM, MAX_CONTACT_STOPS, StopTable,
    TIGHTNESS,
};
pub use readout::{ContactLengthUnit, ContactReadoutText, format_contact_value_in, rounds_to_zero};
pub use stats::ContactStats;

/// No measurement; infinite so it is never mistaken for one.
pub const NO_CONTACT_MM: f32 = f32::INFINITY;

/// Default search radius for gaps, in millimeters; [`ContactSettings::search_radius_mm`] can
/// change it. Penetration is measured at any depth, and scaled penetration stops cap at this
/// value: anything deeper has the deepest color.
pub const SEARCH_RADIUS_MM: f64 = 0.6;

/// Below this magnitude, in millimeters, a signed value is a gap rather than penetration.
pub(crate) const PENETRATION_EPS_MM: f32 = 0.001;
