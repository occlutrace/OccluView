//! Errors from mesh construction, index validation and geometry operations.

use thiserror::Error;

/// Failures from mesh construction, validation and geometry edits.
#[derive(Debug, Error)]
pub enum CoreError {
    /// An index points at or beyond the vertex count.
    #[error("index out of range at position {at_index}: {value} >= vertex_count {vertex_count}")]
    IndexOutOfRange {
        /// Position of the offending entry in the index buffer.
        at_index: usize,
        /// Index value at or beyond the vertex count.
        value: u32,
        /// Number of vertices the index must stay below.
        vertex_count: u32,
    },

    /// The index buffer does not form whole triangles.
    #[error("index count {index_count} is not a multiple of 3")]
    IndexCountNotMultipleOfThree {
        /// Length of the index buffer.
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
        /// Size in bytes of the vertex and index buffers.
        mesh_bytes: u64,
        /// Size in bytes of the source file.
        input_bytes: u64,
    },
}

#[cfg(test)]
mod tests;
