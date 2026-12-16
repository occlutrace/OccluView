//! Offscreen render tests: frame output, retry timing, and renderer state.

#![allow(
    clippy::expect_used,
    reason = "Offscreen render tests assert fixture and renderer setup."
)]

use std::sync::{Arc, Mutex};
use std::time::Instant;

use occluview_render::RenderError;

use super::device::OFFSCREEN_RETRY_DELAY;
use super::offscreen::OFFSCREEN_RENDER_TIMEOUT;
use crate::app::OccluViewApp;
use crate::app::app_test_support::{named_scene, test_app};

const MEASURED: [u8; 4] = [220, 30, 30, 255];

fn render_frame(app: &mut OccluViewApp, ctx: &egui::Context) -> Option<Vec<u8>> {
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
fn a_failed_offscreen_frame_cannot_start_a_repaint_storm() {
    let mut app = test_app("offscreen-failure-does-not-spin");
    app.workspace.scenes[0].document.scene = Some(named_scene("scan", 0.0).into());
    app.workspace.scenes[0].render.offscreen_failed = true;
    assert!(
        !app.active_context()
            .expect("live test scene")
            .offscreen_available()
    );

    let ctx = egui::Context::default();
    for _ in 0..3 {
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .drop_without_applying_deltas();
    }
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
        !ctx.has_requested_repaint(),
        "a latched offscreen frame must not request another repaint"
    );
    assert!(
        app.workspace.scenes[0].render.rendered.is_none(),
        "no frame reached the renderer, so nothing was produced from a broken device"
    );
}

#[test]
fn a_redraw_without_a_scene_does_not_latch_the_offscreen_path_off() {
    let mut app = test_app("offscreen-empty-redraw");
    let ctx = egui::Context::default();
    app.workspace.scenes[0].render.invalidation.request_redraw();
    app.active_context()
        .expect("live test scene")
        .render_pending_frame(&ctx);
    let scene = &app.workspace.scenes[0];
    assert!(
        !scene.render.offscreen_failed,
        "an empty pane has no frame to fail, so it must not latch the offscreen path off"
    );
    assert!(
        !scene.render.invalidation.redraw_pending(),
        "the empty-pane redraw must be consumed"
    );
    assert!(
        scene.presentation.status_message.is_none(),
        "an empty pane must not report a render failure"
    );
    assert!(
        app.ui.app_error.is_none(),
        "an empty pane must not raise the render-failed dialog"
    );
}

#[test]
fn a_readback_deadline_defers_the_offscreen_path_instead_of_killing_it() {
    let mut app = test_app("offscreen-deadline-defers");

    app.active_context()
        .expect("live test scene")
        .note_offscreen_failure(&RenderError::ReadbackTimeout {
            timeout: OFFSCREEN_RENDER_TIMEOUT,
        });

    assert!(
        !app.workspace.scenes[0].render.offscreen_failed,
        "a missed deadline is not a device verdict and must not latch the path off"
    );
    let deadline = app.workspace.scenes[0]
        .render
        .offscreen_retry_after
        .expect("the next attempt must be deferred, not silently dropped");
    let now = Instant::now();
    assert!(
        deadline > now,
        "a deferral in the past is no deferral: the failed submit is retried at once"
    );
    assert!(
        deadline <= now + OFFSCREEN_RETRY_DELAY,
        "the backoff is bounded by the retry delay"
    );
    assert!(
        !app.active_context()
            .expect("live test scene")
            .offscreen_available(),
        "no frame may use the path while the backoff is running"
    );

    app.workspace.scenes[0].render.offscreen_retry_after = Some(Instant::now());
    assert!(
        app.active_context()
            .expect("live test scene")
            .offscreen_available(),
        "once the backoff has elapsed the offscreen path must be usable again"
    );
}

