//! Offscreen recovery tests: logging capture and graphics-fault retry state.

use std::sync::{Arc, Mutex};

use crate::app::test_support::{named_scene, test_app};

use super::offscreen::{frame_or_gpu_skip, render_frame};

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
    let frame = render_frame(&mut app, &ctx);
    if frame_or_gpu_skip(
        "a_second_viewport_frame_does_not_log_at_info",
        app.workspace.scenes[0].render.offscreen.is_some(),
        frame,
    )
    .is_none()
    {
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
    let offscreen = match pollster::block_on(occluview_render::Offscreen::new_prefer_hardware()) {
        Ok(offscreen) => offscreen,
        Err(occluview_render::RenderError::NoAdapter) => {
            occluview_core::test_support::report_gpu_test_skip(
                "retrying_a_graphics_fault_clears_the_offscreen_renderer_fault",
                "no GPU adapter",
            );
            return;
        }
        Err(error) => panic!("offscreen renderer initialization failed: {error:?}"),
    };
    let device = offscreen.renderer().device();
    drop(device.create_texture(&eframe::wgpu::TextureDescriptor {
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
    }));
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

#[test]
fn an_initialized_offscreen_path_without_a_frame_does_not_skip() {
    assert!(
        frame_or_gpu_skip("offscreen-uninitialized", false, None).is_none(),
        "an uninitialized offscreen path gives no frame, which the caller treats as a skip"
    );

    let panicked =
        std::panic::catch_unwind(|| frame_or_gpu_skip("offscreen-initialized", true, None));
    let message = panicked
        .err()
        .map(|payload| match payload.downcast_ref::<String>() {
            Some(message) => message.clone(),
            None => payload
                .downcast_ref::<&str>()
                .map(|message| (*message).to_owned())
                .unwrap_or_default(),
        });
    assert_eq!(
        message.as_deref(),
        Some("an initialized offscreen path must produce a frame"),
        "an initialized offscreen path that produced no frame must fail, not report a GPU skip"
    );
    assert_eq!(
        frame_or_gpu_skip(
            "offscreen-initialized-with-frame",
            true,
            Some(vec![1, 2, 3])
        ),
        Some(vec![1, 2, 3]),
        "an initialized offscreen path that produced a frame returns it"
    );
}
