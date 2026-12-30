//! Versioned single-instance request envelope and acknowledgements for the pipe, socket,
//! and disk transports.

#[cfg(unix)]
use std::os::unix::ffi::{OsStrExt, OsStringExt};
#[cfg(windows)]
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

use super::{Context as _, OpenRequest, Result, SingleInstanceError};

macro_rules! request_error {
    ($($arg:tt)*) => {
        return Err(SingleInstanceError::request(format!($($arg)*)))
    };
}

const REQUEST_MAGIC: &[u8; 4] = b"OCVQ";

const REQUEST_VERSION_PATHS_ONLY: u16 = 1;

const REQUEST_VERSION_WITH_TOKEN: u16 = 2;

const REQUEST_VERSION_NATIVE_PATHS_ONLY: u16 = 3;

const REQUEST_VERSION_NATIVE_PATHS_WITH_TOKEN: u16 = 4;

#[cfg(unix)]
const NATIVE_PATH_CODEC_UNIX_BYTES: u8 = 1;

#[cfg(windows)]
const NATIVE_PATH_CODEC_WINDOWS_UTF16LE: u8 = 2;

/// Reserved, path-free capability probe. Older readers reject version zero.
pub(super) const CAPABILITY_PROBE: [u8; REQUEST_HEADER_BYTES] =
    [b'O', b'C', b'V', b'Q', 0, 0, 0, 0, 0, 0, 0, 0];

/// Reply to a path-free capability probe; the probe is never queued.
pub(super) const CAPABILITY_ACK: [u8; 8] = *b"OCVA\x01\x00\x01\x00";

/// Reply to a native-path request after it has been parsed and queued.
pub(super) const OPEN_REQUEST_ACK: [u8; 8] = *b"OCVA\x01\x00\x02\x00";

const FALLBACK_ACK_MAGIC: &[u8; 4] = b"OCFA";

const FALLBACK_ACK_HEADER_BYTES: usize = 8;

pub(super) const MAX_REQUEST_PATHS: usize = 128;

pub(super) const MAX_REQUEST_BYTES: usize = 256 * 1024;

const REQUEST_HEADER_BYTES: usize = 12;

const MAX_TOKEN_BYTES: usize = 4096;

/// Byte width of a little-endian length prefix.
const LENGTH_PREFIX_BYTES: usize = 4;

/// Index of the last byte in a little-endian length prefix.
const LENGTH_PREFIX_LAST_BYTE: usize = 3;

/// Offset of the request version field.
const REQUEST_VERSION_OFFSET: usize = 4;

/// End offset of the request version field.
const REQUEST_VERSION_END: usize = 6;

/// Offset of the request path count field.
const PATH_COUNT_OFFSET: usize = 6;

/// Offset of the request payload length field.
const PAYLOAD_LENGTH_OFFSET: usize = 8;

/// Byte length of the fallback acknowledgement kind tag.
const FALLBACK_KIND_BYTES: usize = 8;

/// Offset of the acknowledgement payload after the fallback magic.
const FALLBACK_KIND_OFFSET: usize = 4;