#[test]
fn retrying_a_graphics_fault_clears_the_offscreen_latch() {
    let mut app = test_app("offscreen-retry-clears-latch");
    app.workspace.scenes[0].render.offscreen_failed = true;
    app.workspace.scenes[0].render.offscreen_retry_after = Some(Instant::now());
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
    let mut app = test_app("offscreen-retry-wait-no-latch");
    app.workspace.scenes[0].document.scene = Some(named_scene("scan", 0.0).into());
    app.active_context()
        .expect("live test scene")
        .note_offscreen_failure(&RenderError::ReadbackTimeout {
            timeout: OFFSCREEN_RENDER_TIMEOUT,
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

    app.workspace.scenes[0].render.offscreen_retry_after = Some(Instant::now());
    assert!(
        app.active_context()
            .expect("live test scene")
            .offscreen_available(),
        "and the wait still ends on its own, so nothing is latched off"
    );
}

#[test]
fn a_frame_deferred_by_the_retry_delay_keeps_its_redraw_pending() {
    let mut app = test_app("offscreen-deferral-keeps-redraw");
    app.workspace.scenes[0].render.offscreen_retry_after =
        Some(Instant::now() + OFFSCREEN_RETRY_DELAY);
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
    let mut app = test_app("offscreen-latch-cause");
    app.workspace.scenes[0].document.scene = Some(named_scene("scan", 0.0).into());
    app.workspace.scenes[0].render.offscreen_failed = true;
    assert!(
        app.workspace.scenes[0]
            .render
            .offscreen_retry_after
            .is_none()
    );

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
    assert!(
        app.workspace.scenes[0]
            .render
            .offscreen_retry_after
            .is_none()
    );
}

#[test]
fn a_deferred_offscreen_request_does_not_extend_the_retry_deadline() {
    let mut app = test_app("offscreen-deferral-cause");
    let armed = Instant::now() + OFFSCREEN_RETRY_DELAY;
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
    let mut app = test_app("graphics-fault-dialog-offers-retry");
    app.workspace.scenes[0].document.scene = Some(named_scene("scan", 0.0).into());
    app.workspace.scenes[0].render.offscreen_failed = true;
    assert!(
        !app.active_context()
            .expect("live test scene")
            .offscreen_available()
    );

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

#[test]
fn rendering_a_cut_slice_without_a_scene_disables_cut_view() {
    let mut app = test_app("cut-render-without-scene");
    let mut scene = app.active_context().expect("live test scene");
    scene.tools.cut_view.enable();
    assert!(scene.tools.cut_view.is_active());

    scene.render_cut_now(&egui::Context::default());

    assert!(
        !scene.tools.cut_view.is_active(),
        "a missing scene leaves nothing to cut, so Cut View must stand down"
    );
}

#[test]
fn a_failed_cut_slice_does_not_drop_the_pending_viewport_redraw() {
    use crate::cut::cut_manipulator::DiscPose;
    use crate::cut::probe_section::SliceProbe;

    let mut app = test_app("cut-render-failure-keeps-redraw");
    app.workspace.scenes[0].document.scene = Some(named_scene("scan", 0.0).into());
    let ctx = egui::Context::default();
    let mut scene = app.active_context().expect("live test scene");
    scene.tools.cut_view.plant_from_probe(
        DiscPose {
            center: glam::Vec3::ZERO,
            plane_normal: glam::Vec3::Z,
            radius_mm: 4.0,
        },
        true,
        SliceProbe {
            entry: glam::Vec3::ZERO,
            exit: glam::Vec3::new(0.0, 0.0, 1.0),
            thickness_mm: 1.0,
        },
    );
    scene.render.offscreen_failed = true;
    scene.render.invalidation.request_redraw();

    let rendered = scene.render_cut_now(&ctx);

    assert!(!rendered, "a latched device must report the slice failure");
    assert!(
        scene.render.invalidation.redraw_pending(),
        "a failed Cut View slice must leave the viewport redraw pending"
    );
}

#[test]
fn an_armed_or_stroking_sculpt_brush_hides_the_selection_overlay() {
    use std::collections::VecDeque;

    use crate::sculpt::tool::{SculptToolKind, StrokeState};

    let mut app = test_app("selection-overlay-sculpt");
    let layer = named_scene("scan", 0.0).meshes()[0].id();
    let scene = app.active_context().expect("live test scene");

    assert!(
        scene.selection_overlay_visible(),
        "an idle sculpt tool leaves the selection overlay visible"
    );
    scene.tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    assert!(
        !scene.selection_overlay_visible(),
        "an armed sculpt brush hides the selection overlay"
    );
    scene.tools.sculpt.armed = None;
    scene.tools.sculpt.stroke = Some(StrokeState {
        layer_id: layer,
        last_pointer: [0.0; 2],
        input_pointer: [0.0; 2],
        last_ray: None,
        hold_seconds: 0.0,
        path_break_pending: false,
        release_pending: false,
        retained_samples: VecDeque::new(),
    });
    assert!(
        !scene.selection_overlay_visible(),
        "an active sculpt stroke hides the selection overlay"
    );
}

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
fn a_second_viewport_frame_does_not_log_at_info() {
    use tracing_subscriber::prelude::*;

    let _dispatch = crate::test_support::lock_tracing_dispatch();
    let mut app = test_app("offscreen-repaint-does-not-log-info");
    let ctx = egui::Context::default();
    app.workspace.scenes[0].document.scene = Some(named_scene("scan", 0.0).into());
    app.workspace.scenes[0]
        .render
        .invalidation
        .scene_geometry_changed();
    if render_frame(&mut app, &ctx).is_none() {
        occluview_core::test_support::report_gpu_test_skip(
            "a_second_viewport_frame_does_not_log_at_info",
            "no GPU adapter",
        );
        return;
    }

    let captured = InfoCapture::default();
    let subscriber = tracing_subscriber::registry().with(captured.clone());
    tracing::subscriber::with_default(subscriber, || {
        app.active_context()
            .expect("live test scene")
            .render_now(&ctx);
    });

    let events = captured.events();
    assert!(
        events.is_empty(),
        "a repaint must not write an info line per frame, captured {events:?}"
    );
}

#[derive(Clone, Default)]
struct InfoCapture(Arc<Mutex<Vec<String>>>);

impl InfoCapture {
    fn events(&self) -> Vec<String> {
        self.0
            .lock()
            .map(|events| events.clone())
            .expect("info capture lock")
    }
}

#[derive(Default)]
struct MessageVisitor(String);

impl tracing::field::Visit for MessageVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "message" {
            self.0 = value.to_owned();
        }
    }
}

impl<S> tracing_subscriber::Layer<S> for InfoCapture
where
    S: tracing::Subscriber,
{
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let level = *event.metadata().level();
        if !matches!(
            level,
            tracing::Level::INFO | tracing::Level::WARN | tracing::Level::ERROR
        ) {
            return;
        }
        let mut visitor = MessageVisitor::default();
        event.record(&mut visitor);
        let message = visitor.0;
        if let Ok(mut events) = self.0.lock() {
            events.push(format!("{level}: {message}"));
        }
    }
}

