//! Typed render invalidation for the viewport.

/// Render generations that the live view and offscreen passes consume independently.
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
    /// Create a state with every consumer current.
    pub fn new() -> Self {
        Self::default()
    }

    /// Mark the frame stale for a repaint.
    pub fn request_redraw(&mut self) {
        self.frame = self.frame.wrapping_add(1);
    }

    /// Note that overlay tool settings changed, requiring only a repaint.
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

    /// Mark every consumer current without changing any generation.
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

    /// Return whether a repaint was requested and not yet consumed.
    #[must_use]
    pub fn redraw_pending(&self) -> bool {
        self.consumed_frame != self.frame
    }

    /// Accept the pending repaint.
    pub fn consume_redraw(&mut self) {
        self.consumed_frame = self.frame;
    }

    /// Return whether the live scene lags the scene generation.
    #[must_use]
    pub fn live_scene_stale(&self) -> bool {
        self.consumed_live_scene != self.scene
    }

    /// Mark the live scene current.
    pub fn consume_live_scene(&mut self) {
        self.consumed_live_scene = self.scene;
    }

    /// Return whether the offscreen scene lags the scene generation.
    #[must_use]
    pub fn offscreen_scene_stale(&self) -> bool {
        self.consumed_offscreen_scene != self.scene
    }

    /// Mark the offscreen scene current.
    pub fn consume_offscreen_scene(&mut self) {
        self.consumed_offscreen_scene = self.scene;
    }

    /// Return whether the live overlay lags the overlay generation.
    #[must_use]
    pub fn live_overlay_stale(&self) -> bool {
        self.consumed_live_overlay != self.overlay
    }

    /// Mark the live overlay current.
    pub fn consume_live_overlay(&mut self) {
        self.consumed_live_overlay = self.overlay;
    }

    /// Return whether the offscreen overlay lags the overlay generation.
    #[must_use]
    pub fn offscreen_overlay_stale(&self) -> bool {
        self.consumed_offscreen_overlay != self.overlay
    }

    /// Mark the offscreen overlay current.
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
        state.selection_changed();
        assert!(state.live_overlay_stale());
        assert!(state.offscreen_overlay_stale());
        assert!(!state.live_scene_stale());
    }
}
