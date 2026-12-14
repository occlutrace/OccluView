#![allow(clippy::expect_used)]

#[test]
fn a_failed_offscreen_frame_cannot_start_a_repaint_storm() {
    let mut app = crate::app::app_test_support::test_app("offscreen-failure-does-not-spin");
    app.workspace.scenes[0].document.scene =
        Some(crate::app::app_test_support::named_scene("scan", 0.0).into());
    app.workspace.scenes[0].render.offscreen_failed = true;
    assert!(!app
        .active_context()
        .expect("live test scene")
        .offscreen_available());

    let ctx = egui::Context::default();
    for frame in 0..3 {
        app.workspace.scenes[0].render.invalidation.request_redraw();
        assert!(
            app.workspace.scenes[0].render.invalidation.redraw_pending(),
            "frame {frame}: the loop was asked to paint"
        );
        app.active_context()
            .expect("live test scene")
            .render_pending_frame(&ctx);

        assert!(
            !app.workspace.scenes[0].render.invalidation.redraw_pending(),
            "frame {frame}: the failed frame must consume its redraw, or the next frame repeats it"
        );
        assert!(
            app.workspace.scenes[0].render.offscreen_failed,
            "frame {frame}: the fault stays latched until the operator retries"
        );
        assert!(
            app.workspace.scenes[0]
                .presentation
                .status_message
                .is_none()
                && app.ui.app_error.is_none(),
            "frame {frame}: the loop short-circuited instead of asking the dead device for another frame"
        );
    }
    assert!(
        app.workspace.scenes[0].render.rendered.is_none(),
        "no frame reached the renderer, so nothing was produced from a broken device"
    );
}

#[test]
fn a_readback_deadline_defers_the_offscreen_path_instead_of_killing_it() {
    let mut app = crate::app::app_test_support::test_app("offscreen-deadline-defers");

    app.active_context()
        .expect("live test scene")
        .note_offscreen_failure(&super::offscreen::RenderError::ReadbackTimeout {
            timeout: super::offscreen::OFFSCREEN_RENDER_TIMEOUT,
        });

    assert!(
        !app.workspace.scenes[0].render.offscreen_failed,
        "a missed deadline is not a device verdict and must not latch the path off"
    );
    let deadline = app.workspace.scenes[0]
        .render
        .offscreen_retry_after
        .expect("the next attempt must be deferred, not silently dropped");
    let now = std::time::Instant::now();
    assert!(
        deadline > now,
        "a deferral in the past is no deferral: the failed submit is retried at once"
    );
    assert!(
        deadline <= now + super::offscreen::OFFSCREEN_RETRY_DELAY,
        "the backoff is bounded by the retry delay"
    );
    assert!(
        !app.active_context()
            .expect("live test scene")
            .offscreen_available(),
        "no frame may use the path while the backoff is running"
    );

    app.workspace.scenes[0].render.offscreen_retry_after = Some(std::time::Instant::now());
    assert!(
        app.active_context()
            .expect("live test scene")
            .offscreen_available(),
        "once the backoff has elapsed the offscreen path must be usable again"
    );
}

#[test]
fn retrying_a_graphics_fault_clears_the_offscreen_latch() {
    let mut app = crate::app::app_test_support::test_app("offscreen-retry-clears-latch");
    app.workspace.scenes[0].render.offscreen_failed = true;
    app.workspace.scenes[0].render.offscreen_retry_after = Some(std::time::Instant::now());
    assert!(
        !app.active_context()
            .expect("live test scene")
            .offscreen_available(),
        "a latched path must be unavailable before the retry"
    );

    let ctx = app.ui.repaint_ctx.clone();
    app.active_context()
        .expect("live test scene")
        .retry_gpu_after_fault(&ctx);

    assert!(
        !app.workspace.scenes[0].render.offscreen_failed,
        "the retry must clear the terminal offscreen latch, not leave it set"
    );
    assert!(
        app.workspace.scenes[0]
            .render
            .offscreen_retry_after
            .is_none(),
        "and the retry backoff with it, or the next attempt is deferred"
    );
    assert!(
        app.active_context()
            .expect("live test scene")
            .offscreen_available(),
        "so the offscreen path is usable again"
    );
}

