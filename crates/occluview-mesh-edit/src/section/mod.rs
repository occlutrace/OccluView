//! Plane-mesh cross-section kernel: intersects triangles with `n·p = d` and
//! returns stitched, first-point-sorted polylines. Pure, serial, deterministic;
//! positions promote to `f64` and vertices on the plane count as above.

mod kernel;
mod plane;
mod stitch;

pub(crate) use kernel::plane_section_f64;
pub use kernel::{SectionPolyline, SectionResult, plane_section};
pub use plane::{SectionError, SectionPlane};

#[cfg(test)]
mod tests;
