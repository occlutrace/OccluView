use super::*;
use occluview_core::{Mesh, Vertex};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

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
fn convert_file_routes_through_writer_format_mapping() {
    let input = temp_output_path("obj");
    let output = temp_output_path("ply");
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

    let (format, report) = convert_file(&input, &output).expect("convert");
    assert_eq!(format, ExportFormat::Ply);
    assert!(
        !report.warnings.contains(&MeshWriteWarning::UvsNotWritten),
        "PLY carries the coordinates as per-vertex s/t, so a conversion must not              report them as dropped"
    );
    let written = fs::read(&output).expect("the exported ply");
    let header_end = written
        .windows(b"end_header\n".len())
        .position(|window| window == b"end_header\n")
        .expect("end header");
    let header = String::from_utf8_lossy(&written[..header_end]);
    assert!(header.contains("property float s\nproperty float t\n"));
    assert!(output.exists());
    let _ = fs::remove_file(input);
    let _ = fs::remove_file(output);
}

#[test]
fn stl_export_rejects_point_clouds() {
    let path = temp_output_path("stl");
    let mesh = Mesh::point_cloud(
        Some("cloud".to_string()),
        vec![
            Vertex::at(glam::Vec3::new(0.0, 0.0, 0.0)),
            Vertex::at(glam::Vec3::new(1.0, 0.0, 0.0)),
            Vertex::at(glam::Vec3::new(0.0, 1.0, 0.0)),
        ],
    );

    let error = write_mesh_overwrite(
        &path,
        &mesh,
        MeshWriteFormat::StlBinary,
        MeshWriteOptions::default(),
    )
    .expect_err("point cloud to stl");
    assert!(error.to_string().contains("triangle mesh"));
    let _ = fs::remove_file(path);
}

#[test]
fn repeated_terminal_output_extension_is_collapsed_before_writing() {
    assert_eq!(
        normalize_output_path(PathBuf::from("case/scan.stl.stl")),
        PathBuf::from("case/scan.stl")
    );
    assert_eq!(
        normalize_output_path(PathBuf::from("case/scan.STL.StL")),
        PathBuf::from("case/scan.StL")
    );
    assert_eq!(
        normalize_output_path(PathBuf::from("case/scan.stl.obj")),
        PathBuf::from("case/scan.stl.obj")
    );
}

#[cfg(unix)]
#[test]
fn repeated_terminal_extension_is_collapsed_for_non_utf8_names() {
    use std::ffi::OsString;
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    let path = PathBuf::from(OsString::from_vec(b"scan\xff.stl.stl".to_vec()));
    let normalized = normalize_output_path(path);

    assert_eq!(normalized.as_os_str().as_bytes(), b"scan\xff.stl");
}

fn temp_output_path(extension: &str) -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    std::env::temp_dir().join(format!("occluview-export-{unique}.{extension}"))
}
