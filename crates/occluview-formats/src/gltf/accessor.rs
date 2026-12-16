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
        return Err(malformed(&format!(
            "FLOAT (5126) required, got component_type {}",
            acc.component_type
        )));
    }
    if acc.element_type != "VEC3" {
        return Err(malformed(&format!(
            "VEC3 required, got type {}",
            acc.element_type
        )));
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

/// `TEXCOORD_0` as `Vec<[f32; 2]>`: FLOAT VEC2, or normalized UBYTE/USHORT VEC2.
pub(super) fn read_texcoord(
    doc: &schema::Document,
    acc_idx: usize,
    bin_chunk: &[u8],
) -> Result<Vec<[f32; 2]>, FormatError> {
    let acc = accessor(doc, acc_idx)?;
    if acc.element_type != "VEC2" {
        return Err(malformed(&format!(
            "VEC2 TEXCOORD_0 required, got type {}",
            acc.element_type
        )));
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
        other => Err(malformed(&format!(
            "TEXCOORD_0 component_type {other} not supported (use FLOAT/UBYTE/USHORT)"
        ))),
    }
}

/// `COLOR_0` as `Vec<[u8; 4]>`; only `FLOAT` and `UNSIGNED_BYTE` components are
/// accepted. FLOAT components are clamped to `0..=1` and scaled by 255, UBYTE
/// components are copied, a missing alpha is 255, and `normalized` is ignored.
pub(super) fn read_color(
    doc: &schema::Document,
    acc_idx: usize,
    bin_chunk: &[u8],
) -> Result<Vec<[u8; 4]>, FormatError> {
    let acc = accessor(doc, acc_idx)?;
    let comp_per_elem: usize = match acc.element_type.as_str() {
        "VEC3" => 3,
        "VEC4" => 4,
        other => {
            return Err(malformed(&format!(
                "VEC3/VEC4 COLOR_0 required, got {other}"
            )));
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
        other => Err(malformed(&format!(
            "COLOR_0 component_type {other} not supported (FLOAT or UNSIGNED_BYTE only)"
        ))),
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
        return Err(malformed(&format!(
            "index accessor must be SCALAR, not {}",
            acc.element_type
        )));
    }
    let bytes_per = match acc.component_type {
        5125 => 4,
        5123 => 2,
        5121 => 1,
        other => {
            return Err(malformed(&format!(
                "index component_type {other} not supported"
            )));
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
mod tests {
    use super::*;
    use crate::gltf::schema;

    fn accessor_document() -> schema::Document {
        serde_json::from_str(
            r#"{"accessors":[{"bufferView":0,"count":3,"type":"VEC3","componentType":5126}],
                "bufferViews":[{"buffer":0,"byteLength":36}],
                "buffers":[{"byteLength":36}]}"#,
        )
        .expect("document")
    }

    fn single_accessor_document(element_type: &str, component_type: u32) -> schema::Document {
        serde_json::from_value(serde_json::json!({
            "accessors": [{
                "count": 1,
                "type": element_type,
                "componentType": component_type
            }]
        }))
        .expect("document")
    }

    #[test]
    fn accessor_range_rejects_offset_overflow() {
        let mut doc = accessor_document();
        doc.buffer_views[0].byte_offset = Some(usize::MAX);
        doc.accessors[0].byte_offset = Some(1);
        assert!(read_f32_vec3(&doc, 0, &[0; 36]).is_err());
    }

    #[test]
    fn accessor_range_rejects_stride_overflow() {
        let mut doc = accessor_document();
        doc.buffer_views[0].byte_stride = Some(usize::MAX);
        assert!(read_f32_vec3(&doc, 0, &[0; 36]).is_err());
    }

    #[test]
    fn accessor_range_cannot_read_past_its_view() {
        let mut doc = accessor_document();
        doc.buffer_views[0].byte_length = 12;
        assert!(read_f32_vec3(&doc, 0, &[0; 36]).is_err());
    }

    #[test]
    fn accessor_range_cannot_read_past_its_buffer() {
        let mut doc = accessor_document();
        doc.buffers[0].byte_length = 12;
        assert!(read_f32_vec3(&doc, 0, &[0; 36]).is_err());
    }

    #[test]
    fn strided_span_must_fit_inside_the_buffer_view() {
        let mut doc = accessor_document();
        doc.buffer_views[0].byte_stride = Some(24);
        doc.buffers[0].byte_length = 60;
        assert!(read_f32_vec3(&doc, 0, &[0; 60]).is_err());
    }

    #[test]
    fn accessor_range_rejects_overlapping_elements() {
        let mut doc = accessor_document();
        for stride in [0, 4, 8] {
            doc.buffer_views[0].byte_stride = Some(stride);
            assert!(read_f32_vec3(&doc, 0, &[0; 36]).is_err());
        }
    }

    #[test]
    fn accessor_range_reads_valid_interleaved_elements() {
        let mut doc = accessor_document();
        doc.buffer_views[0].byte_stride = Some(24);
        doc.buffer_views[0].byte_length = 60;
        doc.buffers[0].byte_length = 60;
        let mut bin = [0; 60];
        for (index, value) in [1.0_f32, 2.0, 3.0].into_iter().enumerate() {
            bin[index * 24..index * 24 + 4].copy_from_slice(&value.to_le_bytes());
        }
        assert_eq!(
            read_f32_vec3(&doc, 0, &bin).expect("interleaved positions"),
            vec![[1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [3.0, 0.0, 0.0]]
        );
    }

    #[test]
    fn hostile_accessor_count_errors_instead_of_aborting() {
        let doc: schema::Document = serde_json::from_str(
            r#"{"asset":{"version":"2.0"},
                "accessors":[{"bufferView":0,"count":18446744073709551615,"type":"VEC3","componentType":5126}],
                "bufferViews":[{"buffer":0,"byteLength":36}],
                "buffers":[{"byteLength":36}]}"#,
        )
        .expect("doc parses");
        let bin = [0u8; 36];
        assert!(
            read_f32_vec3(&doc, 0, &bin).is_err(),
            "overflowing accessor count must be an error, not a crash"
        );
    }

    #[test]
    fn accessor_without_buffer_view_is_malformed() {
        let doc: schema::Document = serde_json::from_str(
            r#"{"accessors":[{"count":3,"type":"VEC3","componentType":5126}],
                "bufferViews":[{"buffer":0,"byteLength":36}],
                "buffers":[{"byteLength":36}]}"#,
        )
        .expect("document");
        let error = read_f32_vec3(&doc, 0, &[0; 36])
            .expect_err("an accessor without a bufferView is malformed");
        assert!(
            error.to_string().contains("bufferView"),
            "the error must name the missing member: {error}"
        );
    }

    #[test]
    fn normalized_ubyte_texcoords_scale_by_255() {
        let doc: schema::Document = serde_json::from_str(
            r#"{"accessors":[{"bufferView":0,"count":2,"type":"VEC2","componentType":5121,"normalized":true}],
                "bufferViews":[{"buffer":0,"byteLength":4}],
                "buffers":[{"byteLength":4}]}"#,
        )
        .expect("document");
        assert_eq!(
            read_texcoord(&doc, 0, &[0, 128, 255, 64]).expect("ubyte texcoords"),
            vec![[0.0, 128.0 / 255.0], [1.0, 64.0 / 255.0]]
        );
    }

    #[test]
    fn normalized_ushort_texcoords_scale_by_65535() {
        let doc: schema::Document = serde_json::from_str(
            r#"{"accessors":[{"bufferView":0,"count":2,"type":"VEC2","componentType":5123,"normalized":true}],
                "bufferViews":[{"buffer":0,"byteLength":8}],
                "buffers":[{"byteLength":8}]}"#,
        )
        .expect("document");
        let bin = [0_u8, 0, 255, 255, 0, 128, 1, 0];
        assert_eq!(
            read_texcoord(&doc, 0, &bin).expect("ushort texcoords"),
            vec![[0.0, 1.0], [32768.0 / 65535.0, 1.0 / 65535.0]]
        );
    }

    #[test]
    fn ubyte_colors_expand_vec3_to_opaque_alpha() {
        let doc: schema::Document = serde_json::from_str(
            r#"{"accessors":[{"bufferView":0,"count":1,"type":"VEC3","componentType":5121}],
                "bufferViews":[{"buffer":0,"byteLength":3}],
                "buffers":[{"byteLength":3}]}"#,
        )
        .expect("document");
        assert_eq!(
            read_color(&doc, 0, &[10, 20, 30]).expect("ubyte colors"),
            vec![[10, 20, 30, 255]]
        );
    }

    #[test]
    fn unnormalized_integer_texcoords_are_refused() {
        let doc: schema::Document = serde_json::from_str(
            r#"{"accessors":[{"bufferView":0,"count":2,"type":"VEC2","componentType":5121}],
                "bufferViews":[{"buffer":0,"byteLength":4}],
                "buffers":[{"byteLength":4}]}"#,
        )
        .expect("document");
        let error = read_texcoord(&doc, 0, &[0, 128, 255, 64])
            .expect_err("integer TEXCOORD_0 without normalized is invalid glTF");
        assert!(error.to_string().contains("normalized"), "{error}");
    }

    #[test]
    fn ubyte_indices_read_as_u32() {
        let doc: schema::Document = serde_json::from_str(
            r#"{"accessors":[{"bufferView":0,"count":3,"type":"SCALAR","componentType":5121}],
                "bufferViews":[{"buffer":0,"byteLength":3}],
                "buffers":[{"byteLength":3}]}"#,
        )
        .expect("document");
        assert_eq!(
            read_indices(&doc, 0, &[0, 1, 2]).expect("ubyte indices"),
            vec![0, 1, 2]
        );
    }

    #[test]
    fn float_colors_clamp_scale_and_keep_alpha() {
        let doc: schema::Document = serde_json::from_str(
            r#"{"accessors":[{"bufferView":0,"count":2,"type":"VEC4","componentType":5126}],
                "bufferViews":[{"buffer":0,"byteLength":32}],
                "buffers":[{"byteLength":32}]}"#,
        )
        .expect("document");
        let values = [-0.5_f32, 0.5, 1.5, 1.0, 0.25, 0.0, 0.0, 0.5];
        let bin: Vec<u8> = values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        assert_eq!(
            read_color(&doc, 0, &bin).expect("float colors"),
            vec![[0, 127, 255, 255], [63, 0, 0, 127]]
        );
    }

    #[test]
    fn view_and_accessor_byte_offsets_are_applied() {
        let doc: schema::Document = serde_json::from_str(
            r#"{"accessors":[{"bufferView":0,"byteOffset":4,"count":2,"type":"VEC3","componentType":5126}],
                "bufferViews":[{"buffer":0,"byteOffset":8,"byteLength":32}],
                "buffers":[{"byteLength":40}]}"#,
        )
        .expect("document");
        let mut bin = [0_u8; 40];
        for (index, value) in [1.0_f32, 2.0, 3.0, 4.0, 5.0, 6.0].into_iter().enumerate() {
            let offset = 12 + index * 4;
            bin[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        assert_eq!(
            read_f32_vec3(&doc, 0, &bin).expect("offset positions"),
            vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]
        );
    }

    #[test]
    fn non_scalar_index_accessors_are_refused() {
        let doc: schema::Document = serde_json::from_str(
            r#"{"accessors":[{"bufferView":0,"count":1,"type":"VEC3","componentType":5121}],
                "bufferViews":[{"buffer":0,"byteLength":12}],
                "buffers":[{"byteLength":12}]}"#,
        )
        .expect("document");
        let error =
            read_indices(&doc, 0, &[0; 12]).expect_err("a VEC3 index accessor must be refused");
        assert!(error.to_string().contains("SCALAR"), "{error}");
    }

    #[test]
    fn float_index_accessors_are_refused() {
        let doc: schema::Document = serde_json::from_str(
            r#"{"accessors":[{"bufferView":0,"count":3,"type":"SCALAR","componentType":5126}],
                "bufferViews":[{"buffer":0,"byteLength":12}],
                "buffers":[{"byteLength":12}]}"#,
        )
        .expect("document");
        let error =
            read_indices(&doc, 0, &[0; 12]).expect_err("FLOAT index accessors are invalid glTF");
        assert!(error.to_string().contains("not supported"), "{error}");
    }

    #[test]
    fn non_float_positions_are_refused() {
        let doc: schema::Document = serde_json::from_str(
            r#"{"accessors":[{"bufferView":0,"count":3,"type":"VEC3","componentType":5123}],
                "bufferViews":[{"buffer":0,"byteLength":36}],
                "buffers":[{"byteLength":36}]}"#,
        )
        .expect("document");
        let error = read_f32_vec3(&doc, 0, &[0; 36])
            .expect_err("USHORT positions are unsupported in this subset");
        assert!(error.to_string().contains("5126"), "{error}");
    }

    #[test]
    fn accessor_range_reports_a_truncated_bin_chunk() {
        let doc = accessor_document();
        let error = read_f32_vec3(&doc, 0, &[0; 24])
            .expect_err("the BIN chunk is shorter than the buffer view");
        assert!(
            matches!(
                error,
                FormatError::Truncated {
                    expected: 36,
                    got: 24,
                    ..
                }
            ),
            "{error}"
        );
    }

    #[test]
    fn non_finite_float_components_are_refused() {
        let doc = accessor_document();
        let mut bin = [0_u8; 36];
        bin[12..16].copy_from_slice(&f32::NAN.to_le_bytes());
        let error =
            read_f32_vec3(&doc, 0, &bin).expect_err("a NaN position component must be refused");
        assert!(error.to_string().contains("not finite"), "{error}");
        assert!(
            matches!(error, FormatError::Malformed { offset: 12, .. }),
            "{error}"
        );
    }

    #[test]
    fn out_of_range_accessor_index_is_malformed() {
        let doc = accessor_document();
        let error = read_f32_vec3(&doc, 1, &[0; 36]).expect_err("accessor index 1 does not exist");
        assert!(
            error.to_string().contains("accessor out of range"),
            "{error}"
        );
    }

    #[test]
    fn texcoord_accessor_rejects_a_non_vec2_type() {
        let doc = single_accessor_document("SCALAR", 5126);
        let error = read_texcoord(&doc, 0, &[]).expect_err("TEXCOORD_0 must be VEC2");
        assert!(
            error.to_string().contains("VEC2 TEXCOORD_0 required"),
            "{error}"
        );
    }

    #[test]
    fn texcoord_accessor_rejects_an_unsupported_component_type() {
        let doc = single_accessor_document("VEC2", 5122);
        let error = read_texcoord(&doc, 0, &[]).expect_err("SHORT texcoords are unsupported");
        assert!(error.to_string().contains("not supported"), "{error}");
    }

    #[test]
    fn color_accessor_rejects_a_non_vec3_or_vec4_type() {
        let doc = single_accessor_document("VEC2", 5126);
        let error = read_color(&doc, 0, &[]).expect_err("COLOR_0 must be VEC3 or VEC4");
        assert!(
            error.to_string().contains("VEC3/VEC4 COLOR_0 required"),
            "{error}"
        );
    }

    #[test]
    fn color_accessor_rejects_an_unsupported_component_type() {
        let doc = single_accessor_document("VEC3", 5123);
        let error = read_color(&doc, 0, &[]).expect_err("USHORT colors are unsupported");
        assert!(error.to_string().contains("not supported"), "{error}");
    }

    #[test]
    fn position_accessor_rejects_a_non_vec3_type() {
        let doc = single_accessor_document("SCALAR", 5126);
        let error = read_f32_vec3(&doc, 0, &[]).expect_err("POSITION must be VEC3");
        assert!(error.to_string().contains("VEC3 required"), "{error}");
    }
}
