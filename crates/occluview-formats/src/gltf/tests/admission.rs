use super::super::admission::{
    decoded_element_bytes,
    DecodedChannel,
    estimate_peak_bytes,
    estimate_peak_bytes_with_limit,
};
use super::super::{glb, read_admitted};

use super::fixtures::{assert_source_estimate_fits, one_triangle_glb};
use crate::error::FormatError;

/// The estimate counts decoded elements, not source strides.
#[test]
fn the_estimate_counts_decoded_elements_not_source_strides() {
    assert_eq!(decoded_element_bytes(DecodedChannel::Position), 12);
    assert_eq!(decoded_element_bytes(DecodedChannel::Normal), 12);
    assert_eq!(decoded_element_bytes(DecodedChannel::Color), 4);
    assert_eq!(decoded_element_bytes(DecodedChannel::TexCoord), 8);
    assert_eq!(decoded_element_bytes(DecodedChannel::Index), 4);
}

/// The estimate covers the mesh the same fixture decodes to.
#[test]
fn the_estimate_covers_the_fixture_it_admits() {
    let glb = one_triangle_glb();
    let estimate = estimate_peak_bytes(&glb, 0).expect("fixture estimates");
    let mesh = read_admitted(&glb).expect("fixture reads");
    let decoded = size_of_val(mesh.vertices()) + size_of_val(mesh.indices());
    assert!(
        u64::try_from(decoded).expect("fits") <= estimate,
        "the estimate {estimate} must cover the {decoded} bytes the fixture decodes to"
    );
}

/// Compact node records must be charged before typed deserialization.
#[test]
fn node_records_are_admitted_before_typed_document_deserialization() {
    const TEST_BUDGET: u64 = 16 * 1024;
    let mut nodes = String::new();
    for index in 0..128 {
        if index != 0 {
            nodes.push(',');
        }
        nodes.push_str("{}");
    }
    let json = format!("{{\"nodes\":[{nodes}]}}");
    let glb = glb::build_glb(json.as_bytes(), &[]);
    assert_source_estimate_fits(&glb, TEST_BUDGET);

    let error = estimate_peak_bytes_with_limit(&glb, 0, TEST_BUDGET)
        .expect_err("typed node storage must exceed the injected budget");
    assert!(
        matches!(error, FormatError::MemoryBudgetExceeded { limit: TEST_BUDGET, .. }),
        "expected typed metadata admission to refuse the document: {error}"
    );
}

/// A positional root array must be rejected before typed parsing.
#[test]
fn positional_root_record_is_rejected_before_typed_document_deserialization() {
    const TEST_BUDGET: u64 = 48 * 1024;
    let strings = (0..32)
        .map(|_| format!("\"{}\"", "x".repeat(256)))
        .collect::<Vec<_>>()
        .join(",");
    let json = format!("[[{strings}],[],[],[],[],[],[],[],[],[],[],[],null,{{}}]");
    let glb = glb::build_glb(json.as_bytes(), &[]);
    assert_source_estimate_fits(&glb, TEST_BUDGET);

    let error = estimate_peak_bytes_with_limit(&glb, 0, TEST_BUDGET)
        .expect_err("positional root records must be rejected before typed parsing");
    let FormatError::Malformed { reason, .. } = error else {
        unreachable!("positional records must be malformed, got {error:?}");
    };
    assert!(
        reason.contains("glTF records must use JSON objects"),
        "the JSON scan must refuse positional records before typed parsing: {reason}"
    );
}

/// A positional nested node must be rejected before typed parsing.
#[test]
fn positional_nested_node_is_rejected_before_typed_document_deserialization() {
    const TEST_BUDGET: u64 = 12 * 1024;
    let children = (0..512)
        .map(|index| index.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let json = format!("{{\"nodes\":[[null,null,[{children}],null,null,null,null,null]]}}");
    let glb = glb::build_glb(json.as_bytes(), &[]);
    assert_source_estimate_fits(&glb, TEST_BUDGET);

    let error = estimate_peak_bytes_with_limit(&glb, 0, TEST_BUDGET)
        .expect_err("positional node records must be rejected before typed parsing");
    let FormatError::Malformed { reason, .. } = error else {
        unreachable!("positional records must be malformed, got {error:?}");
    };
    assert!(
        reason.contains("glTF records must use JSON objects"),
        "the JSON scan must refuse positional records before typed parsing: {reason}"
    );
}
