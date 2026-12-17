use super::*;
use crate::read::gltf::test_support;

#[test]
fn a_decoded_primitive_over_the_budget_is_refused() {
    let json = br#"{"accessors":[{"bufferView":0,"count":100000000,"type":"VEC3","componentType":5126}],"bufferViews":[{"buffer":0,"byteLength":12}],"buffers":[{"byteLength":12}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}]}"#;
    let glb = test_support::build_glb(json, &[0; 12]);
    let error = estimate_peak_bytes_with_limit(&glb, 0, 64 * 1024)
        .expect_err("a decoded primitive larger than the budget must be refused");
    assert!(matches!(error, FormatError::MemoryBudgetExceeded { .. }));
}

#[test]
fn invalid_json_in_a_glb_is_malformed() {
    let glb = test_support::build_glb(b"{", &[]);
    let error =
        estimate_peak_bytes_with_limit(&glb, 0, 1024).expect_err("invalid JSON must be refused");
    assert!(matches!(error, FormatError::Malformed { .. }), "{error}");
    assert!(error.to_string().contains("invalid JSON"), "{error}");
}

#[test]
fn reserved_bytes_count_toward_the_budget() {
    let glb = test_support::build_glb(b"{}", &[]);
    let error = estimate_peak_bytes_with_limit(&glb, 1023, 1024)
        .expect_err("reserved bytes must count toward the limit");
    assert!(matches!(
        error,
        FormatError::MemoryBudgetExceeded { limit: 1024, .. }
    ));
}

#[test]
fn reserved_bytes_stay_out_of_the_returned_estimate() {
    let glb = test_support::build_glb(b"{}", &[]);
    let unreserved = estimate_peak_bytes_with_limit(&glb, 0, 1024).expect("fits");
    let reserved =
        estimate_peak_bytes_with_limit(&glb, 512, 1024).expect("fits with reserved bytes");
    assert_eq!(reserved, unreserved);
}

#[test]
fn packed_accessor_copy_counts_toward_the_budget() {
    let json = br#"{"accessors":[{"bufferView":0,"count":10000,"type":"VEC4","componentType":5126}],"bufferViews":[{"buffer":0,"byteLength":12}],"buffers":[{"byteLength":12}],"meshes":[{"primitives":[{"attributes":{"COLOR_0":0}}]}]}"#;
    let glb = test_support::build_glb(json, &[0; 12]);
    let error = estimate_peak_bytes_with_limit(&glb, 0, 64 * 1024)
        .expect_err("the packed copy of a float COLOR_0 accessor must be counted");
    assert!(matches!(error, FormatError::MemoryBudgetExceeded { .. }));
}

#[test]
fn non_glb_input_checks_reserved_bytes_against_the_budget() {
    let error = estimate_peak_bytes_with_limit(b"not a glb", 4096, 4096)
        .expect_err("reserved bytes must count for non-GLB input");
    assert!(
        matches!(error, FormatError::MemoryBudgetExceeded { limit: 4096, .. }),
        "{error}"
    );
}

fn assert_position_and_normal_widths(
    width: &impl Fn(DecodedChannel, &str, u32, Option<bool>) -> usize,
) {
    assert_eq!(width(DecodedChannel::Position, "VEC3", 5126, None), 12);
    assert_eq!(width(DecodedChannel::Normal, "VEC3", 5126, None), 12);
    assert_eq!(width(DecodedChannel::Position, "VEC3", 5123, None), 0);
}

fn assert_color_widths(width: &impl Fn(DecodedChannel, &str, u32, Option<bool>) -> usize) {
    assert_eq!(width(DecodedChannel::Color, "VEC3", 5126, None), 12);
    assert_eq!(width(DecodedChannel::Color, "VEC4", 5126, None), 16);
    assert_eq!(width(DecodedChannel::Color, "VEC3", 5121, None), 3);
    assert_eq!(width(DecodedChannel::Color, "VEC4", 5121, None), 4);
    assert_eq!(width(DecodedChannel::Color, "VEC2", 5121, None), 0);
    assert_eq!(width(DecodedChannel::Color, "VEC3", 5123, None), 0);
}

fn assert_texcoord_widths(width: &impl Fn(DecodedChannel, &str, u32, Option<bool>) -> usize) {
    assert_eq!(width(DecodedChannel::TexCoord, "VEC2", 5126, None), 8);
    assert_eq!(width(DecodedChannel::TexCoord, "VEC2", 5121, Some(true)), 2);
    assert_eq!(width(DecodedChannel::TexCoord, "VEC2", 5123, Some(true)), 4);
    assert_eq!(
        width(DecodedChannel::TexCoord, "VEC2", 5121, Some(false)),
        0
    );
    assert_eq!(width(DecodedChannel::TexCoord, "VEC2", 5123, None), 0);
    assert_eq!(width(DecodedChannel::TexCoord, "VEC3", 5126, None), 0);
}

fn assert_index_widths(width: &impl Fn(DecodedChannel, &str, u32, Option<bool>) -> usize) {
    assert_eq!(width(DecodedChannel::Index, "SCALAR", 5125, None), 4);
    assert_eq!(width(DecodedChannel::Index, "SCALAR", 5123, None), 2);
    assert_eq!(width(DecodedChannel::Index, "SCALAR", 5121, None), 1);
    assert_eq!(width(DecodedChannel::Index, "VEC2", 5125, None), 0);
    assert_eq!(width(DecodedChannel::Index, "SCALAR", 5126, None), 0);
}

#[test]
fn packed_element_widths_match_the_supported_accessor_layouts() {
    let accessor =
        |element_type: &str, component_type: u32, normalized: Option<bool>| schema::Accessor {
            sparse: None,
            buffer_view: None,
            byte_offset: None,
            count: 1,
            element_type: element_type.to_string(),
            component_type,
            normalized,
        };
    let width = |channel: DecodedChannel,
                 element_type: &str,
                 component_type: u32,
                 normalized: Option<bool>| {
        packed_element_bytes(channel, &accessor(element_type, component_type, normalized))
    };
    assert_position_and_normal_widths(&width);
    assert_color_widths(&width);
    assert_texcoord_widths(&width);
    assert_index_widths(&width);
}
