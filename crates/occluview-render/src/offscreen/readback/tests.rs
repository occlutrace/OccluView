use std::time::{Duration, Instant};

use super::*;

#[test]
fn pending_map_callback_returns_a_structured_deadline_error() {
    let (_map_tx, map_rx) = mpsc::sync_channel(1);

    assert!(matches!(
        wait_for_map_callback(&map_rx, RenderDeadline::at(Instant::now())),
        Err(RenderError::ReadbackTimeout { timeout }) if timeout == Duration::ZERO
    ));
}

#[test]
fn completed_map_callback_allows_readback() {
    let (map_tx, map_rx) = mpsc::sync_channel(1);
    assert!(map_tx.send(Ok(())).is_ok(), "test sender stays connected");

    assert!(
        wait_for_map_callback(&map_rx, RenderDeadline::after(Duration::from_secs(1))).is_ok(),
        "a completed map must preserve the normal readback path"
    );
}

#[test]
fn row_stride_rounds_up_to_a_256_byte_multiple() {
    assert_eq!(padded_bytes_per_row(1), 256);
    assert_eq!(padded_bytes_per_row(64), 256);
    assert_eq!(padded_bytes_per_row(65), 512);
    assert_eq!(padded_bytes_per_row(129), 768);
}

#[test]
fn row_stride_stays_aligned_for_an_unrepresentable_width() {
    let padded = padded_bytes_per_row(u32::MAX);
    assert_eq!(padded % 256, 0);
    assert!(padded > 0);
}

#[test]
fn row_copy_rejects_a_buffer_shorter_than_the_strided_rows() {
    assert!(copy_rows(&[0u8; 8], 256, [2, 1]).is_none());
    assert_eq!(copy_rows(&[1u8; 256], 256, [2, 1]), Some(vec![1u8; 8]));
}

#[test]
fn row_copy_removes_padding_between_rows() {
    let data = [1, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8, 0, 0, 0, 0];

    assert_eq!(
        copy_rows(&data, 8, [1, 2]),
        Some(vec![1, 2, 3, 4, 5, 6, 7, 8])
    );
}

#[test]
fn failed_map_callback_reports_the_driver_error() {
    let (map_tx, map_rx) = mpsc::sync_channel(1);
    let map_error = ReadbackMapError::MapFailed {
        detail: "device lost".to_owned(),
    };
    assert_eq!(
        map_error.to_string(),
        "offscreen readback failed: device lost"
    );
    assert!(
        map_tx.send(Err(map_error)).is_ok(),
        "test sender stays connected"
    );

    assert!(matches!(
        wait_for_map_callback(&map_rx, RenderDeadline::after(Duration::from_secs(1))),
        Err(RenderError::Surface(error)) if error == "offscreen readback failed: device lost"
    ));
}

#[test]
fn disconnected_map_callback_reports_a_surface_error() {
    let (map_tx, map_rx) = mpsc::sync_channel::<Result<(), ReadbackMapError>>(1);
    drop(map_tx);

    assert!(matches!(
        wait_for_map_callback(&map_rx, RenderDeadline::after(Duration::from_secs(1))),
        Err(RenderError::Surface(error)) if error == "offscreen readback callback dropped"
    ));
}

#[test]
#[allow(
    clippy::expect_used,
    reason = "readback tests unpack fixture buffers with explicit expectations"
)]
fn expired_deadline_readback_does_not_leave_a_pending_map() {
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let device = offscreen.renderer().device();
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("occluview expired deadline readback"),
        size: 256,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    assert!(matches!(
        offscreen.read_back_extent(&buffer, 256, [1, 1], RenderDeadline::after(Duration::ZERO),),
        Err(RenderError::ReadbackTimeout { .. })
    ));

    let slice = buffer.slice(..);
    let (map_tx, map_rx) = mpsc::sync_channel(1);
    slice.map_async(wgpu::MapMode::Read, move |result| {
        drop(map_tx.send(result));
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll for fresh readback map");
    map_rx
        .recv()
        .expect("map callback arrives")
        .expect("no pending map remains after an expired readback");
    buffer.unmap();
}
