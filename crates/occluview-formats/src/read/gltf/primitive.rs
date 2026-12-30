//! Convert glTF mesh primitives into mesh-builder vertices and indices.

use glam::{DMat4, Mat4, Vec3};
use occluview_core::{MeshBuilder, Vertex};

use super::accessor::{element_layout, read_color, read_f32_vec3, read_indices, read_texcoord};
use super::error::malformed;
use super::schema;
use crate::error::FormatError;

/// Emit one primitive into `builder`; winding is reversed when the transform mirrors.
pub(super) fn emit_primitive(
    doc: &schema::Document,
    prim: &schema::Primitive,
    transform: Mat4,
    bin_chunk: &[u8],
    builder: &mut MeshBuilder,
) -> Result<(), FormatError> {
    validate_primitive_mode(prim)?;
    let streams = read_primitive_streams(doc, prim, bin_chunk)?;
    let vertex_count = streams.positions.len();
    validate_stream_lengths(&streams, vertex_count)?;
    // A declared TEXCOORD_0 counts even when every value is zero.
    if prim.attributes.texcoord_0.is_some() {
        builder.mark_texture_coordinates();
    }
    // Byte position of each record, for the offset a refusal reports.
    let layout =
        |index: Option<usize>| index.map_or((0, 12), |index| element_layout(doc, index, 12));
    let base = push_vertices(
        VertexStreams {
            position_layout: layout(prim.attributes.position),
            normal_layout: layout(prim.attributes.normal),
            positions: &streams.positions,
            normals: streams.normals.as_deref(),
            colors: streams.colors.as_deref(),
            uvs: streams.uvs.as_deref(),
        },
        transform,
        builder,
    )?;
    // Positions are baked, so a reflection must reverse corners to keep front faces.
    let mirrored = transform.as_dmat4().determinant() < 0.0;
    let mut emitter = TriangleEmitter { builder, mirrored };

    if let Some(idx_acc) = prim.indices {
        let indices = read_indices(doc, idx_acc, bin_chunk)?;
        if indices.len() % 3 != 0 {
            return Err(malformed(
                "indexed primitive with index count not divisible by 3",
            ));
        }
        for chunk in indices.as_chunks::<3>().0 {
            let (a, b, c) = (chunk[0], chunk[1], chunk[2]);
            // `base + a` can wrap, so reject corners at or above the vertex count.
            let limit = u32::try_from(vertex_count).unwrap_or(u32::MAX);
            if a >= limit || b >= limit || c >= limit {
                return Err(malformed("index out of range for this primitive"));
            }
            emitter.push(base + a, base + b, base + c);
        }
    } else if vertex_count % 3 == 0 {
        for i in (0..vertex_count).step_by(3) {
            emitter.push(
                base + i as u32,
                base + (i + 1) as u32,
                base + (i + 2) as u32,
            );
        }
    } else {
        return Err(malformed(
            "non-indexed primitive with vertex count not divisible by 3",
        ));
    }
    Ok(())
}

fn validate_primitive_mode(prim: &schema::Primitive) -> Result<(), FormatError> {
    if let Some(mode) = prim.mode
        && mode != 4
    {
        return Err(malformed(&format!(
            "primitive mode {mode} not supported (only triangles=4)"
        )));
    }
    Ok(())
}

struct PrimitiveStreams {
    positions: Vec<[f32; 3]>,
    normals: Option<Vec<[f32; 3]>>,
    colors: Option<Vec<[u8; 4]>>,
    uvs: Option<Vec<[f32; 2]>>,
}

