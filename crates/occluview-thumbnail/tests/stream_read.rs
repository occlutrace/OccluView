//! Stream-read caps and bounds tests.

use std::time::{Duration, Instant};

use occluview_thumbnail::stream_read::{
    StreamRead, StreamReadBounds, read_capped_stream, read_capped_stream_until,
};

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
fn maximum_cap_bounds_return_read_failed_instead_of_panicking() {
    let declared = read_capped_stream(
        StreamReadBounds {
            declared_len: Some(u64::MAX),
            max_bytes: usize::MAX,
            min_buffer_bytes: 4,
            chunk_bytes: 8,
        },
        |_| Ok(0),
    );
    assert_eq!(declared, StreamRead::ReadFailed);

    let chunked = read_capped_stream(
        StreamReadBounds {
            declared_len: None,
            max_bytes: usize::MAX,
            min_buffer_bytes: 4,
            chunk_bytes: usize::MAX,
        },
        |_| Ok(0),
    );
    assert_eq!(chunked, StreamRead::ReadFailed);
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
        Instant::now() + Duration::from_secs(10),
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
fn stream_shorter_than_its_declared_length_completes_with_the_bytes_read() {
    let data = *b"short";
    let mut cursor = 0usize;
    let result = read_capped_stream(
        StreamReadBounds {
            declared_len: Some(64),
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

#[test]
fn a_maximum_declared_length_reports_overcap_with_the_clamped_length() {
    let mut called = false;
    let result = read_capped_stream(
        StreamReadBounds {
            declared_len: Some(u64::MAX),
            max_bytes: 1024,
            min_buffer_bytes: 16,
            chunk_bytes: 64,
        },
        |_buf| {
            called = true;
            Ok(0)
        },
    );

    assert_eq!(
        result,
        StreamRead::OverCap {
            byte_len: usize::MAX
        }
    );
    assert!(
        !called,
        "an oversize declaration should fail before any read"
    );
}

#[test]
fn deadline_between_chunks_stops_before_the_next_read() {
    let deadline = Instant::now() + Duration::from_millis(50);
    let mut reads = 0usize;
    let result = read_capped_stream_until(
        StreamReadBounds {
            declared_len: None,
            ..BOUNDS
        },
        deadline,
        |buf| {
            reads += 1;
            if reads == 1 {
                let (_never_tx, never_rx) = std::sync::mpsc::channel::<()>();
                let remaining = deadline.saturating_duration_since(Instant::now());
                let _ignored = never_rx.recv_timeout(remaining);
            }
            buf[0] = 1;
            Ok(1)
        },
    );

    assert_eq!(result, StreamRead::TimedOut);
    assert!(
        reads <= 1,
        "a deadline reached during a read must stop the next chunk"
    );
}
