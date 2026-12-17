use super::super::test_support::build_glb;
use super::*;

#[test]
fn rejects_an_incomplete_chunk_header() {
    let mut bytes = build_glb(b"{}  ", &[0; 4]);
    bytes.extend_from_slice(&[0; 4]);
    let total = u32::try_from(bytes.len()).expect("length");
    bytes[8..12].copy_from_slice(&total.to_le_bytes());
    assert!(split(&bytes).is_err());
}

#[test]
fn rejects_bytes_beyond_the_declared_length() {
    let mut bytes = build_glb(b"{}  ", &[]);
    bytes.extend_from_slice(&[0; 4]);
    assert!(split(&bytes).is_err());
}

#[test]
fn rejects_a_binary_chunk_before_json() {
    let bytes = build_glb(b"{}  ", &[0; 4]);
    let mut reordered = bytes[..12].to_vec();
    reordered.extend_from_slice(&bytes[24..]);
    reordered.extend_from_slice(&bytes[12..24]);
    let error = split(&reordered).expect_err("the first chunk must be JSON");
    assert!(error.to_string().contains("JSON chunk"), "{error}");
}

#[test]
fn rejects_duplicate_json_chunks() {
    let mut bytes = build_glb(b"{}  ", &[]);
    let duplicate = bytes[12..].to_vec();
    bytes.extend_from_slice(&duplicate);
    let total = u32::try_from(bytes.len()).expect("length");
    bytes[8..12].copy_from_slice(&total.to_le_bytes());
    assert!(split(&bytes).is_err());
}

#[test]
fn rejects_unaligned_chunk_lengths() {
    let mut bytes = build_glb(b"{}  ", &[]);
    bytes[12..16].copy_from_slice(&2u32.to_le_bytes());
    let error = split(&bytes).expect_err("a two-byte chunk length is unaligned");
    assert!(matches!(error, FormatError::Malformed { .. }), "{error}");
    assert!(error.to_string().contains("aligned"), "{error}");
}

#[test]
fn splits_json_only_glb() {
    let glb = build_glb(b"{\"scenes\":[]}", &[]);
    let (json, bin) = split(&glb).expect("valid");
    assert_eq!(json, b"{\"scenes\":[]}   ");
    assert!(bin.is_empty());
}