#[test]
fn retrying_a_graphics_fault_reuploads_the_live_scene_and_overlay() {
    let mut app = test_app("offscreen-retry-reuploads-live");
    let ctx = egui::Context::default();
    let mut scene = app.active_context().expect("live test scene");
    scene.render.invalidation.reset();
    scene.retry_gpu_after_fault(&ctx);
    assert!(
        scene.render.invalidation.live_scene_stale(),
        "a retry must re-upload the live scene that was skipped while the renderer was faulted"
    );
    assert!(
        scene.render.invalidation.offscreen_scene_stale(),
        "a retry must re-upload the offscreen scene that was skipped while the renderer was faulted"
    );
    assert!(
        scene.render.invalidation.live_overlay_stale(),
        "a retry must rebuild the selection overlay dropped while the renderer was faulted"
    );
    assert!(
        scene.render.invalidation.redraw_pending(),
        "the retry must still request a frame"
    );
}

#[test]
fn retrying_a_graphics_fault_clears_the_offscreen_renderer_fault() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let mut app = test_app("offscreen-retry-clears-renderer-fault");
    let Some(offscreen) = pollster::block_on(occluview_render::Offscreen::new()).ok() else {
        occluview_core::test_support::report_gpu_test_skip(
            "retrying_a_graphics_fault_clears_the_offscreen_renderer_fault",
            "no GPU adapter",
        );
        return;
    };
    let device = offscreen.renderer().device();
    let _ = device.create_texture(&eframe::wgpu::TextureDescriptor {
        label: Some("zero width validation fault"),
        size: eframe::wgpu::Extent3d {
            width: 0,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: eframe::wgpu::TextureDimension::D2,
        format: eframe::wgpu::TextureFormat::Rgba8Unorm,
        usage: eframe::wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    assert!(
        offscreen.renderer().is_gpu_faulted(),
        "the invalid texture must reach the uncaptured error handler and latch the renderer"
    );
    app.workspace.scenes[0].render.offscreen = Some(offscreen);
    app.workspace.scenes[0].render.offscreen_failed = true;
    let ctx = egui::Context::default();
    app.active_context()
        .expect("live test scene")
        .retry_gpu_after_fault(&ctx);
    assert!(
        !app.workspace.scenes[0]
            .render
            .offscreen
            .as_ref()
            .expect("offscreen renderer")
            .renderer()
            .is_gpu_faulted(),
        "the retry must clear the offscreen renderer fault latch too, or the next frame re-latches the same Surface error"
    );
}
