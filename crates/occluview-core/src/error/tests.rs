use super::*;

#[test]
fn display_messages_are_human_readable() {
    let e = CoreError::IndexOutOfRange {
        at_index: 4,
        value: 99,
        vertex_count: 10,
    };
    let s = format!("{e}");
    assert!(s.contains("99"));
    assert!(s.contains("10"));
}

#[test]
fn index_count_error_carries_value() {
    let e = CoreError::IndexCountNotMultipleOfThree { index_count: 7 };
    assert!(format!("{e}").contains('7'));
}

#[test]
fn every_core_error_variant_renders_an_operator_message() {
    let variants = [
        CoreError::IndexOutOfRange {
            at_index: 4,
            value: 99,
            vertex_count: 10,
        },
        CoreError::IndexCountNotMultipleOfThree { index_count: 7 },
        CoreError::Geometry("a triangle is degenerate".to_string()),
        CoreError::MeshOutgrewItsSource {
            mesh_bytes: 32,
            input_bytes: 8,
        },
    ];
    for variant in &variants {
        let message = variant.to_string();
        assert!(!message.trim().is_empty(), "empty message for {variant:?}");
        assert!(
            !message.contains("occlu-") && !message.contains("occlu_"),
            "operator message names an internal crate: {message:?}"
        );
    }
}
