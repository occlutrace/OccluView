//! Borrowed mesh view, nearest-surface index and cancellation flag for geometry kernels.
//!
//! [`Soup`] is the input view; [`SurfaceIndex`] answers exact nearest-point queries
//! in the frame it was built in. [`GeometryControl`] carries cancellation, wall-clock
//! and work ceilings; [`GeometryMemory`] accounts resident bytes.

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

#[doc(hidden)]
pub use index::{feature_voxel_key, FeaturePoint, SurfaceSample, FEATURE_VOXEL_MM};
