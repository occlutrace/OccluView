//! 3D file format readers and writers.
//!
//! Readers take a borrowed byte slice and return an [`occluview_core::Mesh`].
//! File I/O and companion images live in `read` and `companions`.
//!
//! ## Invariants
//!
//! - Malformed input returns [`FormatError`]; parsers never panic.
//! - Path traversal is forbidden before any external resource format is exposed
//!   to the app or shell (`.gltf` JSON and 3MF are deferred from v1 surfaces).
//! - Readers convert coordinate frames; the renderer does not.
//! - Units: STL/OBJ/PLY/OFF declare none (read as mm, see
//!   [`units::policy_for`]); GLB declares meters but scanner exports vary,
//!   so coordinates are kept unchanged and the layer is flagged ambiguous
//!   ([`units::UnitInterpretation`]) instead of being silently scaled.

#![deny(unsafe_code)]
// Test-only relaxation of strict lints; production parser code stays stricter.
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::float_cmp,
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_lossless,
        clippy::cast_possible_wrap,
    )
)]

mod companions;
pub mod dispatch;
pub mod error;
pub mod glb_writer;
pub mod gltf;
#[cfg(test)]
mod load_perf_tests;
mod memory;
pub mod obj;
pub mod off;
pub mod ply;
pub mod probe;
mod read;
pub mod stl;
mod texture_coordinates;
mod texture_decode;
pub mod units;
pub mod write;

/// File extensions exposed by the v1 open surfaces.
///
/// `.gltf` (JSON) and `.3mf` are deliberately absent; both are recognized and
/// deferred with a message.
pub const V1_OPEN_EXTENSIONS: &[&str] = &["stl", "ply", "obj", "glb", "off"];

/// Reader interface for a format module. Unused: `dispatch` calls each
/// module's `read` directly.
pub trait FormatReader {
    /// Human-readable format name, e.g. `"STL (binary)"`.
    fn format_name(&self) -> &'static str;

    /// Parse `bytes` into a mesh.
    ///
    /// # Errors
    /// See [`FormatError`].
    fn read(&self, bytes: &[u8]) -> Result<occluview_core::Mesh, FormatError>;
}

/// How a reader produces vertex normals.
///
/// `Reconstructed` welds shared positions and averages normals, for display and
/// editing; `AsWritten` keeps the file's normals and fills only absent ones.
/// STL, PLY and OBJ honour it; GLB and OFF do not.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MeshShading {
    /// Weld and average, for a mesh that will be looked at closely or edited.
    #[default]
    Reconstructed,
    /// Keep the normals in the file; fill in absent ones with one pass.
    AsWritten,
}

impl MeshShading {
    pub(crate) fn build(
        self,
        builder: occluview_core::MeshBuilder,
    ) -> Result<occluview_core::Mesh, occluview_core::CoreError> {
        match self {
            Self::Reconstructed => builder.build(),
            Self::AsWritten => builder.build_for_preview(),
        }
    }
}

pub use dispatch::{
    LoadedMesh, dispatch_by_extension, read_file, read_file_loaded, read_files,
    read_files_with_memory_budget,
};
pub use error::FormatError;
pub use glb_writer::write_textured_glb;
pub use memory::SCENE_IMPORT_MEMORY_BUDGET_BYTES;
pub use probe::{FormatKind, probe};
pub use write::{
    MeshWriteFormat, MeshWriteOptions, MeshWriteReport, MeshWriteWarning,
    resolve_overwrite_destination, write_mesh, write_mesh_overwrite, write_mesh_to_new_file,
};

/// Keep non-finite input out of geometry construction and its caches: return
/// `value`, or a [`FormatError::Malformed`] naming the format and offset.
pub(crate) fn finite_coordinate(
    value: f32,
    format: &'static str,
    offset: usize,
) -> Result<f32, FormatError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(FormatError::Malformed {
            format,
            offset,
            reason: "coordinate component is not finite or exceeds f32 range".to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::V1_OPEN_EXTENSIONS;

    #[test]
    fn v1_open_extensions_match_product_contract() {
        assert_eq!(V1_OPEN_EXTENSIONS, ["stl", "ply", "obj", "glb", "off"]);
    }
}
