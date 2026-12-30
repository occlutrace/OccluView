use super::*;

#[test]
fn normals_survive_extreme_nonsingular_scales() {
    for scale in [1.0e-20, 1.0e20, f32::MIN_POSITIVE] {
        let mut builder = MeshBuilder::new();
        push_vertices(
            VertexStreams {
                position_layout: (0, 12),
                normal_layout: (0, 12),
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

#[test]
fn audit_formats_055_2_transformed_overflow_reports_byte_offset() {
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
    for position in [[0.0_f32, 0.0, 0.0], [f32::MAX, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for component in position {
            bytes.extend_from_slice(&component.to_le_bytes());
        }
    }
    let mut builder = MeshBuilder::new();
    let error = emit_primitive(
        &doc,
        &primitive,
        Mat4::from_scale(Vec3::new(2.0, 1.0, 1.0)),
        &bytes,
        &mut builder,
    )
    .expect_err("vertex 1 overflows f32 after the transform");
    assert!(
        matches!(error, FormatError::Malformed { offset: 12, .. }),
        "vertex 1's position record starts at byte 12: {error}"
    );
}
