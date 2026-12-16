//! Request envelope round-trip, wire format and native path tests.

#[cfg(unix)]
use std::os::unix::ffi::{OsStrExt, OsStringExt};
#[cfg(windows)]
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

use super::super::*;
use super::request;

#[test]
fn request_envelope_round_trips_multiple_paths() {
    let original = request(&["/tmp/a.stl", "/tmp/b/scan.ply"], None);

    let payload = serialize_request(&original).expect("serialize request failed");
    // No token: the envelope must stay on the v1 layout for back-compat.
    assert_eq!(&payload[4..6], &REQUEST_VERSION_PATHS_ONLY.to_le_bytes());
    let parsed = parse_request(&payload).expect("parse request failed");
    assert_eq!(parsed.paths, original.paths);
    assert_eq!(parsed.activation_token, None);
}

#[test]
fn request_envelope_round_trips_activation_token() {
    let original = request(&["/tmp/a.stl"], Some("occluview/host/12-3_TIME9876543"));

    let payload = serialize_request(&original).expect("serialize request failed");
    assert_eq!(&payload[4..6], &REQUEST_VERSION_WITH_TOKEN.to_le_bytes());
    let parsed = parse_request(&payload).expect("parse request failed");
    assert_eq!(parsed.paths, original.paths);
    assert_eq!(
        parsed.activation_token.as_deref(),
        Some("occluview/host/12-3_TIME9876543")
    );
}

#[test]
fn legacy_text_request_is_still_accepted() {
    let parsed = parse_request(b"/tmp/a.stl\n/tmp/b.obj\n").expect("parse legacy request failed");
    assert_eq!(
        parsed.paths,
        vec![PathBuf::from("/tmp/a.stl"), PathBuf::from("/tmp/b.obj")]
    );
    assert_eq!(parsed.activation_token, None);
}

#[test]
fn legacy_requests_obey_the_same_path_and_byte_limits() {
    let at_limit = "scan.stl\n".repeat(MAX_REQUEST_PATHS);
    let parsed = parse_request(at_limit.as_bytes())
        .expect("a legacy request at the path limit must be accepted");
    assert_eq!(parsed.paths.len(), MAX_REQUEST_PATHS);

    let too_many = "scan.stl\n".repeat(MAX_REQUEST_PATHS + 1);
    assert!(parse_request(too_many.as_bytes()).is_err());
    assert!(parse_request(&vec![b'x'; MAX_REQUEST_BYTES + 1]).is_err());
}

#[cfg(unix)]
#[test]
fn native_request_serializer_admits_only_envelopes_within_the_byte_limit() {
    let max_path_bytes = MAX_REQUEST_BYTES - REQUEST_HEADER_BYTES - 1 - 4;
    let mut native_bytes = vec![b'x'; max_path_bytes];
    native_bytes[0] = 0xff;
    let request = OpenRequest {
        paths: vec![PathBuf::from(std::ffi::OsString::from_vec(
            native_bytes.clone(),
        ))],
        activation_token: None,
    };

    let encoded = serialize_request(&request).expect("an envelope at the limit must fit");
    assert_eq!(encoded.len(), MAX_REQUEST_BYTES);

    native_bytes.push(b'x');
    let oversized = serialize_request(&OpenRequest {
        paths: vec![PathBuf::from(std::ffi::OsString::from_vec(native_bytes))],
        activation_token: None,
    });
    assert!(
        oversized.is_err(),
        "a path over the envelope budget must fail"
    );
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

    let encoded = serialize_request(&request).expect("a bounded UTF-16 envelope must fit");
    assert_eq!(encoded.len(), MAX_REQUEST_BYTES - 1);

    let mut oversized_units = units;
    oversized_units.push(u16::from(b'x'));
    let oversized = serialize_request(&OpenRequest {
        paths: vec![PathBuf::from(std::ffi::OsString::from_wide(
            &oversized_units,
        ))],
        activation_token: None,
    });
    assert!(
        oversized.is_err(),
        "a path over the envelope budget must fail"
    );
}