fn read_primitive_streams(
    doc: &schema::Document,
    prim: &schema::Primitive,
    bin_chunk: &[u8],
) -> Result<PrimitiveStreams, FormatError> {
    let pos_acc_idx = prim
        .attributes
        .position
        .ok_or_else(|| malformed("primitive has no POSITION"))?;
    let positions = read_f32_vec3(doc, pos_acc_idx, bin_chunk)?;
    let normals = prim
        .attributes
        .normal
        .map(|i| read_f32_vec3(doc, i, bin_chunk))
        .transpose()?;
    let colors = prim
        .attributes
        .color_0
        .map(|i| read_color(doc, i, bin_chunk))
        .transpose()?;
    let uvs = prim
        .attributes
        .texcoord_0
        .map(|i| read_texcoord(doc, i, bin_chunk))
        .transpose()?;
    Ok(PrimitiveStreams {
        positions,
        normals,
        colors,
        uvs,
    })
}

fn validate_stream_lengths(
    streams: &PrimitiveStreams,
    vertex_count: usize,
) -> Result<(), FormatError> {
    for (name, count) in [
        ("NORMAL", streams.normals.as_ref().map(Vec::len)),
        ("COLOR_0", streams.colors.as_ref().map(Vec::len)),
        ("TEXCOORD_0", streams.uvs.as_ref().map(Vec::len)),
    ] {
        if count.is_some_and(|count| count != vertex_count) {
            return Err(malformed(&format!(
                "{name} count does not match POSITION count"
            )));
        }
    }
    Ok(())
}

struct TriangleEmitter<'a> {
    builder: &'a mut MeshBuilder,
    mirrored: bool,
}

impl TriangleEmitter<'_> {
    fn push(&mut self, a: u32, b: u32, c: u32) {
        let (b, c) = if self.mirrored { (c, b) } else { (b, c) };
        self.builder.push_triangle(a, b, c);
    }
}

struct VertexStreams<'a> {
    positions: &'a [[f32; 3]],
    /// Offset of record 0 and the stride between records, in the BIN chunk.
    position_layout: (usize, usize),
    normals: Option<&'a [[f32; 3]]>,
    normal_layout: (usize, usize),
    colors: Option<&'a [[u8; 4]]>,
    uvs: Option<&'a [[f32; 2]]>,
}

/// Push each position with its optional normals, colors and UVs, and return
/// the handle of the first pushed vertex, which is the primitive's index base.
fn push_vertices(
    streams: VertexStreams<'_>,
    transform: Mat4,
    builder: &mut MeshBuilder,
) -> Result<u32, FormatError> {
    let mut first = 0u32;
    let normal_transform = normal_transform_for(transform);
    for (i, p) in streams.positions.iter().enumerate() {
        let position = transform.transform_point3(Vec3::from_array(*p));
        for component in position.to_array() {
            let (start, stride) = streams.position_layout;
            crate::finite_coordinate(component, "glTF", start + i * stride)?;
        }
        let mut v = Vertex::at(position);
        if let Some(ns) = streams.normals
            && i < ns.len()
        {
            let normal = normal_transform.transform_vector3(Vec3::from_array(ns[i]).as_dvec3());
            let normal = if normal.length_squared() > 0.0 {
                normal.normalize()
            } else {
                normal
            };
            let normal = normal.as_vec3();
            for component in normal.to_array() {
                let (start, stride) = streams.normal_layout;
                crate::finite_coordinate(component, "glTF", start + i * stride)?;
            }
            v = v.with_normal(normal);
        }
        if let Some(cs) = streams.colors
            && i < cs.len()
        {
            v = v.with_color(cs[i]);
        }
        if let Some(uvs) = streams.uvs
            && i < uvs.len()
        {
            v = v.with_uv(uvs[i]);
        }
        let h = builder.push_vertex(v);
        if i == 0 {
            first = h;
        }
    }
    Ok(first)
}

/// Inverse-transpose for normals. A singular matrix is used unchanged.
fn normal_transform_for(transform: Mat4) -> DMat4 {
    let transform = transform.as_dmat4();
    if transform.determinant() == 0.0 {
        transform
    } else {
        transform.inverse().transpose()
    }
}

#[cfg(test)]
mod tests;
