//! GLB container splitter: JSON bytes plus the optional BIN chunk.

use super::error::malformed;
use crate::error::FormatError;

pub(super) const MAGIC: &[u8; 4] = b"glTF";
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
mod tests;
