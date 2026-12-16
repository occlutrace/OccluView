//! Offscreen readback encoding, row unpacking, mapping waits, and timeouts.

use std::sync::mpsc;

use thiserror::Error;

use crate::error::RenderError;

use super::{Offscreen, RenderDeadline};

pub(super) fn padded_bytes_per_row(width: u32) -> u32 {
    let unpadded = u64::from(width) * 4;
    let padded = unpadded.div_ceil(256) * 256;
    u32::try_from(padded).unwrap_or(0xFFFF_FF00)
}

/// Copy the first `width * 4` bytes of each row, skipping padding; `None` if `data` is short.
fn copy_rows(data: &[u8], row_stride_bytes: u32, size_px: [u16; 2]) -> Option<Vec<u8>> {
    let [width_px, height_px] = size_px;
    let row_bytes = usize::from(width_px) * 4;
    let stride = row_stride_bytes as usize;
    if data.len() < stride.checked_mul(usize::from(height_px))? {
        return None;
    }
    let mut out = Vec::with_capacity(row_bytes * usize::from(height_px));
    for row in 0..usize::from(height_px) {
        let start = row * stride;
        out.extend_from_slice(data.get(start..start.checked_add(row_bytes)?)?);
    }
    Some(out)
}

pub(super) fn encode_color_readback(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    color_texture: &wgpu::Texture,
    extent: wgpu::Extent3d,
    label: &str,
) -> (wgpu::Buffer, u32) {
    let padded = padded_bytes_per_row(extent.width);
    let output_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: u64::from(padded) * u64::from(extent.height),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: color_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &output_buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(extent.height),
            },
        },
        extent,
    );
    (output_buffer, padded)
}

fn readback_timeout(deadline: RenderDeadline) -> RenderError {
    deadline.timeout_error()
}

/// Why the GPU rejected mapping the offscreen readback buffer.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub(super) enum ReadbackMapError {
    /// The map callback reported a driver mapping error.
    #[error("offscreen readback failed: {detail}")]
    MapFailed {
        /// Driver error text.
        detail: String,
    },
}

fn wait_for_map_callback(
    map_rx: &mpsc::Receiver<Result<(), ReadbackMapError>>,
    deadline: RenderDeadline,
) -> Result<(), RenderError> {
    let mapped = match map_rx.try_recv() {
        Ok(mapped) => mapped,
        Err(mpsc::TryRecvError::Empty) => match deadline.poll_timeout()? {
            Some(timeout) => map_rx.recv_timeout(timeout).map_err(|error| match error {
                mpsc::RecvTimeoutError::Timeout => readback_timeout(deadline),
                mpsc::RecvTimeoutError::Disconnected => {
                    RenderError::Surface("offscreen readback callback dropped".to_owned())
                }
            })?,
            None => map_rx.recv().map_err(|_| {
                RenderError::Surface("offscreen readback callback dropped".to_owned())
            })?,
        },
        Err(mpsc::TryRecvError::Disconnected) => {
            return Err(RenderError::Surface(
                "offscreen readback callback dropped".to_owned(),
            ));
        }
    };

    mapped.map_err(|error| RenderError::Surface(error.to_string()))
}

impl Offscreen {
    pub(super) fn read_back(
        &self,
        output_buffer: &wgpu::Buffer,
        row_stride_bytes: u32,
        size_px: u16,
        deadline: RenderDeadline,
    ) -> Result<Vec<u8>, RenderError> {
        self.read_back_extent(
            output_buffer,
            row_stride_bytes,
            [size_px, size_px],
            deadline,
        )
    }

    /// Copy mapped rows in framebuffer order, skipping padding;
    /// [`RenderError::Surface`] if the range is short.
    pub(super) fn read_back_extent(
        &self,
        output_buffer: &wgpu::Buffer,
        row_stride_bytes: u32,
        size_px: [u16; 2],
        deadline: RenderDeadline,
    ) -> Result<Vec<u8>, RenderError> {
        let slice = output_buffer.slice(..);
        let poll_timeout = deadline.poll_timeout()?;
        let (map_tx, map_rx) = mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            // Receiver is gone after an early return, the send is best-effort.
            drop(
                map_tx.send(result.map_err(|error| ReadbackMapError::MapFailed {
                    detail: error.to_string(),
                })),
            );
        });
        let poll_result = self.renderer.device().poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: poll_timeout,
        });
        // `poll` hides allocation and device faults; a blank frame would be cached
        // as a valid thumbnail.
        if let Some(error) = self.renderer.take_gpu_error() {
            output_buffer.unmap();
            return Err(RenderError::Surface(error));
        }
        if self.renderer.is_gpu_faulted() {
            output_buffer.unmap();
            return Err(RenderError::Surface(
                "offscreen GPU renderer became unavailable during readback".to_owned(),
            ));
        }
        let mapped = match poll_result {
            Ok(_) => wait_for_map_callback(&map_rx, deadline),
            Err(wgpu::PollError::Timeout) => Err(readback_timeout(deadline)),
            Err(error) => Err(RenderError::Surface(format!(
                "offscreen readback poll failed: {error}"
            ))),
        };
        if let Err(error) = mapped {
            output_buffer.unmap();
            return Err(error);
        }

        let pixels_result = (|| {
            let data = match slice.get_mapped_range() {
                Ok(data) => data,
                Err(error) => return Err(RenderError::Surface(error.to_string())),
            };
            copy_rows(&data, row_stride_bytes, size_px).ok_or_else(|| {
                RenderError::Surface(
                    "offscreen readback buffer is shorter than its strided rows".to_owned(),
                )
            })
        })();
        output_buffer.unmap();
        let pixels = pixels_result?;
        Ok(pixels)
    }
}

#[cfg(test)]
mod tests {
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
            offscreen
                .read_back_extent(&buffer, 256, [1, 1], RenderDeadline::after(Duration::ZERO),),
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
}
