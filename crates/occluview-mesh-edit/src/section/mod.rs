//! Plane-mesh cross-sections: cuts indexed triangles into polyline contours.

mod kernel;
mod plane;
mod stitch;

pub(crate) use kernel::plane_section_f64;
pub use kernel::{plane_section, SectionPolyline, SectionResult};
pub use plane::{SectionError, SectionPlane};

#[cfg(test)]
mod tests;
