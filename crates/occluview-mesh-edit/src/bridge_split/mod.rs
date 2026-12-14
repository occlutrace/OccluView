//! Bridge splitting by a separator disc: clip a mesh by two parallel planes
//! `kerf_mm` apart, then cap each side.
//!
//! `split_bridge` requires one closed oriented manifold and returns two closed
//! parts; `split_bridge_surface` accepts an open surface and caps only simple
//! closed rims. All lengths are millimeters; requests are normalized and rejected
//! up front, and `split_bridge` validates both output parts before returning;
//! `split_bridge_surface` validates vertex attributes and part separation only.

mod attributes;
mod cap;
mod clip;
mod lineage;
mod operation;
mod planar_cap;
mod planar_geometry;
mod rims;
mod types;
mod validate;

pub use operation::{split_bridge, split_bridge_surface};
pub use types::{BridgeSplitReport, BridgeSplitRequest, BridgeSplitResult, SurfaceSplitResult};
pub use validate::{
    validate_bridge_split, validate_bridge_split_part, validate_bridge_split_request,
};

#[cfg(test)]
mod tests;
