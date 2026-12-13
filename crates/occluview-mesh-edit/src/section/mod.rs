//! Plane-mesh cross-section kernel; deterministic, on-plane vertices count as positive.

mod kernel;
mod plane;
mod stitch;

pub(crate) use kernel::plane_section_f64;
pub use kernel::{SectionPolyline, SectionResult, plane_section};
pub use plane::{SectionError, SectionPlane};

#[cfg(test)]
mod tests;
