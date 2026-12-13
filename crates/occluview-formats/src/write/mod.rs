//! Mesh export writers for binary STL, binary little-endian PLY, and OBJ.
//! Shared preflight rejects meshes the requested writer cannot represent;
//! each writer appends [`MeshWriteWarning`]s for payloads it drops.

mod file;
mod obj;
mod ply;
mod publish;
mod stl;
mod vertex_color;

pub use file::{write_mesh_overwrite, write_mesh_to_new_file};
pub use publish::resolve_overwrite_destination;

use crate::error::FormatError;
use occluview_core::{Mesh, MeshKind};
use std::io::Write;

/// Mesh export format supported by the shared writer contract.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum MeshWriteFormat {
    /// Binary STL. Triangle mesh only.
    StlBinary,
    /// Binary little-endian PLY.
    PlyBinaryLittleEndian,
    /// Wavefront OBJ.
    Obj,
}

impl MeshWriteFormat {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::StlBinary => "STL",
            Self::PlyBinaryLittleEndian => "PLY",
            Self::Obj => "OBJ",
        }
    }
}

/// Optional payloads to include in the export.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MeshWriteOptions {
    /// Write per-vertex normals when the format supports them.
    pub include_normals: bool,
    /// Write per-vertex RGBA colors when the format supports them.
    pub include_vertex_colors: bool,
    /// Write UV coordinates when the format supports them.
    pub include_uvs: bool,
    /// Sample an attached texture onto the vertices when the format cannot
    /// hold an image (PLY, OBJ).
    pub include_texture: bool,
}

impl Default for MeshWriteOptions {
    fn default() -> Self {
        Self {
            include_normals: true,
            include_vertex_colors: true,
            include_uvs: true,
            include_texture: true,
        }
    }
}

/// Non-fatal export warnings emitted by the writer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MeshWriteWarning {
    /// The mesh's own per-vertex colors were present but not written: excluded
    /// by the options, replaced by a baked atlas, or unsupported by the format.
    VertexColorsNotWritten,
    /// UVs were present but not written.
    UvsNotWritten,
    /// A texture image was attached but could not be carried.
    TextureImageNotWritten,
    /// Per-vertex alpha was present but the format carries only RGB.
    VertexAlphaNotWritten,
}

/// Summary of a successful mesh write.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MeshWriteReport {
    /// The format that was written.
    pub format: MeshWriteFormat,
    /// Number of vertices in the source mesh.
    pub vertices: usize,
    /// Number of triangles emitted.
    pub triangles: usize,
    /// Any non-fatal warnings produced during the write.
    pub warnings: Vec<MeshWriteWarning>,
}

impl MeshWriteReport {
    fn new(format: MeshWriteFormat, mesh: &Mesh) -> Self {
        Self {
            format,
            vertices: mesh.vertices().len(),
            triangles: if mesh.kind() == MeshKind::TriangleMesh {
                mesh.triangle_count()
            } else {
                0
            },
            warnings: Vec::new(),
        }
    }

    pub(super) fn warn(&mut self, warning: MeshWriteWarning) {
        self.warnings.push(warning);
    }
}

/// Write a mesh to any `Write` sink.
///
/// # Errors
///
/// Returns a [`FormatError`] if the sink fails, the mesh cannot be written in
/// the requested format, or a format-specific value overflows the target
/// representation.
pub fn write_mesh<W: Write>(
    writer: &mut W,
    mesh: &Mesh,
    format: MeshWriteFormat,
    options: MeshWriteOptions,
) -> Result<MeshWriteReport, FormatError> {
    ensure_format_can_represent(mesh, format, &options)?;
    write_mesh_unchecked(writer, mesh, format, options)
}

fn write_mesh_unchecked<W: Write>(
    writer: &mut W,
    mesh: &Mesh,
    format: MeshWriteFormat,
    options: MeshWriteOptions,
) -> Result<MeshWriteReport, FormatError> {
    let mut report = MeshWriteReport::new(format, mesh);
    match format {
        MeshWriteFormat::StlBinary => stl::write_mesh(writer, mesh, options, &mut report)?,
        MeshWriteFormat::PlyBinaryLittleEndian => {
            ply::write_mesh(writer, mesh, options, &mut report)?;
        }
        MeshWriteFormat::Obj => obj::write_mesh(writer, mesh, options, &mut report)?,
    }
    Ok(report)
}

/// Reject a mesh the requested format cannot represent before writing starts:
/// shared geometry validity plus STL's triangle-mesh requirement. STL still
/// checks its triangle count and PLY its i32 index range.
fn ensure_format_can_represent(
    mesh: &Mesh,
    format: MeshWriteFormat,
    options: &MeshWriteOptions,
) -> Result<(), FormatError> {
    let malformed = |reason: &str| FormatError::Malformed {
        format: format.label(),
        offset: 0,
        reason: reason.to_owned(),
    };
    if mesh.vertices().is_empty() {
        return Err(malformed("mesh contains no vertices"));
    }
    if mesh
        .vertices()
        .iter()
        .any(|vertex| vertex.position.iter().any(|value| !value.is_finite()))
    {
        return Err(malformed("mesh contains a non-finite vertex position"));
    }
    if options.include_normals
        && mesh
            .vertices()
            .iter()
            .any(|vertex| vertex.normal.iter().any(|value| !value.is_finite()))
    {
        return Err(malformed("mesh contains a non-finite vertex normal"));
    }
    if options.include_uvs
        && mesh.has_uvs()
        && mesh
            .vertices()
            .iter()
            .any(|vertex| vertex.uv.iter().any(|value| !value.is_finite()))
    {
        return Err(malformed("mesh contains a non-finite texture coordinate"));
    }
    if mesh.kind() == MeshKind::TriangleMesh {
        if !mesh.indices().len().is_multiple_of(3) {
            return Err(malformed("triangle index count is not a multiple of three"));
        }
        let vertex_count = u32::try_from(mesh.vertices().len())
            .map_err(|_| malformed("mesh has more vertices than 32-bit indices allow"))?;
        if mesh.indices().iter().any(|index| *index >= vertex_count) {
            return Err(malformed("triangle index is outside the vertex array"));
        }
    }
    if format == MeshWriteFormat::StlBinary && mesh.kind() != MeshKind::TriangleMesh {
        return Err(malformed(
            "STL export requires a triangle mesh; point clouds are not supported",
        ));
    }
    Ok(())
}

pub(super) fn write_f32_le(writer: &mut impl Write, value: f32) -> Result<(), FormatError> {
    writer.write_all(&value.to_le_bytes())?;
    Ok(())
}

pub(super) fn write_i32_le(writer: &mut impl Write, value: i32) -> Result<(), FormatError> {
    writer.write_all(&value.to_le_bytes())?;
    Ok(())
}

#[cfg(test)]
mod ply_tests;
