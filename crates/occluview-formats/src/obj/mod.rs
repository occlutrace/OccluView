//! Wavefront OBJ reader: `v`, `vn`, `vt`, `f`, and `usemtl`. A face that uses a
//! material other than the first face's material is refused; polygons are
//! fan-triangulated, so a concave face is approximated. `p` and free-form
//! directives are ignored; a file without `f` becomes a point cloud of its `v`
//! lines.

use glam::Vec3;

use occluview_core::{Mesh, MeshBuilder};

use crate::error::FormatError;

mod parse;

/// Read an OBJ.
///
/// # Errors
///
/// [`FormatError`] for a malformed `v`, `vn`, `vt`, or `f` line, a face index
/// out of range, a face whose material differs from the first face's, an
/// exceeded memory budget, or a mesh build failure.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

/// Parse-time byte estimate for an OBJ input, excluding companion images.
pub(crate) fn estimate_peak_bytes(bytes: &[u8]) -> u64 {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    };
    let mut positions = 0_u64;
    let mut normals = 0_u64;
    let mut texcoords = 0_u64;
    let mut face_corners = 0_u64;
    let mut triangle_count = 0_u64;
    let mut has_faces = false;

    for line in text.trim_start_matches('\u{feff}').lines() {
        let mut tokens = line
            .split('#')
            .next()
            .unwrap_or_default()
            .split_ascii_whitespace();
        match tokens.next() {
            Some("v") => positions = positions.saturating_add(1),
            Some("vn") => normals = normals.saturating_add(1),
            Some("vt") => texcoords = texcoords.saturating_add(1),
            Some("f") => {
                has_faces = true;
                let corners = u64::try_from(tokens.count()).unwrap_or(u64::MAX);
                face_corners = face_corners.saturating_add(corners);
                triangle_count = triangle_count.saturating_add(corners.saturating_sub(2));
            }
            _ => {}
        }
    }

    let output_vertices = if has_faces { face_corners } else { positions };
    // Reservations in bytes, rounded up per element: 16 per position, 12 per
    // normal, 8 per texcoord, 4 per face corner, 36 per output Vertex, 12 per
    // triangle. The doubled sum is a safety margin.
    let parser_bytes = positions
        .saturating_mul(16)
        .saturating_add(normals.saturating_mul(12))
        .saturating_add(texcoords.saturating_mul(8))
        .saturating_add(face_corners.saturating_mul(4))
        .saturating_add(output_vertices.saturating_mul(36))
        .saturating_add(triangle_count.saturating_mul(12));
    u64::try_from(bytes.len())
        .unwrap_or(u64::MAX)
        .saturating_add(parser_bytes.saturating_mul(2))
}

/// As [`read`], choosing how vertex normals are produced.
///
/// # Errors
/// [`FormatError`] for malformed syntax, an exceeded memory budget, or a mesh
/// build failure.
pub fn read_shaded(bytes: &[u8], shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(crate::memory::estimate_file_peak_bytes(
        crate::probe::FormatKind::Obj,
        bytes,
        0,
    )?)?;
    read_admitted(bytes, shading)
}

pub(crate) fn read_admitted(
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    let text = std::str::from_utf8(bytes).map_err(|_| FormatError::Malformed {
        format: "OBJ",
        offset: 0,
        reason: "file is not valid UTF-8".to_string(),
    })?;

    let mut positions: Vec<Vec3> = Vec::new();
    let mut normals: Vec<Vec3> = Vec::new();
    let mut colors: Vec<[u8; 4]> = Vec::new();
    let mut texcoords: Vec<[f32; 2]> = Vec::new();
    let mut builder = MeshBuilder::new()
        .with_name("OBJ")
        .from_input_of(bytes.len());
    let mut has_faces = false;
    let mut active_material: Option<&str> = None;
    let mut used_material: Option<Option<&str>> = None;

    let bom_len = text.len() - text.trim_start_matches('\u{feff}').len();
    let mut cursor = bom_len;
    for line in text.trim_start_matches('\u{feff}').split_inclusive('\n') {
        let line_offset = cursor;
        cursor += line.len();
        let line = line.split('#').next().unwrap_or(line).trim();
        if line.is_empty() {
            continue;
        }
        let mut tokens = line.split_ascii_whitespace();
        let Some(tag) = tokens.next() else {
            continue;
        };

        match tag {
            "v" => {
                let (pos, color) = parse::vertex_line(&mut tokens, line_offset, line)?;
                positions.push(pos);
                if let Some(c) = color {
                    colors.push(c);
                } else {
                    colors.push([255, 255, 255, 255]);
                }
            }
            "vn" => {
                let n = parse::normal_line(&mut tokens, line_offset, line)?;
                normals.push(n);
            }
            "vt" => {
                texcoords.push(parse::texcoord_line(&mut tokens, line_offset, line)?);
            }
            #[allow(
                clippy::match_same_arms,
                reason = "the listed keywords are named so a reader can see which directives are ignored"
            )]
            "g" | "o" | "s" | "mtllib" | "newmtl" | "bevel" | "cstype" | "deg" | "curv"
            | "curv2" | "surf" | "parm" | "trim" | "hole" | "scrv" | "sp" | "end" | "con"
            | "bmat" | "step" => {}
            "usemtl" => {
                active_material = line
                    .strip_prefix("usemtl")
                    .map(str::trim)
                    .filter(|name| !name.is_empty());
            }
            "f" => {
                if used_material.is_some_and(|used| used != active_material) {
                    return Err(FormatError::Malformed {
                        format: "OBJ",
                        offset: line_offset,
                        reason: "multiple face materials cannot be represented by one mesh; export separate material meshes".to_string(),
                    });
                }
                used_material = Some(active_material);
                has_faces = true;
                let data = parse::MeshArrays {
                    positions: &positions,
                    normals: &normals,
                    colors: &colors,
                    texcoords: &texcoords,
                };
                parse::face_line(&mut tokens, &data, &mut builder, line_offset, line)?;
            }
            _ => {}
        }
    }

    if !has_faces {
        for (index, position) in positions.iter().enumerate() {
            let mut vertex = occluview_core::Vertex::at(*position);
            if let Some(normal) = normals.get(index) {
                vertex = vertex.with_normal(*normal);
            }
            if let Some(color) = colors.get(index).copied() {
                if color != [255, 255, 255, 255] {
                    vertex = vertex.with_color(color);
                }
            }
            if let Some(uv) = texcoords.get(index).copied() {
                builder.mark_texture_coordinates();
                if uv != [0.0, 0.0] {
                    vertex = vertex.with_uv(uv);
                }
            }
            builder.push_vertex(vertex);
        }
        builder = builder.as_point_cloud();
    }

    shading.build(builder).map_err(FormatError::Core)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_refuses_multiple_materials_used_by_faces() {
        let geometry = "v 0 0 0\nv 1 0 0\nv 0 1 0\n";
        for faces in [
            "usemtl first\nf 1 2 3\nusemtl second\nf 1 3 2\n",
            "f 1 2 3\nusemtl second\nf 1 3 2\n",
        ] {
            assert!(
                read(format!("{geometry}{faces}").as_bytes()).is_err(),
                "discarded material partitions"
            );
        }
        assert!(
            read(format!("{geometry}usemtl unused\nusemtl used\nf 1 2 3\n").as_bytes()).is_ok()
        );
    }
}
