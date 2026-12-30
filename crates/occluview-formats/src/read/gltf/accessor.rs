//! Decode glTF accessors into typed vertex attributes and triangle indices.

use super::error::malformed;
use super::schema;
use crate::error::FormatError;

/// Resolve an accessor index or report it out of range.
fn accessor(doc: &schema::Document, index: usize) -> Result<&schema::Accessor, FormatError> {
    doc.accessors
        .get(index)
        .ok_or_else(|| malformed("accessor out of range"))
}

/// `POSITION` or `NORMAL` as `Vec<[f32; 3]>`; requires FLOAT VEC3.
pub(super) fn read_f32_vec3(
    doc: &schema::Document,
    acc_idx: usize,
    bin_chunk: &[u8],
) -> Result<Vec<[f32; 3]>, FormatError> {
    let acc = accessor(doc, acc_idx)?;
    if acc.component_type != 5126 {
        return Err(malformed(
            "FLOAT (5126) required, got an unsupported component_type",
        ));
    }
    if acc.element_type != "VEC3" {
        return Err(malformed("VEC3 required, got an unsupported element type"));
    }
    let bytes = read_accessor_elements(doc, acc, 12, bin_chunk)?;
    let mut out = Vec::with_capacity(acc.count);
    for i in 0..acc.count {
        let off = i * 12;
        let x = f32_at(&bytes[off..off + 4]);
        let y = f32_at(&bytes[off + 4..off + 8]);
        let z = f32_at(&bytes[off + 8..off + 12]);
        out.push([x, y, z]);
    }
    Ok(out)
}

/// Where element 0 of an accessor lies in the BIN chunk and how far apart elements are.
pub(super) fn element_layout(
    doc: &schema::Document,
    acc_idx: usize,
    bytes_per_elem: usize,
) -> (usize, usize) {
    let Ok(acc) = accessor(doc, acc_idx) else {
        return (0, bytes_per_elem);
    };
    let view = acc
        .buffer_view
        .and_then(|index| doc.buffer_views.get(index));
    let start = view
        .and_then(|view| view.byte_offset)
        .unwrap_or(0)
        .saturating_add(acc.byte_offset.unwrap_or(0));
    let stride = view
        .and_then(|view| view.byte_stride)
        .unwrap_or(bytes_per_elem);
    (start, stride)
}

/// `TEXCOORD_0` as `Vec<[f32; 2]>`: FLOAT VEC2, or normalized UBYTE/USHORT VEC2.
pub(super) fn read_texcoord(
    doc: &schema::Document,
    acc_idx: usize,
    bin_chunk: &[u8],
) -> Result<Vec<[f32; 2]>, FormatError> {
    let acc = accessor(doc, acc_idx)?;
    if acc.element_type != "VEC2" {
        return Err(malformed("VEC2 TEXCOORD_0 required"));
    }
    if matches!(acc.component_type, 5121 | 5123) && acc.normalized != Some(true) {
        return Err(malformed("integer TEXCOORD_0 must set normalized to true"));
    }
    match acc.component_type {
        5126 => {
            let bytes = read_accessor_elements(doc, acc, 8, bin_chunk)?;
            let mut out = Vec::with_capacity(acc.count);
            for i in 0..acc.count {
                let off = i * 8;
                let u = f32_at(bytes.get(off..off + 4).unwrap_or(&[0; 4]));
                let v = f32_at(bytes.get(off + 4..off + 8).unwrap_or(&[0; 4]));
                out.push([u, v]);
            }
            Ok(out)
        }
        5121 => {
            let bytes = read_accessor_elements(doc, acc, 2, bin_chunk)?;
            let mut out = Vec::with_capacity(acc.count);
            for i in 0..acc.count {
                let off = i * 2;
                let u = bytes.get(off).copied().unwrap_or(0);
                let v = bytes.get(off + 1).copied().unwrap_or(0);
                out.push([f32::from(u) / 255.0, f32::from(v) / 255.0]);
            }
            Ok(out)
        }
        5123 => {
            let bytes = read_accessor_elements(doc, acc, 4, bin_chunk)?;
            let mut out = Vec::with_capacity(acc.count);
            for i in 0..acc.count {
                let off = i * 4;
                let u = u16_at(bytes.get(off..off + 2).unwrap_or(&[0; 2]));
                let v = u16_at(bytes.get(off + 2..off + 4).unwrap_or(&[0; 2]));
                out.push([f32::from(u) / 65535.0, f32::from(v) / 65535.0]);
            }
            Ok(out)
        }
        _ => Err(malformed(
            "TEXCOORD_0 component_type not supported (use FLOAT/UBYTE/USHORT)",
        )),
    }
}

