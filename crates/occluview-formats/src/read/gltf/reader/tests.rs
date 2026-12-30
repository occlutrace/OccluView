use super::*;

#[test]
fn unsupported_or_missing_asset_version_is_refused() {
    for version in [Some("1.0"), None] {
        let mut json = serde_json::json!({ "scenes": [{}] });
        if let Some(version) = version {
            json["asset"] = serde_json::json!({ "version": version });
        }
        let doc: schema::Document = serde_json::from_value(json).expect("document with scenes");
        let error = read_doc(&doc, &[], 0).expect_err("only glTF 2.0 asset.version is read");
        assert!(error.to_string().contains("asset version"), "{error}");
    }
}

#[test]
fn a_missing_or_out_of_range_scene_is_refused() {
    for json in [
        serde_json::json!({ "asset": { "version": "2.0" }, "scenes": [] }),
        serde_json::json!({ "asset": { "version": "2.0" }, "scenes": [{}], "scene": 1 }),
    ] {
        let doc: schema::Document =
            serde_json::from_value(json).expect("document with a bad scene index");
        let error = read_doc(&doc, &[], 0).expect_err("the selected scene does not exist");
        assert!(error.to_string().contains("scene out of range"), "{error}");
    }
}

#[test]
fn audit_formats_055_1_instanced_nodes_share_one_mesh() {
    let doc: schema::Document = serde_json::from_value(serde_json::json!({
        "asset": { "version": "2.0" },
        "scenes": [{ "nodes": [0, 1, 2, 3, 4] }],
        "nodes": [{ "mesh": 0 }, { "mesh": 0 }, { "mesh": 0 }, { "mesh": 0 }, { "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1 }] }],
        "accessors": [
            { "bufferView": 0, "count": 3, "type": "VEC3", "componentType": 5126 },
            { "bufferView": 1, "count": 3, "type": "SCALAR", "componentType": 5125 }
        ],
        "bufferViews": [
            { "buffer": 0, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 36, "byteLength": 12 }
        ],
        "buffers": [{ "byteLength": 48 }]
    }))
    .expect("five nodes instancing one triangle");
    let mut bin = Vec::new();
    for value in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bin.extend_from_slice(&value.to_le_bytes());
    }
    for index in 0_u32..3 {
        bin.extend_from_slice(&index.to_le_bytes());
    }
    assert_eq!(bin.len(), 48);
    // The GLB these stand for holds the JSON above as well, about 600 bytes in all.
    let mesh = read_doc(&doc, &bin, 600).expect("five nodes may instance the same glTF mesh");
    assert_eq!(mesh.triangle_count(), 5);
}
