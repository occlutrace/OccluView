//! Plane-mesh cross-sections: cuts indexed triangles into polyline contours.

mod kernel;
mod plane;
mod stitch;

pub(crate) use kernel::plane_section_f64;
pub use kernel::{ContourSide, SectionPolyline, SectionResult, plane_section};
pub use plane::{SectionError, SectionPlane};

#[cfg(test)]
mod tests;