pub(super) fn serialize_request(request: &OpenRequest) -> Result<Vec<u8>> {
    if request.paths.len() > MAX_REQUEST_PATHS {
        request_error!(
            "single-instance request has {} paths; max is {}",
            request.paths.len(),
            MAX_REQUEST_PATHS
        );
    }

    let mut payload = Vec::new();
    let native_paths = append_paths(&mut payload, &request.paths)?;

    // Text-path requests without a token keep the v1 layout.
    let version = match request.activation_token.as_deref() {
        Some(token) => {
            append_activation_token(&mut payload, token)?;
            if native_paths {
                REQUEST_VERSION_NATIVE_PATHS_WITH_TOKEN
            } else {
                REQUEST_VERSION_WITH_TOKEN
            }
        }
        None if native_paths => REQUEST_VERSION_NATIVE_PATHS_ONLY,
        None => REQUEST_VERSION_PATHS_ONLY,
    };

    let total_len = REQUEST_HEADER_BYTES
        .checked_add(payload.len())
        .context("single-instance request length overflow")?;
    if total_len > MAX_REQUEST_BYTES {
        request_error!("single-instance request is {total_len} bytes; max is {MAX_REQUEST_BYTES}");
    }

    let mut request_bytes = Vec::with_capacity(total_len);
    request_bytes.extend_from_slice(REQUEST_MAGIC);
    request_bytes.extend_from_slice(&version.to_le_bytes());
    request_bytes.extend_from_slice(
        &u16::try_from(request.paths.len())
            .context("single-instance request path count exceeds u16")?
            .to_le_bytes(),
    );
    request_bytes.extend_from_slice(
        &u32::try_from(payload.len())
            .context("single-instance request payload exceeds u32")?
            .to_le_bytes(),
    );
    request_bytes.extend_from_slice(&payload);
    Ok(request_bytes)
}

fn append_paths(payload: &mut Vec<u8>, paths: &[PathBuf]) -> Result<bool> {
    let native_paths = paths_need_native_encoding(paths);
    if native_paths {
        payload.push(native_path_codec_tag()?);
    }
    for path in paths {
        let text_path = if native_paths {
            None
        } else {
            let text = path
                .to_str()
                .context("single-instance path is not valid Unicode")?;
            validate_request_text(text, "path")?;
            Some(text)
        };
        let encoded_path_len = match text_path {
            Some(text) => text.len(),
            None => native_path_encoded_len(path)?,
        };
        let len = u32::try_from(encoded_path_len).context("request path length exceeds u32")?;
        let path_payload_len = LENGTH_PREFIX_BYTES
            .checked_add(encoded_path_len)
            .context("single-instance request path payload length overflow")?;
        let next_payload_len = checked_payload_len(payload.len(), path_payload_len)?;
        payload.extend_from_slice(&len.to_le_bytes());
        if let Some(text) = text_path {
            payload.extend_from_slice(text.as_bytes());
        } else {
            // Check the envelope budget before building validation buffers.
            validate_native_path(path)?;
            let native_bytes = encode_native_path(path)?;
            if native_bytes.len() != encoded_path_len {
                request_error!("native single-instance path length changed while encoding");
            }
            payload.extend_from_slice(&native_bytes);
        }
        debug_assert_eq!(payload.len(), next_payload_len);
    }
    Ok(native_paths)
}

fn append_activation_token(payload: &mut Vec<u8>, token: &str) -> Result<()> {
    validate_request_text(token, "activation token")?;
    let bytes = token.as_bytes();
    if bytes.len() > MAX_TOKEN_BYTES {
        request_error!(
            "single-instance activation token is {} bytes; max is {MAX_TOKEN_BYTES}",
            bytes.len()
        );
    }
    let len = u32::try_from(bytes.len()).context("activation token length exceeds u32")?;
    let token_payload_len = LENGTH_PREFIX_BYTES
        .checked_add(bytes.len())
        .context("single-instance activation token length overflow")?;
    let next_payload_len = checked_payload_len(payload.len(), token_payload_len)?;
    payload.extend_from_slice(&len.to_le_bytes());
    payload.extend_from_slice(bytes);
    debug_assert_eq!(payload.len(), next_payload_len);
    Ok(())
}

fn checked_payload_len(payload_len: usize, addition: usize) -> Result<usize> {
    let next_payload_len = payload_len
        .checked_add(addition)
        .context("single-instance request payload length overflow")?;
    let total_len = REQUEST_HEADER_BYTES
        .checked_add(next_payload_len)
        .context("single-instance request length overflow")?;
    if total_len > MAX_REQUEST_BYTES {
        request_error!("single-instance request is {total_len} bytes; max is {MAX_REQUEST_BYTES}");
    }
    Ok(next_payload_len)
}

fn paths_need_native_encoding(paths: &[PathBuf]) -> bool {
    paths.iter().any(|path| path.to_str().is_none())
}

