//! Bridge splitting by a separator disc: clip a mesh by two parallel planes `kerf_mm`
//! apart, then cap each side. All lengths are millimeters; `split_bridge` needs a
//! closed manifold, `split_bridge_surface` accepts an open surface.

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
