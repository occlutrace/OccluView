//! Scripted render-invalidation sessions for the live and offscreen consumers.
//! Fixtures are synthetic and step counts are asserted, not wall-clock time.

use occluview_app::invalidation::RenderInvalidation;

fn assert_all_clean(state: &RenderInvalidation, step: &str) {
    assert!(!state.redraw_pending(), "{step}: no frame pending");
    assert!(!state.live_scene_stale(), "{step}: live scene fresh");
    assert!(
        !state.offscreen_scene_stale(),
        "{step}: offscreen scene fresh"
    );
    assert!(!state.live_overlay_stale(), "{step}: live overlay fresh");
    assert!(
        !state.offscreen_overlay_stale(),
        "{step}: offscreen overlay fresh"
    );
}

#[test]
fn live_session_keeps_each_consumer_exact() {
    let mut state = RenderInvalidation::new();
    let mut steps = 0;

    live_geometry_and_redraw_steps(&mut state, &mut steps);
    live_selection_and_sculpt_steps(&mut state, &mut steps);
    live_suppressed_and_cleared_steps(&mut state, &mut steps);
    assert_eq!(steps, 12, "the live session covers twelve cause steps");
}

fn live_geometry_and_redraw_steps(state: &mut RenderInvalidation, steps: &mut i32) {
    state.scene_geometry_changed();
    *steps += 1;
    assert!(state.redraw_pending());
    assert!(state.live_scene_stale() && state.offscreen_scene_stale());
    assert!(state.live_overlay_stale() && state.offscreen_overlay_stale());
    state.consume_redraw();
    state.consume_live_scene();
    state.consume_live_overlay();
    *steps += 1;

    state.request_redraw();
    *steps += 1;
    assert!(state.redraw_pending());
    assert!(!state.live_scene_stale());
    assert!(state.offscreen_scene_stale());
    assert!(state.offscreen_overlay_stale());
    state.consume_redraw();
    *steps += 1;
    assert!(!state.redraw_pending());
    assert!(!state.live_scene_stale() && !state.live_overlay_stale());
}

fn live_selection_and_sculpt_steps(state: &mut RenderInvalidation, steps: &mut i32) {
    state.selection_changed();
    *steps += 1;
    assert!(!state.live_scene_stale());
    assert!(state.live_overlay_stale());
    state.consume_redraw();
    state.consume_live_overlay();
    *steps += 1;
    assert!(!state.live_overlay_stale());

    state.sculpt_topology_changed();
    *steps += 1;
    assert!(state.live_scene_stale());
    assert!(!state.live_overlay_stale());
    state.consume_redraw();
    state.consume_live_scene();
    *steps += 1;
    assert!(!state.live_scene_stale());
}

fn live_suppressed_and_cleared_steps(state: &mut RenderInvalidation, steps: &mut i32) {
    state.scene_geometry_changed();
    state.suppress_redraw();
    *steps += 1;
    assert!(!state.redraw_pending());
    assert!(state.live_scene_stale());
    state.scene_geometry_changed();
    *steps += 1;
    assert!(state.redraw_pending());
    state.consume_redraw();
    state.consume_live_scene();
    state.consume_live_overlay();
    *steps += 1;
    assert!(!state.redraw_pending());
    assert!(!state.live_scene_stale() && !state.live_overlay_stale());

    state.scene_geometry_changed();
    state.reset();
    *steps += 1;
    assert_all_clean(state, "after clear");
}

#[test]
fn offscreen_session_keeps_each_consumer_exact() {
    let mut state = RenderInvalidation::new();
    let mut steps = 0;

    state.scene_geometry_changed();
    steps += 1;
    state.consume_redraw();
    state.consume_offscreen_scene();
    state.consume_offscreen_overlay();
    steps += 1;
    assert!(!state.offscreen_scene_stale() && !state.offscreen_overlay_stale());
    assert!(state.live_scene_stale() && state.live_overlay_stale());

    state.request_redraw();
    steps += 1;
    state.consume_redraw();
    steps += 1;
    assert!(!state.offscreen_scene_stale());

    state.selection_changed();
    steps += 1;
    assert!(!state.offscreen_scene_stale());
    assert!(state.offscreen_overlay_stale());
    state.consume_redraw();
    state.consume_offscreen_overlay();
    steps += 1;
    assert!(!state.offscreen_overlay_stale());

    state.sculpt_topology_changed();
    steps += 1;
    assert!(state.offscreen_scene_stale());
    assert!(!state.offscreen_overlay_stale());
    state.consume_redraw();
    state.consume_offscreen_scene();
    steps += 1;

    state.scene_geometry_changed();
    state.suppress_redraw();
    steps += 1;
    assert!(!state.redraw_pending());
    assert!(state.offscreen_scene_stale());
    state.scene_geometry_changed();
    steps += 1;
    state.consume_redraw();
    state.consume_offscreen_scene();
    state.consume_offscreen_overlay();
    steps += 1;
    assert!(!state.offscreen_scene_stale() && !state.offscreen_overlay_stale());

    state.scene_geometry_changed();
    state.reset();
    steps += 1;
    assert_all_clean(&state, "after clear");

    assert_eq!(steps, 12, "the offscreen session covers twelve cause steps");
}

#[test]
fn interleaved_consumers_never_hide_updates_from_each_other() {
    let mut state = RenderInvalidation::new();
    for generation in 1..=64u32 {
        state.scene_geometry_changed();
        state.consume_redraw();
        if generation % 2 == 0 {
            state.consume_live_scene();
            state.consume_live_overlay();
            assert!(state.offscreen_scene_stale());
            assert!(state.offscreen_overlay_stale());
            state.consume_offscreen_scene();
            state.consume_offscreen_overlay();
        } else {
            state.consume_offscreen_scene();
            state.consume_offscreen_overlay();
            assert!(state.live_scene_stale());
            assert!(state.live_overlay_stale());
            state.consume_live_scene();
            state.consume_live_overlay();
        }
        assert_all_clean(&state, "generation {generation}");
    }
}
