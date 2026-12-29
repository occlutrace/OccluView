//! Tests for Linux activation notification helpers.

use super::*;

/// Expected timestamp parsed from a trailing `_TIME` run.
const SAMPLE_TIMESTAMP: u32 = 1_234_567;

/// Expected timestamp for a short digit run.
const SHORT_TIMESTAMP: u32 = 99;

/// Expected timestamp after the last `_TIME` marker.
const LAST_MARKER_TIMESTAMP: u32 = 8;

/// Number of chunks in the sample remove message.
const SAMPLE_REMOVE_CHUNK_COUNT: usize = 3;

#[test]
fn startup_id_timestamp_parses_trailing_time() {
    assert_eq!(
        startup_id_timestamp("occluview/host/42-7-host_TIME1234567"),
        Some(SAMPLE_TIMESTAMP)
    );
}

#[test]
fn startup_id_timestamp_stops_at_non_digits() {
    assert_eq!(
        startup_id_timestamp("prefix_TIME99trailer"),
        Some(SHORT_TIMESTAMP),
        "only the leading run of digits after _TIME is the timestamp"
    );
}

#[test]
fn startup_id_timestamp_uses_last_time_marker() {
    assert_eq!(
        startup_id_timestamp("_TIME5/thing_TIME8"),
        Some(LAST_MARKER_TIMESTAMP)
    );
}

#[test]
fn startup_id_timestamp_absent_or_malformed_is_none() {
    assert_eq!(startup_id_timestamp("no-time-here"), None);
    assert_eq!(startup_id_timestamp("ends_TIME"), None);
    assert_eq!(startup_id_timestamp("ends_TIMExyz"), None);
}

#[test]
fn startup_id_timestamp_rejects_values_over_32_bits() {
    assert_eq!(startup_id_timestamp("_TIME4294967295"), Some(u32::MAX));
    assert_eq!(startup_id_timestamp("_TIME4294967296"), None);
}

#[test]
fn startup_notification_remove_message_is_chunked_from_the_first_byte() {
    let token = "occluview/host/42-7-host_TIME1234567";
    let chunks = startup_info_chunks(token);
    assert_eq!(chunks.len(), SAMPLE_REMOVE_CHUNK_COUNT);
    assert!(chunks[0].0);
    assert!(chunks[1..].iter().all(|(first, _)| !first));
    let mut bytes = Vec::new();
    for (_, data) in &chunks {
        bytes.extend_from_slice(data);
    }
    let expected = format!("remove: ID=\"{token}\"\0");
    assert_eq!(&bytes[..expected.len()], expected.as_bytes());
    assert!(bytes[expected.len()..].iter().all(|byte| *byte == 0));
}

#[test]
fn startup_notification_id_with_a_quote_is_escaped() {
    let chunks = startup_info_chunks("a\"b");
    let mut bytes = Vec::new();
    for (_, data) in &chunks {
        bytes.extend_from_slice(data);
    }
    assert!(bytes.starts_with(b"remove: ID=\"a\\\"b\"\0"));
}

#[test]
fn raise_target_without_handle_does_not_activate() {
    let target = RaiseTarget::default();
    assert!(!target.try_activate(Some("occluview_TIME1")));
    assert!(!target.try_activate(None));
}

#[test]
fn startup_remove_message_escapes_backslashes() {
    // Key-value strings use backslash as the escape byte, so a literal
    // backslash must be sent as `\\` (freedesktop.org startup protocol).
    let token = r"occluview\host_TIME1234567";
    let chunks = startup_info_chunks(token);
    let mut bytes = Vec::new();
    for (_, data) in &chunks {
        bytes.extend_from_slice(data);
    }
    let expected = b"remove: ID=\"occluview\\\\host_TIME1234567\"\0";
    assert_eq!(&bytes[..expected.len()], expected.as_slice());
}
