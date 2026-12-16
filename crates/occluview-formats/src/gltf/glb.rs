//! GLB container splitter: JSON bytes plus the optional BIN chunk.

use super::error::malformed;
use crate::error::FormatError;

const MAGIC: &[u8; 4] = b"glTF";
pub(crate) const JSON_CHUNK_TYPE: u32 = 0x4E4F_534A;
pub(crate) const BIN_CHUNK_TYPE: u32 = 0x004E_4942;

/// Split a GLB into its JSON chunk and the optional BIN chunk, borrowed from `bytes` when present.
pub(crate) fn split(bytes: &[u8]) -> Result<(&[u8], &[u8]), FormatError> {
    let total_len = validate_header(bytes)?;
    let chunks = collect_chunks(bytes, total_len)?;
    let json = chunks.json.ok_or(FormatError::Malformed {
        format: "glTF (GLB)",
        offset: 0,
        reason: "no JSON chunk".to_string(),
    })?;
    Ok((json, chunks.bin.unwrap_or(&[])))
}

fn validate_header(bytes: &[u8]) -> Result<usize, FormatError> {
    if bytes.len() < 4 || &bytes[..4] != MAGIC {
        return Err(FormatError::BadSignature {
            format: "glTF (GLB)",
            offset: 0,
        });
    }
    if bytes.len() < 12 {
        return Err(FormatError::Truncated {
            format: "glTF (GLB)",
            expected: 12,
            got: bytes.len(),
        });
    }
    let version = u32_from(&bytes[4..8]);
    if version != 2 {
        return Err(FormatError::Malformed {
            format: "glTF (GLB)",
            offset: 4,
            reason: format!("unsupported GLB version {version} (only 2)"),
        });
    }
    let total_len = u32_from(&bytes[8..12]) as usize;
    if total_len > bytes.len() {
        return Err(FormatError::Truncated {
            format: "glTF (GLB)",
            expected: total_len,
            got: bytes.len(),
        });
    }
    if total_len != bytes.len() {
        return Err(malformed("GLB length does not match the complete file"));
    }
    Ok(total_len)
}

struct GlbChunks<'a> {
    json: Option<&'a [u8]>,
    bin: Option<&'a [u8]>,
}

fn collect_chunks(bytes: &[u8], total_len: usize) -> Result<GlbChunks<'_>, FormatError> {
    let mut cursor = 12usize;
    let mut json_chunk: Option<&[u8]> = None;
    let mut bin_chunk: Option<&[u8]> = None;
    let mut chunk_index = 0;
    while cursor < total_len {
        let (chunk_type, payload_start, payload_end) =
            read_chunk_header(bytes, cursor, total_len, chunk_index)?;
        match chunk_type {
            JSON_CHUNK_TYPE => {
                if chunk_index != 0 {
                    return Err(malformed(
                        "GLB contains a duplicate or misplaced JSON chunk",
                    ));
                }
                json_chunk = Some(&bytes[payload_start..payload_end]);
            }
            BIN_CHUNK_TYPE => {
                if chunk_index != 1 {
                    return Err(malformed("GLB contains a duplicate or misplaced BIN chunk"));
                }
                bin_chunk = Some(&bytes[payload_start..payload_end]);
            }
            _ => {
                // The spec lets clients ignore unknown chunks.
            }
        }
        cursor = payload_end;
        chunk_index += 1;
    }
    Ok(GlbChunks {
        json: json_chunk,
        bin: bin_chunk,
    })
}

fn read_chunk_header(
    bytes: &[u8],
    cursor: usize,
    total_len: usize,
    chunk_index: usize,
) -> Result<(u32, usize, usize), FormatError> {
    let header_end = cursor
        .checked_add(8)
        .ok_or_else(|| malformed("GLB chunk header offset overflows"))?;
    if header_end > total_len {
        return Err(FormatError::Truncated {
            format: "glTF (GLB)",
            expected: header_end,
            got: total_len,
        });
    }
    let chunk_len = u32_from(&bytes[cursor..cursor + 4]) as usize;
    let chunk_type = u32_from(&bytes[cursor + 4..cursor + 8]);
    if !chunk_len.is_multiple_of(4) {
        return Err(malformed("GLB chunk length is not aligned to four bytes"));
    }
    if chunk_index == 0 && chunk_type != JSON_CHUNK_TYPE {
        return Err(malformed("GLB must begin with its JSON chunk"));
    }
    let payload_start = header_end;
    let payload_end = payload_start
        .checked_add(chunk_len)
        .ok_or_else(|| malformed("GLB chunk byte range overflows"))?;
    if payload_end > total_len {
        return Err(FormatError::Truncated {
            format: "glTF (GLB)",
            expected: payload_end,
            got: total_len,
        });
    }
    Ok((chunk_type, payload_start, payload_end))
}

fn u32_from(b: &[u8]) -> u32 {
    let arr: [u8; 4] = b.try_into().unwrap_or([0; 4]);
    u32::from_le_bytes(arr)
}

#[cfg(test)]
pub(super) fn build_glb(json: &[u8], bin: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&2u32.to_le_bytes());
    let json_pad = (4 - (json.len() % 4)) % 4;
    let bin_pad = (4 - (bin.len() % 4)) % 4;
    let total = 12
        + 8
        + json.len()
        + json_pad
        + if bin.is_empty() {
            0
        } else {
            8 + bin.len() + bin_pad
        };
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&((json.len() + json_pad) as u32).to_le_bytes());
    out.extend_from_slice(&JSON_CHUNK_TYPE.to_le_bytes());
    out.extend_from_slice(json);
    out.extend(std::iter::repeat_n(b' ', json_pad));
    if !bin.is_empty() {
        out.extend_from_slice(&((bin.len() + bin_pad) as u32).to_le_bytes());
        out.extend_from_slice(&BIN_CHUNK_TYPE.to_le_bytes());
        out.extend_from_slice(bin);
        out.extend(std::iter::repeat_n(0u8, bin_pad));
    }
    out
}

#[cfg(test)]
mod tests {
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
}
