//! Occlusal contacts: where two dental surfaces meet, how hard, in what colour.
//!
//! Each vertex of one posed `Soup` is measured against the other, signed by
//! winding: positive gap, zero touch, negative penetration.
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

/// No opposing surface inside the reach; infinite because zero is exact touch.
pub const NO_CONTACT_MM: f32 = f32::INFINITY;

/// Farthest a vertex looks for the opposing surface, in millimetres.
pub const SEARCH_RADIUS_MM: f64 = 0.6;

pub(crate) const PENETRATION_EPS_MM: f32 = 0.001;

pub(crate) const CANCEL_CHECK_STRIDE: usize = 4096;
