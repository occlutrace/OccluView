use std::fs::File;

use occluview_formats::dispatch::dispatch_by_kind;

use super::*;
use crate::preview_scene::test_support::{
    binary_stl_triangle, noisy_obj_with_early_faces, obj_with_early_faces, valid_obj_tiles,
};

#[test]
fn preview_scene_detects_stream_backed_obj_without_extension() {
    let obj = br"# stream-backed OBJ from Explorer
v 0 0 0 255 220 180
v 1 0 0 255 220 180
v 0 1 0 255 220 180
f 1 2 3
";

    let state = PreviewSceneState::from_bytes(None, obj);

    assert!(
        state.is_ok(),
        "preview streams should use shell format inference for OBJ text instead of falling back to placeholder"
    );
}

#[test]
fn preview_scene_rejects_geometry_that_cannot_render() {
    let empty_ply = concat!(
        "ply\nformat ascii 1.0\nelement vertex 0\n",
        "property float x\nproperty float y\nproperty float z\nend_header\n",
    )
    .as_bytes();
    let collinear_stl = occluview_core::test_support::binary_stl(&[[
        0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 2.0, 0.0, 0.0,
    ]]);
    let cases: [(Option<&str>, &[u8]); 2] =
        [(Some("ply"), empty_ply), (Some("stl"), &collinear_stl)];
    for (extension, bytes) in cases {
        let Err(error) = PreviewSceneState::from_bytes(extension, bytes) else {
            panic!("non-renderable {extension:?} input must fail");
        };
        assert!(
            error.to_string().contains("no renderable geometry"),
            "{error}"
        );
    }
}

#[test]
fn preview_scene_uses_canonical_obj_mesh_inside_fidelity_budget() {
    let obj = valid_obj_tiles(2 * 1024 * 1024);
    assert!(
        obj.len() as u64 <= full_fidelity_file_bytes(FormatKind::Obj),
        "fixture should stay inside preview's full-fidelity OBJ budget"
    );
    let full_mesh = dispatch_by_kind(FormatKind::Obj, &obj)
        .expect("canonical OBJ parser should load valid preview fixture");

    let preview_mesh = load_preview_mesh_from_bytes_kind(FormatKind::Obj, &obj)
        .expect("preview OBJ mesh should load");

    assert_eq!(
        preview_mesh.triangle_count(),
        full_mesh.triangle_count(),
        "valid OBJ live preview should keep full mesh fidelity instead of showing a sparse placeholder-like surrogate"
    );
}

#[test]
fn preview_scene_recovers_800kb_obj_through_fast_surrogate() {
    let obj = obj_with_early_faces(800 * 1024);
    assert!(
        obj.len() >= 800 * 1024,
        "fixture should cover an 800 KiB OBJ; got {} bytes",
        obj.len()
    );
    assert!(
        dispatch_by_kind(FormatKind::Obj, &obj).is_err(),
        "fixture must be beyond the canonical OBJ reader so the surrogate path runs"
    );

    let state = PreviewSceneState::from_bytes(Some("obj"), &obj);

    assert!(
        state.is_ok(),
        "preview should recover OBJ geometry through the fast surrogate before falling back to placeholder"
    );
    let state = state.expect("preview OBJ mesh should load");
    assert!(
        state
            .scene
            .meshes()
            .first()
            .is_some_and(|entry| entry.mesh.triangle_count() > 0),
        "fast surrogate should recover at least one triangle from the 800 KiB OBJ"
    );
}

#[test]
fn preview_scene_recovers_noisy_800kb_obj_stream_without_extension_hint() {
    let obj = noisy_obj_with_early_faces(800 * 1024);
    assert!(
        obj.len() >= 800 * 1024,
        "fixture should cover an 800 KiB OBJ; got {} bytes",
        obj.len()
    );
    assert!(
        dispatch_by_kind(FormatKind::Obj, &obj).is_err(),
        "fixture must be beyond the canonical OBJ reader so the surrogate path runs"
    );

    let state = PreviewSceneState::from_bytes(None, &obj);

    assert!(
        state.is_ok(),
        "Explorer preview streams should recover noisy OBJ geometry without relying on a file extension hint"
    );
    let state = state.expect("preview OBJ mesh should load");
    assert!(
        state
            .scene
            .meshes()
            .first()
            .is_some_and(|entry| entry.mesh.triangle_count() > 0),
        "fast surrogate should recover at least one triangle from the 800 KiB OBJ"
    );
}

#[test]
fn preview_metadata_error_does_not_name_the_scan_path() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock after the Unix epoch")
        .as_nanos();
    let file = std::env::temp_dir().join(format!("occluview-missing-{stamp}-scan.stl"));
    let Err(error) = PreviewSceneState::from_file(&file) else {
        panic!("a missing file must fail");
    };
    let message = error.to_string();
    assert!(
        message.contains("preview metadata read failed"),
        "{message}"
    );
    assert!(!message.contains("occluview-missing-"), "{message}");
    assert!(!message.contains("scan.stl"), "{message}");
}

#[test]
fn preview_scene_loads_a_small_stl_file_from_disk() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock after the Unix epoch")
        .as_nanos();
    let file = std::env::temp_dir().join(format!(
        "occluview-preview-{}-{stamp}.stl",
        std::process::id()
    ));
    std::fs::write(&file, binary_stl_triangle()).expect("STL fixture should be written");

    let loaded = PreviewSceneState::from_file(&file);

    occluview_formats::remove_best_effort(&file);
    let state = loaded.expect("a small STL file path should load");
    assert_eq!(state.scene.meshes().len(), 1);
    assert_eq!(state.scene.meshes()[0].mesh.triangle_count(), 1);
}

#[test]
fn preview_file_over_the_input_cap_is_rejected_before_reading() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock after the Unix epoch")
        .as_nanos();
    let file = std::env::temp_dir().join(format!(
        "occluview-oversize-{}-{stamp}.stl",
        std::process::id()
    ));
    let handle = File::create(&file).expect("oversize fixture should be created");
    handle
        .set_len(MAX_THUMBNAIL_INPUT_BYTES as u64 + 1)
        .expect("oversize fixture should be sized");
    drop(handle);

    let loaded = PreviewSceneState::from_file(&file);

    occluview_formats::remove_best_effort(&file);
    let Err(error) = loaded else {
        panic!("a preview input over the cap must fail");
    };
    let message = error.to_string();
    assert!(message.contains("preview input too large"), "{message}");
    assert!(
        message.contains(&MAX_THUMBNAIL_INPUT_BYTES.to_string()),
        "{message}"
    );
    assert!(!message.contains("occluview-oversize-"), "{message}");
}

#[test]
fn preview_file_rejects_a_directory_before_reading() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock after the Unix epoch")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "occluview-directory-{}-{stamp}.stl",
        std::process::id()
    ));
    std::fs::create_dir(&directory).expect("directory fixture should be created");

    let loaded = PreviewSceneState::from_file(&directory);

    drop(std::fs::remove_dir(&directory));
    let Err(error) = loaded else {
        panic!("a directory preview input must fail");
    };
    assert!(
        error
            .to_string()
            .contains("preview input is not a regular file"),
        "{error}"
    );
}
