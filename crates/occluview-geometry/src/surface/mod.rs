//! Borrowed mesh view, nearest-surface index and cancellation flag for geometry kernels.

mod control;
mod grid;
mod index;
mod mesh;
mod soup;
mod surface_topology;
mod union_find;

pub use control::{
    BuildOutcome, CancelFlag, GeometryControl, GeometryCounters, GeometryLimits, GeometryMemory,
    GeometryStop, QueryOutcome,
};
pub use index::{SurfaceHit, SurfaceIndex, SurfaceQueryHint, SurfaceQueryScratch};
pub use soup::Soup;

/// Alignment sampling support.
#[doc(hidden)]
pub use index::{feature_voxel_key, FeaturePoint, SurfaceSample, FEATURE_VOXEL_MM};
