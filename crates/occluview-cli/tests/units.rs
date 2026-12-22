//! Black-box tests for `--units`: glTF scale, refusals and millimeter limits.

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

/// One-triangle GLB whose longest side is `extent` file units.
fn triangle_glb(extent: f32) -> Vec<u8> {
    glb_from_mesh(
        &[[0.0, 0.0, 0.0], [extent, 0.0, 0.0], [0.0, extent, 0.0]],
        &[0, 1, 2],
    )
}

/// GLB with `positions` as `VEC3` floats and `indices` as `u32` triangles.
fn glb_from_mesh(positions: &[[f32; 3]], indices: &[u32]) -> Vec<u8> {
    let mut bin = Vec::with_capacity(positions.len() * 12 + indices.len() * 4);
    for position in positions {
        for coordinate in position {
            bin.extend_from_slice(&coordinate.to_le_bytes());
        }
    }
    let index_offset = bin.len();
    for index in indices {
        bin.extend_from_slice(&index.to_le_bytes());
    }
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"accessors":[{{"bufferView":0,"count":{},"type":"VEC3","componentType":5126}},{{"bufferView":1,"count":{},"type":"SCALAR","componentType":5125}}],"bufferViews":[{{"buffer":0,"byteLength":{}}},{{"buffer":0,"byteOffset":{},"byteLength":{}}}],"buffers":[{{"byteLength":{}}}]}}"#,
        positions.len(),
        indices.len(),
        positions.len() * 12,
        index_offset,
        indices.len() * 4,
        bin.len()
    );
    glb_bytes(json.as_bytes(), &bin)
}

/// Insert `json` and `bin` as GLB chunks, padded to four bytes.
fn glb_bytes(json: &[u8], bin: &[u8]) -> Vec<u8> {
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
    glb.extend_from_slice(bin);
    let padded_bin_len = glb.len() + bin_pad;
    glb.resize(padded_bin_len, 0);
    glb
}

#[test]
fn convert_scales_a_glb_declared_in_meters_to_millimeters() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(directory.path().join("part.glb"), triangle_glb(0.060))
        .expect("write GLB fixture");

    let output = run(
        directory.path(),
        &["convert", "part.glb", "-o", "part.stl", "--units", "m"],
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let info = run(directory.path(), &["info", "part.stl"]);
    assert!(
        info.status.success(),
        "{}",
        String::from_utf8_lossy(&info.stderr)
    );
    let stdout = String::from_utf8_lossy(&info.stdout);
    assert!(
        stdout.contains("Bbox:       60.00 x 60.00 x 0.00 mm"),
        "{stdout}"
    );
}

#[test]
fn convert_refuses_an_ambiguous_glb_without_a_units_flag() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(directory.path().join("part.glb"), triangle_glb(0.060))
        .expect("write GLB fixture");

    let output = run(directory.path(), &["convert", "part.glb", "-o", "part.stl"]);

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("ambiguous units"), "{stderr}");
    assert!(stderr.contains("Pass --units m or --units mm"), "{stderr}");
    assert!(!directory.path().join("part.stl").exists());
}

#[test]
fn convert_refuses_units_meters_for_an_stl() {
    let directory = tempfile::tempdir().expect("temporary directory");
    std::fs::write(
        directory.path().join("scan.stl"),
        occluview_core::test_support::binary_stl(&[[
            0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0,
        ]]),
    )
    .expect("write STL fixture");

    let output = run(
        directory.path(),
        &["convert", "scan.stl", "-o", "scan.obj", "--units", "m"],
    );

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--units m applies to glTF only"),
        "{stderr}"
    );
    assert!(stderr.contains("millimeters"), "{stderr}");
    assert!(!directory.path().join("scan.obj").exists());
}

#[test]
fn close_holes_limit_mm_measures_the_converted_mesh() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let mut positions: Vec<[f32; 3]> = Vec::new();
    for y in [0.0, 0.001, 0.002, 0.003] {
        for x in [0.0, 0.001, 0.002, 0.003] {
            positions.push([x, y, 0.0]);
        }
    }
    let mut indices: Vec<u32> = Vec::new();
    for row in 0..3_u32 {
        for column in 0..3_u32 {
            let a = row * 4 + column;
            let b = a + 1;
            let d = a + 4;
            let e = d + 1;
            if row == 1 && column == 1 {
                indices.extend_from_slice(&[a, e, d]);
            } else {
                indices.extend_from_slice(&[a, b, e, a, e, d]);
            }
        }
    }
    std::fs::write(
        directory.path().join("open.glb"),
        glb_from_mesh(&positions, &indices),
    )
    .expect("write GLB fixture");

    let skipped = run(
        directory.path(),
        &[
            "close-holes",
            "open.glb",
            "-o",
            "skipped.stl",
            "--units",
            "m",
            "--limit-mm",
            "3",
        ],
    );
    assert!(
        skipped.status.success(),
        "{}",
        String::from_utf8_lossy(&skipped.stderr)
    );
    let stdout = String::from_utf8_lossy(&skipped.stdout);
    assert!(stdout.contains("Closed holes:       0"), "{stdout}");
    assert!(stdout.contains("Skipped (oversize): 1"), "{stdout}");

    let closed = run(
        directory.path(),
        &[
            "close-holes",
            "open.glb",
            "-o",
            "closed.stl",
            "--units",
            "m",
            "--limit-mm",
            "4",
        ],
    );
    assert!(
        closed.status.success(),
        "{}",
        String::from_utf8_lossy(&closed.stderr)
    );
    let stdout = String::from_utf8_lossy(&closed.stdout);
    assert!(stdout.contains("Closed holes:       1"), "{stdout}");
}
