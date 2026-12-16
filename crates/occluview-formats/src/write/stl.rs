//! Writes binary STL for a triangle mesh, warning when color, UV or texture data is dropped.
//! Non-triangle meshes fail and degenerate or non-finite facets use a +Z normal.

use std::io::Write;

use occluview_core::{Mesh, MeshKind};

use crate::error::FormatError;

use super::{MeshWriteFormat, MeshWriteOptions, MeshWriteReport, MeshWriteWarning, write_f32_le};

pub(super) fn write_mesh<W: Write>(
    writer: &mut W,
    mesh: &Mesh,
    _options: MeshWriteOptions,
    report: &mut MeshWriteReport,
) -> Result<(), FormatError> {
    // Also guards direct calls; must precede the warnings so a rejection reports nothing.
    if mesh.kind() != MeshKind::TriangleMesh {
        return Err(FormatError::Malformed {
            format: MeshWriteFormat::StlBinary.label(),
            offset: 0,
            reason: "STL export requires a triangle mesh; point clouds are not supported"
                .to_string(),
        });
    }

    if mesh.has_vertex_colors() {
        report.warn(MeshWriteWarning::VertexColorsNotWritten);
    }
    if mesh.has_uvs() {
        report.warn(MeshWriteWarning::UvsNotWritten);
    }
    if mesh.texture().is_some() {
        report.warn(MeshWriteWarning::TextureImageNotWritten);
    }

    let triangle_count =
        u32::try_from(mesh.triangle_count()).map_err(|_| FormatError::Malformed {
            format: MeshWriteFormat::StlBinary.label(),
            offset: 0,
            reason: "triangle count exceeds STL limit".to_string(),
        })?;

    let mut header = [0_u8; 80];
    let label = b"OccluView binary STL export";
    header[..label.len()].copy_from_slice(label);
    writer.write_all(&header)?;
    writer.write_all(&triangle_count.to_le_bytes())?;

    for triangle in mesh.indices().as_chunks::<3>().0 {
        let a = mesh_vertex_position(mesh, triangle[0])?;
        let b = mesh_vertex_position(mesh, triangle[1])?;
        let c = mesh_vertex_position(mesh, triangle[2])?;
        let normal = triangle_normal(a, b, c);
        for value in normal.to_array() {
            write_f32_le(writer, value)?;
        }
        for value in a.to_array() {
            write_f32_le(writer, value)?;
        }
        for value in b.to_array() {
            write_f32_le(writer, value)?;
        }
        for value in c.to_array() {
            write_f32_le(writer, value)?;
        }
        writer.write_all(&[0, 0])?;
    }

    Ok(())
}

fn mesh_vertex_position(mesh: &Mesh, index: u32) -> Result<glam::Vec3, FormatError> {
    let vertex = mesh
        .vertices()
        .get(index as usize)
        .ok_or_else(|| FormatError::Malformed {
            format: MeshWriteFormat::StlBinary.label(),
            offset: 0,
            reason: format!("mesh index {index} out of range during export"),
        })?;
    Ok(glam::Vec3::from_array(vertex.position))
}

/// Facet normal; degenerate or non-finite input returns +Z.
fn triangle_normal(a: glam::Vec3, b: glam::Vec3, c: glam::Vec3) -> glam::Vec3 {
    let a = a.as_dvec3();
    let normal = (b.as_dvec3() - a).cross(c.as_dvec3() - a);
    if normal.is_finite() && normal.length_squared() > 0.0 {
        normal.normalize().as_vec3()
    } else {
        glam::Vec3::Z
    }
}

#[cfg(test)]
mod tests;
