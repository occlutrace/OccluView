//! Plane-mesh cross-sections: cuts indexed triangles with a plane and stitches
//! the crossing segments into polylines. Contour points are `f64` mesh units.

mod kernel;
mod plane;
mod stitch;

pub(crate) use kernel::plane_section_f64;
pub use kernel::{SectionPolyline, SectionResult, plane_section};
pub use plane::{SectionError, SectionPlane};

#[cfg(test)]
mod tests;
