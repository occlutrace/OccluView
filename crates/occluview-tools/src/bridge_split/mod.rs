//! Bridge Split overlay: separator-disc preview requests and scene application.

mod controller;

mod job;

pub mod scene_apply;

mod source_cache;

mod state;

pub use controller::BridgeSplitController;
pub use scene_apply::apply_preview_to_scene;
#[cfg(any(test, feature = "test-support"))]
pub use state::BridgeSplitSession;
pub use state::{
    BridgeSplitMode, BridgeSplitPose, BridgeSplitTarget, BridgeSplitToolError,
    MAX_BRIDGE_SPLIT_KERF_MM, MIN_BRIDGE_SPLIT_KERF_MM,
};

#[cfg(test)]
mod test_fixtures;

#[cfg(test)]
mod tests;
