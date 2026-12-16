//! GPU error-latch and fault-isolation tests for headless renders.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::Duration;

use glam::Vec3;
use occluview_core::{MeshBuilder, Vertex};

use crate::pipeline::{GpuErrorLatch, drain_gpu_error, record_gpu_error, record_gpu_fault};
use crate::{GpuCamera, Offscreen, RenderDeadline, ThumbnailSpec};

#[test]
fn gpu_error_latch_records_and_drains_once() {
    let latch: GpuErrorLatch = Arc::new(Mutex::new(None));
    assert!(drain_gpu_error(&latch).is_none(), "fresh latch is empty");

    record_gpu_error(&latch, "validation error: bad draw".to_string());
    assert_eq!(
        drain_gpu_error(&latch).as_deref(),
        Some("validation error: bad draw"),
        "a recorded error is surfaced once"
    );
    assert!(
        drain_gpu_error(&latch).is_none(),
        "draining clears the latch so the same fault is not reported forever"
    );
}

#[test]
fn gpu_fault_stays_fail_closed_after_its_message_is_drained() {
    let latch: GpuErrorLatch = Arc::new(Mutex::new(None));
    let faulted = AtomicBool::new(false);

    record_gpu_fault(&latch, &faulted, "device lost".to_string());
    assert!(
        faulted.load(Ordering::Acquire),
        "draining the message must not make a failed device look healthy"
    );
    assert_eq!(drain_gpu_error(&latch).as_deref(), Some("device lost"));
    assert!(
        faulted.load(Ordering::Acquire),
        "the paint callback needs a persistent stop signal after UI polling"
    );
}

#[test]
#[allow(
    clippy::expect_used,
    reason = "GPU fault tests assert renderer setup and readback with explicit expectations"
)]
fn an_acknowledged_fault_can_be_cleared_and_re_raised() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let renderer = pollster::block_on(crate::Renderer::new_headless(
        wgpu::TextureFormat::Rgba8Unorm,
    ))
    .expect("a headless renderer");

    record_gpu_fault(
        &renderer.gpu_error,
        &renderer.gpu_faulted,
        "device reset".to_string(),
    );
    assert!(renderer.is_gpu_faulted());

    renderer.clear_gpu_fault();
    assert!(
        !renderer.is_gpu_faulted(),
        "acknowledging must let the next frame try to draw again"
    );
    assert!(
        renderer.is_gpu_error_pending(),
        "the unread message must survive the acknowledgement"
    );

    record_gpu_fault(
        &renderer.gpu_error,
        &renderer.gpu_faulted,
        "device lost again".to_string(),
    );
    assert!(
        renderer.is_gpu_faulted(),
        "a later fault must re-arm the stop signal"
    );
    assert_eq!(
        renderer.take_gpu_error().as_deref(),
        Some("device lost again"),
        "the retried fault reaches the operator as a new message"
    );
}

#[test]
// Poisoning needs a panic while a guard is held; the drain must return `None`.
#[allow(
    clippy::expect_used,
    clippy::panic,
    reason = "the poisoned-latch test asserts mutex recovery with expect and panic"
)]
fn gpu_error_latch_poison_is_ignored_not_fatal() {
    let latch: GpuErrorLatch = Arc::new(Mutex::new(None));
    let poisoned = Arc::clone(&latch);
    drop(
        thread::spawn(move || {
            let _guard = poisoned.lock().expect("lock");
            panic!("poison the latch");
        })
        .join(),
    );
    assert!(
        drain_gpu_error(&latch).is_none(),
        "poisoned latch drains to None instead of panicking"
    );
}

/// A recorded GPU fault must fail the readback, not return a blank thumbnail.
#[test]
#[allow(
    clippy::expect_used,
    reason = "GPU fault tests assert renderer setup and readback with explicit expectations"
)]
fn a_recorded_gpu_fault_fails_the_readback_instead_of_returning_a_blank_frame() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let offscreen = pollster::block_on(Offscreen::new()).expect("an offscreen adapter");

    let mut builder = MeshBuilder::new();
    let a = builder.push_vertex(Vertex::at(Vec3::new(-0.5, -0.5, 0.0)).with_normal(Vec3::Z));
    let b = builder.push_vertex(Vertex::at(Vec3::new(0.5, -0.5, 0.0)).with_normal(Vec3::Z));
    let c = builder.push_vertex(Vertex::at(Vec3::new(0.0, 0.5, 0.0)).with_normal(Vec3::Z));
    builder.push_triangle(a, b, c);
    let mesh = builder.build().expect("a triangle is a mesh");
    let camera = GpuCamera::new(
        glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 3.0), Vec3::ZERO, Vec3::Y),
        glam::camera::rh::proj::directx::orthographic(-1.0, 1.0, -1.0, 1.0, 0.1, 10.0),
        Vec3::new(0.0, 0.0, 1.0),
        Vec3::new(0.0, 0.0, 3.0),
    );
    let spec = ThumbnailSpec {
        size_px: 32,
        ..ThumbnailSpec::default()
    };

    let clean = pollster::block_on(offscreen.render_with_deadline(
        &mesh,
        &camera,
        spec,
        RenderDeadline::after(Duration::from_secs(10)),
    ))
    .map(|pixels| pixels.len());
    assert!(clean.is_ok(), "a triangle renders: {clean:?}");

    record_gpu_fault(
        &offscreen.renderer().gpu_error,
        &offscreen.renderer().gpu_faulted,
        "buffer allocation refused".to_string(),
    );
    // Map the pixels away so a failure prints the reason, not rows of RGBA.
    let faulted = pollster::block_on(offscreen.render_with_deadline(
        &mesh,
        &camera,
        spec,
        RenderDeadline::after(Duration::from_secs(10)),
    ))
    .map(|pixels| format!("{} pixels", pixels.len()));
    let error = faulted.expect_err("a recorded fault must not return pixels");
    assert!(
        format!("{error}").contains("buffer allocation refused"),
        "the fault the driver reported must be the one the caller sees: {error}"
    );
}

/// Pipeline validation errors must fail construction, not return a faulted renderer.
#[test]
#[allow(
    clippy::expect_used,
    reason = "GPU fault tests assert renderer setup failure with explicit expectations"
)]
fn an_invalid_color_target_fails_renderer_creation() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let owner = pollster::block_on(crate::Renderer::new_headless(
        wgpu::TextureFormat::Rgba8Unorm,
    ))
    .expect("a headless renderer");
    let result = crate::Renderer::with_shared_device(
        Arc::new(owner.device().clone()),
        Arc::new(owner.queue().clone()),
        wgpu::TextureFormat::Depth32Float,
    );

    let error = result
        .err()
        .expect("a depth format cannot be a color target");
    assert!(
        matches!(error, crate::RenderError::Surface(_)),
        "pipeline validation must surface as Surface: {error}"
    );
}
