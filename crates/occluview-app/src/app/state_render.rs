//! Render-owned state: GPU mirrors, caches, and typed invalidation cursors.
//!
//! `camera` is `None` exactly when there is no scene to frame. Prepared scenes
//! and the section cache rebuild only when their cursor or content key changes.

use super::egui;
use super::Instant;
use crate::invalidation::RenderInvalidation;
use crate::live_viewport::SharedLiveViewport;
use crate::viewer::DEFAULT_RENDER_EXTENT_PX;
use occluview_core::Camera;
use occluview_render::{Offscreen, PreparedScene};

pub(super) struct RenderedFrame {
    pub(super) texture: egui::TextureHandle,
    pub(super) pixels: Vec<u8>,
    pub(super) size_px: [u16; 2],
}

pub(super) struct RenderState {
    pub(super) camera: Option<Camera>,
    pub(super) live_viewport: Option<SharedLiveViewport>,
    /// Live viewport size in physical pixels. Unclamped, unlike
    /// `render_extent_px`, so point-splat radii use it.
    pub(super) live_viewport_px: Option<[u32; 2]>,
    pub(super) offscreen: Option<Offscreen>,
    /// Terminal offscreen GPU failure latch; a failure must not be retried on
    /// every repaint.
    pub(super) offscreen_failed: bool,
    /// When the last retryable offscreen failure happened; a deadline edit
    /// gets one retry, not one per repaint.
    pub(super) offscreen_retry_after: Option<Instant>,
    pub(super) prepared_scene: Option<PreparedScene>,
    pub(super) prepared_selection_overlay: Option<PreparedScene>,
    pub(super) render_extent_px: [u16; 2],
    /// Aspect of the displayed canvas, independent of texture allocation limits.
    pub(super) viewport_aspect: f32,
    pub(super) rendered: Option<RenderedFrame>,
    /// Typed redraw and cache-staleness state; see [`RenderInvalidation`].
    pub(super) invalidation: RenderInvalidation,
    /// Content-keyed cache of the section contour for the active cut plane.
    pub(super) section_cache: occluview_mesh_edit::scene::SectionCache,
}

impl RenderState {
    /// Drop GPU mirrors that describe the outgoing scene.
    pub(super) fn drop_prepared_scene(&mut self) {
        self.prepared_scene = None;
        self.prepared_selection_overlay = None;
    }

    /// Drop the camera and presented frame, and reset the cursors.
    pub(super) fn clear_camera_and_frame(&mut self) {
        self.camera = None;
        self.rendered = None;
        self.invalidation.reset();
    }

    /// The texture edge the device grants, not the requested one.
    ///
    /// Sizing a buffer against the request exceeds the adapter limit and
    /// freezes the viewport with a wgpu validation error.
    pub(super) fn granted_texture_dimension(&self) -> u32 {
        if let Some(viewport) = self.live_viewport.as_ref() {
            if let Ok(viewport) = viewport.lock() {
                return viewport.granted_texture_dimension();
            }
        }
        self.offscreen.as_ref().map_or(
            crate::app_bootstrap::MAX_RENDER_TEXTURE_DIMENSION,
            |offscreen| offscreen.renderer().granted_texture_dimension(),
        )
    }

    pub(super) fn new(live_viewport: Option<SharedLiveViewport>) -> Self {
        Self {
            camera: None,
            live_viewport,
            live_viewport_px: None,
            offscreen: None,
            offscreen_failed: false,
            offscreen_retry_after: None,
            prepared_scene: None,
            prepared_selection_overlay: None,
            render_extent_px: DEFAULT_RENDER_EXTENT_PX,
            viewport_aspect: f32::from(DEFAULT_RENDER_EXTENT_PX[0])
                / f32::from(DEFAULT_RENDER_EXTENT_PX[1]),
            rendered: None,
            invalidation: RenderInvalidation::new(),
            section_cache: occluview_mesh_edit::scene::SectionCache::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_state_starts_with_clean_caches() {
        let state = RenderState::new(None);

        assert!(state.camera.is_none());
        assert!(state.prepared_scene.is_none());
        assert!(state.prepared_selection_overlay.is_none());
        assert!(state.rendered.is_none());
        assert!(!state.offscreen_failed);
        assert!(!state.invalidation.redraw_pending());
        assert!(!state.invalidation.live_scene_stale());
        assert!(!state.invalidation.offscreen_scene_stale());
        assert!(!state.invalidation.live_overlay_stale());
        assert!(!state.invalidation.offscreen_overlay_stale());
    }
}
