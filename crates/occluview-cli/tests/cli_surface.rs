//! Black-box tests for the command-line interface.

#![allow(
    clippy::expect_used,
    reason = "black-box CLI tests assert subprocess setup and output with expect"
)]

use std::path::Path;
use std::process::{Command, Output};

fn run(directory: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_occluview-cli"))
        .current_dir(directory)
        .args(args)
        .output()
        .expect("run occluview-cli")
}

fn entries(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .expect("read the scratch directory")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn triangle_obj() -> &'static str {
    "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n"
}

fn tetrahedron_obj() -> &'static str {
    "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nf 1 3 2\nf 1 2 4\nf 1 4 3\nf 2 3 4\n"
}

/// One-triangle GLB from the shared chunks, with both chunks padded to four bytes.
fn unit_triangle_glb() -> Vec<u8> {
    let (json, bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
    let json_pad = (4 - json.len() % 4) % 4;
    let bin_pad = (4 - bin.len() % 4) % 4;
    let total = 12 + 8 + json.len() + json_pad + 8 + bin.len() + bin_pad;
    let mut glb = Vec::with_capacity(total);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&u32::try_from(total).expect("GLB fits in u32").to_le_bytes());
    glb.extend_from_slice(
        &u32::try_from(json.len() + json_pad)
            .expect("JSON chunk fits in u32")
            .to_le_bytes(),
    );
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(json);
    let padded_json_len = glb.len() + json_pad;
    glb.resize(padded_json_len, b' ');
    glb.extend_from_slice(
        &u32::try_from(bin.len() + bin_pad)
            .expect("BIN chunk fits in u32")
            .to_le_bytes(),
    );
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    let padded_bin_len = glb.len() + bin_pad;
    glb.resize(padded_bin_len, 0);
    glb
}

#[test]
fn help_after_the_file_position_is_refused_by_info() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let output = run(directory.path(), &["info", "scan.obj", "--help"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("expected file paths"), "{stderr}");
    assert!(stderr.contains("--help"), "{stderr}");
}

#[test]
fn info_reports_the_detected_format_for_mislabeled_files() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(
        directory.path().join("scan.obj"),
        b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n1 2 3\n",
    )
    .expect("mislabeled PLY");
    let output = run(directory.path(), &["info", "scan.obj"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout
            .lines()
            .any(|line| line.strip_prefix("Format:").map(str::trim) == Some("ply")),
        "{stdout}"
    );
}

#[test]
fn info_multi_file_reports_each_detected_format() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(
        directory.path().join("scan.obj"),
        b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n1 2 3\n",
    )
    .expect("mislabeled PLY");
    std::fs::write(directory.path().join("second.obj"), triangle_obj()).expect("write OBJ fixture");
    let output = run(directory.path(), &["info", "scan.obj", "second.obj"]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout
            .lines()
            .any(|line| line.contains("scan.obj") && line.contains("format=ply")),
        "info FILE [FILE ...] must report the detected format of each file: {stdout}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line.contains("second.obj") && line.contains("format=obj")),
        "info FILE [FILE ...] must report the detected format of each file: {stdout}"
    );
}

#[test]
fn help_prints_output_placeholders_with_single_braces() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let output = run(directory.path(), &["--help"]);

    assert!(output.status.success(), "--help should succeed");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("-o output.{stl|ply|obj}"),
        "the output placeholder must be literal text: {stdout:?}"
    );
    assert!(!stdout.contains("{{"), "no doubled braces: {stdout:?}");
}

#[test]
fn help_is_answered_on_stdout_and_writes_nothing() {
    let directory = tempfile::tempdir().expect("temporary directory");
    for args in [
        vec!["--help"],
        vec!["thumbnail", "--help"],
        vec!["info", "-h"],
    ] {
        let output = run(directory.path(), &args);
        assert!(
            output.status.success(),
            "{args:?} should succeed, got {:?}",
            output.status
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("USAGE:"),
            "{args:?} should print the usage text on stdout, got {stdout:?}"
        );
        assert!(
            output.stderr.is_empty(),
            "{args:?} should leave stderr alone, got {:?}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            entries(directory.path()).is_empty(),
            "{args:?} wrote {:?} into the working directory",
            entries(directory.path())
        );
    }
}

#[test]
fn no_arguments_prints_the_usage_once_on_stdout() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let output = run(directory.path(), &[]);

    assert!(
        output.status.success(),
        "asking for the usage is not a failure, got {:?}",
        output.status
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout.matches("USAGE:").count(),
        1,
        "the usage must be printed exactly once, got {stdout:?}"
    );
    assert!(
        output.stderr.is_empty(),
        "nothing went wrong, so stderr stays empty: {:?}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn an_unknown_subcommand_fails_and_explains_itself_on_stderr() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let output = run(directory.path(), &["bogus"]);

    assert_eq!(
        output.status.code(),
        Some(1),
        "an unknown subcommand is a failure"
    );
    assert!(
        output.stdout.is_empty(),
        "stdout belongs to the work that was going to be produced"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown subcommand: bogus"), "{stderr}");
    assert!(
        stderr.contains("USAGE:"),
        "the usage belongs beside the error that needed it: {stderr}"
    );
}

#[test]
fn a_flag_where_the_file_belongs_fails_instead_of_rendering() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let output = run(
        directory.path(),
        &["thumbnail", "-o", "out.png", "scan.stl"],
    );

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("expected a file path"), "{stderr}");
    assert!(stderr.contains("-o"), "{stderr}");
    assert!(
        entries(directory.path()).is_empty(),
        "nothing should have been written: {:?}",
        entries(directory.path())
    );
}

