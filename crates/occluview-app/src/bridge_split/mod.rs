//! Bridge Split overlay: separator-disc preview requests and scene application.

mod controller;

mod job;

mod scene_apply;

mod source_cache;

mod state;

pub(crate) use controller::BridgeSplitController;
pub(crate) use scene_apply::apply_preview_to_scene;
#[cfg(test)]
pub(crate) use state::BridgeSplitSession;
pub(crate) use state::{
    BridgeSplitMode, BridgeSplitPose, BridgeSplitTarget, BridgeSplitToolError,
    MAX_BRIDGE_SPLIT_KERF_MM, MIN_BRIDGE_SPLIT_KERF_MM,
};

#[cfg(test)]
mod controller_tests;

#[cfg(test)]
mod scene_apply_tests;

#[cfg(test)]
mod state_tests;

#[cfg(test)]
mod test_fixtures;

#[cfg(test)]
mod worker_tests;