#[test]
fn a_frame_during_the_retry_wait_cannot_latch_the_offscreen_path_off() {
    let mut app = crate::app::app_test_support::test_app("offscreen-retry-wait-no-latch");
    app.workspace.scenes[0].document.scene =
        Some(crate::app::app_test_support::named_scene("scan", 0.0).into());
    app.active_context()
        .expect("live test scene")
        .note_offscreen_failure(&super::offscreen::RenderError::ReadbackTimeout {
            timeout: super::offscreen::OFFSCREEN_RENDER_TIMEOUT,
        });
    assert!(
        !app.active_context()
            .expect("live test scene")
            .offscreen_available(),
        "the retry wait is armed"
    );

    let ctx = egui::Context::default();
    for frame in 0..3 {
        app.workspace.scenes[0].render.invalidation.request_redraw();
        assert!(app.workspace.scenes[0].render.invalidation.redraw_pending());
        app.active_context()
            .expect("live test scene")
            .render_now(&ctx);

        assert!(
            !app.workspace.scenes[0].render.offscreen_failed,
            "frame {frame}: a frame inside the wait must not latch the path off"
        );
        assert!(
            app.workspace.scenes[0]
                .render
                .offscreen_retry_after
                .is_some(),
            "frame {frame}: and the retry must stay armed"
        );
        assert!(
            app.ui.app_error.is_none(),
            "frame {frame}: a transient failure must not bury the viewport in a modal per attempt"
        );
        assert!(
            app.workspace.scenes[0]
                .presentation
                .status_message
                .is_some(),
            "frame {frame}: the operator is still told the frame failed"
        );
        assert!(
            !app.workspace.scenes[0].render.invalidation.redraw_pending(),
            "frame {frame}: the failed frame consumed its redraw"
        );
    }

    app.workspace.scenes[0].render.offscreen_retry_after = Some(std::time::Instant::now());
    assert!(
        app.active_context()
            .expect("live test scene")
            .offscreen_available(),
        "and the wait still ends on its own, so nothing is latched off"
    );
}

#[test]
fn a_frame_deferred_by_the_retry_delay_keeps_its_redraw_pending() {
    let mut app = crate::app::app_test_support::test_app("offscreen-deferral-keeps-redraw");
    app.workspace.scenes[0].render.offscreen_retry_after =
        Some(std::time::Instant::now() + super::offscreen::OFFSCREEN_RETRY_DELAY);
    app.workspace.scenes[0].render.invalidation.request_redraw();

    let ctx = egui::Context::default();
    app.active_context()
        .expect("live test scene")
        .render_pending_frame(&ctx);

    assert!(
        app.workspace.scenes[0].render.invalidation.redraw_pending(),
        "a deferred frame must stay pending, or the deadline wake-up finds nothing to render"
    );
    assert!(
        ctx.has_requested_repaint(),
        "the retry must wake the UI when the retry delay ends"
    );
}

#[test]
fn a_latched_offscreen_path_reports_the_latch_not_a_readback_timeout() {
    let mut app = crate::app::app_test_support::test_app("offscreen-latch-cause");
    app.workspace.scenes[0].document.scene =
        Some(crate::app::app_test_support::named_scene("scan", 0.0).into());
    app.workspace.scenes[0].render.offscreen_failed = true;
    assert!(app.workspace.scenes[0].render.offscreen_retry_after.is_none());

    let error = app
        .active_context()
        .expect("live test scene")
        .ensure_offscreen()
        .expect_err("a latched path cannot start a frame");
    let text = format!("{error:#}");
    assert!(
        text.contains("disabled after a previous GPU failure"),
        "{text}"
    );
    assert!(!text.contains("readback timed out"), "{text}");

    app.active_context()
        .expect("live test scene")
        .note_render_failure(&error);
    assert!(app.workspace.scenes[0].render.offscreen_failed);
    assert!(app.workspace.scenes[0].render.offscreen_retry_after.is_none());
}

