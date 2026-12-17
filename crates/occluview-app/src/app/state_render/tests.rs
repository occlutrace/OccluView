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
