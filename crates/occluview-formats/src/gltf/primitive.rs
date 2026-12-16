//! Convert glTF mesh primitives into mesh-builder vertices and indices.

use glam::{DMat4, Mat4, Vec3};
use occluview_core::{MeshBuilder, Vertex};

use super::accessor::{read_color, read_f32_vec3, read_indices, read_texcoord};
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
    let base = push_vertices(
        VertexStreams {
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
    normals: Option<&'a [[f32; 3]]>,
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
            crate::finite_coordinate(component, "glTF", i)?;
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
                crate::finite_coordinate(component, "glTF", i)?;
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
mod tests {
    use super::*;

    #[test]
    fn normals_survive_extreme_nonsingular_scales() {
        for scale in [1.0e-20, 1.0e20, f32::MIN_POSITIVE] {
            let mut builder = MeshBuilder::new();
            push_vertices(
                VertexStreams {
                    positions: &[[0.0, 0.0, 0.0]],
                    normals: Some(&[[1.0, 1.0, 0.0]]),
                    colors: None,
                    uvs: None,
                },
                Mat4::from_scale(Vec3::new(scale, scale * 2.0, scale)),
                &mut builder,
            )
            .expect("a finite nonsingular transform");
            let mesh = builder.build().expect("a point with a normal");
            let actual = Vec3::from_array(mesh.vertices()[0].normal);
            let expected = Vec3::new(2.0, 1.0, 0.0).normalize();
            assert!(
                actual.abs_diff_eq(expected, 1.0e-6),
                "scale {scale}: {actual:?}"
            );
        }
    }

    #[test]
    fn tiny_reflections_preserve_front_face_winding() {
        let doc: schema::Document = serde_json::from_value(serde_json::json!({
            "buffers": [{ "byteLength": 36 }],
            "bufferViews": [{ "buffer": 0, "byteLength": 36 }],
            "accessors": [{
                "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"
            }]
        }))
        .expect("a position stream");
        let primitive = schema::Primitive {
            targets: Vec::new(),
            attributes: schema::VertexAttributes {
                position: Some(0),
                ..schema::VertexAttributes::default()
            },
            indices: None,
            mode: None,
            material: None,
        };
        let bytes: Vec<u8> = [Vec3::ZERO, Vec3::X, Vec3::Y]
            .into_iter()
            .flat_map(|p| p.to_array().into_iter().flat_map(f32::to_le_bytes))
            .collect();
        let mut builder = MeshBuilder::new();
        emit_primitive(
            &doc,
            &primitive,
            Mat4::from_scale(Vec3::new(-1.0e-20, 1.0e-20, 1.0e-20)),
            &bytes,
            &mut builder,
        )
        .expect("a finite reflection");
        let mesh = builder.build().expect("a reflected triangle");
        assert_eq!(mesh.indices(), [0, 2, 1]);
    }

    #[test]
    fn small_nonsingular_scales_use_inverse_transpose_normals() {
        let transform = Mat4::from_scale(Vec3::new(0.0001, 0.0002, 0.0001));
        let normal = Vec3::new(1.0, 1.0, 0.0).normalize();
        let actual = normal_transform_for(transform)
            .transform_vector3(normal.as_dvec3())
            .normalize()
            .as_vec3();
        let expected = Vec3::new(2.0, 1.0, 0.0).normalize();
        assert!(
            actual.abs_diff_eq(expected, 1.0e-6),
            "{actual:?} != {expected:?}"
        );
    }

    #[test]
    fn a_declared_zero_uv_channel_is_reported_as_uvs() {
        let doc: schema::Document = serde_json::from_value(serde_json::json!({
            "buffers": [{ "byteLength": 60 }],
            "bufferViews": [
                { "buffer": 0, "byteLength": 36 },
                { "buffer": 0, "byteOffset": 36, "byteLength": 24 }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
                { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2" }
            ]
        }))
        .expect("position and texcoord streams");
        let primitive = schema::Primitive {
            targets: Vec::new(),
            attributes: schema::VertexAttributes {
                position: Some(0),
                texcoord_0: Some(1),
                ..schema::VertexAttributes::default()
            },
            indices: None,
            mode: None,
            material: None,
        };
        let mut bytes = Vec::new();
        for position in [Vec3::ZERO, Vec3::X, Vec3::Y] {
            bytes.extend(position.to_array().into_iter().flat_map(f32::to_le_bytes));
        }
        bytes.extend([0_u8; 24]);
        let mut builder = MeshBuilder::new();
        emit_primitive(&doc, &primitive, Mat4::IDENTITY, &bytes, &mut builder)
            .expect("a finite triangle with zero UVs");
        let mesh = builder.build().expect("a triangle with zero UVs");
        assert!(
            mesh.has_uvs(),
            "a declared TEXCOORD_0 channel must count as UVs even when all zero"
        );
        assert_eq!(mesh.vertices()[0].uv, [0.0, 0.0]);
    }

    #[test]
    fn non_indexed_vertex_count_not_divisible_by_three_is_refused() {
        let doc: schema::Document = serde_json::from_value(serde_json::json!({
            "buffers": [{ "byteLength": 48 }],
            "bufferViews": [{ "buffer": 0, "byteLength": 48 }],
            "accessors": [{
                "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3"
            }]
        }))
        .expect("four positions");
        let primitive = schema::Primitive {
            targets: Vec::new(),
            attributes: schema::VertexAttributes {
                position: Some(0),
                ..schema::VertexAttributes::default()
            },
            indices: None,
            mode: None,
            material: None,
        };
        let mut builder = MeshBuilder::new();
        let error = emit_primitive(&doc, &primitive, Mat4::IDENTITY, &[0_u8; 48], &mut builder)
            .expect_err("four unindexed vertices cannot form triangles");
        assert!(error.to_string().contains("not divisible by 3"), "{error}");
    }

    #[test]
    fn a_singular_transform_leaves_normals_unchanged() {
        let transform = Mat4::from_scale(Vec3::new(1.0, 0.0, 1.0));
        let actual = normal_transform_for(transform).transform_vector3(Vec3::X.as_dvec3());
        assert_eq!(actual, Vec3::X.as_dvec3());
    }

    #[test]
    fn a_primitive_without_positions_is_refused() {
        let doc: schema::Document =
            serde_json::from_value(serde_json::json!({})).expect("empty document");
        let primitive = schema::Primitive {
            targets: Vec::new(),
            attributes: schema::VertexAttributes::default(),
            indices: None,
            mode: None,
            material: None,
        };
        let mut builder = MeshBuilder::new();
        let error = emit_primitive(&doc, &primitive, Mat4::IDENTITY, &[], &mut builder)
            .expect_err("a primitive without POSITION is malformed");
        assert!(error.to_string().contains("no POSITION"), "{error}");
    }

    #[test]
    fn a_transformed_non_finite_position_is_refused() {
        let doc: schema::Document = serde_json::from_value(serde_json::json!({
            "buffers": [{ "byteLength": 36 }],
            "bufferViews": [{ "buffer": 0, "byteLength": 36 }],
            "accessors": [{
                "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"
            }]
        }))
        .expect("a position stream");
        let primitive = schema::Primitive {
            targets: Vec::new(),
            attributes: schema::VertexAttributes {
                position: Some(0),
                ..schema::VertexAttributes::default()
            },
            indices: None,
            mode: None,
            material: None,
        };
        let mut bytes = Vec::new();
        for _ in 0..9 {
            bytes.extend_from_slice(&f32::MAX.to_le_bytes());
        }
        let mut builder = MeshBuilder::new();
        let error = emit_primitive(
            &doc,
            &primitive,
            Mat4::from_scale(Vec3::new(2.0, 1.0, 1.0)),
            &bytes,
            &mut builder,
        )
        .expect_err("a position that overflows f32 after the transform must be refused");
        assert!(error.to_string().contains("not finite"), "{error}");
    }
}
