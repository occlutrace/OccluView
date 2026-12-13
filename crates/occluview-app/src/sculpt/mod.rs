//! Interactive sculpting of the edit-mode mesh: brush state, the
//! `occluview-sculpt` adapter, and the off-frame worker.

pub(crate) mod kernel;
pub(crate) mod tool;
pub(crate) mod worker;

pub(crate) use self::kernel as sculpt_kernel;
pub(crate) use self::tool as sculpt_tool;
pub(crate) use self::worker as sculpt_worker;