/// `COLOR_0` as `Vec<[u8; 4]>` from `FLOAT`, `UNSIGNED_BYTE` or normalized `UNSIGNED_SHORT`
/// components. FLOAT components are clamped to `0..=1` and scaled by 255, UBYTE components are
/// copied whatever `normalized` says, USHORT components are rounded from `0..=65535` to
/// `0..=255`, and a missing alpha is 255.
pub(super) fn read_color(
    doc: &schema::Document,
    acc_idx: usize,
    bin_chunk: &[u8],
) -> Result<Vec<[u8; 4]>, FormatError> {
    let acc = accessor(doc, acc_idx)?;
    let comp_per_elem: usize = match acc.element_type.as_str() {
        "VEC3" => 3,
        "VEC4" => 4,
        _ => {
            return Err(malformed("VEC3/VEC4 COLOR_0 required"));
        }
    };

    match acc.component_type {
        5126 => {
            let bytes = read_accessor_elements(doc, acc, comp_per_elem * 4, bin_chunk)?;
            #[expect(
                clippy::cast_sign_loss,
                reason = "the value is clamped to 0..=1 before scaling to 0..=255"
            )]
            let to_u8 = |f: f32| (f.clamp(0.0, 1.0) * 255.0) as u8;
            let mut out = Vec::with_capacity(acc.count);
            for i in 0..acc.count {
                let off = i * comp_per_elem * 4;
                let r = to_u8(f32_at(bytes.get(off..off + 4).unwrap_or(&[0; 4])));
                let g = to_u8(f32_at(bytes.get(off + 4..off + 8).unwrap_or(&[0; 4])));
                let b = to_u8(f32_at(bytes.get(off + 8..off + 12).unwrap_or(&[0; 4])));
                let a = if comp_per_elem == 4 {
                    to_u8(f32_at(bytes.get(off + 12..off + 16).unwrap_or(&[0; 4])))
                } else {
                    255
                };
                out.push([r, g, b, a]);
            }
            Ok(out)
        }
        5121 => {
            let bytes = read_accessor_elements(doc, acc, comp_per_elem, bin_chunk)?;
            let mut out = Vec::with_capacity(acc.count);
            for i in 0..acc.count {
                let off = i * comp_per_elem;
                let r = bytes[off];
                let g = bytes[off + 1];
                let b = bytes[off + 2];
                let a = if comp_per_elem == 4 {
                    bytes[off + 3]
                } else {
                    255
                };
                out.push([r, g, b, a]);
            }
            Ok(out)
        }
        5123 => {
            if acc.normalized != Some(true) {
                return Err(malformed("UNSIGNED_SHORT COLOR_0 must be normalized"));
            }
            let bytes = read_accessor_elements(doc, acc, comp_per_elem * 2, bin_chunk)?;
            Ok(bytes
                .chunks_exact(comp_per_elem * 2)
                .map(|element| {
                    let mut color = [255; 4];
                    for (channel, pair) in color.iter_mut().zip(element.as_chunks::<2>().0) {
                        let value = (u32::from(u16::from_le_bytes(*pair)) * 255 + 32_767) / 65_535;
                        *channel = u8::try_from(value).unwrap_or(u8::MAX);
                    }
                    color
                })
                .collect())
        }
        _ => Err(malformed(
            "COLOR_0 component_type not supported (FLOAT, UNSIGNED_BYTE or UNSIGNED_SHORT only)",
        )),
    }
}

/// Read an index accessor as `Vec<u32>` (UINT, USHORT or UBYTE).
pub(super) fn read_indices(
    doc: &schema::Document,
    acc_idx: usize,
    bin_chunk: &[u8],
) -> Result<Vec<u32>, FormatError> {
    let acc = accessor(doc, acc_idx)?;
    // Must be SCALAR: a 4-byte stride over 12-byte elements yields wrong indices.
    if acc.element_type != "SCALAR" {
        return Err(malformed(
            "index accessor must be SCALAR, got an unsupported element type",
        ));
    }
    let bytes_per = match acc.component_type {
        5125 => 4,
        5123 => 2,
        5121 => 1,
        _ => {
            return Err(malformed("index component_type not supported"));
        }
    };
    let bytes = read_accessor_elements(doc, acc, bytes_per, bin_chunk)?;
    let mut out = Vec::with_capacity(acc.count);
    for i in 0..acc.count {
        let off = i * bytes_per;
        let v = if bytes_per == 4 {
            u32_at(bytes.get(off..off + 4).unwrap_or(&[0; 4]))
        } else if bytes_per == 2 {
            u32::from(u16_at(bytes.get(off..off + 2).unwrap_or(&[0; 2])))
        } else {
            u32::from(*bytes.get(off).unwrap_or(&0))
        };
        out.push(v);
    }
    Ok(out)
}