#[test]
fn a_deferred_offscreen_request_does_not_extend_the_retry_deadline() {
    let mut app = crate::app::app_test_support::test_app("offscreen-deferral-cause");
    let armed = std::time::Instant::now() + super::offscreen::OFFSCREEN_RETRY_DELAY;
    app.workspace.scenes[0].render.offscreen_retry_after = Some(armed);

    let error = app
        .active_context()
        .expect("live test scene")
        .ensure_offscreen()
        .expect_err("a deferred path cannot start a frame");
    let text = format!("{error:#}");
    assert!(text.contains("waiting out a retry delay"), "{text}");
    assert!(!text.contains("readback timed out"), "{text}");

    app.active_context()
        .expect("live test scene")
        .note_render_failure(&error);
    assert_eq!(
        app.workspace.scenes[0].render.offscreen_retry_after,
        Some(armed),
        "a skipped frame must not push the retry deadline out"
    );
    assert!(!app.workspace.scenes[0].render.offscreen_failed);
}

#[test]
fn the_graphics_fault_dialog_offers_the_retry_action() {
    let mut app = crate::app::app_test_support::test_app("graphics-fault-dialog-offers-retry");
    app.workspace.scenes[0].document.scene =
        Some(crate::app::app_test_support::named_scene("scan", 0.0).into());
    app.workspace.scenes[0].render.offscreen_failed = true;
    assert!(!app
        .active_context()
        .expect("live test scene")
        .offscreen_available());

    let ctx = egui::Context::default();
    app.active_context()
        .expect("live test scene")
        .render_now(&ctx);

    let dialog = app
        .ui
        .app_error
        .as_ref()
        .expect("a terminal fault with no live viewport must raise the fault dialog");
    assert_eq!(
        dialog.action,
        crate::app::AppErrorAction::RetryGraphics,
        "the dialogue must offer the retry, or the latch has no way out that keeps the scene"
    );
    assert!(
        !dialog.title.is_empty() && !dialog.summary.is_empty() && !dialog.details.is_empty(),
        "the dialogue must say what failed, not only offer the button"
    );

    app.active_context()
        .expect("live test scene")
        .retry_gpu_after_fault(&ctx);
    assert!(
        app.active_context()
            .expect("live test scene")
            .offscreen_available(),
        "so pressing it gives the offscreen path back"
    );
}

const MEASURED: [u8; 4] = [220, 30, 30, 255];

fn render_frame(app: &mut crate::app::OccluViewApp, ctx: &egui::Context) -> Option<Vec<u8>> {
    app.workspace.scenes[0].render.invalidation.request_redraw();
    app.active_context()
        .expect("live test scene")
        .render_now(ctx);
    app.workspace.scenes[0]
        .render
        .rendered
        .as_ref()
        .map(|frame| frame.pixels.clone())
}

#[test]
fn the_offscreen_viewport_replays_overlay_vertices_after_scene_upload() {
    use crate::app::align::display::AlignOverlay;

    let mut app = crate::app::app_test_support::test_app("offscreen-replays-measured-colours");
    let scene = crate::app::app_test_support::named_scene("scan", 0.0);
    let layer = scene.meshes()[0].id();
    app.workspace.scenes[0].document.scene = Some(scene.into());
    let ctx = egui::Context::default();

    app.workspace.scenes[0]
        .render
        .invalidation
        .scene_geometry_changed();
    let Some(scan_frame) = render_frame(&mut app, &ctx) else {
        assert!(
            app.workspace.scenes[0].render.offscreen.is_none(),
            "an initialized offscreen path must produce a frame"
        );
        occluview_core::test_support::report_gpu_test_skip(
            "the_offscreen_viewport_replays_overlay_vertices_after_scene_upload",
            "no GPU adapter",
        );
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
    let rebuilt_frame = render_frame(&mut app, &ctx).expect("the rebuilt scan must render");

    assert_eq!(
        rebuilt_frame, measured_frame,
        "the rebuild must replay the measured colours; falling back to the scan's own colours shows the operator an unmeasured scan"
    );
}
