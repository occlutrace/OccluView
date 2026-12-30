//! Wavefront OBJ export writer with vertex colors, normals and UVs.

use std::io::Write;

use occluview_core::{Mesh, MeshKind};

use crate::error::FormatError;

use super::vertex_color::baked_colors;
use super::{MeshWriteOptions, MeshWriteReport, MeshWriteWarning, append_omission_warnings};

pub(super) fn write_mesh<W: Write>(
    writer: &mut W,
    mesh: &Mesh,
    options: MeshWriteOptions,
    report: &mut MeshWriteReport,
) -> Result<(), FormatError> {
    // This writer emits no material or image file, so bake the atlas into per-vertex RGB.
    let baked = baked_colors(mesh, &options);
    let write_colors =
        options.include_vertex_colors() && (baked.is_some() || mesh.has_vertex_colors());
    let write_uvs = options.include_uvs() && mesh.has_uvs() && baked.is_none();
    append_omission_warnings(mesh, &options, baked.as_deref(), write_uvs, report);

    if let Some(name) = mesh.name() {
        writeln!(writer, "o {}", sanitize_obj_name(name))?;
    } else {
        writeln!(writer, "o OccluViewExport")?;
    }

    let alpha_present =
        write_colors
            && mesh.vertices().iter().enumerate().any(|(index, vertex)| {
                baked.as_ref().map_or(vertex.color[3], |b| b[index][3]) != 255
            });
    for (index, vertex) in mesh.vertices().iter().enumerate() {
        if write_colors {
            let color = baked.as_ref().map_or(vertex.color, |baked| baked[index]);
            let [red, green, blue, _] = color.map(|channel| f64::from(channel) / 255.0);
            // Always with a decimal point: readers take a bare `1` for a byte.
            writeln!(
                writer,
                "v {} {} {} {red:.6} {green:.6} {blue:.6}",
                vertex.position[0], vertex.position[1], vertex.position[2],
            )?;
        } else {
            writeln!(
                writer,
                "v {} {} {}",
                vertex.position[0], vertex.position[1], vertex.position[2],
            )?;
        }
    }

    if write_uvs {
        for vertex in mesh.vertices() {
            writeln!(
                writer,
                "vt {} {}",
                vertex.uv[0],
                crate::support::texture_coordinates::flip_vertical(vertex.uv)[1],
            )?;
        }
    }

    if options.include_normals() {
        for vertex in mesh.vertices() {
            writeln!(
                writer,
                "vn {} {} {}",
                vertex.normal[0], vertex.normal[1], vertex.normal[2],
            )?;
        }
    }

    if mesh.kind() == MeshKind::TriangleMesh {
        for triangle in mesh.indices().as_chunks::<3>().0 {
            let a = triangle[0] + 1;
            let b = triangle[1] + 1;
            let c = triangle[2] + 1;
            match (write_uvs, options.include_normals()) {
                (true, true) => writeln!(writer, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}")?,
                (true, false) => writeln!(writer, "f {a}/{a} {b}/{b} {c}/{c}")?,
                (false, true) => writeln!(writer, "f {a}//{a} {b}//{b} {c}//{c}")?,
                (false, false) => writeln!(writer, "f {a} {b} {c}")?,
            }
        }
    } else if !mesh.vertices().is_empty() {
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

fn sanitize_obj_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "OccluViewExport".to_string();
    }
    trimmed
        .chars()
        .map(|ch| if ch.is_control() { '_' } else { ch })
        .collect()
}

#[cfg(test)]
mod tests;