#[test]
fn the_version_is_the_crate_version_on_stdout() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let output = run(directory.path(), &["--version"]);

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        format!("occluview-cli {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn convert_keeps_an_explicit_repeated_terminal_extension() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(directory.path().join("scan.obj"), triangle_obj()).expect("write OBJ fixture");
    std::fs::create_dir(directory.path().join("exports")).expect("create export directory");
    std::fs::write(
        directory.path().join("exports/upper.stl"),
        b"short destination",
    )
    .expect("seed short destination");

    let output = run(
        directory.path(),
        &["convert", "scan.obj", "-o", "exports/upper.stl.stl"],
    );

    assert!(
        output.status.success(),
        "convert should succeed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(directory.path().join("exports/upper.stl.stl").is_file());
    assert_eq!(
        std::fs::read(directory.path().join("exports/upper.stl")).expect("short destination"),
        b"short destination"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.replace('\\', "/").contains("exports/upper.stl.stl"),
        "conversion should report the chosen destination: {stderr}"
    );
}

#[test]
fn convert_reports_the_output_format_as_its_extension() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(directory.path().join("scan.obj"), triangle_obj()).expect("write OBJ fixture");

    let output = run(directory.path(), &["convert", "scan.obj", "-o", "scan.stl"]);

    assert!(
        output.status.success(),
        "convert should succeed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("(stl)"), "{stderr}");
}

#[test]
fn close_holes_writes_the_repaired_mesh_and_prints_the_aligned_report() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(directory.path().join("tetra.obj"), tetrahedron_obj())
        .expect("write OBJ fixture");

    let output = run(
        directory.path(),
        &[
            "close-holes",
            "tetra.obj",
            "-o",
            "repaired.stl",
            "--limit-mm",
            "5",
        ],
    );

    assert!(
        output.status.success(),
        "close-holes should repair the closed tetrahedron: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(directory.path().join("repaired.stl").is_file());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Closed holes:"), "{stdout}");
    assert!(stdout.contains("repaired.stl"), "{stdout}");
    assert!(stdout.contains("Skipped (oversize): 0"), "{stdout}");
}

#[test]
fn close_holes_report_values_start_in_one_column() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(directory.path().join("tetra.obj"), tetrahedron_obj())
        .expect("write OBJ fixture");

    let output = run(
        directory.path(),
        &["close-holes", "tetra.obj", "-o", "repaired.stl"],
    );

    assert!(
        output.status.success(),
        "close-holes should succeed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let columns: std::collections::BTreeSet<usize> = stdout
        .lines()
        .filter_map(|line| line.split_once(':'))
        .map(|(label, value)| label.len() + 1 + (value.len() - value.trim_start().len()))
        .collect();
    assert_eq!(columns.len(), 1, "{stdout}");
}

#[test]
fn info_reports_an_empty_mesh_without_infinite_bounds() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(
        directory.path().join("empty.ply"),
        b"ply\nformat ascii 1.0\nelement vertex 0\nend_header\n",
    )
    .expect("empty PLY");

    let output = run(directory.path(), &["info", "empty.ply"]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Bbox:       empty"), "{stdout}");
    assert!(!stdout.contains("inf"), "{stdout}");
    assert!(!stdout.contains("NaN"), "{stdout}");
}

#[test]
fn info_labels_glb_boxes_as_source_units() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(directory.path().join("unit.glb"), unit_triangle_glb()).expect("GLB fixture");

    let output = run(directory.path(), &["info", "unit.glb"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Bbox:       1.00 x 1.00 x 0.00 (source units)"),
        "{stdout}"
    );

    let output = run(directory.path(), &["info", "unit.glb", "unit.glb"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("bbox=1.0x1.0x0.0 (source units)"),
        "{stdout}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line.starts_with("Scene bbox:") && line.ends_with("(source units)  (2)")),
        "{stdout}"
    );
}

#[test]
fn info_scene_box_reports_mixed_units() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(directory.path().join("scan.obj"), triangle_obj()).expect("OBJ fixture");
    std::fs::write(directory.path().join("scan.glb"), unit_triangle_glb()).expect("GLB fixture");

    let output = run(directory.path(), &["info", "scan.obj", "scan.glb"]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout
            .lines()
            .any(|line| line.starts_with("Scene bbox:") && line.contains("(mixed units)")),
        "{stdout}"
    );
}

#[test]
fn convert_warns_about_each_dropped_attribute() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(
        directory.path().join("colored.obj"),
        "o sample\nv 0 0 0 255 0 0\nv 1 0 0 0 255 0\nv 0 1 0 0 0 255\nvt 0 0\nvt 1 0\nvt 0 1\nvn 0 0 1\nvn 0 0 1\nvn 0 0 1\nf 1/1/1 2/2/2 3/3/3\n",
    )
    .expect("colored OBJ fixture");
    let output = run(
        directory.path(),
        &["convert", "colored.obj", "-o", "colored.stl"],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Warning: vertex colors not included"),
        "{stderr}"
    );
    assert!(stderr.contains("Warning: UVs not included"), "{stderr}");
}

#[test]
fn convert_warns_about_an_obj_material_color() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(
        directory.path().join("scan.obj"),
        format!("mtllib scan.mtl\nusemtl used\n{}", triangle_obj()),
    )
    .expect("OBJ fixture");
    std::fs::write(
        directory.path().join("scan.mtl"),
        "newmtl used\nKd 0.8 0.8 0.8\n",
    )
    .expect("MTL fixture");
    let output = run(directory.path(), &["convert", "scan.obj", "-o", "scan.stl"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(
        stderr.contains("Warning: OBJ material color not included"),
        "{stderr}"
    );
}
