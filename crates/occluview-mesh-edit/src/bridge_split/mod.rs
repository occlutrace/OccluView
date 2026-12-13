//! Separator-disc bridge splitting.
//!
//! [`operation`] is the entry point: `split_bridge` for closed solids, `split_bridge_surface`
//! for open surfaces. [`validate`] owns input and request checks, [`clip`] cuts the mesh at the
//! two kerf planes and records source lineage, [`rims`] walks the cut edges into loops, and
//! [`cap`] triangulates those loops. All request lengths are millimetres.

mod attributes;
mod cap;
pub(crate) mod clip;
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
