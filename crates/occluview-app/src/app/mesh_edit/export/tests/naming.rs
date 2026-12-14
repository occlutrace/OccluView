#![allow(clippy::expect_used)]

use super::*;
use crate::app::mesh_edit::export::naming::sanitize_filename_stem;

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
fn batch_export_stem_prefers_the_source_name_and_removes_its_format_suffix() -> Result<()> {
    let scene = exportable_scene()?;
    let paths = vec![PathBuf::from("upper.stl")];
    assert_eq!(
        default_layer_export_stem(&paths, &scene, 0, MeshWriteFormat::StlBinary),
        "upper"
    );
    let repeated = vec![PathBuf::from("upper.stl.stl")];
    assert_eq!(
        default_layer_export_stem(&repeated, &scene, 0, MeshWriteFormat::StlBinary),
        "upper"
    );
    Ok(())
}

#[test]
fn derived_layer_stem_uses_the_nearest_source_when_it_has_no_path() -> Result<()> {
    let scene = exportable_scene()?;
    let paths = vec![PathBuf::new(), PathBuf::from("/case/upper.obj")];
    assert_eq!(
        default_layer_export_stem(&paths, &scene, 0, MeshWriteFormat::Obj),
        "upper"
    );
    Ok(())
}

#[test]
fn generated_stems_avoid_windows_device_names() {
    assert_eq!(sanitize_filename_stem("CON"), "_CON");
    assert_eq!(sanitize_filename_stem("lpt1.final"), "_lpt1.final");
    assert_eq!(sanitize_filename_stem("COM10"), "COM10");
}

#[test]
fn generated_stems_remove_path_separators_and_leading_dots() {
    assert_eq!(sanitize_filename_stem("../../etc/passwd"), "_.._etc_passwd");
    assert_eq!(sanitize_filename_stem(r"..\..\scan"), "_.._scan");
}

#[test]
fn export_status_can_carry_writer_warnings_without_dropping_the_success() {
    let locale = crate::i18n::LocaleManager::for_tests();
    let rendered =
        append_mesh_export_warnings("Scene saved".to_owned(), Some("UVs not included"), &locale);

    assert!(rendered.starts_with("Scene saved"));
    assert!(rendered.contains("UVs not included"));
}

