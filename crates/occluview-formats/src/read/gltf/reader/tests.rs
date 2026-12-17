use super::*;

#[test]
fn unsupported_or_missing_asset_version_is_refused() {
    for version in [Some("1.0"), None] {
        let mut json = serde_json::json!({ "scenes": [{}] });
        if let Some(version) = version {
            json["asset"] = serde_json::json!({ "version": version });
        }
        let doc: schema::Document = serde_json::from_value(json).expect("document with scenes");
        let error = read_doc(&doc, &[]).expect_err("only glTF 2.0 asset.version is read");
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
        let error = read_doc(&doc, &[]).expect_err("the selected scene does not exist");
        assert!(error.to_string().contains("scene out of range"), "{error}");
    }
}
