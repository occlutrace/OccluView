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
