//! Mesh export writers for binary STL, binary little-endian PLY, and OBJ.
//! Coordinates are written as stored, in mesh units, with no unit conversion.
//! PLY and OBJ bake an attached atlas into per-vertex color when the options allow it;
//! STL writes geometry only. Preflight rejects meshes a writer cannot represent, and
//! writers warn about dropped vertex colors, texture coordinates, and image data.
//! The file helpers stage the export next to the destination and publish it after a
//! complete write.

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

/// Export container and encoding selected by the caller.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum MeshWriteFormat {
    /// Binary STL; triangle meshes only.
    StlBinary,
    /// Binary little-endian PLY.
    PlyBinaryLittleEndian,
    /// Wavefront OBJ text.
    Obj,
}

impl MeshWriteFormat {
    fn label(self) -> &'static str {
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
    /// Write vertex normals.
    pub include_normals: bool,
    /// Write per-vertex colors.
    pub include_vertex_colors: bool,
    /// Write texture coordinates.
    pub include_uvs: bool,
    /// Write the referenced texture image, where the format supports it.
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
    /// Vertex colors were present but the format or options dropped them.
    VertexColorsNotWritten,
    /// Texture coordinates were present but not written.
    UvsNotWritten,
    /// A texture image was referenced but could not be embedded.
    TextureImageNotWritten,
    /// Vertex alpha was dropped because the target carries no alpha channel.
    VertexAlphaNotWritten,
}

/// Summary of a successful mesh write.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MeshWriteReport {
    /// Format that was written.
    pub format: MeshWriteFormat,
    /// Number of vertices in the source mesh. The binary STL writer emits only the
    /// positions its triangles reference, so the file can hold fewer.
    pub vertices: usize,
    /// Number of triangles written; zero for point clouds.
    pub triangles: usize,
    /// Non-fatal losses encountered while writing.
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

    fn warn(&mut self, warning: MeshWriteWarning) {
        self.warnings.push(warning);
    }
}

/// One RGBA pixel, as stored in a baked atlas.
type Rgba8 = [u8; 4];

pub(super) fn append_omission_warnings(
    mesh: &Mesh,
    options: &MeshWriteOptions,
    baked: Option<&[Rgba8]>,
    uvs_written: bool,
    report: &mut MeshWriteReport,
) {
    if mesh.has_vertex_colors() && (!options.include_vertex_colors || baked.is_some()) {
        report.warn(MeshWriteWarning::VertexColorsNotWritten);
    }
    if mesh.has_uvs() && !uvs_written {
        report.warn(MeshWriteWarning::UvsNotWritten);
    }
    if mesh.texture().is_some() && baked.is_none() {
        report.warn(MeshWriteWarning::TextureImageNotWritten);
    }
}

/// Write a mesh to any `Write` sink.
///
/// Representability is checked before the first byte, so a rejected mesh leaves
/// `writer` untouched. A writer or sink failure after that point can leave a
/// partial export in `writer`; the file helpers stage a temporary instead.
///
/// # Errors
///
/// Returns [`FormatError::Malformed`] when the mesh cannot be represented in `format`, and [`FormatError::Io`] when the sink fails.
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

/// Reject a mesh the requested format cannot represent before writing starts.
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
    // STL writes only a facet normal recomputed from the triangle positions
    // and carries no texture coordinates, so a non-finite vertex normal or UV
    // is not part of what it writes and cannot make the export invalid.
    if format != MeshWriteFormat::StlBinary
        && options.include_normals
        && mesh
            .vertices()
            .iter()
            .any(|vertex| vertex.normal.iter().any(|value| !value.is_finite()))
    {
        return Err(malformed("mesh contains a non-finite vertex normal"));
    }
    if format != MeshWriteFormat::StlBinary
        && options.include_uvs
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

fn write_f32_le(writer: &mut impl Write, value: f32) -> Result<(), FormatError> {
    writer.write_all(&value.to_le_bytes())?;
    Ok(())
}

fn write_i32_le(writer: &mut impl Write, value: i32) -> Result<(), FormatError> {
    writer.write_all(&value.to_le_bytes())?;
    Ok(())
}