#[test]
fn unicode_requests_keep_the_exact_v1_and_v2_wire_bytes() {
    let no_token =
        serialize_request(&request(&["/tmp/π.stl"], None)).expect("serialize request failed");
    assert_eq!(
        no_token.as_slice(),
        b"OCVQ\x01\x00\x01\x00\x0f\x00\x00\x00\x0b\x00\x00\x00/tmp/\xcf\x80.stl"
    );

    let with_token =
        serialize_request(&request(&["/tmp/π.stl"], Some("t"))).expect("serialize request failed");
    assert_eq!(
        with_token.as_slice(),
        b"OCVQ\x02\x00\x01\x00\x14\x00\x00\x00\x0b\x00\x00\x00/tmp/\xcf\x80.stl\x01\x00\x00\x00t"
    );
}

#[test]
fn capability_probe_is_path_free_and_not_an_open_request() {
    assert!(is_capability_probe(&CAPABILITY_PROBE));
    let parsed = parse_request(&CAPABILITY_PROBE);
    assert!(
        parsed.is_err(),
        "a probe must not be accepted as an open request"
    );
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
    let truncated = &ack[..ack.len() - 1];
    assert!(!is_fallback_ack(truncated, CAPABILITY_ACK, "123-45-6"));
    let mut extended = ack.clone();
    extended.push(b'x');
    assert!(!is_fallback_ack(&extended, CAPABILITY_ACK, "123-45-6"));
}

#[cfg(unix)]
#[test]
fn unix_native_paths_round_trip_without_loss_and_reject_other_codec_tags() {
    let native_path = PathBuf::from(std::ffi::OsString::from_vec(b"/tmp/scan-\xff.stl".to_vec()));
    let original = OpenRequest {
        paths: vec![PathBuf::from("/tmp/π.stl"), native_path.clone()],
        activation_token: Some("launch-token".to_owned()),
    };
    let encoded = serialize_request(&original).expect("serialize failed");
    assert_eq!(
        &encoded[4..6],
        &REQUEST_VERSION_NATIVE_PATHS_WITH_TOKEN.to_le_bytes()
    );
    assert_eq!(encoded[REQUEST_HEADER_BYTES], NATIVE_PATH_CODEC_UNIX_BYTES);
    let decoded = parse_request(&encoded).expect("parse failed");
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
    })
    .expect("serialize request failed");
    assert_eq!(
        &encoded[4..6],
        &REQUEST_VERSION_NATIVE_PATHS_ONLY.to_le_bytes()
    );
    assert_eq!(
        encoded[REQUEST_HEADER_BYTES],
        NATIVE_PATH_CODEC_WINDOWS_UTF16LE
    );
    let decoded = parse_request(&encoded).expect("parse request failed");
    assert_eq!(
        decoded.paths[0]
            .as_os_str()
            .encode_wide()
            .collect::<Vec<_>>(),
        original_units
    );
}

#[test]
fn wire_predicates_match_native_versions_and_text_only_requests() {
    assert!(is_native_request(b"OCVQ\x03\x00"));
    assert!(is_native_request(b"OCVQ\x04\x00"));
    assert!(!is_native_request(b"OCVQ\x01\x00"));
    assert!(!is_native_request(b"OCVQ\x02\x00"));
    assert!(!is_native_request(b"OCVQ"));
    assert!(!is_native_request(&CAPABILITY_PROBE));
    assert!(is_capability_probe(&CAPABILITY_PROBE));

    let text_request = request(&["/tmp/a.stl"], None);
    assert!(!request_needs_native_encoding(&text_request));
    let text_payload = serialize_request(&text_request).expect("serialize text request");
    assert!(!is_native_request(&text_payload));
    assert!(!is_capability_probe(&text_payload));

    #[cfg(unix)]
    {
        let native = OpenRequest {
            paths: vec![PathBuf::from(std::ffi::OsString::from_vec(
                b"/tmp/\xff.stl".to_vec(),
            ))],
            activation_token: None,
        };
        assert!(request_needs_native_encoding(&native));
        let encoded = serialize_request(&native).expect("serialize native request");
        assert!(is_native_request(&encoded));
    }
}
