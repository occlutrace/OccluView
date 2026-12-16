//! Tests for the glTF GLB reader, materials, textures and transforms.

use super::*;

mod admission;
mod fixtures;

use fixtures::{
    assert_vec3_close, assert_whitelist_rejection, chain_glb, edited_triangle_glb,
    one_triangle_glb, solid_raster, textured_quad_glb, textured_triangle_glb,
    transformed_triangle_glb, two_primitive_glb_with_index,
};

#[test]
fn the_public_reader_accounts_for_texture_decode_memory_before_parsing() {
    let json = br#"{"asset":{"version":"2.0"},
"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
"textures":[],
"accessors":[{"bufferView":0,"count":70000000,"type":"VEC3","componentType":5126}],
"bufferViews":[{"buffer":0,"byteLength":12}],
"buffers":[{"byteLength":12}]}"#;
    let glb = glb::build_glb(json, &[0; 12]);
    let error = read(&glb).expect_err("geometry plus texture workspace exceeds the import budget");
    assert!(
        matches!(error, FormatError::MemoryBudgetExceeded { .. }),
        "the public reader must include texture decode memory in its budget: {error}"
    );
}

#[test]
fn incompatible_glb_materials_are_refused() {
    let (json, bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
    for second_material in [Some(1), None] {
        let mut doc: serde_json::Value = serde_json::from_slice(json).expect("JSON");
        doc["materials"] = serde_json::json!([{}, {}]);
        doc["meshes"][0]["primitives"][0]["material"] = serde_json::json!(0);
        let mut second = doc["meshes"][0]["primitives"][0].clone();
        second
            .as_object_mut()
            .expect("primitive")
            .remove("material");
        if let Some(material) = second_material {
            second["material"] = serde_json::json!(material);
        }
        doc["meshes"][0]["primitives"]
            .as_array_mut()
            .expect("primitives")
            .push(second);
        let bytes = glb::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &bin);
        let error = read(&bytes).expect_err("merged incompatible material identities");
        assert!(
            format!("{error}").contains("multiple primitive materials"),
            "{error}"
        );
    }
}

#[test]
fn a_mesh_with_two_primitives_sharing_one_material_is_accepted() {
    let (json, bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
    let mut doc: serde_json::Value = serde_json::from_slice(json).expect("JSON");
    doc["materials"] = serde_json::json!([{}]);
    doc["meshes"][0]["primitives"][0]["material"] = serde_json::json!(0);
    let second = doc["meshes"][0]["primitives"][0].clone();
    doc["meshes"][0]["primitives"]
        .as_array_mut()
        .expect("primitives")
        .push(second);
    let bytes = glb::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &bin);
    let mesh = read(&bytes).expect("two primitives sharing one material are representable");
    assert_eq!(mesh.triangle_count(), 2);
}

