#![allow(clippy::expect_used, clippy::float_cmp, clippy::panic)]

#[test]
fn a_deviation_overlay_forces_unlit_vertex_colors() {
    use glam::Vec3;
    use occluview_core::scene::SceneMesh;
    use occluview_core::{Mesh, OverlayKind, Vertex};

    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh");

    let mut entry = SceneMesh::new(mesh);
    entry.show_vertex_colors = false;
    entry.show_texture = true;

    let plain = super::uniform::scene_mesh_uniform(&entry);
    assert_eq!(plain.measured_map, 0);
    assert_eq!(plain.overlay_paint, 0);
    assert_eq!(plain.show_vertex_colors, 0);

    let colors = std::sync::Arc::new(vec![[0u8, 0, 0, 255]; 3]);
    let measured = entry
        .clone()
        .with_overlay(OverlayKind::Measured, Some(std::sync::Arc::clone(&colors)));
    let mapped = super::uniform::scene_mesh_uniform(&measured);
    assert_eq!(mapped.measured_map, 1, "a deviation map must draw unlit");
    assert_eq!(mapped.overlay_paint, 0);
    assert_eq!(mapped.show_vertex_colors, 1);
    assert_eq!(mapped.show_texture, 0);

    let mut textured = entry.clone();
    textured.show_vertex_colors = true;
    let textured = textured.with_overlay(
        OverlayKind::Measured,
        Some(std::sync::Arc::clone(&colors)),
    );
    let textured_mapped = super::uniform::scene_mesh_uniform(&textured);
    assert_eq!(
        textured_mapped.show_texture, 0,
        "a measured map must replace a visible scan texture"
    );

    let paint = entry.with_overlay(OverlayKind::Paint, Some(colors));
    let painted = super::uniform::scene_mesh_uniform(&paint);
    assert_eq!(painted.measured_map, 0, "paint must stay lit");
    assert_eq!(painted.overlay_paint, 1);
    assert_eq!(
        painted.show_vertex_colors, 0,
        "paint respects the scan-colour control"
    );
    assert_eq!(
        painted.show_texture, 0,
        "paint must not reactivate a hidden scan texture"
    );
    assert_eq!(
        painted.tint, plain.tint,
        "paint must not drop the scan's tint"
    );
}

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

#[test]
fn inactive_scene_keeps_its_ruler_visible_without_consuming_escape() {
    use crate::app::app_test_support::{named_scene, test_app};
    use crate::app::workspace::commands::SplitSide;
    use crate::measure::measure_tool::MeasureMode;
    use eframe::egui;
    let mut app = test_app("inactive-ruler-annotation");
    let key = app.workspace.scenes[0].key;
    app.scene_context(key)
        .expect("first scene")
        .set_scene(named_scene("scan", 0.0), true);
    let ruler = &mut app.workspace.scenes[0].tools.measure;
    ruler.arm(MeasureMode::Ruler);
    ruler.place_ruler_point(glam::Vec3::ZERO);
    ruler.place_ruler_point(glam::Vec3::X);
    app.active_context()
        .expect("active scene")
        .queue_new_scene(SplitSide::Right);
    let ctx = egui::Context::default();
    app.apply_workspace_commands(&ctx);
    let texture = ctx.load_texture(
        "inactive-scene-frame",
        egui::ColorImage::filled([2, 2], egui::Color32::BLACK),
        egui::TextureOptions::LINEAR,
    );
    app.workspace.scenes[0].render.rendered = Some(crate::app::state_render::RenderedFrame {
        texture,
        pixels: vec![0; 16],
        size_px: [2, 2],
    });
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 600.0));
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ui| {
            let mut scene = app.scene_context(key).expect("inactive scene");
            assert!(!scene.is_active);
            scene.show_pane(ui, bounds, bounds, &ctx);
            assert!(ctx.input(|input| input.key_pressed(egui::Key::Escape)));
        },
    );
    let expected = crate::measure::measure_tool::format_length(
        1.0,
        app.persistence.settings.unit_display,
        crate::i18n::catalog::NumberFormat::for_tag("en"),
    );
    assert!(
        output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::epaint::Shape::Text(text) if text.galley.text().contains(&expected))),
        "an inactive pane must still paint its ruler reading"
    );
    assert_eq!(app.workspace.scenes[0].tools.measure.ruler_count(), 1);
    output.drop_without_applying_deltas();
}
