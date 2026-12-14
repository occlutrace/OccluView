//! Bounded copies of shell-provided streams into memory.
//!
//! Reading stops at `max_bytes`, or one byte past it when the stream continues; a
//! crossing is reported as [`StreamRead::OverCap`]. A source that declares a length
//! above `max_bytes` is reported as `OverCap` without reading, with the declared
//! length. [`read_capped_stream_until`] checks its deadline before each chunk, so a
//! read in progress may finish after it.

use std::time::Instant;

/// Result of a bounded stream copy.
#[derive(Debug, PartialEq, Eq)]
pub enum StreamRead {
    /// The stream ended at or below `max_bytes`; holds every byte read.
    Complete(Vec<u8>),
    /// The declared length or the read crossed the cap.
    OverCap {
        /// Declared length when it exceeds the cap, otherwise `max_bytes + 1`.
        byte_len: usize,
    },
    /// The reader errored, reported more bytes than requested, or `chunk_bytes` was zero.
    ReadFailed,
    /// The deadline was reached before a chunk could start.
    TimedOut,
}

/// Size policy and allocation limits for one stream copy.
#[derive(Clone, Copy, Debug)]
pub struct StreamReadBounds {
    /// Length reported by the source; sizes the initial allocation and rejects a
    /// declaration above `max_bytes` before the first read.
    pub declared_len: Option<u64>,
    /// Largest payload returned in `Complete`; one further byte is requested at
    /// the cap to detect a crossing.
    pub max_bytes: usize,
    /// Floor for the initial allocation, capped at `max_bytes`.
    pub min_buffer_bytes: usize,
    /// Upper bound on bytes requested per read; zero returns `ReadFailed` before
    /// any read and before `declared_len` is checked.
    pub chunk_bytes: usize,
}

/// Read at most `max_bytes` in `chunk_bytes` increments. `declared_len` is a hint:
/// an over-cap declaration is rejected before any read, and `None` reads to EOF.
pub fn read_capped_stream(
    bounds: StreamReadBounds,
    read_chunk: impl FnMut(&mut [u8]) -> Result<usize, ()>,
) -> StreamRead {
    read_capped_stream_inner(bounds, None, read_chunk)
}

/// Read in bounded chunks until `deadline`; the deadline is checked before
/// each chunk, so an in-flight read may finish after it.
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
    let mut buf = Vec::with_capacity(initial_capacity);
    while buf.len() <= bounds.max_bytes {
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return StreamRead::TimedOut;
        }
        // The extra byte reports a crossing read as OverCap instead of truncating it.
        let want = (bounds.max_bytes - buf.len())
            .saturating_add(1)
            .min(bounds.chunk_bytes);
        let write_offset = buf.len();
        buf.resize(write_offset + want, 0);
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

#[cfg(test)]
mod tests {
    use super::{read_capped_stream, read_capped_stream_until, StreamRead, StreamReadBounds};
    use std::time::{Duration, Instant};

    const BOUNDS: StreamReadBounds = StreamReadBounds {
        declared_len: Some(8),
        max_bytes: 1024,
        min_buffer_bytes: 4,
        chunk_bytes: 8,
    };

    #[test]
    fn an_impossible_read_count_cannot_become_a_complete_payload() {
        for invalid_count in [BOUNDS.chunk_bytes + 1, usize::MAX] {
            let mut first = true;
            let result = read_capped_stream(BOUNDS, |_| {
                if first {
                    first = false;
                    Ok(invalid_count)
                } else {
                    Ok(0)
                }
            });
            assert_eq!(result, StreamRead::ReadFailed);
        }
    }

    #[test]
    fn a_zero_chunk_limit_cannot_report_an_unread_stream_as_complete() {
        let mut called = false;
        let result = read_capped_stream(
            StreamReadBounds {
                chunk_bytes: 0,
                ..BOUNDS
            },
            |_| {
                called = true;
                Ok(0)
            },
        );
        assert_eq!(result, StreamRead::ReadFailed);
        assert!(!called, "a zero-size read cannot establish EOF");
    }

    #[test]
    fn stream_bounds_are_safe_at_zero_and_maximum_caps() {
        for max_bytes in [0, 2, usize::MAX] {
            let result = read_capped_stream(
                StreamReadBounds {
                    declared_len: Some(0),
                    max_bytes,
                    min_buffer_bytes: 4,
                    chunk_bytes: 8,
                },
                |_| Ok(0),
            );
            assert_eq!(result, StreamRead::Complete(Vec::new()));
        }
    }

    #[test]
    fn expired_deadline_prevents_the_next_shell_stream_read() {
        let mut read_started = false;
        let result = read_capped_stream_until(BOUNDS, Instant::now(), |_buf| {
            read_started = true;
            Ok(0)
        });

        assert_eq!(result, StreamRead::TimedOut);
        assert!(
            !read_started,
            "an expired request must not issue a shell read"
        );
    }

