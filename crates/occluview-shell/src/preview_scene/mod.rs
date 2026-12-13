//! Live preview-pane scene controller: mesh loading, camera interaction, and
//! pixel rendering. Win32 windowing lives in the COM layer.

#![cfg_attr(not(windows), allow(dead_code))]
#![cfg_attr(test, allow(clippy::cast_possible_truncation, clippy::expect_used))]

mod interaction;
mod load;
mod render;

#[cfg(test)]
mod test_support;

use occluview_core::{Camera, Scene};
use occluview_render::{Offscreen, PreparedScene};
use std::sync::Arc;

pub(crate) struct PreviewSceneState {
    pub(super) scene: Scene,
    pub(super) camera: Camera,
    /// Process-shared renderer, so successive loads reuse one device.
    pub(super) offscreen: Arc<Offscreen>,
    pub(super) prepared_scene: PreparedScene,
}

impl PreviewSceneState {
    /// Class of the verified offscreen adapter retained for this scene.
    #[cfg(feature = "diagnostic-logs")]
    pub(crate) fn adapter_result(&self) -> occluview_render::AdapterResult {
        self.offscreen.adapter_result()
    }
}
