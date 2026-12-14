//! Integration contract for `occluview-cli thumbnail`: placeholder and real renders.

#![allow(clippy::expect_used)]

use std::path::PathBuf;
use std::process::Command;

use occluview_core::test_support::binary_stl;

fn unique_temp_path(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!("occluview-cli-thumb-{nanos}-{name}"))
}

fn corrupt_stl_bytes() -> Vec<u8> {
    let mut bytes = vec![0u8; 84];
    bytes[..7].copy_from_slice(b"corrupt");
    bytes[80..84].copy_from_slice(&5_000_000u32.to_le_bytes());
    bytes.extend_from_slice(b"not-a-triangle-soup");
    bytes
}

#[test]
fn thumbnail_of_corrupt_file_exits_zero_and_writes_placeholder_png() {
    let input = unique_temp_path("garbage.stl");
    let output = unique_temp_path("garbage.png");
    std::fs::write(&input, corrupt_stl_bytes()).expect("write corrupt STL fixture");

    let status = Command::new(env!("CARGO_BIN_EXE_occluview-cli"))
        .args(["thumbnail"])
        .arg(&input)
        .arg("-o")
        .arg(&output)
        .args(["--size", "128"])
        .status()
        .expect("run occluview-cli thumbnail");

    assert!(
        status.success(),
        "thumbnailing a corrupt file must exit 0 so the file manager shows the \
         placeholder instead of a broken-image glyph (got {status:?})"
    );

    let bytes = std::fs::read(&output).expect("placeholder PNG must be written");
    let image = image::load_from_memory(&bytes)
        .expect("output must be a valid PNG")
        .to_rgba8();
    assert_eq!(image.width(), 128);
    assert_eq!(image.height(), 128);
    let any_opaque = image.pixels().any(|px| px.0[3] == 255);
    let any_transparent = image.pixels().any(|px| px.0[3] == 0);
    assert!(any_opaque, "placeholder should have an opaque cube body");
    assert!(
        any_transparent,
        "placeholder should keep a transparent background"
    );

    let _ = std::fs::remove_file(input);
    let _ = std::fs::remove_file(output);
}

// Without `-o` the thumbnail lands beside the input, published by a hard link.
#[test]
fn thumbnail_without_output_flag_writes_a_png_beside_the_input() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(directory.path().join("scan.stl"), corrupt_stl_bytes())
        .expect("write corrupt STL fixture");

    let status = Command::new(env!("CARGO_BIN_EXE_occluview-cli"))
        .current_dir(directory.path())
        .args(["thumbnail", "scan.stl", "--size", "64"])
        .status()
        .expect("run occluview-cli thumbnail");

    assert!(status.success(), "a decode verdict exits 0: {status:?}");
    let bytes = std::fs::read(directory.path().join("scan.png"))
        .expect("the implicit output is written beside the input");
    assert!(bytes.starts_with(b"\x89PNG"), "the output must be a PNG");
}

// A corrupt container exits 0 and writes a placeholder; a missing input does not.
#[test]
fn an_unopenable_input_exits_non_zero_and_still_writes_a_png() {
    let directory = std::env::temp_dir().join(format!(
        "occluview-cli-thumb-missing-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    std::fs::create_dir_all(&directory).expect("scratch directory");
    let missing = directory.join("does-not-exist.stl");
    let output_path = directory.join("out.png");

    let status = Command::new(env!("CARGO_BIN_EXE_occluview-cli"))
        .args(["thumbnail"])
        .arg(&missing)
        .arg("-o")
        .arg(&output_path)
        .args(["--size", "128"])
        .status()
        .expect("run occluview-cli thumbnail");

    assert!(
        !status.success(),
        "thumbnailing a file that does not exist must not report success: {status:?}"
    );
    let bytes = std::fs::read(&output_path).expect("a placeholder PNG is still written");
    assert!(bytes.starts_with(b"\x89PNG"), "the output must be a PNG");

    std::fs::remove_dir_all(&directory).ok();
}

#[test]
fn a_real_mesh_on_disk_renders_a_real_thumbnail() {
    let directory = std::env::temp_dir().join(format!(
        "occluview-cli-thumb-real-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    std::fs::create_dir_all(&directory).expect("scratch directory");

    let bytes = binary_stl(&[[
        0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0,
    ]]);
    let mesh_path = directory.join("triangle.stl");
    std::fs::write(&mesh_path, &bytes).expect("write fixture");

    let output_path = directory.join("out.png");
    let status = Command::new(env!("CARGO_BIN_EXE_occluview-cli"))
        .args(["thumbnail"])
        .arg(&mesh_path)
        .arg("-o")
        .arg(&output_path)
        .args(["--size", "128"])
        .status()
        .expect("run occluview-cli thumbnail");
    assert!(
        status.success(),
        "a readable mesh must thumbnail: {status:?}"
    );

    let written = std::fs::read(&output_path).expect("a PNG is written");
    assert!(written.starts_with(b"\x89PNG"));
    // The placeholder is shaded too, so the comparison below discriminates.
    let image = image::load_from_memory(&written)
        .expect("output parses as an image")
        .to_rgba8();
    let mut colours = std::collections::BTreeSet::new();
    for pixel in image.pixels() {
        colours.insert((pixel[0], pixel[1], pixel[2], pixel[3]));
        if colours.len() > 8 {
            break;
        }
    }
    assert!(
        colours.len() > 1,
        "a real scan must render shaded geometry, not a flat placeholder tile \
         (the bytes path cannot produce this)"
    );

    let unreadable_path = directory.join("coincident.stl");
    std::fs::write(
        &unreadable_path,
        binary_stl(&[[
            0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0,
        ]]),
    )
    .expect("write the unreadable fixture");
    let unreadable_png = directory.join("refused.png");
    let status = Command::new(env!("CARGO_BIN_EXE_occluview-cli"))
        .args(["thumbnail"])
        .arg(&unreadable_path)
        .arg("-o")
        .arg(&unreadable_png)
        .args(["--size", "128"])
        .status()
        .expect("run occluview-cli thumbnail");
    assert!(status.success(), "the failure picture still exits 0");
    let unreadable_image =
        image::load_from_memory(&std::fs::read(&unreadable_png).expect("a PNG is written"))
            .expect("output parses as an image")
            .to_rgba8();
    assert_ne!(
        image.as_raw(),
        unreadable_image.as_raw(),
        "a real scan must not come back as the picture of a failure"
    );

    std::fs::remove_dir_all(&directory).ok();
}
