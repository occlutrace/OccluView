//! Borrowed mesh view, nearest-surface index and resource-control types for geometry kernels.

mod control;
mod grid;
mod index;
mod soup;
mod topology;
mod triangle;
mod union_find;

pub use control::{
    BuildOutcome, CancelFlag, GeometryControl, GeometryCounters, GeometryLimits, GeometryMemory,
    GeometryStop, QueryOutcome,
};
pub use index::{SurfaceHit, SurfaceIndex, SurfaceQueryHint, SurfaceQueryScratch};
pub use soup::Soup;

#[doc(hidden)]
pub use index::{feature_voxel_key, FeaturePoint, SurfaceSample, FEATURE_VOXEL_MM};
