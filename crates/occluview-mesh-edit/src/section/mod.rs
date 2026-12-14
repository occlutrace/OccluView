//! Plane-mesh cross-sections: `plane_section` cuts indexed triangles with a plane
//! and stitches the crossing segments into polylines.
//!
//! Positions are `f32` in mesh units and contour points are `f64` in the same
//! units. A vertex on the plane counts as on the kept side. The walk order and
//! the polyline order are deterministic: polylines are sorted by first point.

mod kernel;
mod plane;
mod stitch;

pub(crate) use kernel::plane_section_f64;
pub use kernel::{SectionPolyline, SectionResult, plane_section};
pub use plane::{SectionError, SectionPlane};

#[cfg(test)]
mod tests;
