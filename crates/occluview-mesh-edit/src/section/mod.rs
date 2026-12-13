//! Plane-mesh cross-section kernel: intersects triangle geometry with `n·p = d`
//! and returns stitched polylines. Pure, serial, deterministic. Callers depend on
//! `f64` intersection arithmetic (`f32` positions are promoted), half-open vertex
//! classification (`n·v - d >= 0` is kept, so a plane through a vertex produces no
//! duplicate or missing segment), stitching by quantized endpoint (a node of
//! degree > 2 ends the polylines that reach it, tolerating non-manifold
//! junctions), open polylines (scan shells are open surfaces), and polylines
//! sorted by first point.

mod kernel;
mod plane;
mod stitch;

pub(crate) use kernel::plane_section_f64;
pub use kernel::{SectionPolyline, SectionResult, plane_section};
pub use plane::{SectionError, SectionPlane};

#[cfg(test)]
mod tests;
