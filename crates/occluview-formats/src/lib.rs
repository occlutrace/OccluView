//! 3D file format readers and writers.
//!
//! Readers take a borrowed byte slice and return an [`occluview_core::Mesh`];
//! file I/O and companion images live in `read` and `companions`.
//!
//! Malformed input returns [`FormatError`]; parsers never panic. Readers convert
//! coordinate frames, not the renderer. STL/OBJ/PLY/OFF declare no units and read
//! as mm ([`units::policy_for`]); GLB keeps its coordinates and flags the layer
//! ambiguous ([`units::UnitInterpretation`]).

#![deny(unsafe_code)]
// Test-only lint relaxation.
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

/// File extensions the v1 open surfaces accept; `.gltf` and `.3mf` are
/// recognized but deferred.
pub const V1_OPEN_EXTENSIONS: &[&str] = &["stl", "ply", "obj", "glb", "off"];

/// Reader interface; unused, since `dispatch` calls each module's `read`
/// directly.
pub trait FormatReader {
    fn format_name(&self) -> &'static str;

    /// Parse `bytes` into a mesh; malformed input returns [`FormatError`].
    fn read(&self, bytes: &[u8]) -> Result<occluview_core::Mesh, FormatError>;
}

/// How a reader produces vertex normals; only STL, PLY and OBJ honour it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MeshShading {
    #[default]
    Reconstructed,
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

/// Return `value`, or [`FormatError::Malformed`] naming the format and offset
/// when it is not finite.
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
