//! Tests for CLI export routing and error messages.

#![allow(
    clippy::expect_used,
    reason = "export tests assert fixture setup and parsed output with expect"
)]

use std::fs;

use super::*;

#[test]
fn output_extension_maps_to_supported_formats() {
    assert_eq!(
        ExportFormat::from_output_path(Path::new("scan.obj"), "convert").expect("obj"),
        ExportFormat::Obj
    );
    assert_eq!(
        ExportFormat::from_output_path(Path::new("scan.ply"), "convert").expect("ply"),
        ExportFormat::Ply
    );
    assert_eq!(
        ExportFormat::from_output_path(Path::new("scan.stl"), "convert").expect("stl"),
        ExportFormat::Stl
    );
}

/// The error must name the command that was invoked.
#[test]
fn an_unsupported_output_names_the_calling_command() {
    let message = ExportFormat::from_output_path(Path::new("scan.glb"), "convert")
        .expect_err("glb export should not be supported yet")
        .to_string();
    assert!(message.starts_with("convert: "), "{message}");
    assert!(message.contains("unsupported output format"), "{message}");

    let message = ExportFormat::from_output_path(Path::new("scan.glb"), "close-holes")
        .expect_err("glb export should not be supported yet")
        .to_string();
    assert!(message.starts_with("close-holes: "), "{message}");

    let message = ExportFormat::from_output_path(Path::new("scan"), "close-holes")
        .expect_err("an extension-less output cannot name a format")
        .to_string();
    assert!(message.starts_with("close-holes: "), "{message}");
    assert!(message.contains("has no extension"), "{message}");
}

#[test]
fn unsupported_output_extension_is_rejected_before_loading_the_input() {
    let missing = Path::new("missing.obj");
    let convert_error = convert_file(missing, Path::new("out.glb"), None)
        .expect_err("unsupported output extension")
        .to_string();
    assert!(convert_error.starts_with("convert: "), "{convert_error}");
    assert!(
        convert_error.contains("unsupported output format"),
        "{convert_error}"
    );
    let close_error = close_holes_file(missing, Path::new("out.glb"), None, None)
        .expect_err("unsupported output extension")
        .to_string();
    assert!(close_error.starts_with("close-holes: "), "{close_error}");
    assert!(
        close_error.contains("unsupported output format"),
        "{close_error}"
    );
}

#[test]
fn convert_file_routes_through_writer_format_mapping() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = directory.path().join("scan.obj");
    let output = directory.path().join("scan.ply");
    fs::write(
        &input,
        "o sample\n\
             v 0 0 0 255 0 0\n\
             v 1 0 0 0 255 0\n\
             v 0 1 0 0 0 255\n\
             vt 0 0\n\
             vt 1 0\n\
             vt 0 1\n\
             vn 0 0 1\n\
             vn 0 0 1\n\
             vn 0 0 1\n\
             f 1/1/1 2/2/2 3/3/3\n",
    )
    .expect("seed input obj");

    let (format, report) = convert_file(&input, &output, None).expect("convert");
    assert_eq!(format, ExportFormat::Ply);
    assert!(
        !report.warnings.contains(&MeshWriteWarning::UvsNotWritten),
        "PLY carries the coordinates as per-vertex s/t, so a conversion must not report them as dropped"
    );
    let written = fs::read(&output).expect("the exported ply");
    let header_end = written
        .windows(b"end_header\n".len())
        .position(|window| window == b"end_header\n")
        .expect("end header");
    let header = String::from_utf8_lossy(&written[..header_end]);
    assert!(header.contains("property float s\nproperty float t\n"));
}
