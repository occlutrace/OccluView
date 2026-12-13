use super::vertex_color::baked_colors;
use super::{MeshWriteOptions, MeshWriteReport, MeshWriteWarning};
use crate::error::FormatError;
use occluview_core::{Mesh, MeshKind};
use std::io::Write;

pub(super) fn write_mesh<W: Write>(
    writer: &mut W,
    mesh: &Mesh,
    options: MeshWriteOptions,
    report: &mut MeshWriteReport,
) -> Result<(), FormatError> {
    // OBJ cannot carry the atlas, so bake it into per-vertex RGB.
    let baked = baked_colors(mesh, &options);
    let write_colors =
        options.include_vertex_colors && (baked.is_some() || mesh.has_vertex_colors());
    // `vt` is written whenever an atlas was not baked, including an atlas that
    // was rejected or excluded; a reader with no image then draws the scan white.
    let write_uvs = options.include_uvs && mesh.has_uvs() && baked.is_none();
    // The baked atlas replaces the mesh's own colours, so report that loss.
    if mesh.has_vertex_colors() && (!options.include_vertex_colors || baked.is_some()) {
        report.warn(MeshWriteWarning::VertexColorsNotWritten);
    }
    if mesh.has_uvs() && !write_uvs {
        report.warn(MeshWriteWarning::UvsNotWritten);
    }
    if mesh.texture().is_some() && baked.is_none() {
        report.warn(MeshWriteWarning::TextureImageNotWritten);
    }

    if let Some(name) = mesh.name() {
        writeln!(writer, "o {}", sanitize_obj_name(name))?;
    } else {
        writeln!(writer, "o OccluViewExport")?;
    }

    // OBJ carries RGB only; non-opaque alpha is reported below.
    let alpha_present =
        write_colors
            && mesh.vertices().iter().enumerate().any(|(index, vertex)| {
                baked.as_ref().map_or(vertex.color[3], |b| b[index][3]) != 255
            });
    for (index, vertex) in mesh.vertices().iter().enumerate() {
        if write_colors {
            let color = baked.as_ref().map_or(vertex.color, |baked| baked[index]);
            writeln!(
                writer,
                "v {} {} {} {} {} {}",
                ObjCoordinate(vertex.position[0]),
                ObjCoordinate(vertex.position[1]),
                ObjCoordinate(vertex.position[2]),
                color[0],
                color[1],
                color[2],
            )?;
        } else {
            writeln!(
                writer,
                "v {} {} {}",
                ObjCoordinate(vertex.position[0]),
                ObjCoordinate(vertex.position[1]),
                ObjCoordinate(vertex.position[2]),
            )?;
        }
    }

    if write_uvs {
        for vertex in mesh.vertices() {
            writeln!(
                writer,
                "vt {} {}",
                ObjCoordinate(vertex.uv[0]),
                ObjCoordinate(crate::texture_coordinates::flip_vertical(vertex.uv)[1]),
            )?;
        }
    }

    let include_normals = options.include_normals;
    if include_normals {
        for vertex in mesh.vertices() {
            writeln!(
                writer,
                "vn {} {} {}",
                ObjCoordinate(vertex.normal[0]),
                ObjCoordinate(vertex.normal[1]),
                ObjCoordinate(vertex.normal[2]),
            )?;
        }
    }

    if mesh.kind() == MeshKind::TriangleMesh {
        for triangle in mesh.indices().as_chunks::<3>().0 {
            let a = triangle[0] + 1;
            let b = triangle[1] + 1;
            let c = triangle[2] + 1;
            match (write_uvs, include_normals) {
                (true, true) => writeln!(writer, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}")?,
                (true, false) => writeln!(writer, "f {a}/{a} {b}/{b} {c}/{c}")?,
                (false, true) => writeln!(writer, "f {a}//{a} {b}//{b} {c}//{c}")?,
                (false, false) => writeln!(writer, "f {a} {b} {c}")?,
            }
        }
    } else if !mesh.vertices().is_empty() {
        // OBJ's point element keeps a vertex-only mesh loadable: readers that
        // materialize only referenced vertices would otherwise produce nothing.
        write!(writer, "p")?;
        for index in 1..=mesh.vertices().len() {
            write!(writer, " {index}")?;
        }
        writeln!(writer)?;
    }

    if alpha_present {
        report.warn(MeshWriteWarning::VertexAlphaNotWritten);
    }

    Ok(())
}

/// Keep an OBJ name on one line and non-empty.
pub(super) fn sanitize_obj_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "OccluViewExport".to_string();
    }
    trimmed
        .chars()
        .map(|ch| if ch.is_control() { '_' } else { ch })
        .collect()
}

/// Format an OBJ coordinate with enough digits to recover the original f32.
pub(super) struct ObjCoordinate(pub(super) f32);

impl std::fmt::Display for ObjCoordinate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

#[cfg(test)]
mod tests;
