//! Occlusal contacts: geometric measurement and visualization of where two
//! dental surfaces meet, in millimeters.
//!
//! Normals come from triangle winding, so the opposing winding decides which side
//! is penetration. A positive value is the Euclidean gap, a negative value is the
//! local normal-projected penetration depth; [`NO_CONTACT_MM`] marks a vertex
//! without a measurement. No physical force is estimated.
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

pub use field::{compute_contact_field, ContactDiagnostics, ContactField, ContactSettings};
pub use hover::{interpolate_field_at_triangle, is_no_contact, ContactReading, ContactReadingKind};
pub use readout::{format_contact_value, format_contact_value_in, ContactLengthUnit};
pub use law::{
    ContactLaw, ContactScale, StopTable, CLINICAL, LOAD_MAX_MM, LOAD_MIN_MM, MAX_CONTACT_STOPS,
    TIGHTNESS,
};
pub use field_texture::{FIELD_FAR_SENTINEL_MM, FieldTexels, pack_field_texels};
pub use stats::ContactStats;

/// No measurement: out of reach, beyond the gap gate, or unprobeable. Infinite so
/// it cannot be mistaken for a measurement; texture packing uses [`FIELD_FAR_SENTINEL_MM`].
pub const NO_CONTACT_MM: f32 = f32::INFINITY;

/// Default search radius and minimum penetration-search reach, in millimeters.
/// A larger `ContactSettings::search_radius_mm` widens it; scaled stops stay capped here.
pub const SEARCH_RADIUS_MM: f64 = 0.6;

/// Penetration no deeper than this reads as a gap, in millimeters.
pub(crate) const PENETRATION_EPS_MM: f32 = 0.001;
