//! Bridge splitting by a separator disc: clip a mesh by two parallel planes `kerf_mm` apart,
//! then cap each side. Lengths are millimeters; `split_bridge` requires one closed oriented
//! manifold; `split_bridge_surface` accepts any triangle mesh and caps only simple closed cut
//! rims, leaving refused rims open.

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
