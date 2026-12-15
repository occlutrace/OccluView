#[cfg(unix)]
use std::os::unix::ffi::{OsStrExt, OsStringExt};
#[cfg(windows)]
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

use super::*;

fn request(paths: &[&str], token: Option<&str>) -> OpenRequest {
    OpenRequest {
        paths: paths.iter().map(PathBuf::from).collect(),
        activation_token: token.map(str::to_string),
    }
}

#[test]
fn request_envelope_round_trips_multiple_paths() {
    let original = request(&["/tmp/a.stl", "/tmp/b/scan.ply"], None);

    let payload = serialize_request(&original);
    assert!(payload.is_ok(), "serialize request failed: {payload:?}");
    let Ok(payload) = payload else {
        panic!("required test setup or expected result was missing");
    };
    // No token: the envelope must stay on the v1 layout for back-compat.
    assert_eq!(&payload[4..6], &REQUEST_VERSION_PATHS_ONLY.to_le_bytes());
    let parsed = parse_request(&payload);
    assert!(parsed.is_ok(), "parse request failed: {parsed:?}");
    let Ok(parsed) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(parsed.paths, original.paths);
    assert_eq!(parsed.activation_token, None);
}

#[test]
fn request_envelope_round_trips_activation_token() {
    let original = request(&["/tmp/a.stl"], Some("occluview/host/12-3_TIME9876543"));

    let payload = serialize_request(&original);
    assert!(payload.is_ok(), "serialize request failed: {payload:?}");
    let Ok(payload) = payload else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(&payload[4..6], &REQUEST_VERSION_WITH_TOKEN.to_le_bytes());
    let parsed = parse_request(&payload);
    assert!(parsed.is_ok(), "parse request failed: {parsed:?}");
    let Ok(parsed) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(parsed.paths, original.paths);
    assert_eq!(
        parsed.activation_token.as_deref(),
        Some("occluview/host/12-3_TIME9876543")
    );
}

#[test]
fn legacy_text_request_is_still_accepted() {
    let parsed = parse_request(b"/tmp/a.stl\n/tmp/b.obj\n");
    assert!(parsed.is_ok(), "parse legacy request failed: {parsed:?}");
    let Ok(parsed) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        parsed.paths,
        vec![PathBuf::from("/tmp/a.stl"), PathBuf::from("/tmp/b.obj")]
    );
    assert_eq!(parsed.activation_token, None);
}

#[test]
fn legacy_requests_obey_the_same_path_and_byte_limits() {
    let at_limit = "scan.stl\n".repeat(MAX_REQUEST_PATHS);
    let parsed = parse_request(at_limit.as_bytes());
    assert!(parsed.is_ok());
    let Ok(parsed) = parsed else {
        panic!("a legacy request at the path limit must be accepted");
    };
    assert_eq!(parsed.paths.len(), MAX_REQUEST_PATHS);

    let too_many = "scan.stl\n".repeat(MAX_REQUEST_PATHS + 1);
    assert!(parse_request(too_many.as_bytes()).is_err());
    assert!(parse_request(&vec![b'x'; MAX_REQUEST_BYTES + 1]).is_err());
}