    #[test]
    fn stream_read_with_a_future_deadline_completes() {
        let data = *b"deadline";
        let mut cursor = 0usize;
        let result = read_capped_stream_until(
            StreamReadBounds {
                declared_len: Some(data.len() as u64),
                ..BOUNDS
            },
            Instant::now() + Duration::from_secs(1),
            |buf| {
                if cursor >= data.len() {
                    return Ok(0);
                }
                let take = (data.len() - cursor).min(buf.len());
                buf[..take].copy_from_slice(&data[cursor..cursor + take]);
                cursor += take;
                Ok(take)
            },
        );
        assert_eq!(result, StreamRead::Complete(data.to_vec()));
    }

    #[test]
    fn unknown_length_stream_reads_to_completion_instead_of_overcap() {
        let data = *b"stream without a declared size";
        let mut cursor = 0usize;
        let result = read_capped_stream(
            StreamReadBounds {
                declared_len: None,
                ..BOUNDS
            },
            |buf| {
                if cursor >= data.len() {
                    return Ok(0);
                }
                let take = (data.len() - cursor).min(buf.len());
                buf[..take].copy_from_slice(&data[cursor..cursor + take]);
                cursor += take;
                Ok(take)
            },
        );

        assert_eq!(result, StreamRead::Complete(data.to_vec()));
    }

    #[test]
    fn unknown_length_stream_still_detects_overcap_while_reading() {
        let result = read_capped_stream(
            StreamReadBounds {
                declared_len: None,
                max_bytes: 32,
                min_buffer_bytes: 8,
                chunk_bytes: 16,
            },
            |buf| {
                for byte in buf.iter_mut() {
                    *byte = 9;
                }
                Ok(buf.len())
            },
        );

        assert_eq!(result, StreamRead::OverCap { byte_len: 33 });
    }

    #[test]
    fn declared_oversize_stream_returns_overcap_without_reading() {
        let mut called = false;
        let result = read_capped_stream(
            StreamReadBounds {
                declared_len: Some(1025),
                max_bytes: 1024,
                min_buffer_bytes: 16,
                chunk_bytes: 64,
            },
            |_buf| {
                called = true;
                Ok(0)
            },
        );

        assert_eq!(result, StreamRead::OverCap { byte_len: 1025 });
        assert!(!called, "oversize declaration should fail before any read");
    }

    #[test]
    fn mid_stream_read_error_does_not_become_truncated_success() {
        let mut reads = 0;
        let result = read_capped_stream(
            StreamReadBounds {
                declared_len: Some(32),
                max_bytes: 1024,
                min_buffer_bytes: 16,
                chunk_bytes: 16,
            },
            |buf| {
                reads += 1;
                match reads {
                    1 => {
                        buf[..4].copy_from_slice(&[1, 2, 3, 4]);
                        Ok(4)
                    }
                    _ => Err(()),
                }
            },
        );

        assert_eq!(result, StreamRead::ReadFailed);
    }

    #[test]
    fn chunked_stream_that_crosses_limit_returns_overcap() {
        let mut remaining = 33usize;
        let result = read_capped_stream(
            StreamReadBounds {
                declared_len: Some(0),
                max_bytes: 32,
                min_buffer_bytes: 8,
                chunk_bytes: 16,
            },
            |buf| {
                if remaining == 0 {
                    return Ok(0);
                }
                let take = remaining.min(buf.len());
                for byte in &mut buf[..take] {
                    *byte = 7;
                }
                remaining -= take;
                Ok(take)
            },
        );

        assert_eq!(result, StreamRead::OverCap { byte_len: 33 });
    }

    #[test]
    fn stream_ending_exactly_at_the_cap_is_complete_not_overcap() {
        let data = [7u8; 32];
        let mut cursor = 0usize;
        let result = read_capped_stream(
            StreamReadBounds {
                declared_len: Some(data.len() as u64),
                max_bytes: data.len(),
                min_buffer_bytes: 8,
                chunk_bytes: 16,
            },
            |buf| {
                if cursor >= data.len() {
                    return Ok(0);
                }
                let take = (data.len() - cursor).min(buf.len());
                buf[..take].copy_from_slice(&data[cursor..cursor + take]);
                cursor += take;
                Ok(take)
            },
        );
        assert_eq!(result, StreamRead::Complete(data.to_vec()));
    }

    #[test]
    fn successful_stream_returns_complete_bytes() {
        let data = *b"hello mesh";
        let mut cursor = 0usize;
        let result = read_capped_stream(
            StreamReadBounds {
                declared_len: Some(data.len() as u64),
                max_bytes: 1024,
                min_buffer_bytes: 4,
                chunk_bytes: 5,
            },
            |buf| {
                if cursor >= data.len() {
                    return Ok(0);
                }
                let take = (data.len() - cursor).min(buf.len());
                buf[..take].copy_from_slice(&data[cursor..cursor + take]);
                cursor += take;
                Ok(take)
            },
        );

        assert_eq!(result, StreamRead::Complete(data.to_vec()));
    }
}
