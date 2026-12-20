//! Export naming tests: default stems, path normalization, and filename sanitization.

#![allow(
    clippy::expect_used,
    reason = "Naming tests assert fixed export path expectations."
)]

use super::*;
use crate::app::layer_export::naming::sanitize_filename_stem;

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
fn a_layer_index_beyond_the_scene_does_not_overflow_the_default_stem() -> Result<()> {
    let scene = exportable_scene()?;
    let paths: Vec<PathBuf> = Vec::new();

    let stem = default_layer_export_stem(&paths, &scene, usize::MAX, MeshWriteFormat::StlBinary);

    assert_eq!(stem, format!("layer-{}", usize::MAX));
    Ok(())
}

#[test]
fn generated_stems_remove_path_separators_and_leading_dots() {
    assert_eq!(sanitize_filename_stem("../../etc/passwd"), "_.._etc_passwd");
    assert_eq!(sanitize_filename_stem(r"..\..\scan"), "_.._scan");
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
fn export_dialog_keeps_the_chosen_repeated_terminal_extensions() {
    assert_eq!(
        normalize_layer_export_path(PathBuf::from("edited.stl.stl"), MeshWriteFormat::StlBinary),
        PathBuf::from("edited.stl.stl")
    );
    assert_eq!(
        normalize_layer_export_path(PathBuf::from("edited.STL.StL"), MeshWriteFormat::StlBinary),
        PathBuf::from("edited.STL.StL")
    );
    assert_eq!(
        normalize_layer_export_path(
            PathBuf::from("case/edited.ply.ply.ply"),
            MeshWriteFormat::PlyBinaryLittleEndian,
        ),
        PathBuf::from("case/edited.ply.ply.ply")
    );
    assert_eq!(
        normalize_layer_export_path(PathBuf::from("edited.stl.obj"), MeshWriteFormat::StlBinary),
        PathBuf::from("edited.stl.obj"),
        "a different final format is an intentional filename, not a duplicate"
    );
}

#[cfg(unix)]
#[test]
fn export_dialog_keeps_repeated_extensions_for_non_utf8_names() {
    use std::ffi::OsString;
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    let path = PathBuf::from(OsString::from_vec(b"edited\xff.stl.stl".to_vec()));
    let normalized = normalize_layer_export_path(path, MeshWriteFormat::StlBinary);

    assert_eq!(normalized.as_os_str().as_bytes(), b"edited\xff.stl.stl");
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
    let directory = std::env::temp_dir().join(format!("occluview-export-{}", std::process::id()));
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
