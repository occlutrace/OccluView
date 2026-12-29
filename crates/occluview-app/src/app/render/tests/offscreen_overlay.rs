//! Offscreen overlay replay tests: measured colours and detached overlay restoration.

#![allow(
    clippy::expect_used,
    reason = "Offscreen render tests assert fixture and renderer setup."
)]

use crate::app::test_support::{named_scene, test_app};

use super::offscreen::{frame_or_gpu_skip, render_frame};

const MEASURED: [u8; 4] = [220, 30, 30, 255];

/// Overlay color of the layer whose overlay survives a detach.
const DETACHED_OVERLAY_FIXED: [u8; 4] = [30, 60, 220, 255];

#[test]
fn the_offscreen_viewport_replays_overlay_vertices_after_scene_upload() {
    use crate::align::state::AlignOverlay;

    let mut app = test_app("offscreen-replays-measured-colours");
    let scene = named_scene("scan", 0.0);
    let layer = scene.meshes()[0].id();
    app.workspace.scenes[0].document.scene = Some(scene.into());
    let ctx = egui::Context::default();

    app.workspace.scenes[0]
        .render
        .invalidation
        .scene_geometry_changed();
    let frame = render_frame(&mut app, &ctx);
    let Some(scan_frame) = frame_or_gpu_skip(
        "the_offscreen_viewport_replays_overlay_vertices_after_scene_upload",
        app.workspace.scenes[0].render.offscreen.is_some(),
        frame,
    ) else {
        return;
    };

    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(layer, vec![MEASURED; 3], AlignOverlay::Map),
        "the map must attach to a layer whose vertex count it matches"
    );
    let measured_frame = render_frame(&mut app, &ctx).expect("the mapped scan must render");
    assert_ne!(
        measured_frame, scan_frame,
        "the frame must actually show the measurement, or this test proves nothing"
    );

    app.workspace.scenes[0].render.prepared_scene = None;
    app.workspace.scenes[0]
        .render
        .invalidation
        .scene_geometry_changed();
    app.workspace.scenes[0]
        .render
        .rendered
        .as_mut()
        .expect("measured frame")
        .pixels = vec![0; measured_frame.len()];
    let rebuilt_frame = render_frame(&mut app, &ctx).expect("the rebuilt scan must render");

    assert_eq!(
        rebuilt_frame, measured_frame,
        "the rebuild must replay the measured colours; falling back to the scan's own colours shows the operator an unmeasured scan"
    );
}

#[test]
fn a_detached_overlay_is_restored_in_the_offscreen_viewport() {
    use crate::align::state::AlignOverlay;
    use crate::app::test_support::push_named_layer;

    let mut app = test_app("offscreen-restores-detached-overlay");
    let mut scene = named_scene("lower", 0.0);
    let fixed = scene.meshes()[0].id();
    let moving = push_named_layer(&mut scene, "upper", 5.0);
    app.workspace.scenes[0].document.scene = Some(scene.into());
    let ctx = egui::Context::default();
    app.workspace.scenes[0]
        .render
        .invalidation
        .scene_geometry_changed();

    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(moving, vec![MEASURED; 3], AlignOverlay::Marks),
        "the moving layer's marks overlay must attach"
    );
    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(fixed, vec![DETACHED_OVERLAY_FIXED; 3], AlignOverlay::Marks),
        "the fixed layer's marks overlay must attach"
    );
    let frame = render_frame(&mut app, &ctx);
    let Some(painted) = frame_or_gpu_skip(
        "a_detached_overlay_is_restored_in_the_offscreen_viewport",
        app.workspace.scenes[0].render.offscreen.is_some(),
        frame,
    ) else {
        return;
    };

    // A geometry change on the moving layer detaches its overlay while the fixed
    // layer's overlay stays up, so the shared overlay replay still has work to do.
    app.active_context()
        .expect("live test scene")
        .invalidate_alignment_for_geometry_changes(&[moving]);
    assert!(
        app.active_context()
            .expect("live test scene")
            .align_overlay_is_up(),
        "the fixed layer's overlay must still be up after the detach"
    );
    let detached = render_frame(&mut app, &ctx).expect("the detached pair must render");

    // Expected frame: the same scene with only the fixed layer overlaid, reached by
    // clearing every overlay (which restores each layer's own colours) and then
    // attaching the fixed layer again.
    app.active_context()
        .expect("live test scene")
        .clear_align_overlay();
    let _clean = render_frame(&mut app, &ctx).expect("the clean pair must render");
    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(fixed, vec![DETACHED_OVERLAY_FIXED; 3], AlignOverlay::Marks),
        "the fixed layer's overlay must re-attach"
    );
    let expected = render_frame(&mut app, &ctx).expect("the fixed-only pair must render");

    assert_ne!(
        painted, expected,
        "the moving layer's overlay must change the frame before the detach"
    );
    assert_eq!(
        detached, expected,
        "after the detach the moving layer must draw its own scan colours, exactly as the cleared-and-reattached frame does"
    );
}
