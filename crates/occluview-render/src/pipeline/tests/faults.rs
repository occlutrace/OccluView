#[test]
fn gpu_error_latch_records_and_drains_once() {
    // The device error handler records into this latch; the app drains it each frame.
    let latch: super::GpuErrorLatch = std::sync::Arc::new(std::sync::Mutex::new(None));
    assert!(
        super::drain_gpu_error(&latch).is_none(),
        "fresh latch is empty"
    );

    super::record_gpu_error(&latch, "validation error: bad draw".to_string());
    assert_eq!(
        super::drain_gpu_error(&latch).as_deref(),
        Some("validation error: bad draw"),
        "a recorded error is surfaced once"
    );
    assert!(
        super::drain_gpu_error(&latch).is_none(),
        "draining clears the latch so the same fault is not reported forever"
    );
}

#[test]
fn gpu_fault_stays_fail_closed_after_its_message_is_drained() {
    let latch: super::GpuErrorLatch = std::sync::Arc::new(std::sync::Mutex::new(None));
    let faulted = std::sync::atomic::AtomicBool::new(false);

    super::record_gpu_fault(&latch, &faulted, "device lost".to_string());
    assert!(
        faulted.load(std::sync::atomic::Ordering::Acquire),
        "draining the message must not make a failed device look healthy"
    );
    assert_eq!(
        super::drain_gpu_error(&latch).as_deref(),
        Some("device lost")
    );
    assert!(
        faulted.load(std::sync::atomic::Ordering::Acquire),
        "the paint callback needs a persistent stop signal after UI polling"
    );
}
/// The fault flag is a stop signal, not proof the device is gone; the retry
/// path clears it and a later fault sets it again.
#[test]
fn an_acknowledged_fault_can_be_cleared_and_re_raised() {
    let latch: super::GpuErrorLatch = std::sync::Arc::new(std::sync::Mutex::new(None));
    let faulted = std::sync::atomic::AtomicBool::new(false);

    super::record_gpu_fault(&latch, &faulted, "device reset".to_string());
    assert!(super::drain_gpu_error(&latch).is_some());
    assert!(faulted.load(std::sync::atomic::Ordering::Acquire));

    // What the retry button does.
    faulted.store(false, std::sync::atomic::Ordering::Release);
    assert!(
        !faulted.load(std::sync::atomic::Ordering::Acquire),
        "acknowledging must let the next frame try to draw again"
    );

    // A renderer whose device is genuinely gone raises it again immediately.
    super::record_gpu_fault(&latch, &faulted, "device lost again".to_string());
    assert!(
        faulted.load(std::sync::atomic::Ordering::Acquire),
        "a later fault must re-arm the stop signal"
    );
    assert_eq!(
        super::drain_gpu_error(&latch).as_deref(),
        Some("device lost again"),
        "the retried fault reaches the operator as a new message"
    );
}

#[test]
// Poisoning needs a panic while a guard is held; the drain must still return `None`.
#[allow(clippy::expect_used, clippy::panic)]
fn gpu_error_latch_poison_is_ignored_not_fatal() {
    // A worker that panics mid-record poisons the mutex. Draining a poisoned
    // latch must return None, never panic. The UI poll must not crash.
    let latch: super::GpuErrorLatch = std::sync::Arc::new(std::sync::Mutex::new(None));
    let poisoned = std::sync::Arc::clone(&latch);
    let _ = std::thread::spawn(move || {
        let _guard = poisoned.lock().expect("lock");
        panic!("poison the latch");
    })
    .join();
    assert!(
        super::drain_gpu_error(&latch).is_none(),
        "poisoned latch drains to None instead of panicking"
    );
}

/// A recorded GPU fault must fail the readback. The handler records rather
/// than panics because a panic inside the shell surrogate is a crash; without
/// the check a refused allocation (a scan of three million triangles against a
/// 256 MiB buffer limit, say) returns a blank frame that passes as a valid
/// thumbnail, and Explorer caches it against the file's timestamp.
#[test]
#[allow(clippy::expect_used)]
fn a_recorded_gpu_fault_fails_the_readback_instead_of_returning_a_blank_frame() {
    use crate::{GpuCamera, Offscreen, RenderDeadline, ThumbnailSpec};
    use glam::Vec3;
    use occluview_core::{MeshBuilder, Vertex};
    use std::time::Duration;

    // This GPU suite needs an adapter; the software fallback counts.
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
        RenderDeadline::after(Duration::from_secs(2)),
    ));
    assert!(clean.is_ok(), "a triangle renders: {clean:?}");

    super::record_gpu_fault(
        &offscreen.renderer().gpu_error,
        &offscreen.renderer().gpu_faulted,
        "buffer allocation refused".to_string(),
    );
    // Map the pixels away before asserting: a failure here must print the
    // reason, not thirty-two rows of RGBA.
    let faulted = pollster::block_on(offscreen.render_with_deadline(
        &mesh,
        &camera,
        spec,
        RenderDeadline::after(Duration::from_secs(2)),
    ))
    .map(|pixels| format!("{} pixels", pixels.len()));
    let error = faulted.expect_err("a recorded fault must not return pixels");
    assert!(
        format!("{error}").contains("buffer allocation refused"),
        "the fault the driver reported must be the one the caller sees: {error}"
    );
}