pub(super) fn request_needs_native_encoding(request: &OpenRequest) -> bool {
    paths_need_native_encoding(&request.paths)
}

pub(super) fn is_capability_probe(bytes: &[u8]) -> bool {
    bytes == CAPABILITY_PROBE.as_slice()
}

pub(super) fn is_native_request(bytes: &[u8]) -> bool {
    bytes.starts_with(REQUEST_MAGIC)
        && bytes.len() >= REQUEST_VERSION_END
        && matches!(
            u16::from_le_bytes([
                bytes[REQUEST_VERSION_OFFSET],
                bytes[REQUEST_VERSION_OFFSET + 1],
            ]),
            REQUEST_VERSION_NATIVE_PATHS_ONLY | REQUEST_VERSION_NATIVE_PATHS_WITH_TOKEN
        )
}

pub(super) fn serialize_fallback_ack(kind: [u8; FALLBACK_KIND_BYTES], nonce: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(FALLBACK_ACK_HEADER_BYTES + nonce.len());
    bytes.extend_from_slice(FALLBACK_ACK_MAGIC);
    bytes.extend_from_slice(&kind[FALLBACK_KIND_OFFSET..]);
    bytes.extend_from_slice(nonce.as_bytes());
    bytes
}

pub(super) fn is_fallback_ack(bytes: &[u8], kind: [u8; FALLBACK_KIND_BYTES], nonce: &str) -> bool {
    bytes.len() == FALLBACK_ACK_HEADER_BYTES + nonce.len()
        && bytes.starts_with(FALLBACK_ACK_MAGIC)
        && bytes.get(FALLBACK_KIND_OFFSET..FALLBACK_ACK_HEADER_BYTES)
            == Some(&kind[FALLBACK_KIND_OFFSET..])
        && bytes.get(FALLBACK_ACK_HEADER_BYTES..) == Some(nonce.as_bytes())
}

pub(super) fn parse_request(bytes: &[u8]) -> Result<OpenRequest> {
    if bytes.len() > MAX_REQUEST_BYTES {
        request_error!("single-instance request exceeds the byte limit");
    }
    if bytes.starts_with(REQUEST_MAGIC) {
        parse_enveloped_request(bytes)
    } else {
        parse_legacy_request(bytes)
    }
}

fn parse_enveloped_request(bytes: &[u8]) -> Result<OpenRequest> {
    let (path_count, native_paths) = parse_header(bytes)?;
    let mut cursor = REQUEST_HEADER_BYTES;
    let version = request_version(bytes);
    if native_paths {
        let codec = *bytes
            .get(cursor)
            .context("single-instance request is missing its native path codec")?;
        cursor += 1;
        let expected_codec = native_path_codec_tag()?;
        if codec != expected_codec {
            request_error!(
                "single-instance native path codec does not match this operating system"
            );
        }
    }
    let paths = parse_paths(bytes, &mut cursor, path_count, native_paths)?;

    let activation_token = if matches!(
        version,
        REQUEST_VERSION_WITH_TOKEN | REQUEST_VERSION_NATIVE_PATHS_WITH_TOKEN
    ) {
        Some(parse_token(bytes, &mut cursor)?)
    } else {
        None
    };

    if cursor != bytes.len() {
        request_error!("single-instance request has trailing bytes");
    }

    Ok(OpenRequest {
        paths,
        activation_token,
    })
}

