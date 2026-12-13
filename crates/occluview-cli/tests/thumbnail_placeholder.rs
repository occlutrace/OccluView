//! Integration contract for placeholder output from `occluview-cli thumbnail`.

#![allow(clippy::expect_used)]

use std::path::PathBuf;
use std::process::Command;

fn unique_temp_path(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!("occluview-cli-thumb-{nanos}-{name}"))
}

/// One triangle per entry, as a binary STL: face normal, then the three corners.
/// Coincident corners make the decoder refuse the file, so fixture corners must
/// be distinct or the test never reaches the render path.
fn binary_stl_bytes(triangles: &[[[f32; 3]; 3]]) -> Vec<u8> {
    let mut bytes = vec![0u8; 80];
    let count = u32::try_from(triangles.len()).expect("fixture triangle count");
    bytes.extend_from_slice(&count.to_le_bytes());
    for corners in triangles {
        occluview_core::test_support::append_binary_stl_facet(
            &mut bytes,
            [0.0, 0.0, 1.0],
            corners[0],
            corners[1],
            corners[2],
        );
    }
    bytes
}

/// A truncated binary STL fixture.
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
    // The placeholder cube has an opaque body over a transparent background.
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

// A missing or inaccessible input is a command failure (non-zero exit); a
// corrupt container is a content verdict (exit 0) and still writes the badged
// placeholder.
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
    // The thumbnailer contract still requires a PNG, so the failure is a
    // picture of the failure rather than no output at all.
    let bytes = std::fs::read(&output_path).expect("a placeholder PNG is still written");
    assert!(bytes.starts_with(b"\x89PNG"), "the output must be a PNG");

    std::fs::remove_dir_all(&directory).ok();
}

/// A file on disk must render a real thumbnail, not the in-memory placeholder.
#[test]
fn a_real_mesh_on_disk_renders_a_real_thumbnail() {
    let directory = std::env::temp_dir().join(format!(
        "occluview-cli-thumb-real-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    std::fs::create_dir_all(&directory).expect("scratch directory");

    let bytes = binary_stl_bytes(&[[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]]);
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
    // A rendered mesh is shaded, so it shows more than one distinct colour. The
    // placeholder is shaded and antialiased too, so the colour count alone does
    // not discriminate; the comparison below does.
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

    // A file that cannot be read as geometry must produce a different image,
    // not the same placeholder.
    let unreadable_path = directory.join("coincident.stl");
    std::fs::write(
        &unreadable_path,
        binary_stl_bytes(&[[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 0.0]]]),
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
