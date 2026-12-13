use super::{Offscreen, RenderDeadline};
use crate::error::RenderError;
use std::sync::mpsc;

/// Bytes per row for a copy out of a width-pixel RGBA8 texture, rounded up to
/// wgpu's 256-byte row alignment.
pub(super) fn padded_bytes_per_row(width: u32) -> u32 {
    let unpadded = width * 4;
    unpadded.div_ceil(256) * 256
}

fn readback_timeout(deadline: RenderDeadline) -> RenderError {
    deadline.timeout_error()
}

fn wait_for_map_callback(
    map_rx: &mpsc::Receiver<Result<(), String>>,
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

    mapped.map_err(|error| RenderError::Surface(format!("offscreen readback failed: {error}")))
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

    /// Copy the mapped rows out of a readback buffer, skipping row padding.
    /// `padded_bytes_per_row` must be at least `width * 4` and the buffer must
    /// hold `padded_bytes_per_row * height` bytes; a mismatch panics on the row
    /// slice.
    pub(super) fn read_back_extent(
        &self,
        output_buffer: &wgpu::Buffer,
        row_stride_bytes: u32,
        size_px: [u16; 2],
        deadline: RenderDeadline,
    ) -> Result<Vec<u8>, RenderError> {
        let [width_px, height_px] = size_px;
        let slice = output_buffer.slice(..);
        let (map_tx, map_rx) = mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = map_tx.send(result.map_err(|error| error.to_string()));
        });
        let poll_timeout = deadline.poll_timeout()?;
        let poll_result = self.renderer.device().poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: poll_timeout,
        });
        // Drain the GPU error latch before reading pixels: `poll` does not
        // surface a refused allocation or lost device, so without this check
        // the frame reads as a valid empty image and Explorer caches that
        // thumbnail against the file timestamp, never recomputing it.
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
            // `unmap` cancels an outstanding map operation, so the local
            // readback buffer is not dropped while wgpu still considers it
            // mapped or pending.
            output_buffer.unmap();
            return Err(error);
        }

        let row_bytes = usize::from(width_px) * 4;
        let row_count = usize::from(height_px);
        let pixels_result = (|| {
            let data = match slice.get_mapped_range() {
                Ok(data) => data,
                Err(error) => return Err(RenderError::Surface(error.to_string())),
            };
            let mut out = Vec::with_capacity(row_bytes * row_count);
            for row in 0..row_count {
                let start = row * row_stride_bytes as usize;
                out.extend_from_slice(&data[start..start + row_bytes]);
            }
            Ok(out)
        })();
        output_buffer.unmap();
        let pixels = pixels_result?;

        // Rows are returned top-down in framebuffer order. Consumers paint them
        // without flipping, so reversing here would mirror every thumbnail and
        // preview.
        Ok(pixels)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn pending_map_callback_returns_a_structured_deadline_error() {
        let (_map_tx, map_rx) = mpsc::sync_channel(1);

        assert!(matches!(
            wait_for_map_callback(&map_rx, RenderDeadline::at(Instant::now())),
            Err(RenderError::ReadbackTimeout { timeout }) if timeout == Duration::ZERO
        ));
    }

    #[test]
    fn caller_owned_deadline_expires_without_a_global_readback_budget() {
        let expired_at = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .expect("one second before now is representable");
        let deadline = RenderDeadline::at(expired_at);

        assert!(matches!(
            deadline.remaining(),
            Err(RenderError::ReadbackTimeout {
                timeout: Duration::ZERO
            })
        ));
    }

    #[test]
    fn map_callback_accepts_the_callers_absolute_deadline() {
        let (_map_tx, map_rx) = mpsc::sync_channel(1);

        assert!(matches!(
            wait_for_map_callback(&map_rx, RenderDeadline::at(Instant::now())),
            Err(RenderError::ReadbackTimeout {
                timeout: Duration::ZERO
            })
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
    fn failed_map_callback_reports_the_driver_error() {
        let (map_tx, map_rx) = mpsc::sync_channel(1);
        assert!(
            map_tx.send(Err("device lost".to_owned())).is_ok(),
            "test sender stays connected"
        );

        assert!(matches!(
            wait_for_map_callback(&map_rx, RenderDeadline::after(Duration::from_secs(1))),
            Err(RenderError::Surface(error)) if error == "offscreen readback failed: device lost"
        ));
    }

    #[test]
    fn disconnected_map_callback_reports_a_surface_error() {
        let (map_tx, map_rx) = mpsc::sync_channel::<Result<(), String>>(1);
        drop(map_tx);

        assert!(matches!(
            wait_for_map_callback(&map_rx, RenderDeadline::after(Duration::from_secs(1))),
            Err(RenderError::Surface(error)) if error == "offscreen readback callback dropped"
        ));
    }
}
