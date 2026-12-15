//! 3D file format readers and writers for OccluView meshes.
//!
//! Readers cover STL, PLY, OBJ, OFF and GLB; `.gltf` and 3MF are deferred with
//! [`FormatError::Deferred`]. Writers produce binary STL, binary little-endian PLY, OBJ
//! and textured GLB. Units are reported, not applied. STL, PLY and OBJ apply
//! [`MeshShading`] to triangle meshes; GLB and OFF always reconstruct.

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

/// File extensions the v1 open surfaces accept: lowercase, without a leading dot.
pub const V1_OPEN_EXTENSIONS: &[&str] = &["stl", "ply", "obj", "glb", "off"];

/// Reads one mesh format from a complete byte buffer.
pub trait FormatReader {
    /// Static format name used in diagnostics.
    fn format_name(&self) -> &'static str;

    /// Decode `bytes` into a mesh.
    /// # Errors
    /// Returns [`FormatError`] when the bytes cannot be decoded as this format.
    fn read(&self, bytes: &[u8]) -> Result<occluview_core::Mesh, FormatError>;
}

/// How a reader builds normals and whether it computes the principal frame.
/// Point clouds keep authored normals and compute the principal frame under both variants.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MeshShading {
    /// Repair absent or unusable normals on triangle meshes and compute the principal frame.
    #[default]
    Reconstructed,
    /// Keep authored normals on triangle meshes when any are usable, else smooth;
    /// skip the principal frame.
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
    dispatch_by_extension, read_file, read_file_loaded, read_files, read_files_with_memory_budget,
    LoadedMesh,
};
pub use error::FormatError;
pub use glb_writer::write_textured_glb;
pub use memory::SCENE_IMPORT_MEMORY_BUDGET_BYTES;
pub use probe::{probe, FormatKind};
pub use write::{
    resolve_overwrite_destination, write_mesh, write_mesh_overwrite, write_mesh_to_new_file,
    MeshWriteFormat, MeshWriteOptions, MeshWriteReport, MeshWriteWarning,
};

/// Return `value`, or [`FormatError::Malformed`] if not finite.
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
        for extension in V1_OPEN_EXTENSIONS {
            assert!(
                crate::probe::by_extension(extension).is_some(),
                "{extension}"
            );
        }
        let mut unique = V1_OPEN_EXTENSIONS.to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(
            unique.len(),
            V1_OPEN_EXTENSIONS.len(),
            "duplicate extension"
        );
    }
}
