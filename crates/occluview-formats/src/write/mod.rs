//! Mesh export writers for binary STL, binary little-endian PLY, OBJ and textured GLB;
//! preflight rejects unrepresentable meshes.

mod file;
pub mod glb;
mod obj;
mod path;
mod ply;
mod publish;
mod stl;
mod vertex_color;

pub use file::{write_mesh_overwrite, write_mesh_to_new_file};
pub use path::normalize_output_path;
pub use publish::{remove_best_effort, resolve_overwrite_destination};

use std::io::Write;

use occluview_core::{Mesh, MeshKind};

use crate::error::FormatError;

/// Export container and encoding.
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

/// Optional payloads to include in the export; every flag defaults to true.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MeshWriteOptions {
    flags: MeshWriteFlags,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct MeshWriteFlags(u8);

impl MeshWriteFlags {
    const NORMALS: u8 = 1 << 0;
    const VERTEX_COLORS: u8 = 1 << 1;
    const UVS: u8 = 1 << 2;
    const TEXTURE: u8 = 1 << 3;
    const ALL: u8 = Self::NORMALS | Self::VERTEX_COLORS | Self::UVS | Self::TEXTURE;

    fn contains(self, flag: u8) -> bool {
        self.0 & flag != 0
    }

    fn set(&mut self, flag: u8, enabled: bool) {
        if enabled {
            self.0 |= flag;
        } else {
            self.0 &= !flag;
        }
    }
}

impl MeshWriteOptions {
    /// Whether vertex normals are written.
    #[must_use]
    pub fn include_normals(&self) -> bool {
        self.flags.contains(MeshWriteFlags::NORMALS)
    }

    /// Whether per-vertex colors are written.
    #[must_use]
    pub fn include_vertex_colors(&self) -> bool {
        self.flags.contains(MeshWriteFlags::VERTEX_COLORS)
    }

    /// Whether texture coordinates are written.
    #[must_use]
    pub fn include_uvs(&self) -> bool {
        self.flags.contains(MeshWriteFlags::UVS)
    }

    /// Whether the attached texture may be sampled into per-vertex colors; no writer writes the
    /// image.
    #[must_use]
    pub fn include_texture(&self) -> bool {
        self.flags.contains(MeshWriteFlags::TEXTURE)
    }

    /// Set whether vertex normals are written.
    #[must_use]
    pub fn with_normals(mut self, include: bool) -> Self {
        self.flags.set(MeshWriteFlags::NORMALS, include);
        self
    }

    /// Set whether per-vertex colors are written.
    #[must_use]
    pub fn with_vertex_colors(mut self, include: bool) -> Self {
        self.flags.set(MeshWriteFlags::VERTEX_COLORS, include);
        self
    }

    /// Set whether texture coordinates are written.
    #[must_use]
    pub fn with_uvs(mut self, include: bool) -> Self {
        self.flags.set(MeshWriteFlags::UVS, include);
        self
    }

    /// Set whether the attached texture may be sampled into per-vertex colors.
    #[must_use]
    pub fn with_texture(mut self, include: bool) -> Self {
        self.flags.set(MeshWriteFlags::TEXTURE, include);
        self
    }
}

impl Default for MeshWriteOptions {
    fn default() -> Self {
        Self {
            flags: MeshWriteFlags(MeshWriteFlags::ALL),
        }
    }
}

/// Non-fatal export warnings.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MeshWriteWarning {
    /// Vertex colors were present but not written.
    VertexColorsNotWritten,
    /// Texture coordinates were present but not written.
    UvsNotWritten,
    /// A texture image was referenced but not embedded or baked into vertex colors.
    TextureImageNotWritten,
    /// Vertex alpha was dropped because the target carries no alpha channel.
    VertexAlphaNotWritten,
}

/// Summary of a successful mesh write.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MeshWriteReport {
    /// Format that was written.
    pub format: MeshWriteFormat,
    /// Number of vertices in the source mesh.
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

type Rgba8 = [u8; 4];

fn append_omission_warnings(
    mesh: &Mesh,
    options: &MeshWriteOptions,
    baked: Option<&[Rgba8]>,
    uvs_written: bool,
    report: &mut MeshWriteReport,
) {
    if mesh.has_vertex_colors() && (!options.include_vertex_colors() || baked.is_some()) {
        report.warn(MeshWriteWarning::VertexColorsNotWritten);
    }
    if mesh.has_uvs() && !uvs_written {
        report.warn(MeshWriteWarning::UvsNotWritten);
    }
    if mesh.texture().is_some() && baked.is_none() {
        report.warn(MeshWriteWarning::TextureImageNotWritten);
    }
}

/// Write a mesh to any `Write` sink; representability is checked before the first byte.
///
/// # Errors
/// Returns [`FormatError::Malformed`] when the mesh cannot be represented, and
/// [`FormatError::Io`] when the sink fails.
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
    if format != MeshWriteFormat::StlBinary
        && options.include_normals()
        && mesh
            .vertices()
            .iter()
            .any(|vertex| vertex.normal.iter().any(|value| !value.is_finite()))
    {
        return Err(malformed("mesh contains a non-finite vertex normal"));
    }
    if format != MeshWriteFormat::StlBinary
        && options.include_uvs()
        && mesh.has_uvs()
        && vertex_color::bakeable_texture(mesh, options).is_none()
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
    if format == MeshWriteFormat::StlBinary && mesh.triangle_count() == 0 {
        return Err(malformed("STL export requires at least one triangle"));
    }
    if format == MeshWriteFormat::StlBinary && u32::try_from(mesh.triangle_count()).is_err() {
        return Err(malformed("triangle count exceeds STL limit"));
    }
    if format == MeshWriteFormat::PlyBinaryLittleEndian
        && mesh.kind() == MeshKind::TriangleMesh
        && mesh
            .indices()
            .iter()
            .any(|&index| i32::try_from(index).is_err())
    {
        return Err(malformed("triangle index exceeds i32"));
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

#[cfg(test)]
mod tests;
