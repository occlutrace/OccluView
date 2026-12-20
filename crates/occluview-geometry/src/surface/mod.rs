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
pub use index::{MIN_DOUBLE_AREA, SurfaceHit, SurfaceIndex, SurfaceQueryScratch, mapped_normal};
pub use soup::Soup;
