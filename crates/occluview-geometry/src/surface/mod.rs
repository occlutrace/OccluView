//! Borrowed mesh view, nearest-surface index and resource-control types for geometry kernels.

mod components;
mod control;
mod grid;
mod index;
mod key_groups;
mod meter;
mod parallel;
mod soup;
mod topology;
mod triangle;
mod union_find;

pub use control::{
    BuildOutcome, CancelFlag, GeometryControl, GeometryCounters, GeometryLimits, GeometryMemory,
    GeometryStop, QueryOutcome,
};
pub use index::{MIN_DOUBLE_AREA, SurfaceHit, SurfaceIndex, SurfaceQueryScratch, mapped_normal};
pub use key_groups::{KeyGroups, NO_GROUP};
pub use soup::Soup;
