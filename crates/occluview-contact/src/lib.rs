//! Occlusal contacts: where two dental surfaces meet, how hard, in what colour.
//!
//! Each vertex of one surface is measured against the nearest point of the other,
//! signed by winding: positive is a gap, zero touch, negative penetration, and
//! [`NO_CONTACT_MM`] when nothing is in reach. Inputs are posed
//! [`occluview_geometry::surface::Soup`] meshes; the field, colour laws and GPU
//! stop table live here, so CPU readout and GPU pixel agree.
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

/// A vertex carries no measurement: no opposing surface inside the reach.
/// Infinite because zero is exact touch; GPU callers substitute [`FIELD_FAR_SENTINEL_MM`].
pub const NO_CONTACT_MM: f32 = f32::INFINITY;

/// Farthest a vertex looks for the opposing surface, in millimetres. `stop_mm`
/// caps the paint ramp here; a deeper vertex falls back to [`NO_CONTACT_MM`].
pub const SEARCH_RADIUS_MM: f64 = 0.6;

/// Sign dead-band in millimetres: below this, scanner noise decides the sign.
pub(crate) const PENETRATION_EPS_MM: f32 = 0.001;

/// How often a long probe checks the caller's cancellation flag, in vertices.
pub(crate) const CANCEL_CHECK_STRIDE: usize = 4096;
