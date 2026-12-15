//! Bounded copies of shell-provided streams into memory. [`StreamRead::OverCap`] reports an
//! over-cap declared length or read, and an in-flight read may finish after the deadline.

use std::time::Instant;

/// Result of a bounded stream copy.
#[derive(Debug, PartialEq, Eq)]
pub enum StreamRead {
    /// The stream ended at or below `max_bytes`; holds every byte read.
    Complete(Vec<u8>),
    /// The declared length or the read crossed the cap.
    OverCap {
        /// Over-cap declared length clamped to `usize::MAX`, otherwise `max_bytes + 1`.
        byte_len: usize,
    },
    /// Reader error, read count above the buffer, zero `chunk_bytes`, or unavailable memory.
    ReadFailed,
    /// The deadline was reached before a chunk could start.
    TimedOut,
}

/// Size policy and allocation limits for one stream copy.
#[derive(Clone, Copy, Debug)]
pub struct StreamReadBounds {
    /// Length reported by the source; sizes the initial allocation; over-cap values are rejected.
    pub declared_len: Option<u64>,
    /// Largest payload returned in `Complete`; one further byte is requested to detect a crossing.
    pub max_bytes: usize,
    /// Floor for the initial allocation, capped at `max_bytes`.
    pub min_buffer_bytes: usize,
    /// Upper bound on bytes requested per read; zero returns `ReadFailed` before any read.
    pub chunk_bytes: usize,
}

/// Read to EOF or one byte past `max_bytes`; an over-cap `declared_len` is rejected unread.
pub fn read_capped_stream(
    bounds: StreamReadBounds,
    read_chunk: impl FnMut(&mut [u8]) -> Result<usize, ()>,
) -> StreamRead {
    read_capped_stream_inner(bounds, None, read_chunk)
}

/// Read in bounded chunks until `deadline`; an in-flight read may finish after it.
pub fn read_capped_stream_until(
    bounds: StreamReadBounds,
    deadline: Instant,
    read_chunk: impl FnMut(&mut [u8]) -> Result<usize, ()>,
) -> StreamRead {
    read_capped_stream_inner(bounds, Some(deadline), read_chunk)
}

fn read_capped_stream_inner(
    bounds: StreamReadBounds,
    deadline: Option<Instant>,
    mut read_chunk: impl FnMut(&mut [u8]) -> Result<usize, ()>,
) -> StreamRead {
    if bounds.chunk_bytes == 0 {
        return StreamRead::ReadFailed;
    }
    let declared_cap = match bounds.declared_len {
        Some(len) => {
            let len = usize::try_from(len).unwrap_or(usize::MAX);
            if len > bounds.max_bytes {
                return StreamRead::OverCap { byte_len: len };
            }
            len
        }
        None => 0,
    };

    let min_capacity = bounds.min_buffer_bytes.min(bounds.max_bytes);
    let initial_capacity = if declared_cap == 0 {
        min_capacity
    } else {
        declared_cap.clamp(min_capacity, bounds.max_bytes)
    };
    let mut buf = Vec::new();
    if buf.try_reserve_exact(initial_capacity).is_err() {
        return StreamRead::ReadFailed;
    }
    while buf.len() <= bounds.max_bytes {
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return StreamRead::TimedOut;
        }
        // The extra byte reports a crossing read as OverCap instead of truncating it.
        let want = (bounds.max_bytes - buf.len())
            .saturating_add(1)
            .min(bounds.chunk_bytes);
        let write_offset = buf.len();
        let Some(write_end) = write_offset.checked_add(want) else {
            return StreamRead::ReadFailed;
        };
        if buf.try_reserve(want).is_err() {
            return StreamRead::ReadFailed;
        }
        buf.resize(write_end, 0);
        let Ok(read) = read_chunk(&mut buf[write_offset..write_offset + want]) else {
            return StreamRead::ReadFailed;
        };
        if read > want {
            return StreamRead::ReadFailed;
        }
        if read == 0 {
            buf.truncate(write_offset);
            break;
        }
        buf.truncate(write_offset + read);
        if buf.len() > bounds.max_bytes {
            return StreamRead::OverCap {
                byte_len: buf.len(),
            };
        }
    }
    StreamRead::Complete(buf)
}