#[test]
fn a_read_only_source_format_falls_to_what_the_scan_holds() -> Result<()> {
    let scene = exportable_scene()?;
    let plain = (*scene.meshes()[0].mesh).clone();
    let paths = vec![PathBuf::from("source-scan.glb")];

    // A geometry-only scan from a format with no writer becomes STL.
    let format = automatic_export_format(&paths, 0, &plain);
    assert_eq!(format, MeshWriteFormat::StlBinary);
    assert_eq!(
        default_layer_export_name(&paths, &scene, 0, format),
        "source-scan-edited.stl"
    );

    let mut coloured = plain;
    coloured.set_texture(occluview_core::MeshTexture::new(1, 1, vec![1, 2, 3, 255]));
    let format = automatic_export_format(&paths, 0, &coloured);
    assert_eq!(format, MeshWriteFormat::PlyBinaryLittleEndian);
    assert_eq!(
        default_layer_export_name(&paths, &scene, 0, format),
        "source-scan-edited.ply"
    );
    Ok(())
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

#[test]
fn export_without_an_extension_uses_the_source_format() {
    assert_eq!(
        normalize_layer_export_path(PathBuf::from("edited"), MeshWriteFormat::StlBinary),
        PathBuf::from("edited.stl")
    );
    assert_eq!(
        normalize_layer_export_path(PathBuf::from("edited.obj"), MeshWriteFormat::StlBinary),
        PathBuf::from("edited.obj")
    );
}

#[test]
fn export_dialog_does_not_persist_repeated_terminal_extensions() {
    assert_eq!(
        normalize_layer_export_path(PathBuf::from("edited.stl.stl"), MeshWriteFormat::StlBinary),
        PathBuf::from("edited.stl")
    );
    assert_eq!(
        normalize_layer_export_path(PathBuf::from("edited.STL.StL"), MeshWriteFormat::StlBinary),
        PathBuf::from("edited.StL")
    );
    assert_eq!(
        normalize_layer_export_path(
            PathBuf::from("case/edited.ply.ply.ply"),
            MeshWriteFormat::PlyBinaryLittleEndian,
        ),
        PathBuf::from("case/edited.ply")
    );
    assert_eq!(
        normalize_layer_export_path(PathBuf::from("edited.stl.obj"), MeshWriteFormat::StlBinary),
        PathBuf::from("edited.stl.obj"),
        "a different final format is an intentional filename, not a duplicate"
    );
}

#[cfg(unix)]
#[test]
fn export_dialog_collapses_repeated_extension_for_non_utf8_names() {
    use std::ffi::OsString;
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    let path = PathBuf::from(OsString::from_vec(b"edited\xff.stl.stl".to_vec()));
    let normalized = normalize_layer_export_path(path, MeshWriteFormat::StlBinary);

    assert_eq!(normalized.as_os_str().as_bytes(), b"edited\xff.stl");
}

#[test]
fn two_layers_with_the_same_file_name_get_two_files() {
    let layers = vec![
        ("upper".to_owned(), MeshWriteFormat::StlBinary),
        ("upper".to_owned(), MeshWriteFormat::StlBinary),
        ("lower".to_owned(), MeshWriteFormat::StlBinary),
    ];

    let destinations = unique_layer_export_paths(Path::new("/case"), &layers);

    assert_eq!(destinations.len(), 3);
    assert_eq!(destinations[0], Path::new("/case/upper.stl"));
    assert_eq!(destinations[1], Path::new("/case/upper (2).stl"));
    assert_eq!(destinations[2], Path::new("/case/lower.stl"));
}

#[test]
fn every_destination_in_a_batch_is_distinct() {
    let layers: Vec<(String, MeshWriteFormat)> = (0..6)
        .map(|_| ("scan".to_owned(), MeshWriteFormat::PlyBinaryLittleEndian))
        .collect();

    let destinations = unique_layer_export_paths(Path::new("/case"), &layers);

    let mut seen = std::collections::HashSet::new();
    for path in &destinations {
        assert!(
            seen.insert(path.clone()),
            "batch export produced a duplicate destination: {}",
            path.display()
        );
    }
    assert_eq!(destinations.len(), layers.len());
}

#[test]
fn a_name_that_differs_only_in_case_still_counts_as_taken() {
    let layers = vec![
        ("Upper".to_owned(), MeshWriteFormat::StlBinary),
        ("upper".to_owned(), MeshWriteFormat::StlBinary),
    ];

    let destinations = unique_layer_export_paths(Path::new("/case"), &layers);

    assert_eq!(destinations[0], Path::new("/case/Upper.stl"));
    assert_eq!(destinations[1], Path::new("/case/upper (2).stl"));
}

#[test]
fn a_file_already_in_the_directory_is_not_overwritten() {
    let directory =
        std::env::temp_dir().join(format!("occluview-export-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("create the test directory");
    std::fs::write(directory.join("upper.stl"), b"previous export")
        .expect("write the previous export");

    let layers = vec![("upper".to_owned(), MeshWriteFormat::StlBinary)];
    let destinations = unique_layer_export_paths(&directory, &layers);

    assert_eq!(
        destinations[0],
        directory.join("upper (2).stl"),
        "the export already in the folder must survive the next one"
    );

    std::fs::write(directory.join("Lower.stl"), b"previous export")
        .expect("write the previous export");
    let layers = vec![("lower".to_owned(), MeshWriteFormat::StlBinary)];
    let destinations = unique_layer_export_paths(&directory, &layers);
    assert_eq!(destinations[0], directory.join("lower (2).stl"));

    std::fs::remove_dir_all(&directory).ok();
}

#[test]
fn the_same_stem_in_two_formats_needs_no_suffix() {
    let layers = vec![
        ("scan".to_owned(), MeshWriteFormat::StlBinary),
        ("scan".to_owned(), MeshWriteFormat::PlyBinaryLittleEndian),
    ];

    let destinations = unique_layer_export_paths(Path::new("/case"), &layers);

    assert_eq!(destinations[0], Path::new("/case/scan.stl"));
    assert_eq!(destinations[1], Path::new("/case/scan.ply"));
}
