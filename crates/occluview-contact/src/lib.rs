//! Occlusal contacts: measure and visualize where two dental surfaces meet, in millimeters.
//! Normals come from winding (positive gap, negative penetration); [`NO_CONTACT_MM`] marks no measurement.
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
pub use field_texture::{pack_field_texels, FieldTexels, FIELD_FAR_SENTINEL_MM};
pub use hover::{interpolate_field_at_triangle, is_no_contact, ContactReading, ContactReadingKind};
pub use law::{
    ContactLaw, ContactScale, StopTable, CLINICAL, LOAD_MAX_MM, LOAD_MIN_MM, MAX_CONTACT_STOPS,
    TIGHTNESS,
};
pub use readout::{format_contact_value, format_contact_value_in, ContactLengthUnit};
pub use stats::ContactStats;

/// No measurement; infinite so it is never mistaken for one.
pub const NO_CONTACT_MM: f32 = f32::INFINITY;

/// Default search radius and reach, in millimeters; scaled stops cap at this radius.
pub const SEARCH_RADIUS_MM: f64 = 0.6;

pub(crate) const PENETRATION_EPS_MM: f32 = 0.001;
