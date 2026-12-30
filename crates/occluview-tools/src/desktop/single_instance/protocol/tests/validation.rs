//! Request parser and serializer rejection tests.

#[cfg(unix)]
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

use super::super::*;
use super::request;

#[test]
fn request_parser_rejects_control_characters() {
    let mut payload = serialize_request(&request(&["/tmp/a.stl"], None)).expect("serialize failed");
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
    let mut payload =
        serialize_request(&request(&["/tmp/a.stl"], Some("token"))).expect("serialize failed");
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
    let payload = serialize_request(&request(&["/tmp/a.stl"], None)).expect("serialize failed");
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
    let payload =
        serialize_request(&request(&["/tmp/a.stl"], Some("token"))).expect("serialize failed");
    let truncated = &payload[..payload.len() - 1];

    let parsed = parse_request(truncated);
    assert!(parsed.is_err(), "truncated token must fail: {parsed:?}");

    let missing_token = b"OCVQ\x02\x00\x00\x00\x00\x00\x00\x00";
    let parsed_missing_token = parse_request(missing_token);
    assert!(
        parsed_missing_token.is_err(),
        "a missing token payload must fail: {parsed_missing_token:?}"
    );
    let Err(error) = parsed_missing_token else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("truncated before token length"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn request_parser_rejects_trailing_bytes_after_the_envelope() {
    let mut payload = serialize_request(&request(&["/tmp/a.stl"], None)).expect("serialize failed");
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

#[test]
fn envelope_header_path_count_over_limit_is_rejected() {
    let path_count =
        u16::try_from(MAX_REQUEST_PATHS + 1).expect("the path limit must fit a u16 header field");
    let mut payload = b"OCVQ".to_vec();
    payload.extend_from_slice(&REQUEST_VERSION_PATHS_ONLY.to_le_bytes());
    payload.extend_from_slice(&path_count.to_le_bytes());
    payload.extend_from_slice(&0_u32.to_le_bytes());

    let parsed = parse_request(&payload);
    assert!(
        parsed.is_err(),
        "a header above the path limit must fail: {parsed:?}"
    );
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("max is"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn envelope_path_length_past_the_payload_end_is_rejected() {
    let mut payload = b"OCVQ".to_vec();
    payload.extend_from_slice(&REQUEST_VERSION_PATHS_ONLY.to_le_bytes());
    payload.extend_from_slice(&1_u16.to_le_bytes());
    payload.extend_from_slice(&4_u32.to_le_bytes());
    payload.extend_from_slice(&5_u32.to_le_bytes());

    let parsed = parse_request(&payload);
    assert!(
        parsed.is_err(),
        "a path past the payload end must fail: {parsed:?}"
    );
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
    let token_len =
        u32::try_from(MAX_TOKEN_BYTES + 1).expect("the token limit must fit a u32 header field");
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

#[test]
fn request_serializer_rejects_token_over_the_byte_limit() {
    let token = "t".repeat(MAX_TOKEN_BYTES + 1);
    let oversized = serialize_request(&request(&["/tmp/a.stl"], Some(&token)));
    assert!(
        oversized.is_err(),
        "an over-limit token must fail: {oversized:?}"
    );
    let Err(error) = oversized else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("max is"),
        "unexpected error: {error:?}"
    );

    let at_limit = "t".repeat(MAX_TOKEN_BYTES);
    let accepted = serialize_request(&request(&["/tmp/a.stl"], Some(&at_limit)));
    assert!(
        accepted.is_ok(),
        "a token at the limit must serialize: {accepted:?}"
    );
}

#[cfg(unix)]
#[test]
fn native_envelope_with_control_character_path_is_rejected_on_parse() {
    let native = OpenRequest {
        paths: vec![PathBuf::from(std::ffi::OsString::from_vec(
            b"/tmp/\xffa.stl".to_vec(),
        ))],
        activation_token: None,
    };
    let mut payload = serialize_request(&native).expect("serialize native request");
    let control_at = payload
        .iter()
        .position(|&byte| byte == 0xff)
        .expect("native path byte is present");
    payload[control_at] = b'\n';

    let parsed = parse_request(&payload);
    assert!(
        parsed.is_err(),
        "a native path with a control character must fail: {parsed:?}"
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
fn request_parser_rejects_header_shorter_than_the_envelope_header() {
    let parsed = parse_request(b"OCVQ\x01\x00");
    assert!(
        parsed.is_err(),
        "a short envelope header must fail: {parsed:?}"
    );
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("header truncated"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn request_parser_rejects_token_truncated_inside_payload() {
    let mut payload = b"OCVQ".to_vec();
    payload.extend_from_slice(&REQUEST_VERSION_WITH_TOKEN.to_le_bytes());
    payload.extend_from_slice(&0_u16.to_le_bytes());
    payload.extend_from_slice(&5_u32.to_le_bytes());
    payload.extend_from_slice(&4_u32.to_le_bytes());
    payload.push(b't');

    let parsed = parse_request(&payload);
    assert!(
        parsed.is_err(),
        "a truncated token payload must fail: {parsed:?}"
    );
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("truncated inside token payload"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn request_parser_rejects_non_utf8_text_path() {
    let mut payload = b"OCVQ".to_vec();
    payload.extend_from_slice(&REQUEST_VERSION_PATHS_ONLY.to_le_bytes());
    payload.extend_from_slice(&1_u16.to_le_bytes());
    payload.extend_from_slice(&6_u32.to_le_bytes());
    payload.extend_from_slice(&2_u32.to_le_bytes());
    payload.extend_from_slice(&[0xff, b'a']);

    let parsed = parse_request(&payload);
    assert!(
        parsed.is_err(),
        "a non-UTF-8 text path must fail: {parsed:?}"
    );
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("not valid utf-8"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn legacy_request_with_non_utf8_bytes_is_rejected() {
    let parsed = parse_request(&[0xff]);
    assert!(
        parsed.is_err(),
        "non-UTF-8 legacy bytes must fail: {parsed:?}"
    );
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("not utf-8"),
        "unexpected error: {error:?}"
    );
}

#[cfg(windows)]
#[test]
fn windows_native_envelope_with_odd_utf16_path_length_is_rejected() {
    let mut payload = b"OCVQ".to_vec();
    payload.extend_from_slice(&REQUEST_VERSION_NATIVE_PATHS_ONLY.to_le_bytes());
    payload.extend_from_slice(&1_u16.to_le_bytes());
    payload.extend_from_slice(&8_u32.to_le_bytes());
    payload.push(NATIVE_PATH_CODEC_WINDOWS_UTF16LE);
    payload.extend_from_slice(&3_u32.to_le_bytes());
    payload.extend_from_slice(&[b'x', 0, b'y']);

    let parsed = parse_request(&payload);
    assert!(
        parsed.is_err(),
        "an odd UTF-16 byte length must fail: {parsed:?}"
    );
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("odd byte length"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn request_parser_rejects_non_utf8_token() {
    let mut payload = b"OCVQ".to_vec();
    payload.extend_from_slice(&REQUEST_VERSION_WITH_TOKEN.to_le_bytes());
    payload.extend_from_slice(&0_u16.to_le_bytes());
    payload.extend_from_slice(&6_u32.to_le_bytes());
    payload.extend_from_slice(&2_u32.to_le_bytes());
    payload.extend_from_slice(&[0xff, b't']);

    let parsed = parse_request(&payload);
    assert!(parsed.is_err(), "a non-UTF-8 token must fail: {parsed:?}");
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("not valid utf-8"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn empty_activation_token_is_rejected() {
    let serialized = serialize_request(&request(&["/tmp/a.stl"], Some("")));
    assert!(
        serialized.is_err(),
        "an empty token must not serialize: {serialized:?}"
    );
    let Err(error) = serialized else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("activation token is empty"),
        "unexpected error: {error:?}"
    );

    let mut payload = b"OCVQ".to_vec();
    payload.extend_from_slice(&REQUEST_VERSION_WITH_TOKEN.to_le_bytes());
    payload.extend_from_slice(&0_u16.to_le_bytes());
    payload.extend_from_slice(&4_u32.to_le_bytes());
    payload.extend_from_slice(&0_u32.to_le_bytes());

    let parsed = parse_request(&payload);
    assert!(parsed.is_err(), "an empty token must fail: {parsed:?}");
    let Err(error) = parsed else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        error.to_string().contains("activation token is empty"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn audit_tools_123_1_legacy_paths_keep_bytes() {
    let trailing = parse_request(b"/tmp/scan.stl \n").expect("legacy request must parse");
    assert_eq!(
        trailing.paths,
        vec![PathBuf::from("/tmp/scan.stl ")],
        "a newline-delimited legacy path keeps its trailing space"
    );
    assert!(
        parse_request(b"\x0b/tmp/scan.stl\n").is_err(),
        "leading control whitespace must not be trimmed away before validation"
    );
}
