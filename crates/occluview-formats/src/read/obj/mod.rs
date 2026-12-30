//! Wavefront OBJ reader: `v`, `vn`, `vt`, `f`, `usemtl`, and per-vertex RGB colors.

use glam::Vec3;

use occluview_core::{Mesh, MeshBuilder};

use crate::error::FormatError;

use color::ColorChannels;

pub mod color;
mod parse;

/// Read an OBJ.
///
/// # Errors
/// [`FormatError`] for malformed syntax, an out-of-range index, mixed face materials, an exceeded
/// memory budget, or a mesh build failure.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

pub(crate) fn estimate_peak_bytes(bytes: &[u8]) -> u64 {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    };
    let mut positions = 0_u64;
    let mut normals = 0_u64;
    let mut texcoords = 0_u64;
    let mut face_corners = 0_u64;
    let mut triangle_count = 0_u64;
    let mut max_face_corners = 0_u64;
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
                max_face_corners = max_face_corners.max(corners);
                triangle_count = triangle_count.saturating_add(corners.saturating_sub(2));
            }
            _ => {}
        }
    }

    let output_vertices = if has_faces { face_corners } else { positions };
    let parser_bytes = positions
        .saturating_mul(16)
        .saturating_add(normals.saturating_mul(12))
        .saturating_add(texcoords.saturating_mul(8))
        .saturating_add(face_corners.saturating_mul(4))
        .saturating_add(output_vertices.saturating_mul(36))
        .saturating_add(triangle_count.saturating_mul(12))
        // Points and triangles of the largest face while it is triangulated.
        .saturating_add(max_face_corners.saturating_mul(12))
        .saturating_add(max_face_corners.saturating_sub(2).saturating_mul(24));
    u64::try_from(bytes.len())
        .unwrap_or(u64::MAX)
        .saturating_add(parser_bytes.saturating_mul(2))
}

/// As [`read`], choosing how triangle-mesh normals are produced.
///
/// # Errors
/// [`FormatError`] for malformed syntax, an out-of-range index, mixed face materials, an exceeded
/// memory budget, or a mesh build failure.
pub fn read_shaded(bytes: &[u8], shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    crate::support::memory::check_estimate(crate::support::memory::estimate_file_peak_bytes(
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

    let mut parser = parse_text(text, ColorChannels::default())?;
    if let Some(colors) = parser.color_channels.second_pass() {
        drop(parser);
        parser = parse_text(text, colors)?;
    }

    shading
        .build(parser.into_builder())
        .map_err(FormatError::Core)
}

fn parse_text(text: &str, colors: ColorChannels) -> Result<ObjParser<'_>, FormatError> {
    let mut parser = ObjParser::new(text.len(), colors);
    let bom_len = text.len() - text.trim_start_matches('\u{feff}').len();
    let mut cursor = bom_len;
    for line in text.trim_start_matches('\u{feff}').split_inclusive('\n') {
        let line_offset = cursor;
        cursor += line.len();
        parser.parse_line(line, line_offset)?;
    }
    Ok(parser)
}

struct ObjParser<'a> {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    colors: Vec<[u8; 4]>,
    color_channels: ColorChannels,
    texcoords: Vec<[f32; 2]>,
    builder: MeshBuilder,
    has_faces: bool,
    active_material: Option<&'a str>,
    used_material: Option<FaceMaterial<'a>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FaceMaterial<'a> {
    None,
    Named(&'a str),
}

impl<'a> FaceMaterial<'a> {
    fn from_active(active: Option<&'a str>) -> Self {
        match active {
            Some(name) => Self::Named(name),
            None => Self::None,
        }
    }
}

impl<'a> ObjParser<'a> {
    fn new(input_len: usize, color_channels: ColorChannels) -> Self {
        Self {
            positions: Vec::new(),
            normals: Vec::new(),
            colors: Vec::new(),
            color_channels,
            texcoords: Vec::new(),
            builder: MeshBuilder::new().with_name("OBJ").from_input_of(input_len),
            has_faces: false,
            active_material: None,
            used_material: None,
        }
    }

    fn parse_line(&mut self, raw: &'a str, line_offset: usize) -> Result<(), FormatError> {
        let line = raw.split('#').next().unwrap_or(raw).trim();
        if line.is_empty() {
            return Ok(());
        }
        let mut tokens = line.split_ascii_whitespace();
        let Some(tag) = tokens.next() else {
            return Ok(());
        };

        match tag {
            "v" => {
                let (pos, color) =
                    parse::vertex_line(&mut tokens, &mut self.color_channels, line_offset, line)?;
                self.positions.push(pos);
                if let Some(c) = color {
                    self.colors.push(c);
                } else {
                    self.colors.push([255, 255, 255, 255]);
                }
                Ok(())
            }
            "vn" => {
                let n = parse::normal_line(&mut tokens, line_offset, line)?;
                self.normals.push(n);
                Ok(())
            }
            "vt" => {
                self.texcoords
                    .push(parse::texcoord_line(&mut tokens, line_offset, line)?);
                Ok(())
            }
            #[allow(
                clippy::match_same_arms,
                reason = "the listed keywords are named so a reader can see which directives are ignored"
            )]
            "g" | "o" | "s" | "mtllib" | "newmtl" | "bevel" | "cstype" | "deg" | "curv"
            | "curv2" | "surf" | "parm" | "trim" | "hole" | "scrv" | "sp" | "end" | "con"
            | "bmat" | "step" => Ok(()),
            "usemtl" => {
                self.active_material = line
                    .strip_prefix("usemtl")
                    .map(str::trim)
                    .filter(|name| !name.is_empty());
                Ok(())
            }
            "f" => self.parse_face(&mut tokens, line, line_offset),
            _ => Ok(()),
        }
    }

    fn parse_face(
        &mut self,
        tokens: &mut std::str::SplitAsciiWhitespace<'a>,
        line: &str,
        line_offset: usize,
    ) -> Result<(), FormatError> {
        let active = FaceMaterial::from_active(self.active_material);
        if self.used_material.is_some_and(|used| used != active) {
            return Err(FormatError::Malformed {
                format: "OBJ",
                offset: line_offset,
                reason: "multiple face materials cannot be represented by one mesh; export separate material meshes".to_string(),
            });
        }
        self.used_material = Some(active);
        self.has_faces = true;
        let data = parse::MeshArrays {
            positions: &self.positions,
            normals: &self.normals,
            colors: &self.colors,
            texcoords: &self.texcoords,
        };
        parse::face_line(tokens, &data, &mut self.builder, line_offset, line)
    }

    fn into_builder(self) -> MeshBuilder {
        let Self {
            positions,
            normals,
            colors,
            texcoords,
            mut builder,
            has_faces,
            ..
        } = self;
        if has_faces {
            return builder;
        }
        for (index, position) in positions.iter().enumerate() {
            let mut vertex = occluview_core::Vertex::at(*position);
            if let Some(normal) = normals.get(index) {
                vertex = vertex.with_normal(*normal);
            }
            if let Some(color) = colors.get(index).copied()
                && color != [255, 255, 255, 255]
            {
                vertex = vertex.with_color(color);
            }
            if let Some(uv) = texcoords.get(index).copied() {
                builder.mark_texture_coordinates();
                if uv != [0.0, 0.0] {
                    vertex = vertex.with_uv(uv);
                }
            }
            builder.push_vertex(vertex);
        }
        builder.as_point_cloud()
    }
}

#[cfg(test)]
mod tests;
