//! Occlusal contacts: geometric measurement and visualization of where two
//! dental surfaces meet.
//!
//! Each vertex of one surface is probed against the other, in millimeters.
//! Normals come from triangle winding, so the opposing winding decides which
//! side is penetration. A positive value is the Euclidean gap, a negative
//! value is the local normal-projected penetration depth, and a value within
//! the sign tolerance counts as a gap; [`NO_CONTACT_MM`] marks a vertex
//! without a measurement.
//!
//! [`TIGHTNESS`] and [`CLINICAL`] map the field to a color ramp. Hover
//! classification, render opacity, and the statistics pass use different
//! thresholds for what they show or count. No physical force is estimated.
#![forbid(unsafe_code)]

mod components;
mod field;
mod field_texture;
mod flatten;
mod hover;
mod law;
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

/// No measurement: the opposing surface was out of reach or beyond the gap
/// gate, or the vertex could not be probed. Infinite because a finite value
/// would be a measurement.
pub const NO_CONTACT_MM: f32 = f32::INFINITY;

/// Default search radius and minimum penetration-search reach, in millimeters.
/// A larger `ContactSettings::search_radius_mm` widens the reach; scaled
/// penetration stops stay capped at this value.
pub const SEARCH_RADIUS_MM: f64 = 0.6;

/// Penetration no deeper than this reads as a gap, in millimeters.
pub(crate) const PENETRATION_EPS_MM: f32 = 0.001;

/// Vertex-index interval at which a probe consults the cancellation flag.
pub(crate) const CANCEL_CHECK_STRIDE: usize = 4096;