#[test]
fn splits_json_and_bin() {
    let glb = build_glb(b"{}", &[1, 2, 3, 4, 5, 6, 7, 8]);
    let (json, bin) = split(&glb).expect("valid");
    assert_eq!(json, b"{}  ");
    assert_eq!(bin, &[1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn split_borrows_the_json_chunk_from_the_input() {
    let glb = build_glb(b"{}", &[]);
    let (json, _) = split(&glb).expect("valid");
    assert!(
        (glb.as_ptr() as usize..glb.as_ptr() as usize + glb.len())
            .contains(&(json.as_ptr() as usize))
    );
}

#[test]
fn rejects_bad_magic() {
    let error = split(b"XXXX\x02\x00\x00\x00\x0c\x00\x00\x00")
        .expect_err("a 12-byte header with wrong magic must be a bad signature");
    assert!(matches!(error, FormatError::BadSignature { .. }), "{error}");
}

#[test]
fn rejects_wrong_version() {
    let mut bytes = MAGIC.to_vec();
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&12u32.to_le_bytes());
    let error = split(&bytes).expect_err("version 1 is unsupported");
    assert!(
        matches!(error, FormatError::Malformed { offset: 4, .. }),
        "{error}"
    );
    assert!(error.to_string().contains("version"), "{error}");
}

#[test]
fn rejects_truncated_header() {
    assert!(split(b"gl").is_err());
}

#[test]
fn magic_matching_short_header_is_truncated() {
    let error = split(b"glTF\x02\x00\x00\x00").expect_err("an 8-byte GLB header is truncated");
    assert!(
        matches!(
            error,
            FormatError::Truncated {
                expected: 12,
                got: 8,
                ..
            }
        ),
        "{error}"
    );
}

#[test]
fn ignores_unknown_chunk() {
    let json = b"{}";
    let json_pad = (4 - (json.len() % 4)) % 4;
    let unknown = [9u8; 4];
    let unknown_pad = (4 - (unknown.len() % 4)) % 4;
    let total = 12 + 8 + json.len() + json_pad + 8 + unknown.len() + unknown_pad;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&2u32.to_le_bytes());
    bytes.extend_from_slice(&(total as u32).to_le_bytes());
    bytes.extend_from_slice(&((json.len() + json_pad) as u32).to_le_bytes());
    bytes.extend_from_slice(&JSON_CHUNK_TYPE.to_le_bytes());
    bytes.extend_from_slice(json);
    bytes.extend(std::iter::repeat_n(b' ', json_pad));
    bytes.extend_from_slice(&(unknown.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
    bytes.extend_from_slice(&unknown);
    bytes.extend(std::iter::repeat_n(0u8, unknown_pad));
    let (parsed_json, bin) = split(&bytes).expect("valid despite unknown chunk");
    assert_eq!(parsed_json, b"{}  ");
    assert!(bin.is_empty());
}

#[test]
fn rejects_a_bin_chunk_that_is_not_the_second_chunk() {
    let json = b"{}";
    let json_pad = (4 - (json.len() % 4)) % 4;
    let unknown = [7_u8; 4];
    let bin = [1_u8, 2, 3, 4];
    let total = 12 + 8 + json.len() + json_pad + 8 + unknown.len() + 8 + bin.len();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&2_u32.to_le_bytes());
    bytes.extend_from_slice(&u32::try_from(total).expect("length").to_le_bytes());
    bytes.extend_from_slice(
        &u32::try_from(json.len() + json_pad)
            .expect("json length")
            .to_le_bytes(),
    );
    bytes.extend_from_slice(&JSON_CHUNK_TYPE.to_le_bytes());
    bytes.extend_from_slice(json);
    bytes.extend(std::iter::repeat_n(b' ', json_pad));
    bytes.extend_from_slice(
        &u32::try_from(unknown.len())
            .expect("unknown length")
            .to_le_bytes(),
    );
    bytes.extend_from_slice(&0xDEAD_BEEF_u32.to_le_bytes());
    bytes.extend_from_slice(&unknown);
    bytes.extend_from_slice(&u32::try_from(bin.len()).expect("bin length").to_le_bytes());
    bytes.extend_from_slice(&BIN_CHUNK_TYPE.to_le_bytes());
    bytes.extend_from_slice(&bin);
    assert!(split(&bytes).is_err(), "the BIN chunk must be second");

    let mut duplicated = build_glb(b"{}", &bin);
    let second_bin = duplicated[24..].to_vec();
    duplicated.extend_from_slice(&second_bin);
    let total = u32::try_from(duplicated.len()).expect("length");
    duplicated[8..12].copy_from_slice(&total.to_le_bytes());
    assert!(split(&duplicated).is_err(), "a second BIN chunk is invalid");
}

#[test]
fn rejects_a_glb_without_a_json_chunk() {
    let bytes = b"glTF\x02\x00\x00\x00\x0c\x00\x00\x00";
    let error = split(bytes).expect_err("a 12-byte header has no JSON chunk");
    assert!(matches!(error, FormatError::Malformed { .. }), "{error}");
    assert!(error.to_string().contains("no JSON chunk"), "{error}");
}

#[test]
fn rejects_a_chunk_that_extends_past_the_file() {
    let mut bytes = build_glb(b"{}", &[]);
    bytes[12..16].copy_from_slice(&8u32.to_le_bytes());
    let error = split(&bytes).expect_err("the JSON chunk length exceeds the file");
    assert!(matches!(error, FormatError::Truncated { .. }), "{error}");
}

#[test]
fn rejects_a_declared_length_longer_than_the_file() {
    let mut bytes = build_glb(b"{}", &[]);
    bytes[8..12].copy_from_slice(&100u32.to_le_bytes());
    let error = split(&bytes).expect_err("the header length exceeds the file");
    assert!(
        matches!(
            error,
            FormatError::Truncated {
                expected: 100,
                got: 24,
                ..
            }
        ),
        "{error}"
    );
}
