//! Errors from mesh construction, index validation and geometry operations.

use thiserror::Error;

/// Failures building or validating a mesh.
#[derive(Debug, Error)]
pub enum CoreError {
    /// An index points at or beyond the vertex count.
    #[error("index out of range at position {at_index}: {value} >= vertex_count {vertex_count}")]
    IndexOutOfRange {
        /// Position in the index buffer, counted in indices.
        at_index: usize,
        /// Offending index value.
        value: u32,
        /// Number of vertices available.
        vertex_count: u32,
    },

    /// The index buffer does not form whole triangles.
    #[error("index count {index_count} is not a multiple of 3")]
    IndexCountNotMultipleOfThree {
        /// Number of indices supplied.
        index_count: usize,
    },

    /// Failure detail without a dedicated variant; diagnostic text, not localized.
    #[error("geometry invariant violated: {0}")]
    Geometry(String),

    /// Geometry would exceed the byte budget derived from the source size.
    #[error(
        "mesh outgrew its source: {mesh_bytes} bytes of geometry from {input_bytes} bytes of file"
    )]
    MeshOutgrewItsSource {
        /// Bytes of geometry produced.
        mesh_bytes: u64,
        /// Bytes of source file read.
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
