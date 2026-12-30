//! 3D file format readers and writers for OccluView meshes.
#![doc = include_str!("../README.md")]
#![deny(unsafe_code)]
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
        reason = "format tests use explicit fixture casts, expectations and floating comparisons"
    )
)]

pub mod dispatch;
pub mod error;
pub mod probe;
mod read;
mod support;
pub mod units;
pub mod write;

pub use read::{gltf, obj, off, ply, stl};
pub use write::glb as glb_writer;

/// File extensions the v1 open surfaces accept: lowercase, without a leading dot.
pub const V1_OPEN_EXTENSIONS: &[&str] = &["stl", "ply", "obj", "glb", "off"];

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

pub use error::FormatError;
pub use probe::{FormatKind, probe};
pub use read::read_regular_file;
pub use support::memory::{memory_size_for, scene_import_memory_budget_bytes};
pub use support::polygon::triangulate as triangulate_polygon;
pub use write::glb::write_textured_glb;
pub use write::{
    MeshWriteFormat, MeshWriteOptions, MeshWriteReport, MeshWriteWarning, remove_best_effort,
    resolve_overwrite_destination, write_mesh, write_mesh_overwrite, write_mesh_to_new_file,
};

/// Untrusted-input entry points used by the standalone fuzz crate.
#[cfg(feature = "fuzz")]
pub mod fuzz {
    /// Exercise OBJ companion directives and material property validation in memory.
    pub fn companions(obj: &[u8], material: &[u8]) {
        drop(super::support::companions::used_face_material(obj));
        let _ignored = super::support::companions::directive_values(obj, "mtllib")
            .take(super::support::companions::MAX_MATERIAL_LIBRARIES)
            .count();
        if let Ok(text) = std::str::from_utf8(material) {
            let lines: Vec<&str> = text.lines().collect();
            drop(super::support::companions::validate_material_properties(
                &lines,
            ));
            for line in &lines {
                drop(super::support::companions::directives(
                    line.as_bytes(),
                    "map_Kd",
                ));
            }
        }
    }

    /// Decode untrusted PNG or JPEG texture bytes through the bounded decoder.
    pub fn texture(bytes: &[u8]) {
        drop(super::support::texture_decode::decode_embedded_raster(
            bytes, "fuzz",
        ));
    }
}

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

/// Strip a leading UTF-8 byte-order mark when present.
pub(crate) fn strip_utf8_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
}

#[cfg(test)]
mod tests;