fn u16_at(b: &[u8]) -> u16 {
    let arr: [u8; 2] = b.try_into().unwrap_or([0; 2]);
    u16::from_le_bytes(arr)
}

fn u32_at(b: &[u8]) -> u32 {
    let arr: [u8; 4] = b.try_into().unwrap_or([0; 4]);
    u32::from_le_bytes(arr)
}

/// Copy `acc.count` elements from the BIN chunk, honoring the view and accessor
/// byte offsets and the view stride. The result is tightly packed; FLOAT
/// components must be finite and every range is checked before any read.
fn read_accessor_elements(
    doc: &schema::Document,
    acc: &schema::Accessor,
    bytes_per_elem: usize,
    bin_chunk: &[u8],
) -> Result<Vec<u8>, FormatError> {
    let view_idx = acc
        .buffer_view
        .ok_or_else(|| malformed("accessor has no bufferView"))?;
    let view = doc
        .buffer_views
        .get(view_idx)
        .ok_or_else(|| malformed("buffer_view out of range"))?;
    let buffer = doc
        .buffers
        .get(view.buffer)
        .ok_or_else(|| malformed("buffer out of range"))?;
    // Only the embedded GLB BIN chunk is supported: buffer 0 with no URI.
    if view.buffer != 0 || buffer.uri.is_some() {
        return Err(malformed(
            "external buffer URIs not supported in v1 (GLB only)",
        ));
    }

    let stride = view.byte_stride.unwrap_or(bytes_per_elem);
    if stride < bytes_per_elem {
        return Err(malformed(
            "accessor stride is smaller than its element size",
        ));
    }
    let view_start = view.byte_offset.unwrap_or(0);
    let view_end = view_start
        .checked_add(view.byte_length as usize)
        .ok_or_else(|| malformed("buffer view byte range overflows"))?;
    if view_end > buffer.byte_length as usize {
        return Err(malformed("buffer view extends past its declared buffer"));
    }
    if view_end > bin_chunk.len() {
        return Err(FormatError::Truncated {
            format: "glTF",
            expected: view_end,
            got: bin_chunk.len(),
        });
    }
    let accessor_offset = acc.byte_offset.unwrap_or(0);
    let start = view_start
        .checked_add(accessor_offset)
        .ok_or_else(|| malformed("accessor byte offset overflows"))?;
    let span = acc
        .count
        .checked_mul(bytes_per_elem)
        .ok_or_else(|| malformed("accessor count times element size overflows"))?;
    let source_span = if acc.count == 0 {
        0
    } else {
        (acc.count - 1)
            .checked_mul(stride)
            .and_then(|bytes| bytes.checked_add(bytes_per_elem))
            .ok_or_else(|| malformed("accessor count times stride overflows"))?
    };
    let accessor_end = accessor_offset
        .checked_add(source_span)
        .ok_or_else(|| malformed("accessor byte range overflows"))?;
    if accessor_end > view.byte_length as usize {
        return Err(malformed("accessor extends past its buffer view"));
    }
    let mut out = Vec::with_capacity(span);
    for i in 0..acc.count {
        let off = start + i * stride;
        out.extend_from_slice(bin_chunk.get(off..off + bytes_per_elem).ok_or_else(|| {
            FormatError::Truncated {
                format: "glTF",
                expected: off + bytes_per_elem,
                got: bin_chunk.len(),
            }
        })?);
    }
    if acc.component_type == 5126 {
        let components_per_element = (bytes_per_elem / 4).max(1);
        for (chunk_index, component) in out.as_chunks::<4>().0.iter().enumerate() {
            let element = chunk_index / components_per_element;
            let component_offset = (chunk_index % components_per_element) * 4;
            let offset = start + element * stride + component_offset;
            crate::finite_coordinate(f32::from_le_bytes(*component), "glTF", offset)?;
        }
    }
    Ok(out)
}

fn f32_at(b: &[u8]) -> f32 {
    let arr: [u8; 4] = b.try_into().unwrap_or([0; 4]);
    f32::from_le_bytes(arr)
}

#[cfg(test)]
mod tests;
