//! Preview-pane scene: mesh, camera and prepared GPU data. Win32 and COM stay in `com::preview`.

mod interaction;
mod load;
mod render;

#[cfg(test)]
mod test_support;

use std::sync::Arc;

use occluview_core::{Camera, Scene};
use occluview_render::{Offscreen, PreparedScene};

pub(crate) struct PreviewSceneState {
    scene: Scene,
    camera: Camera,
    offscreen: Arc<Offscreen>,
    /// GPU sources matching `scene`; rebuilt by `set_wireframe`.
    prepared_scene: PreparedScene,
}

impl PreviewSceneState {
    #[cfg(all(windows, feature = "diagnostic-logs"))]
    pub(crate) fn adapter_result(&self) -> occluview_render::AdapterResult {
        self.offscreen.adapter_result()
    }
}