fn parse_header(bytes: &[u8]) -> Result<(usize, bool)> {
    if bytes.len() < REQUEST_HEADER_BYTES {
        request_error!(
            "single-instance request header truncated: {} < {}",
            bytes.len(),
            REQUEST_HEADER_BYTES
        );
    }
    if &bytes[..REQUEST_MAGIC.len()] != REQUEST_MAGIC {
        request_error!("single-instance request magic mismatch");
    }

    let version = request_version(bytes);
    if !matches!(
        version,
        REQUEST_VERSION_PATHS_ONLY
            | REQUEST_VERSION_WITH_TOKEN
            | REQUEST_VERSION_NATIVE_PATHS_ONLY
            | REQUEST_VERSION_NATIVE_PATHS_WITH_TOKEN
    ) {
        request_error!("single-instance request version {version} is unsupported");
    }

    let path_count =
        u16::from_le_bytes([bytes[PATH_COUNT_OFFSET], bytes[PATH_COUNT_OFFSET + 1]]) as usize;
    if path_count > MAX_REQUEST_PATHS {
        request_error!(
            "single-instance request has {path_count} paths; max is {MAX_REQUEST_PATHS}"
        );
    }

    let payload_len = u32::from_le_bytes([
        bytes[PAYLOAD_LENGTH_OFFSET],
        bytes[PAYLOAD_LENGTH_OFFSET + 1],
        bytes[PAYLOAD_LENGTH_OFFSET + 2],
        bytes[PAYLOAD_LENGTH_OFFSET + LENGTH_PREFIX_LAST_BYTE],
    ]) as usize;
    let total_len = REQUEST_HEADER_BYTES
        .checked_add(payload_len)
        .context("single-instance request payload length overflow")?;
    if total_len != bytes.len() {
        request_error!(
            "single-instance request length mismatch: header says {total_len}, actual {}",
            bytes.len()
        );
    }
    if total_len > MAX_REQUEST_BYTES {
        request_error!("single-instance request is {total_len} bytes; max is {MAX_REQUEST_BYTES}");
    }

    let native_paths = matches!(
        version,
        REQUEST_VERSION_NATIVE_PATHS_ONLY | REQUEST_VERSION_NATIVE_PATHS_WITH_TOKEN
    );
    Ok((path_count, native_paths))
}

fn request_version(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([
        bytes[REQUEST_VERSION_OFFSET],
        bytes[REQUEST_VERSION_OFFSET + 1],
    ])
}

fn parse_paths(
    bytes: &[u8],
    cursor: &mut usize,
    path_count: usize,
    native_paths: bool,
) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::with_capacity(path_count);
    for _ in 0..path_count {
        let len_end = cursor
            .checked_add(LENGTH_PREFIX_BYTES)
            .context("single-instance request path length overflow")?;
        if len_end > bytes.len() {
            request_error!("single-instance request truncated before path length");
        }
        let path_len = u32::from_le_bytes([
            bytes[*cursor],
            bytes[*cursor + 1],
            bytes[*cursor + 2],
            bytes[*cursor + LENGTH_PREFIX_LAST_BYTE],
        ]) as usize;
        *cursor = len_end;
        let path_end = cursor
            .checked_add(path_len)
            .context("single-instance request path bytes overflow")?;
        if path_end > bytes.len() {
            request_error!("single-instance request truncated inside path payload");
        }
        if native_paths {
            let path = decode_native_path(&bytes[*cursor..path_end])?;
            validate_native_path(&path)?;
            paths.push(path);
        } else {
            let text = std::str::from_utf8(&bytes[*cursor..path_end])
                .context("single-instance request path is not valid utf-8")?;
            validate_request_text(text, "path")?;
            paths.push(PathBuf::from(text));
        }
        *cursor = path_end;
    }
    Ok(paths)
}

fn parse_token(bytes: &[u8], cursor: &mut usize) -> Result<String> {
    let len_end = cursor
        .checked_add(LENGTH_PREFIX_BYTES)
        .context("single-instance request token length overflow")?;
    if len_end > bytes.len() {
        request_error!("single-instance request truncated before token length");
    }
    let token_len = u32::from_le_bytes([
        bytes[*cursor],
        bytes[*cursor + 1],
        bytes[*cursor + 2],
        bytes[*cursor + LENGTH_PREFIX_LAST_BYTE],
    ]) as usize;
    *cursor = len_end;
    if token_len > MAX_TOKEN_BYTES {
        request_error!(
            "single-instance activation token is {token_len} bytes; max is {MAX_TOKEN_BYTES}"
        );
    }
    let token_end = cursor
        .checked_add(token_len)
        .context("single-instance request token bytes overflow")?;
    if token_end > bytes.len() {
        request_error!("single-instance request truncated inside token payload");
    }
    let text = std::str::from_utf8(&bytes[*cursor..token_end])
        .context("single-instance request token is not valid utf-8")?;
    validate_request_text(text, "activation token")?;
    *cursor = token_end;
    Ok(text.to_string())
}

