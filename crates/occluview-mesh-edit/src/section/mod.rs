//! Plane-mesh cross-section: triangle-plane crossings stitched into ordered
//! polylines. Positions are `f32`, intersections are solved in `f64`, and a
//! vertex exactly on the plane counts as on the positive side.

mod kernel;
mod plane;
mod stitch;

pub(crate) use kernel::plane_section_f64;
pub use kernel::{SectionPolyline, SectionResult, plane_section};
pub use plane::{SectionError, SectionPlane};

#[cfg(test)]
mod tests;
