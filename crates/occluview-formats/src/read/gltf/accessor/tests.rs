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
    let error = read_indices(&doc, 0, &[0; 12]).expect_err("a VEC3 index accessor must be refused");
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
    let error = read_f32_vec3(&doc, 0, &bin).expect_err("a NaN position component must be refused");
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
    let doc = single_accessor_document("VEC3", 5125);
    let error = read_color(&doc, 0, &[]).expect_err("UINT colors are not valid glTF");
    assert!(error.to_string().contains("not supported"), "{error}");
}

#[test]
fn normalized_ushort_colors_round_to_bytes() {
    // 65535 = 255 * 257, so a byte b is stored as b * 257 and must come back as b;
    // 128 is 0.498 of a byte step and rounds down, 129 is 0.502 and rounds up.
    let doc: schema::Document = serde_json::from_str(
        r#"{"accessors":[{"bufferView":0,"count":2,"type":"VEC4","componentType":5123,"normalized":true},
                         {"bufferView":0,"count":2,"type":"VEC3","componentType":5123,"normalized":true}],
            "bufferViews":[{"buffer":0,"byteLength":16,"byteStride":8}],
            "buffers":[{"byteLength":16}]}"#,
    )
    .expect("document");
    let bin: Vec<u8> = [0_u16, 65535, 200 * 257, 77 * 257, 128, 129, 32768, 0]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(
        read_color(&doc, 0, &bin).expect("ushort RGBA colors"),
        vec![[0, 255, 200, 77], [0, 1, 128, 0]]
    );
    assert_eq!(
        read_color(&doc, 1, &bin).expect("ushort RGB colors"),
        vec![[0, 255, 200, 255], [0, 1, 128, 255]]
    );
}

#[test]
fn unnormalized_ushort_colors_are_refused() {
    let doc = single_accessor_document("VEC3", 5123);
    let error = read_color(&doc, 0, &[]).expect_err("the scale of these colors is unknown");
    assert!(error.to_string().contains("normalized"), "{error}");
}

#[test]
fn position_accessor_rejects_a_non_vec3_type() {
    let doc = single_accessor_document("SCALAR", 5126);
    let error = read_f32_vec3(&doc, 0, &[]).expect_err("POSITION must be VEC3");
    assert!(error.to_string().contains("VEC3 required"), "{error}");
}