fn parse_legacy_request(bytes: &[u8]) -> Result<OpenRequest> {
    let text = std::str::from_utf8(bytes).context("legacy single-instance request is not utf-8")?;
    let mut paths = Vec::new();
    // A path keeps its own spaces; only the newline separates two of them.
    for line in text.lines().filter(|line| !line.is_empty()) {
        if paths.len() >= MAX_REQUEST_PATHS {
            request_error!("legacy single-instance request exceeds the path limit");
        }
        validate_request_text(line, "path")?;
        paths.push(PathBuf::from(line));
    }
    Ok(OpenRequest {
        paths,
        activation_token: None,
    })
}

fn validate_request_text(text: &str, kind: &str) -> Result<()> {
    if text.is_empty() {
        request_error!("single-instance request {kind} is empty");
    }
    if text.chars().any(char::is_control) {
        request_error!("single-instance request {kind} contains control characters");
    }
    Ok(())
}

fn validate_native_path(path: &std::path::Path) -> Result<()> {
    let text = path.to_string_lossy();
    validate_request_text(&text, "path")
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "unsupported targets return an error from this codec helper"
)]
fn native_path_codec_tag() -> Result<u8> {
    #[cfg(unix)]
    {
        Ok(NATIVE_PATH_CODEC_UNIX_BYTES)
    }
    #[cfg(windows)]
    {
        Ok(NATIVE_PATH_CODEC_WINDOWS_UTF16LE)
    }
    #[cfg(not(any(unix, windows)))]
    {
        request_error!("native single-instance paths are unsupported on this operating system")
    }
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "unsupported targets return an error from this codec helper"
)]
fn encode_native_path(path: &std::path::Path) -> Result<Vec<u8>> {
    #[cfg(unix)]
    {
        Ok(path.as_os_str().as_bytes().to_vec())
    }
    #[cfg(windows)]
    {
        let units = path.as_os_str().encode_wide();
        let mut bytes = Vec::new();
        for unit in units {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        Ok(bytes)
    }
    #[cfg(not(any(unix, windows)))]
    {
        // Path is unused on unsupported targets.
        let _ = path;
        request_error!("native single-instance paths are unsupported on this operating system")
    }
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Windows branch can overflow and unsupported targets return an error"
)]
fn native_path_encoded_len(path: &std::path::Path) -> Result<usize> {
    #[cfg(unix)]
    {
        Ok(path.as_os_str().as_bytes().len())
    }
    #[cfg(windows)]
    {
        path.as_os_str()
            .encode_wide()
            .count()
            .checked_mul(2)
            .context("native single-instance path length overflow")
    }
    #[cfg(not(any(unix, windows)))]
    {
        // Path is unused on unsupported targets.
        let _ = path;
        request_error!("native single-instance paths are unsupported on this operating system")
    }
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "unsupported targets return an error from this codec helper"
)]
fn decode_native_path(bytes: &[u8]) -> Result<PathBuf> {
    #[cfg(unix)]
    {
        Ok(PathBuf::from(std::ffi::OsString::from_vec(bytes.to_vec())))
    }
    #[cfg(windows)]
    {
        if !bytes.len().is_multiple_of(2) {
            request_error!("single-instance UTF-16 path has an odd byte length");
        }
        let units = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>();
        Ok(PathBuf::from(std::ffi::OsString::from_wide(&units)))
    }
    #[cfg(not(any(unix, windows)))]
    {
        // Bytes are unused on unsupported targets.
        let _ = bytes;
        request_error!("native single-instance paths are unsupported on this operating system")
    }
}

#[cfg(test)]
mod tests;
