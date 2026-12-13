//! Errors from mesh construction and index validation.
//! Variants stay narrow so callers can map them; absence uses `Option`.

use thiserror::Error;

/// Errors raised by `occluview-core` or by callers validating its products.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("index out of range at position {at_index}: {value} >= vertex_count {vertex_count}")]
    IndexOutOfRange {
        at_index: usize,
        value: u32,
        vertex_count: u32,
    },

    #[error("index count {index_count} is not a multiple of 3")]
    IndexCountNotMultipleOfThree {
        index_count: usize,
    },

    /// Free-form failure; the message is for users and must not be parsed.
    #[error("geometry invariant violated: {0}")]
    Geometry(String),

    /// The built mesh is larger than the input file could describe.
    #[error(
        "mesh outgrew its source: {mesh_bytes} bytes of geometry from {input_bytes} bytes of file"
    )]
    MeshOutgrewItsSource {
        mesh_bytes: u64,
        input_bytes: u64,
    },
}

#[cfg(test)]
mod tests {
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

    /// Variant name; the exhaustive match keeps this list complete.
    fn variant_name(error: &CoreError) -> &'static str {
        match error {
            CoreError::IndexOutOfRange { .. } => "IndexOutOfRange",
            CoreError::IndexCountNotMultipleOfThree { .. } => "IndexCountNotMultipleOfThree",
            CoreError::Geometry(_) => "Geometry",
            CoreError::MeshOutgrewItsSource { .. } => "MeshOutgrewItsSource",
        }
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
            assert!(!variant_name(variant).is_empty());
            let message = variant.to_string();
            assert!(!message.trim().is_empty(), "empty message for {variant:?}");
            assert!(
                !message.contains("occlu-") && !message.contains("occlu_"),
                "operator message names an internal crate: {message:?}"
            );
        }
    }
}
