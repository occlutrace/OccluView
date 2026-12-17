//! Bridge splitting by a separator disc: clip by two parallel planes `kerf_mm`
//! apart and cap each side, in millimeters.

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
pub(crate) mod world_bridge_split;

pub use operation::{split_bridge, split_bridge_surface};
pub use types::{BridgeSplitReport, BridgeSplitRequest, BridgeSplitResult, SurfaceSplitResult};
pub use validate::{
    validate_bridge_split, validate_bridge_split_part, validate_bridge_split_request,
};

#[cfg(test)]
mod tests;
