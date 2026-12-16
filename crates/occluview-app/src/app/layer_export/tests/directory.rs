//! Export directory tests: candidate folders and derived layer defaults.

use super::*;

#[test]
fn export_directory_candidates_list_each_folder_once() {
    let paths = vec![
        PathBuf::from("/case/upper/upper.stl"),
        PathBuf::from("/case/lower/lower.ply"),
    ];

    assert_eq!(
        export_directory_candidates(&paths, 0, Some(Path::new("/case/upper"))),
        vec![PathBuf::from("/case/upper"), PathBuf::from("/case/lower")],
        "the remembered export folder repeats the exact source folder"
    );
}

#[test]
fn derived_layer_uses_its_neighbour_for_folder_and_format() {
    let paths = vec![PathBuf::new(), PathBuf::from("/case/scans/upper.obj")];

    let Ok(scene) = exportable_scene() else {
        panic!("required test setup or expected result was missing");
    };
    let plain = (*scene.meshes()[0].mesh).clone();
    assert_eq!(
        automatic_export_format(&paths, 0, &plain),
        MeshWriteFormat::Obj,
        "a layer with no file of its own takes its neighbour's format"
    );
    assert_eq!(
        export_directory_candidates(&paths, 0, None),
        vec![PathBuf::from("/case/scans")]
    );
}

#[test]
fn export_directory_prefers_the_exact_layer_source() {
    let paths = vec![
        PathBuf::from("/case/upper/upper.stl"),
        PathBuf::from("/case/lower/lower.ply"),
    ];

    assert_eq!(
        export_directory_candidates(&paths, 1, None),
        vec![PathBuf::from("/case/lower"), PathBuf::from("/case/upper")]
    );
    let Ok(scene) = exportable_scene() else {
        panic!("required test setup or expected result was missing");
    };
    let plain = (*scene.meshes()[0].mesh).clone();
    assert_eq!(
        automatic_export_format(&paths, 1, &plain),
        MeshWriteFormat::PlyBinaryLittleEndian,
        "the layer's own .ply is kept"
    );
}

#[test]
fn a_split_part_prefers_its_source_over_an_earlier_case() {
    // Split parts sit right after their source, so the backward neighbour is the source scan.
    let paths = vec![
        PathBuf::from("/other-case/scan.stl"),
        PathBuf::from("/case/scans/bridge.stl"),
        PathBuf::new(),
    ];

    assert_eq!(
        export_directory_candidates(&paths, 2, None),
        vec![PathBuf::from("/case/scans")]
    );
    let Ok(scene) = exportable_scene() else {
        panic!("required test setup or expected result was missing");
    };
    let plain = (*scene.meshes()[0].mesh).clone();
    assert_eq!(
        automatic_export_format(&paths, 2, &plain),
        MeshWriteFormat::StlBinary,
        "the split part takes the source it descends from"
    );
}

#[test]
fn the_last_export_folder_backs_up_a_layer_with_no_sources_anywhere() {
    let paths = vec![PathBuf::new()];

    assert_eq!(
        export_directory_candidates(&paths, 0, Some(Path::new("/exports/today"))),
        vec![PathBuf::from("/exports/today")]
    );
    assert!(export_directory_candidates(&paths, 0, None).is_empty());
}

#[test]
fn a_folder_that_no_longer_exists_is_passed_over() {
    let vanished = PathBuf::from("/occluview-test-this-folder-does-not-exist");
    let temp = std::env::temp_dir();

    assert_eq!(
        first_existing_directory(vec![vanished.clone(), temp.clone()]),
        Some(temp)
    );
    assert_eq!(first_existing_directory(vec![vanished]), None);
}