#[test]
fn primitives_with_different_materials_across_nodes_are_refused() {
    let (json, bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
    let mut doc: serde_json::Value = serde_json::from_slice(json).expect("JSON");
    doc["materials"] = serde_json::json!([{}, {}]);
    doc["meshes"] = serde_json::json!([
        {"primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 0}]},
        {"primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 1}]}
    ]);
    doc["nodes"] = serde_json::json!([{"mesh": 0}, {"mesh": 1}]);
    doc["scenes"] = serde_json::json!([{"nodes": [0, 1]}]);
    let bytes = glb::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &bin);
    let error = read(&bytes).expect_err("merged materials from two nodes");
    assert!(
        format!("{error}").contains("multiple primitive materials"),
        "{error}"
    );
}

#[test]
fn unrepresented_glb_base_color_properties_are_refused() {
    let (json, bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
    let mut doc: serde_json::Value = serde_json::from_slice(json).expect("JSON");
    doc["meshes"][0]["primitives"][0]["material"] = serde_json::json!(0);
    doc["materials"] =
        serde_json::json!([{"pbrMetallicRoughness":{"baseColorFactor":[0.2,0.3,0.4,1.0]}}]);
    let bytes = glb::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &bin);
    let error = read(&bytes).expect_err("discarded base color properties");
    assert!(
        matches!(&error, FormatError::Malformed { .. }),
        "a non-default baseColorFactor must be malformed: {error}"
    );
    assert!(
        format!("{error}").contains("baseColorFactor"),
        "the refusal must name baseColorFactor: {error}"
    );
}

/// Explicit default-valued base-color fields are representable, not a lost material.
#[test]
fn default_valued_base_color_fields_are_accepted() {
    let glb = textured_triangle_glb(&solid_raster(image::ImageFormat::Png), "image/png");
    let (json, bin) = glb::split(&glb).expect("valid GLB fixture");
    let mut doc: serde_json::Value = serde_json::from_slice(json).expect("JSON");
    let pbr = &mut doc["materials"][0]["pbrMetallicRoughness"];
    pbr["baseColorFactor"] = serde_json::json!([1.0, 1.0, 1.0, 1.0]);
    pbr["baseColorTexture"]["texCoord"] = serde_json::json!(0);
    pbr["baseColorTexture"]["extensions"] = serde_json::json!({});
    let bytes = glb::build_glb(&serde_json::to_vec(&doc).expect("JSON"), bin);
    let mesh = read(&bytes).expect("default-valued fields are representable");
    assert_eq!(mesh.texture().expect("texture").width, 1);
}

/// A base-color texture that resolves must still be refused for unsupported coordinates.
#[test]
fn unsupported_base_color_coordinates_are_refused() {
    let glb = textured_triangle_glb(&solid_raster(image::ImageFormat::Png), "image/png");
    assert!(read(&glb).is_ok());
    for field in ["texCoord", "extensions"] {
        let (json, bin) = glb::split(&glb).expect("valid GLB fixture");
        let mut doc: serde_json::Value = serde_json::from_slice(json).expect("JSON");
        let texture = if field == "texCoord" {
            serde_json::json!(1)
        } else {
            serde_json::json!({"KHR_texture_transform": {"offset": [0.5, 0.0]}})
        };
        doc["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"][field] = texture;
        let bytes = glb::build_glb(&serde_json::to_vec(&doc).expect("JSON"), bin);
        let Err(error) = read(&bytes) else {
            unreachable!("accepted {field} for base-color coordinates");
        };
        assert!(
            format!("{error}").contains("alternate or transformed base-color coordinates"),
            "the refusal must name the unsupported coordinates for {field}: {error}"
        );
    }
}

#[test]
fn unsupported_glb_geometry_features_are_refused() {
    let (json, bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
    for feature in [
        "sparse",
        "extensionsRequired",
        "targets",
        "skin",
        "animations",
    ] {
        let mut doc: serde_json::Value = serde_json::from_slice(json).expect("JSON");
        match feature {
            "sparse" => {
                doc["accessors"][0]["sparse"] = serde_json::json!({"count":1,"indices":{"bufferView":1,"componentType":5125},"values":{"bufferView":0}});
            }
            "extensionsRequired" => {
                doc[feature] = serde_json::json!(["KHR_draco_mesh_compression"]);
            }
            "targets" => {
                doc["meshes"][0]["primitives"][0][feature] = serde_json::json!([{"POSITION":0}]);
            }
            "skin" => doc["nodes"][0][feature] = serde_json::json!(0),
            "animations" => doc[feature] = serde_json::json!([{"channels":[],"samplers":[]}]),
            _ => unreachable!(),
        }
        let bytes = glb::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &bin);
        assert!(
            matches!(read(&bytes), Err(FormatError::Malformed { .. })),
            "silently accepted {feature}"
        );
    }
}

#[test]
fn optional_attribute_counts_must_match_positions() {
    let (json, bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
    for attribute in ["NORMAL", "TEXCOORD_0", "COLOR_0"] {
        for count in [2usize, 4] {
            let components = if attribute == "TEXCOORD_0" { 2 } else { 3 };
            let mut data = bin.clone();
            let offset = data.len();
            data.resize(offset + count * components * 4, 0);
            let mut doc: serde_json::Value = serde_json::from_slice(json).expect("JSON");
            doc["meshes"][0]["primitives"][0]["attributes"][attribute] = serde_json::json!(2);
            doc["accessors"].as_array_mut().expect("accessors").push(serde_json::json!({
                "bufferView": 2, "count": count, "type": if components == 2 { "VEC2" } else { "VEC3" }, "componentType": 5126
            }));
            doc["bufferViews"]
                .as_array_mut()
                .expect("views")
                .push(serde_json::json!({
                    "buffer": 0, "byteOffset": offset, "byteLength": data.len() - offset
                }));
            doc["buffers"][0]["byteLength"] = serde_json::json!(data.len());
            let bytes = glb::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &data);
            let error = read(&bytes).expect_err("attribute count must match positions");
            assert!(
                format!("{error}").contains("count does not match POSITION count"),
                "accepted {attribute} count {count} for three positions: {error}"
            );
        }
    }
}

#[test]
fn mirrored_nodes_preserve_front_face_winding() {
    let (json, bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
    for indexed in [false, true] {
        for (parent, child, expected) in [
            ([-1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [0, 2, 1]),
            ([1.0, 1.0, 1.0], [-1.0, 1.0, 1.0], [0, 2, 1]),
            ([-1.0, 1.0, 1.0], [1.0, -1.0, 1.0], [0, 1, 2]),
        ] {
            let mut doc: serde_json::Value = serde_json::from_slice(json).expect("JSON");
            doc["nodes"] = serde_json::json!([
                {"children": [1], "scale": parent}, {"mesh": 0, "scale": child}
            ]);
            if !indexed {
                doc["meshes"][0]["primitives"][0]
                    .as_object_mut()
                    .expect("primitive")
                    .remove("indices");
            }
            let json = serde_json::to_vec(&doc).expect("JSON");
            let mesh = read(&glb::build_glb(&json, &bin)).expect("mirrored GLB");
            assert_eq!(
                mesh.indices(),
                expected,
                "indexed={indexed}, parent={parent:?}, child={child:?}"
            );
            let corners: Vec<_> = mesh
                .indices()
                .iter()
                .map(|&i| glam::Vec3::from_array(mesh.vertices()[i as usize].position))
                .collect();
            assert!((corners[1] - corners[0]).cross(corners[2] - corners[0]).z > 0.0);
        }
    }
}

#[test]
fn reads_minimal_triangle() {
    let bytes = one_triangle_glb();
    let mesh = read(&bytes).expect("valid GLB");
    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.vertices()[1].position, [1.0, 0.0, 0.0]);
}

#[test]
fn rejects_non_glb() {
    let error = read(b"not gltf").expect_err("bytes without the glTF magic are refused");
    assert!(
        matches!(
            error,
            FormatError::BadSignature {
                format: "glTF",
                offset: 0
            }
        ),
        "{error}"
    );
}

#[test]
fn rejects_unsupported_primitive_mode() {
    let bytes = edited_triangle_glb(|doc| {
        let primitive = &mut doc["meshes"][0]["primitives"][0];
        primitive["mode"] = serde_json::json!(6);
        primitive
            .as_object_mut()
            .expect("primitive")
            .remove("indices");
    });
    let err = read(&bytes).unwrap_err();
    assert!(matches!(err, FormatError::Malformed { .. }));
    assert!(
        format!("{err}").contains("primitive mode 6 not supported"),
        "{err}"
    );
}

#[test]
fn explicit_triangles_mode_is_accepted() {
    let bytes = edited_triangle_glb(|doc| {
        let primitive = &mut doc["meshes"][0]["primitives"][0];
        primitive["mode"] = serde_json::json!(4);
        primitive
            .as_object_mut()
            .expect("primitive")
            .remove("indices");
    });
    let mesh = read(&bytes).expect("mode 4 is triangles");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn handles_non_indexed_primitive() {
    let bytes = edited_triangle_glb(|doc| {
        doc["meshes"][0]["primitives"][0]
            .as_object_mut()
            .expect("primitive")
            .remove("indices");
    });
    let mesh = read(&bytes).expect("valid");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn index_values_round_trip_exactly() {
    let json = br#"{"asset":{"version":"2.0"},
"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
"meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],
"accessors":[{"bufferView":0,"count":6,"type":"VEC3","componentType":5126},
             {"bufferView":1,"count":6,"type":"SCALAR","componentType":5125}],
"bufferViews":[{"buffer":0,"byteLength":72},{"buffer":0,"byteOffset":72,"byteLength":24}],
"buffers":[{"byteLength":96}]}"#;
    let mut bin = Vec::new();
    for _ in 0..18 {
        bin.extend_from_slice(&0.0_f32.to_le_bytes());
    }
    for i in [1u32, 4, 2, 5, 0, 3] {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let bytes = glb::build_glb(json, &bin);
    let mesh = read(&bytes).expect("valid GLB");
    assert_eq!(mesh.indices(), &[1, 4, 2, 5, 0, 3]);
}

#[test]
fn ushort_index_values_round_trip() {
    let json = br#"{"asset":{"version":"2.0"},
"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
"meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],
"accessors":[{"bufferView":0,"count":6,"type":"VEC3","componentType":5126},
             {"bufferView":1,"count":6,"type":"SCALAR","componentType":5123}],
"bufferViews":[{"buffer":0,"byteLength":72},{"buffer":0,"byteOffset":72,"byteLength":12}],
"buffers":[{"byteLength":84}]}"#;
    let mut bin = Vec::new();
    for _ in 0..18 {
        bin.extend_from_slice(&0.0_f32.to_le_bytes());
    }
    for i in [1u16, 4, 2, 5, 0, 3] {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let bytes = glb::build_glb(json, &bin);
    let mesh = read(&bytes).expect("valid GLB");
    assert_eq!(mesh.indices(), &[1, 4, 2, 5, 0, 3]);
}

#[test]
fn textured_glb_round_trips_uvs_and_texture() {
    let mesh = read(&textured_quad_glb()).expect("valid textured GLB");

    assert!(mesh.has_uvs());
    let verts = mesh.vertices();
    assert_eq!(verts.len(), 6);
    assert_eq!(verts[0].uv, [0.0, 0.0]);
    assert_eq!(verts[1].uv, [1.0, 0.0]);
    assert_eq!(verts[2].uv, [0.5, 1.0]);

    let tex = mesh.texture().expect("texture should be attached");
    assert_eq!(tex.width, 2);
    assert_eq!(tex.height, 2);
    assert!(
        tex.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [255, 0, 0, 255])
    );
}

#[test]
fn embedded_png_and_jpeg_remain_accepted() {
    for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
        let mesh = read(&textured_triangle_glb(&solid_raster(format), "image/png"));
        assert!(
            mesh.is_ok(),
            "{format:?} texture should remain accepted: {mesh:?}"
        );
    }
}

#[test]
fn valid_bmp_is_rejected_by_whitelist_before_decode() {
    let bmp = solid_raster(image::ImageFormat::Bmp);
    // Claiming a supported MIME type must not widen the real byte-level policy.
    assert_whitelist_rejection(read(&textured_triangle_glb(&bmp, "image/png")));
}

#[test]
fn malformed_bmp_magic_is_rejected_by_whitelist_before_decode() {
    assert_whitelist_rejection(read(&textured_triangle_glb(b"BM", "image/png")));
}

#[test]
fn an_empty_parent_mesh_does_not_hide_the_child_material() {
    let glb_bytes = textured_quad_glb();
    let (json, bin) = glb::split(&glb_bytes).expect("valid GLB fixture");
    let mut doc: serde_json::Value = serde_json::from_slice(json).expect("JSON");
    doc["nodes"] = serde_json::json!([
        {"mesh": 1, "children": [1]},
        {"mesh": 0}
    ]);
    doc["meshes"]
        .as_array_mut()
        .expect("meshes")
        .push(serde_json::json!({"primitives": []}));
    let bytes = glb::build_glb(&serde_json::to_vec(&doc).expect("JSON"), bin);
    let mesh = read(&bytes).expect("valid GLB");
    let texture = mesh
        .texture()
        .expect("the child's material must still be found");
    assert_eq!((texture.width, texture.height), (2, 2));
}

#[test]
fn untextured_glb_has_no_texture() {
    let bytes = one_triangle_glb();
    let mesh = read(&bytes).expect("valid GLB");
    assert!(mesh.texture().is_none(), "untextured mesh got a texture");
    assert!(!mesh.has_uvs(), "mesh with no TEXCOORD_0 reported has_uvs");
}

#[test]
fn applies_node_matrix_transform_through_hierarchy() {
    let transform = transformed_triangle_glb(
        serde_json::json!([
            {"children": [1], "translation": [10, 0, 0]},
            {"mesh": 0, "matrix": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 5, 0, 1]}
        ]),
        [1.0, 2.0, 3.0, 2.0, 2.0, 3.0, 1.0, 3.0, 3.0],
        [0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0],
    );
    let mesh = read(&transform).expect("valid GLB");
    assert_eq!(mesh.triangle_count(), 1);
    assert_vec3_close(mesh.vertices()[0].position, [11.0, 7.0, 3.0]);
    assert_vec3_close(mesh.vertices()[0].normal, [0.0, 0.0, 1.0]);
}

#[test]
fn applies_node_trs_transform_and_normalizes_normals() {
    let transform = transformed_triangle_glb(
        serde_json::json!([
            {"mesh": 0, "translation": [10, 20, 30], "rotation": [0, 0, 0.707_106_77, 0.707_106_77], "scale": [2, 3, 4]}
        ]),
        [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    );
    let mesh = read(&transform).expect("valid GLB");
    assert_eq!(mesh.triangle_count(), 1);
    assert_vec3_close(mesh.vertices()[0].position, [10.0, 22.0, 30.0]);
    assert_vec3_close(mesh.vertices()[0].normal, [0.0, 1.0, 0.0]);
}

#[test]
fn transforms_normals_with_inverse_transpose_for_non_uniform_scale() {
    let transform = transformed_triangle_glb(
        serde_json::json!([{"mesh": 0, "scale": [2, 1, 1]}]),
        [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        [
            0.707_106_77_f32,
            0.707_106_77,
            0.0,
            0.707_106_77,
            0.707_106_77,
            0.0,
            0.707_106_77,
            0.707_106_77,
            0.0,
        ],
    );
    let mesh = read(&transform).expect("valid GLB");
    assert_vec3_close(mesh.vertices()[0].normal, [0.447_213_6, 0.894_427_2, 0.0]);
}

#[test]
fn tolerates_material_without_pbr_base_color_texture() {
    let bytes = edited_triangle_glb(|doc| {
        doc["materials"] = serde_json::json!([{"name": "plain-material"}]);
        doc["meshes"][0]["primitives"][0]["material"] = serde_json::json!(0);
    });
    let mesh = read(&bytes).expect("valid GLB");
    assert_eq!(mesh.triangle_count(), 1);
    assert!(mesh.texture().is_none());
}

#[test]
fn external_buffer_uris_and_nonzero_buffers_are_refused() {
    let json = br#"{"asset":{"version":"2.0"},
"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
"accessors":[{"bufferView":0,"count":3,"type":"VEC3","componentType":5126}],
"bufferViews":[{"buffer":0,"byteLength":36}],
"buffers":[{"byteLength":36,"uri":"scan.bin"}]}"#;
    let bin = [0u8; 36];
    let error = read(&glb::build_glb(json, &bin)).expect_err("an external buffer must be refused");
    assert!(matches!(&error, FormatError::Malformed { .. }), "{error}");
    assert!(format!("{error}").contains("GLB only"), "{error}");

    let json = br#"{"asset":{"version":"2.0"},
"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
"accessors":[{"bufferView":0,"count":3,"type":"VEC3","componentType":5126}],
"bufferViews":[{"buffer":1,"byteLength":36}],
"buffers":[{"byteLength":36},{"byteLength":36}]}"#;
    let error = read(&glb::build_glb(json, &bin)).expect_err("only buffer 0 may be read");
    assert!(matches!(&error, FormatError::Malformed { .. }), "{error}");
    assert!(format!("{error}").contains("GLB only"), "{error}");
}

#[test]
fn rejects_index_count_not_divisible_by_three() {
    let (json, mut bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
    let mut doc: serde_json::Value = serde_json::from_slice(json).expect("JSON");
    doc["accessors"][1]["count"] = serde_json::json!(4);
    doc["bufferViews"][1]["byteLength"] = serde_json::json!(16);
    doc["buffers"][0]["byteLength"] = serde_json::json!(52);
    bin.extend_from_slice(&0u32.to_le_bytes());
    let bytes = glb::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &bin);
    let err = read(&bytes).unwrap_err();
    assert!(matches!(err, FormatError::Malformed { .. }));
    assert!(
        format!("{err}").contains("index count not divisible by 3"),
        "{err}"
    );
}

/// A node that lists itself as a child is malformed, and the error names the cycle.
#[test]
fn rejects_a_node_that_is_its_own_child() {
    let bytes = edited_triangle_glb(|doc| {
        doc["nodes"] = serde_json::json!([{"children": [0], "mesh": 0}]);
    });
    let error = read(&bytes).expect_err("a cyclic node graph is malformed");
    assert!(
        format!("{error}").contains("cyclic"),
        "error should name the cycle: {error}"
    );
}

/// A two-node cycle is rejected by the cycle check, not by the depth bound.
#[test]
fn rejects_a_two_node_cycle() {
    let bytes = edited_triangle_glb(|doc| {
        doc["nodes"] = serde_json::json!([{"children": [1]}, {"children": [0], "mesh": 0}]);
    });
    let error = read(&bytes).expect_err("a two-node cycle is malformed");
    assert!(
        format!("{error}").contains("cyclic"),
        "error should name the cycle: {error}"
    );
}

#[test]
fn accepts_a_parent_with_two_distinct_children() {
    let bytes = edited_triangle_glb(|doc| {
        doc["nodes"] = serde_json::json!([
            {"children": [1, 2]},
            {"mesh": 0, "translation": [0, 0, 0]},
            {"mesh": 0, "translation": [5, 0, 0]}
        ]);
    });
    let mesh = read(&bytes).expect("a tree is valid");
    assert_eq!(mesh.triangle_count(), 2);
}

#[test]
fn rejects_a_node_chain_deeper_than_the_bound() {
    // Refused before recursion reaches a stack overflow.
    let error = read(&chain_glb(60_000)).expect_err("a chain this deep is malformed");
    assert!(
        format!("{error}").contains("nested too deeply"),
        "the error should name the depth: {error}"
    );
}

#[test]
fn rejects_a_chain_one_node_past_the_bound() {
    // The bound is exclusive: a node at `MAX_NODE_DEPTH` is rejected.
    let past = usize::try_from(scene::MAX_NODE_DEPTH).expect("bound fits") + 1;
    let error = read(&chain_glb(past)).expect_err("one node past the bound is malformed");
    assert!(format!("{error}").contains("nested too deeply"), "{error}");
}

#[test]
fn accepts_a_chain_within_the_bound() {
    let depth = usize::try_from(scene::MAX_NODE_DEPTH).expect("bound fits");
    let mesh = read(&chain_glb(depth)).expect("a chain within the bound is legal glTF");
    assert_eq!(
        mesh.vertices().len(),
        0,
        "the fixture carries no primitives; what matters is that it was read"
    );
}

#[test]
fn an_index_sentinel_cannot_wrap_onto_a_valid_vertex() {
    // `base + a` wraps, so the sentinel aliases the vertex before `base`; the
    // first primitive cannot show this because its base is zero.
    let glb = two_primitive_glb_with_index(0xFFFF_FFFF);
    let error = read(&glb).expect_err("an out-of-range corner is malformed");
    assert!(
        matches!(&error, FormatError::Malformed { .. }),
        "the glTF index guard must refuse before the mesh builder: {error}"
    );
    assert!(
        format!("{error}").contains("index out of range for this primitive"),
        "the refusal should name the cause: {error}"
    );
}

#[test]
fn the_scene_index_selects_that_scene() {
    let bytes = edited_triangle_glb(|doc| {
        doc["scenes"] = serde_json::json!([{"nodes": [1]}, {"nodes": [0]}]);
        doc["nodes"] = serde_json::json!([
            {"mesh": 0, "translation": [0, 0, 0]},
            {"mesh": 0, "translation": [5, 0, 0]}
        ]);
        doc["scene"] = serde_json::json!(1);
    });
    let mesh = read(&bytes).expect("valid GLB");
    assert_eq!(mesh.triangle_count(), 1);
    assert_vec3_close(mesh.vertices()[0].position, [0.0, 0.0, 0.0]);
}

#[test]
fn a_scene_index_out_of_range_is_refused() {
    let bytes = edited_triangle_glb(|doc| {
        doc["scene"] = serde_json::json!(1);
    });
    let error = read(&bytes).expect_err("scene index 1 does not exist");
    assert!(format!("{error}").contains("scene out of range"), "{error}");
}
