use super::*;

#[test]
fn a_retained_string_over_the_budget_is_refused() {
    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"{}"}}}}"#,
        "g".repeat(4096)
    );
    let error = estimate_heap_bytes(json.as_bytes(), 4096)
        .expect_err("a retained generator string must exhaust the budget");
    assert!(matches!(error, MetadataAdmissionError::BudgetExceeded(_)));
}

#[test]
fn an_unknown_field_does_not_consume_the_budget() {
    let json = format!(r#"{{"extras":{{"note":"{}"}}}}"#, "g".repeat(4096));
    assert_eq!(
        estimate_heap_bytes(json.as_bytes(), 1)
            .expect("unknown fields are not retained by the typed document"),
        0
    );
}

#[test]
fn a_retained_value_map_is_charged() {
    let json = format!(r#"{{"materials":[{{"note":"{}"}}]}}"#, "g".repeat(4096));
    let error = estimate_heap_bytes(json.as_bytes(), 4096)
        .expect_err("a retained materials value must be charged");
    assert!(matches!(error, MetadataAdmissionError::BudgetExceeded(_)));
}

#[test]
fn a_retained_value_array_is_charged() {
    let json = format!(r#"{{"materials":[["{}"]]}}"#, "g".repeat(4096));
    let error = estimate_heap_bytes(json.as_bytes(), 4096)
        .expect_err("a retained materials array value must be charged");
    assert!(matches!(error, MetadataAdmissionError::BudgetExceeded(_)));
}

#[test]
fn trailing_bytes_after_the_document_are_rejected() {
    let error = estimate_heap_bytes(b"{} x", 1024)
        .expect_err("trailing data after the JSON document must be rejected");
    assert!(matches!(error, MetadataAdmissionError::Json(_)));
}

#[test]
fn value_map_entries_are_charged_for_strings_and_btree_nodes() {
    let entries = (0..8)
        .map(|index| format!("\"k{index}\":0"))
        .collect::<Vec<_>>()
        .join(",");
    let json = format!(r#"{{"materials":[{{{entries}}}]}}"#);
    let error = estimate_heap_bytes(json.as_bytes(), 512)
        .expect_err("retained value map entries must exceed the budget");
    assert!(matches!(error, MetadataAdmissionError::BudgetExceeded(_)));
}
