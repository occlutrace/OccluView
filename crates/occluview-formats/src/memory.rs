//! Peak-memory estimates and admission checks for format imports.

use crate::error::FormatError;
use crate::probe::FormatKind;

/// Maximum estimated bytes for a scene and its active import (2 GiB).
pub const SCENE_IMPORT_MEMORY_BUDGET_BYTES: u64 = 2 << 30;

pub(crate) fn estimate_file_peak_bytes(
    kind: FormatKind,
    bytes: &[u8],
    reserved_bytes: u64,
) -> Result<u64, FormatError> {
    let source_bytes = byte_count(bytes.len());
    let geometry_limit = occluview_core::MeshBuilder::MAX_GEOMETRY_BYTES_PER_INPUT_BYTE;
    let parser_bytes = match kind {
        FormatKind::Stl => crate::stl::estimate_peak_bytes(bytes)?,
        FormatKind::Ply => {
            let input_growth = source_bytes.saturating_mul(geometry_limit.saturating_add(2));
            check_estimate(reserved_bytes.saturating_add(input_growth))?;
            let declared = crate::ply::estimate_declared_bytes(bytes).unwrap_or(0);
            input_growth.max(source_bytes.saturating_add(declared))
        }
        FormatKind::Obj => crate::obj::estimate_peak_bytes(bytes),
        FormatKind::Off => source_bytes.saturating_mul(geometry_limit.saturating_add(2)),
        FormatKind::Gltf => crate::gltf::estimate_peak_bytes(bytes, reserved_bytes)?,

        FormatKind::Threemf => source_bytes,
    };
    let texture_bytes = if may_decode_texture(kind, bytes) {
        crate::texture_decode::MAX_TEXTURE_RGBA_BYTES.saturating_mul(2)
    } else {
        0
    };
    Ok(parser_bytes.saturating_add(texture_bytes))
}

pub(crate) fn estimate_companion_peak_bytes(kind: FormatKind, _bytes: &[u8]) -> u64 {
    if matches!(kind, FormatKind::Obj | FormatKind::Ply) {
        crate::companions::MAX_COMPANION_IMAGE_BYTES
            .saturating_add(crate::texture_decode::MAX_TEXTURE_RGBA_BYTES.saturating_mul(2))
    } else {
        0
    }
}

pub(crate) fn check_estimate(estimated_bytes: u64) -> Result<(), FormatError> {
    if estimated_bytes > SCENE_IMPORT_MEMORY_BUDGET_BYTES {
        return Err(FormatError::MemoryBudgetExceeded {
            estimated_bytes,
            limit: SCENE_IMPORT_MEMORY_BUDGET_BYTES,
        });
    }
    Ok(())
}

fn may_decode_texture(kind: FormatKind, bytes: &[u8]) -> bool {
    match kind {
        FormatKind::Stl | FormatKind::Off | FormatKind::Threemf | FormatKind::Obj => false,
        FormatKind::Ply => {
            contains_ignore_ascii_case(bytes, b"OccluViewTexture")
                && crate::ply::may_have_uvs(bytes)
        }
        FormatKind::Gltf => {
            let Ok((json, _)) = crate::gltf::glb::split(bytes) else {
                return false;
            };
            contains_json_key(json, &[b"images", b"textures"])
        }
    }
}

#[cfg(test)]
fn contains(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|window| window == needle)
}

fn contains_ignore_ascii_case(bytes: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && bytes
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle))
}

