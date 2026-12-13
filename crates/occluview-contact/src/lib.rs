//! Occlusal contacts: where two dental surfaces meet, how hard, in what colour.
//!
//! Each vertex of one surface is measured against the nearest point of the
//! other, signed by that surface's winding: positive is a gap in millimetres,
//! zero is touch, negative is penetration depth, and [`NO_CONTACT_MM`] means
//! nothing was inside the reach.
//!
//! Inputs are posed [`occluview_geometry::surface::Soup`] meshes; normals come
//! from winding. The field, both colour laws and the GPU stop table live here,
//! and the surface is painted per fragment from the table
//! [`ContactScale::stop_table`] compiles, so CPU readout and GPU pixel agree.
//!
//! Three gates read the same field with different widths: the hover readout
//! ([`ContactScale::is_painted`]), the shader's painted weight, and the area
//! counters' touch dead-band (`stats::TOUCH_MM`). They are separate
//! definitions, not one shared predicate: for the tightness law the counters'
//! band is wider, so a measured area does not fall short by a feather's width.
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
///
/// Infinite rather than zero because zero is exact touch. GPU callers substitute
/// [`FIELD_FAR_SENTINEL_MM`] first.
pub const NO_CONTACT_MM: f32 = f32::INFINITY;

/// Farthest a vertex looks for the opposing surface, in millimetres.
///
/// A deeper vertex finds nothing and falls back to [`NO_CONTACT_MM`], which
/// paints as a donut hole inside a strong mark. `ContactScale::stop_mm` caps
/// the ramp at this reach; a larger `ContactSettings::search_radius_mm` widens
/// the search, not the cap. At 1.2x the widest `clamp_mm` the reach is above
/// every law's saturation depth, so a paintable interference is never
/// sentinelled, and short enough that probe cost stays bounded.
pub const SEARCH_RADIUS_MM: f64 = 0.6;

/// Sign dead-band, in millimetres.
///
/// Below one micrometre scanner noise decides the sign, so a sub-micron
/// interference reports the positive gap instead of a depth.
pub(crate) const PENETRATION_EPS_MM: f32 = 0.001;

/// How often a long probe checks the caller's cancellation flag, in vertices.
pub(crate) const CANCEL_CHECK_STRIDE: usize = 4096;
