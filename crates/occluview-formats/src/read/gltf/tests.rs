//! Tests for the glTF GLB reader, materials, textures and transforms.

use super::test_support;
use super::*;

mod admission;
mod fixtures;
mod reader;

use fixtures::{solid_raster, textured_triangle_glb};

#[test]
fn the_public_reader_accounts_for_texture_decode_memory_before_parsing() {
    // A position stream costs 24 bytes a vertex, so this one ends 256 MiB under the budget on
    // its own, and the 512 MiB of texture decode memory takes it over.
    let budget = crate::support::memory::scene_import_memory_budget_bytes();
    let count = (budget - (256 << 20)) / 24;
    let glb = |textures: &str| {
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},
"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],
{textures}
"accessors":[{{"bufferView":0,"count":{count},"type":"VEC3","componentType":5126}}],
"bufferViews":[{{"buffer":0,"byteLength":12}}],
"buffers":[{{"byteLength":12}}]}}"#
        );
        test_support::build_glb(json.as_bytes(), &[0; 12])
    };
    let error = read(&glb(r#""textures":[],"#))
        .expect_err("geometry plus texture workspace exceeds the import budget");
    assert!(
        matches!(error, FormatError::MemoryBudgetExceeded { .. }),
        "the public reader must include texture decode memory in its budget: {error}"
    );
    let error = read(&glb("")).expect_err("twelve bytes cannot hold that many positions");
    assert!(
        !matches!(error, FormatError::MemoryBudgetExceeded { .. }),
        "without textures the same geometry is inside the budget: {error}"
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
        let bytes = test_support::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &bin);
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
    let bytes = test_support::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &bin);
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
    let bytes = test_support::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &bin);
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
    let bytes = test_support::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &bin);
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
    let bytes = test_support::build_glb(&serde_json::to_vec(&doc).expect("JSON"), bin);
    let mesh = read(&bytes).expect("default-valued fields are representable");
    assert_eq!(mesh.texture().expect("texture").width(), 1);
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
        let bytes = test_support::build_glb(&serde_json::to_vec(&doc).expect("JSON"), bin);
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
        let bytes = test_support::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &bin);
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
            let bytes = test_support::build_glb(&serde_json::to_vec(&doc).expect("JSON"), &data);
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
            let mesh = read(&test_support::build_glb(&json, &bin)).expect("mirrored GLB");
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
