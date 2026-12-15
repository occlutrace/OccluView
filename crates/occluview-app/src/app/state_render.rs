//! Render-owned state: GPU mirrors, caches, and invalidation generations. `camera`
//! is framed per scene and cleared with it; prepared scenes and the section cache
//! rebuild on invalidation or content-key changes.

use std::time::Instant;

use eframe::egui;

use occluview_core::Camera;
use occluview_mesh_edit::scene::SectionCache;
use occluview_render::{Offscreen, PreparedScene};

use crate::app_bootstrap::MAX_RENDER_TEXTURE_DIMENSION;
use crate::invalidation::RenderInvalidation;
use crate::live_viewport::SharedLiveViewport;
use crate::viewer::DEFAULT_RENDER_EXTENT_PX;

/// One rendered viewport frame: GPU texture, CPU pixel bytes, and pixel size.
pub(super) struct RenderedFrame {
    pub(super) texture: egui::TextureHandle,
    pub(super) pixels: Vec<u8>,
    pub(super) size_px: [u16; 2],
}

/// Per-scene render state: camera, live viewport, GPU caches, and invalidation.
pub(super) struct RenderState {
    pub(super) camera: Option<Camera>,
    pub(super) live_viewport: Option<SharedLiveViewport>,
    /// Live viewport size in physical pixels, unclamped.
    pub(super) live_viewport_px: Option<[u32; 2]>,
    pub(super) offscreen: Option<Offscreen>,
    /// Latches a terminal offscreen failure, so it is not retried every repaint.
    pub(super) offscreen_failed: bool,
    /// Deadline for the next retry after a retryable offscreen failure.
    pub(super) offscreen_retry_after: Option<Instant>,
    pub(super) prepared_scene: Option<PreparedScene>,
    pub(super) prepared_selection_overlay: Option<PreparedScene>,
    pub(super) render_extent_px: [u16; 2],
    pub(super) viewport_aspect: f32,
    pub(super) rendered: Option<RenderedFrame>,
    pub(super) invalidation: RenderInvalidation,
    /// Last section contour computed for a plane, keyed by plane bits and each
    /// visible triangle-mesh layer's id, geometry id, and transform, with tint excluded.
    pub(super) section_cache: SectionCache,
}

impl RenderState {
    /// Drop the prepared scene and selection overlay caches.
    pub(super) fn drop_prepared_scene(&mut self) {
        self.prepared_scene = None;
        self.prepared_selection_overlay = None;
    }

    /// Clear the camera, rendered frame, and invalidation flags.
    pub(super) fn clear_camera_and_frame(&mut self) {
        self.camera = None;
        self.rendered = None;
        self.invalidation.reset();
    }

    /// Texture edge the active device grants: the live viewport when its lock
    /// succeeds, otherwise offscreen, otherwise `MAX_RENDER_TEXTURE_DIMENSION`.
    pub(super) fn granted_texture_dimension(&self) -> u32 {
        if let Some(viewport) = self.live_viewport.as_ref() {
            if let Ok(viewport) = viewport.lock() {
                return viewport.granted_texture_dimension();
            }
        }
        self.offscreen
            .as_ref()
            .map_or(MAX_RENDER_TEXTURE_DIMENSION, |offscreen| {
                offscreen.renderer().granted_texture_dimension()
            })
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
            section_cache: SectionCache::new(),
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

    #[test]
    fn granted_texture_dimension_falls_back_to_the_app_cap() {
        let state = RenderState::new(None);

        assert_eq!(
            state.granted_texture_dimension(),
            MAX_RENDER_TEXTURE_DIMENSION
        );
    }

    #[test]
    fn clear_camera_and_frame_resets_camera_and_invalidation() {
        let mut state = RenderState::new(None);
        state.camera = Some(Camera::default());
        state.invalidation.scene_geometry_changed();

        state.clear_camera_and_frame();

        assert!(state.camera.is_none());
        assert!(state.rendered.is_none());
        assert!(!state.invalidation.redraw_pending());
        assert!(!state.invalidation.live_scene_stale());
        assert!(!state.invalidation.offscreen_scene_stale());
        assert!(!state.invalidation.live_overlay_stale());
        assert!(!state.invalidation.offscreen_overlay_stale());
    }
}
