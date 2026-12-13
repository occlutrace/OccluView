//! Typed render invalidation for the viewport.
//! Three generations feed four consumers; each consumer tracks its cursor.

/// Redraw and cache-staleness state for the viewport.
/// A scene change stales the live consumer even with no viewport attached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RenderInvalidation {
    frame: u64,
    scene: u64,
    overlay: u64,
    consumed_frame: u64,
    consumed_live_scene: u64,
    consumed_offscreen_scene: u64,
    consumed_live_overlay: u64,
    consumed_offscreen_overlay: u64,
}

impl RenderInvalidation {
    /// Clean state: nothing pending, no consumer stale.
    pub fn new() -> Self {
        Self::default()
    }

    /// The camera moved; uploaded geometry stays valid and only a repaint is needed.
    pub fn request_redraw(&mut self) {
        self.frame = self.frame.wrapping_add(1);
    }

    /// Tool overlays, dialogs, or panels changed presentation state.
    pub fn overlay_tools_changed(&mut self) {
        self.request_redraw();
    }

    /// The selection changed; both overlays rebuild, scenes stay untouched.
    pub fn selection_changed(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        self.overlay = self.overlay.wrapping_add(1);
    }

    /// Scene structure, geometry, or layer materials changed; every consumer is stale.
    pub fn scene_geometry_changed(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        self.scene = self.scene.wrapping_add(1);
        self.overlay = self.overlay.wrapping_add(1);
    }

    /// Sculpt densification replaced the vertex array; scenes rebuild, the overlay stays.
    pub fn sculpt_topology_changed(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        self.scene = self.scene.wrapping_add(1);
    }

    /// Clear pending work and bring all cursors up to current generations.
    pub fn reset(&mut self) {
        self.consumed_frame = self.frame;
        self.consumed_live_scene = self.scene;
        self.consumed_offscreen_scene = self.scene;
        self.consumed_live_overlay = self.overlay;
        self.consumed_offscreen_overlay = self.overlay;
    }

    /// Drop the pending frame but leave scene and overlay generations stale.
    pub fn suppress_redraw(&mut self) {
        self.consumed_frame = self.frame;
    }

    #[must_use]
    pub fn redraw_pending(&self) -> bool {
        self.consumed_frame != self.frame
    }

    pub fn consume_redraw(&mut self) {
        self.consumed_frame = self.frame;
    }

    #[must_use]
    pub fn live_scene_stale(&self) -> bool {
        self.consumed_live_scene != self.scene
    }

    pub fn consume_live_scene(&mut self) {
        self.consumed_live_scene = self.scene;
    }

    #[must_use]
    pub fn offscreen_scene_stale(&self) -> bool {
        self.consumed_offscreen_scene != self.scene
    }

    pub fn consume_offscreen_scene(&mut self) {
        self.consumed_offscreen_scene = self.scene;
    }

    #[must_use]
    pub fn live_overlay_stale(&self) -> bool {
        self.consumed_live_overlay != self.overlay
    }

    pub fn consume_live_overlay(&mut self) {
        self.consumed_live_overlay = self.overlay;
    }

    #[must_use]
    pub fn offscreen_overlay_stale(&self) -> bool {
        self.consumed_offscreen_overlay != self.overlay
    }

    pub fn consume_offscreen_overlay(&mut self) {
        self.consumed_offscreen_overlay = self.overlay;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_state_is_clean() {
        let state = RenderInvalidation::new();
        assert!(!state.redraw_pending());
        assert!(!state.live_scene_stale());
        assert!(!state.offscreen_scene_stale());
        assert!(!state.live_overlay_stale());
        assert!(!state.offscreen_overlay_stale());
    }

    #[test]
    fn camera_change_requests_only_a_repaint() {
        let mut state = RenderInvalidation::new();
        state.request_redraw();
        assert!(state.redraw_pending());
        assert!(!state.live_scene_stale());
        assert!(!state.offscreen_scene_stale());
        assert!(!state.live_overlay_stale());
        assert!(!state.offscreen_overlay_stale());
        state.consume_redraw();
        assert!(!state.redraw_pending());
    }

    #[test]
    fn overlay_tool_change_costs_a_repaint_like_a_camera_move() {
        let mut state = RenderInvalidation::new();
        state.overlay_tools_changed();
        assert!(state.redraw_pending());
        assert!(!state.live_scene_stale());
        assert!(!state.offscreen_scene_stale());
        assert!(!state.live_overlay_stale());
        assert!(!state.offscreen_overlay_stale());
    }

    #[test]
    fn selection_change_stales_only_both_overlays() {
        let mut state = RenderInvalidation::new();
        state.selection_changed();
        assert!(state.redraw_pending());
        assert!(state.live_overlay_stale());
        assert!(state.offscreen_overlay_stale());
        assert!(!state.live_scene_stale());
        assert!(!state.offscreen_scene_stale());
    }

    #[test]
    fn scene_change_stales_every_consumer_independently() {
        let mut state = RenderInvalidation::new();
        state.scene_geometry_changed();
        assert!(state.redraw_pending());
        assert!(state.live_scene_stale());
        assert!(state.offscreen_scene_stale());
        assert!(state.live_overlay_stale());
        assert!(state.offscreen_overlay_stale());
        // One path consuming must not hide the update from the other.
        state.consume_live_scene();
        state.consume_live_overlay();
        assert!(!state.live_scene_stale());
        assert!(!state.live_overlay_stale());
        assert!(state.offscreen_scene_stale());
        assert!(state.offscreen_overlay_stale());
    }

    #[test]
    fn sculpt_topology_change_spares_the_selection_overlay() {
        let mut state = RenderInvalidation::new();
        state.sculpt_topology_changed();
        assert!(state.redraw_pending());
        assert!(state.live_scene_stale());
        assert!(state.offscreen_scene_stale());
        assert!(!state.live_overlay_stale());
        assert!(!state.offscreen_overlay_stale());
    }

    #[test]
    fn suppressed_burst_frame_keeps_scene_generations_stale() {
        let mut state = RenderInvalidation::new();
        state.scene_geometry_changed();
        state.suppress_redraw();
        assert!(!state.redraw_pending());
        assert!(state.live_scene_stale());
        assert!(state.offscreen_scene_stale());
        assert!(state.live_overlay_stale());
        assert!(state.offscreen_overlay_stale());
    }

    #[test]
    fn reset_clears_every_consumer() {
        let mut state = RenderInvalidation::new();
        state.scene_geometry_changed();
        state.reset();
        assert!(!state.redraw_pending());
        assert!(!state.live_scene_stale());
        assert!(!state.offscreen_scene_stale());
        assert!(!state.live_overlay_stale());
        assert!(!state.offscreen_overlay_stale());
        // Generations keep advancing after a reset.
        state.selection_changed();
        assert!(state.live_overlay_stale());
        assert!(state.offscreen_overlay_stale());
        assert!(!state.live_scene_stale());
    }
}