fn contains_json_key(bytes: &[u8], keys: &[&[u8]]) -> bool {
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'"' {
            index += 1;
            continue;
        }
        index += 1;
        let mut decoded = [0_u8; 16];
        let mut length = 0usize;
        let mut too_long = false;
        let mut closed = false;
        while index < bytes.len() {
            let byte = bytes[index];
            index += 1;
            if byte == b'"' {
                closed = true;
                break;
            }
            let value = if byte == b'\\' {
                let Some(&escape) = bytes.get(index) else {
                    return false;
                };
                index += 1;
                match escape {
                    b'"' | b'\\' | b'/' => escape,
                    b'b' => 0x08,
                    b'f' => 0x0c,
                    b'n' => b'\n',
                    b'r' => b'\r',
                    b't' => b'\t',
                    b'u' => {
                        let Some(end) = index.checked_add(4) else {
                            return false;
                        };
                        let Some(hex) = bytes.get(index..end) else {
                            return false;
                        };
                        index = end;
                        let mut code = 0_u32;
                        for &digit in hex {
                            let Some(nibble) = hex_nibble(digit) else {
                                return false;
                            };
                            code = (code << 4) | u32::from(nibble);
                        }
                        if code <= 0x7f {
                            u8::try_from(code).unwrap_or(0xff)
                        } else {
                            0xff
                        }
                    }
                    _ => return false,
                }
            } else {
                byte
            };
            if length < decoded.len() {
                decoded[length] = value;
                length += 1;
            } else {
                too_long = true;
            }
        }
        if !closed {
            return false;
        }
        let matches = !too_long
            && keys
                .iter()
                .any(|key| key.len() == length && *key == &decoded[..length]);
        if matches {
            let mut next = index;
            while bytes.get(next).is_some_and(u8::is_ascii_whitespace) {
                next += 1;
            }
            if bytes.get(next) == Some(&b':') {
                return true;
            }
        }
    }
    false
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn byte_count(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn companion_formats_reserve_compressed_and_decoded_image_memory() {
        let obj = b"v 0 0 0\nvt 0.5 0.5\n";
        let obj_peak = estimate_file_peak_bytes(FormatKind::Obj, obj, 0).expect("OBJ estimate");
        assert!(obj_peak < 1024 * 1024);
        assert!(
            estimate_companion_peak_bytes(FormatKind::Obj, obj)
                >= crate::companions::MAX_COMPANION_IMAGE_BYTES.saturating_add(
                    crate::texture_decode::MAX_TEXTURE_RGBA_BYTES.saturating_mul(2)
                ),
            "path-aware companion decoding must be inside the import estimate"
        );
        let untextured_obj = estimate_file_peak_bytes(FormatKind::Obj, b"v 0 0 0\n", 0)
            .expect("untextured OBJ estimate");
        assert!(untextured_obj < 1024 * 1024);
        assert!(
            estimate_companion_peak_bytes(FormatKind::Obj, b"v 0 0 0\n")
                >= crate::companions::MAX_COMPANION_IMAGE_BYTES.saturating_add(
                    crate::texture_decode::MAX_TEXTURE_RGBA_BYTES.saturating_mul(2)
                )
        );
    }

    #[test]
    fn same_stem_ply_companions_do_not_require_a_texture_file_header() {
        let ply = b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nproperty float s\nproperty float t\nend_header\n0 0 0 0 0\n";
        assert!(!contains(ply, b"TextureFile"));
        assert!(crate::ply::may_have_uvs(ply));
        let reserve = crate::companions::MAX_COMPANION_IMAGE_BYTES
            .saturating_add(crate::texture_decode::MAX_TEXTURE_RGBA_BYTES.saturating_mul(2));
        assert_eq!(estimate_companion_peak_bytes(FormatKind::Ply, ply), reserve);
        assert_eq!(
            estimate_companion_peak_bytes(FormatKind::Ply, b"ply\n"),
            reserve
        );
        assert_eq!(estimate_companion_peak_bytes(FormatKind::Stl, ply), 0);
    }

    #[test]
    fn embedded_texture_comment_case_does_not_change_the_ply_estimate() {
        let lower = b"ply\nformat ascii 1.0\ncomment occluviewtextureformat png\ncomment occluviewtexturebase64 QUJD\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nproperty float s\nproperty float t\nend_header\n0 0 0 0 0\n";
        let upper = b"ply\nformat ascii 1.0\ncomment OccluViewTextureFormat png\ncomment OccluViewTextureBase64 QUJD\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nproperty float s\nproperty float t\nend_header\n0 0 0 0 0\n";
        assert_eq!(
            estimate_file_peak_bytes(FormatKind::Ply, lower, 0).expect("lowercase estimate"),
            estimate_file_peak_bytes(FormatKind::Ply, upper, 0).expect("uppercase estimate"),
            "comment keys are case-insensitive, so both headers need the texture reserve"
        );
    }

    #[test]
    fn escaped_json_texture_keys_still_reserve_texture_workspace() {
        fn glb_with_json(json: &[u8]) -> Vec<u8> {
            let padding = (4 - json.len() % 4) % 4;
            let json_length = json.len() + padding;
            let total = 12 + 8 + json_length;
            let mut glb = Vec::new();
            glb.extend_from_slice(b"glTF");
            glb.extend_from_slice(&2u32.to_le_bytes());
            glb.extend_from_slice(&u32::try_from(total).expect("length").to_le_bytes());
            glb.extend_from_slice(&u32::try_from(json_length).expect("length").to_le_bytes());
            glb.extend_from_slice(&crate::gltf::glb::JSON_CHUNK_TYPE.to_le_bytes());
            glb.extend_from_slice(json);
            glb.extend(std::iter::repeat_n(b' ', padding));
            glb
        }
        let plain = glb_with_json(br#"{"asset":{"version":"2.0"},"images":[],"textures":[]}"#);
        let escaped =
            glb_with_json(br#"{"asset":{"version":"2.0"},"\u0069mages":[],"text\u0075res":[]}"#);
        let reserve = crate::texture_decode::MAX_TEXTURE_RGBA_BYTES.saturating_mul(2);
        let plain_estimate =
            estimate_file_peak_bytes(FormatKind::Gltf, &plain, 0).expect("plain estimate");
        let escaped_estimate =
            estimate_file_peak_bytes(FormatKind::Gltf, &escaped, 0).expect("escaped estimate");
        assert!(plain_estimate >= reserve);
        assert!(
            escaped_estimate >= reserve,
            "escaped texture keys must reserve texture workspace: {escaped_estimate} < {reserve}"
        );
    }
}
