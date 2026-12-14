//! Preview-pane scene: one mesh from a file or stream, its camera and the GPU
//! sources for each frame.
//!
//! `load` chooses between the full-fidelity reader and the fast thumbnail
//! surrogate, `interaction` maps pointer and wheel input, and `render` uploads
//! the scene and draws a frame. Win32 windows and COM interfaces stay in
//! `com::preview`.

#![cfg_attr(not(windows), allow(dead_code))]
#![cfg_attr(test, allow(clippy::cast_possible_truncation, clippy::expect_used))]

mod interaction;
mod load;
mod render;

#[cfg(test)]
mod test_support;

use std::sync::Arc;

use occluview_core::{Camera, Scene};
use occluview_render::{Offscreen, PreparedScene};

/// One preview pane's scene, camera and GPU-prepared frame data.
pub(crate) struct PreviewSceneState {
    scene: Scene,
    camera: Camera,
    /// Process-shared renderer, so successive loads reuse one device.
    offscreen: Arc<Offscreen>,
    /// GPU sources matching `scene`; rebuilt by `set_wireframe`.
    prepared_scene: PreparedScene,
}

impl PreviewSceneState {
    /// Adapter and backend behind the shared renderer, for diagnostic events.
    #[cfg(feature = "diagnostic-logs")]
    pub(crate) fn adapter_result(&self) -> occluview_render::AdapterResult {
        self.offscreen.adapter_result()
    }
}