#[test]
fn request_parser_rejects_control_characters() {
    let payload = serialize_request(&request(&["/tmp/a.stl"], None));
    assert!(payload.is_ok(), "serialize failed: {payload:?}");
    let Ok(mut payload) = payload else {
        panic!("required test setup or expected result was missing");
    };
    assert!(!payload.is_empty(), "payload should not be empty");
    let Some(last) = payload.last_mut() else {
        panic!("required test setup or expected result was missing");
    };
    *last = b'\n';

    let parsed = parse_request(&payload);
    assert!(
        parsed.is_err(),
        "control characters must be rejected: {parsed:?}"
    );
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("control characters"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn request_parser_rejects_token_with_control_characters() {
    let payload = serialize_request(&request(&["/tmp/a.stl"], Some("token")));
    assert!(payload.is_ok(), "serialize failed: {payload:?}");
    let Ok(mut payload) = payload else {
        panic!("required test setup or expected result was missing");
    };
    let Some(last) = payload.last_mut() else {
        panic!("required test setup or expected result was missing");
    };
    *last = 0x07;

    let parsed = parse_request(&payload);
    assert!(parsed.is_err(), "token control chars must fail: {parsed:?}");
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("control characters"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn request_parser_rejects_truncated_envelope() {
    let payload = serialize_request(&request(&["/tmp/a.stl"], None));
    assert!(payload.is_ok(), "serialize failed: {payload:?}");
    let Ok(payload) = payload else {
        panic!("required test setup or expected result was missing");
    };
    let truncated = &payload[..payload.len() - 1];

    let parsed = parse_request(truncated);
    assert!(parsed.is_err(), "truncated envelope must fail: {parsed:?}");
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("truncated") || error.to_string().contains("mismatch"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn request_parser_rejects_truncated_token() {
    let payload = serialize_request(&request(&["/tmp/a.stl"], Some("token")));
    assert!(payload.is_ok(), "serialize failed: {payload:?}");
    let Ok(payload) = payload else {
        panic!("required test setup or expected result was missing");
    };
    let truncated = &payload[..payload.len() - 1];

    let parsed = parse_request(truncated);
    assert!(parsed.is_err(), "truncated token must fail: {parsed:?}");
}

#[test]
fn request_parser_rejects_trailing_bytes_after_the_envelope() {
    let payload = serialize_request(&request(&["/tmp/a.stl"], None));
    assert!(payload.is_ok(), "serialize failed: {payload:?}");
    let Ok(mut payload) = payload else {
        panic!("required test setup or expected result was missing");
    };
    let declared = u32::from_le_bytes([payload[8], payload[9], payload[10], payload[11]]);
    payload[8..12].copy_from_slice(&(declared + 1).to_le_bytes());
    payload.push(b'X');

    let parsed = parse_request(&payload);
    assert!(parsed.is_err(), "trailing bytes must fail: {parsed:?}");
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("trailing bytes"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn request_serializer_rejects_path_count_over_limit() {
    let paths = (0..=MAX_REQUEST_PATHS)
        .map(|index| format!("/tmp/{index}.stl"))
        .collect::<Vec<_>>();
    let request = OpenRequest {
        paths: paths.iter().map(PathBuf::from).collect(),
        activation_token: None,
    };

    let result = serialize_request(&request);
    assert!(result.is_err(), "too many paths must fail: {result:?}");
    let Err(error) = result else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("max is"),
        "unexpected error: {error:?}"
    );
}

#[cfg(unix)]
#[test]
fn native_request_serializer_admits_only_envelopes_within_the_byte_limit() {
    let max_path_bytes = MAX_REQUEST_BYTES - REQUEST_HEADER_BYTES - 1 - 4;
    let mut native_bytes = vec![b'x'; max_path_bytes];
    native_bytes[0] = 0xff;
    let request = OpenRequest {
        paths: vec![PathBuf::from(std::ffi::OsString::from_vec(native_bytes.clone()))],
        activation_token: None,
    };

    let encoded = serialize_request(&request);
    assert!(encoded.is_ok(), "an envelope at the limit must fit: {encoded:?}");
    let Ok(encoded) = encoded else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(encoded.len(), MAX_REQUEST_BYTES);

    native_bytes.push(b'x');
    let oversized = serialize_request(&OpenRequest {
        paths: vec![PathBuf::from(std::ffi::OsString::from_vec(native_bytes))],
        activation_token: None,
    });
    assert!(oversized.is_err(), "a path over the envelope budget must fail");
}

#[cfg(windows)]
#[test]
fn native_windows_request_serializer_admits_only_bounded_utf16_paths() {
    let max_path_bytes = MAX_REQUEST_BYTES - REQUEST_HEADER_BYTES - 1 - 4;
    let mut units = vec![u16::from(b'x'); max_path_bytes / 2];
    units[0] = 0xD800;
    let request = OpenRequest {
        paths: vec![PathBuf::from(std::ffi::OsString::from_wide(&units))],
        activation_token: None,
    };

    let encoded = serialize_request(&request);
    assert!(encoded.is_ok(), "a bounded UTF-16 envelope must fit: {encoded:?}");
    let Ok(encoded) = encoded else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(encoded.len(), MAX_REQUEST_BYTES - 1);

    let mut oversized_units = units;
    oversized_units.push(u16::from(b'x'));
    let oversized = serialize_request(&OpenRequest {
        paths: vec![PathBuf::from(std::ffi::OsString::from_wide(&oversized_units))],
        activation_token: None,
    });
    assert!(oversized.is_err(), "a path over the envelope budget must fail");
}

#[test]
fn unicode_requests_keep_the_exact_v1_and_v2_wire_bytes() {
    let no_token = serialize_request(&request(&["/tmp/π.stl"], None));
    assert!(no_token.is_ok());
    let Ok(no_token) = no_token else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        no_token.as_slice(),
        b"OCVQ\x01\x00\x01\x00\x0f\x00\x00\x00\x0b\x00\x00\x00/tmp/\xcf\x80.stl"
    );

    let with_token = serialize_request(&request(&["/tmp/π.stl"], Some("t")));
    assert!(with_token.is_ok());
    let Ok(with_token) = with_token else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        with_token.as_slice(),
        b"OCVQ\x02\x00\x01\x00\x14\x00\x00\x00\x0b\x00\x00\x00/tmp/\xcf\x80.stl\x01\x00\x00\x00t"
    );
}

#[test]
fn capability_probe_is_path_free_and_not_an_open_request() {
    assert!(is_capability_probe(&CAPABILITY_PROBE));
    let parsed = parse_request(&CAPABILITY_PROBE);
    assert!(parsed.is_err(), "a probe must not be accepted as an open request");
    let Err(error) = parsed else {
        panic!("a capability probe unexpectedly parsed as a request");
    };
    assert!(error.to_string().contains("version 0"));
}

#[test]
fn fallback_ack_requires_the_matching_nonce_and_kind() {
    let ack = serialize_fallback_ack(CAPABILITY_ACK, "123-45-6");
    assert!(is_fallback_ack(&ack, CAPABILITY_ACK, "123-45-6"));
    assert!(!is_fallback_ack(&ack, CAPABILITY_ACK, "123-45-7"));
    assert!(!is_fallback_ack(&ack, OPEN_REQUEST_ACK, "123-45-6"));
}

#[cfg(unix)]
#[test]
fn unix_native_paths_round_trip_without_loss_and_reject_other_codec_tags() {
    let native_path = PathBuf::from(std::ffi::OsString::from_vec(
        b"/tmp/scan-\xff.stl".to_vec(),
    ));
    let original = OpenRequest {
        paths: vec![PathBuf::from("/tmp/π.stl"), native_path.clone()],
        activation_token: Some("launch-token".to_owned()),
    };
    let encoded = serialize_request(&original);
    assert!(encoded.is_ok(), "serialize failed: {encoded:?}");
    let Ok(encoded) = encoded else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(&encoded[4..6], &REQUEST_VERSION_NATIVE_PATHS_WITH_TOKEN.to_le_bytes());
    assert_eq!(encoded[REQUEST_HEADER_BYTES], NATIVE_PATH_CODEC_UNIX_BYTES);
    let decoded = parse_request(&encoded);
    assert!(decoded.is_ok(), "parse failed: {decoded:?}");
    let Ok(decoded) = decoded else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(decoded.paths[0], original.paths[0]);
    assert_eq!(
        decoded.paths[1].as_os_str().as_bytes(),
        native_path.as_os_str().as_bytes()
    );
    assert_eq!(decoded.activation_token, original.activation_token);

    let mut mismatched = encoded;
    mismatched[REQUEST_HEADER_BYTES] = 2;
    assert!(parse_request(&mismatched).is_err());
}

#[cfg(unix)]
#[test]
fn unix_native_paths_still_reject_control_characters() {
    let path = PathBuf::from(std::ffi::OsString::from_vec(b"/tmp/a\n\xff".to_vec()));
    let request = OpenRequest {
        paths: vec![path],
        activation_token: None,
    };
    assert!(serialize_request(&request).is_err());
}

#[cfg(windows)]
#[test]
fn windows_native_paths_round_trip_unpaired_utf16_units() {
    let original_units = [u16::from(b'\\'), 0xD800, u16::from(b'.'), u16::from(b's')];
    let path = PathBuf::from(std::ffi::OsString::from_wide(&original_units));
    let encoded = serialize_request(&OpenRequest {
        paths: vec![path.clone()],
        activation_token: None,
    });
    assert!(encoded.is_ok());
    let Ok(encoded) = encoded else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(&encoded[4..6], &REQUEST_VERSION_NATIVE_PATHS_ONLY.to_le_bytes());
    assert_eq!(encoded[REQUEST_HEADER_BYTES], NATIVE_PATH_CODEC_WINDOWS_UTF16LE);
    let decoded = parse_request(&encoded);
    assert!(decoded.is_ok());
    let Ok(decoded) = decoded else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        decoded.paths[0]
            .as_os_str()
            .encode_wide()
            .collect::<Vec<_>>(),
        original_units
    );
}

#[test]
fn envelope_header_path_count_over_limit_is_rejected() {
    let path_count = u16::try_from(MAX_REQUEST_PATHS + 1);
    assert!(path_count.is_ok(), "the path limit must fit a u16 header field");
    let Ok(path_count) = path_count else {
        panic!("required test setup or expected result was missing");
    };
    let mut payload = b"OCVQ".to_vec();
    payload.extend_from_slice(&REQUEST_VERSION_PATHS_ONLY.to_le_bytes());
    payload.extend_from_slice(&path_count.to_le_bytes());
    payload.extend_from_slice(&0_u32.to_le_bytes());

    let parsed = parse_request(&payload);
    assert!(parsed.is_err(), "a header above the path limit must fail: {parsed:?}");
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(error.to_string().contains("max is"), "unexpected error: {error:?}");
}

#[test]
fn envelope_path_length_past_the_payload_end_is_rejected() {
    let mut payload = b"OCVQ".to_vec();
    payload.extend_from_slice(&REQUEST_VERSION_PATHS_ONLY.to_le_bytes());
    payload.extend_from_slice(&1_u16.to_le_bytes());
    payload.extend_from_slice(&4_u32.to_le_bytes());
    payload.extend_from_slice(&5_u32.to_le_bytes());

    let parsed = parse_request(&payload);
    assert!(parsed.is_err(), "a path past the payload end must fail: {parsed:?}");
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("truncated inside path payload"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn request_parser_rejects_token_over_the_byte_limit() {
    let token_len = u32::try_from(MAX_TOKEN_BYTES + 1);
    assert!(token_len.is_ok(), "the token limit must fit a u32 header field");
    let Ok(token_len) = token_len else {
        panic!("required test setup or expected result was missing");
    };
    let mut payload = b"OCVQ".to_vec();
    payload.extend_from_slice(&REQUEST_VERSION_WITH_TOKEN.to_le_bytes());
    payload.extend_from_slice(&0_u16.to_le_bytes());
    payload.extend_from_slice(&(4 + token_len).to_le_bytes());
    payload.extend_from_slice(&token_len.to_le_bytes());
    payload.extend_from_slice(&vec![b't'; token_len as usize]);

    let parsed = parse_request(&payload);
    assert!(parsed.is_err(), "an over-limit token must fail: {parsed:?}");
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("max is"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn request_parser_rejects_empty_path() {
    let mut payload = b"OCVQ".to_vec();
    payload.extend_from_slice(&REQUEST_VERSION_PATHS_ONLY.to_le_bytes());
    payload.extend_from_slice(&1_u16.to_le_bytes());
    payload.extend_from_slice(&4_u32.to_le_bytes());
    payload.extend_from_slice(&0_u32.to_le_bytes());

    let parsed = parse_request(&payload);
    assert!(parsed.is_err(), "an empty path must fail: {parsed:?}");
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("is empty"),
        "unexpected error: {error:?}"
    );
}
