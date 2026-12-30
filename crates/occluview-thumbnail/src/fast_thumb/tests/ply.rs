//! PLY fast-path parsing, color handling, streaming and file-extension tests.

use std::io::Write;

use occluview_formats::FormatError;

use super::super::FormatKind;
use super::super::*;

#[test]
fn ply_ascii_fast_path_preserves_vertex_colors() {
    let bytes = br"ply
format ascii 1.0
element vertex 3
property float x
property float y
property float z
property uchar red
property uchar green
property uchar blue
end_header
0 0 0 255 220 180
1 0 0 200 180 120
0 1 0 150 120 90
";

    let mesh = fast_ply_thumbnail_mesh(bytes).expect("fast PLY thumbnail");

    assert!(mesh.is_point_cloud());
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.vertices()[1].color, [200, 180, 120, 255]);
}

#[test]
fn ply_ascii_float_color_scales_an_integer_token() {
    let bytes = br"ply
format ascii 1.0
element vertex 1
property float x
property float y
property float z
property float red
property float green
property float blue
end_header
0 0 0 1 0 0
";

    let mesh = fast_ply_thumbnail_mesh(bytes).expect("fast float-color PLY");

    assert_eq!(mesh.vertices()[0].color, [255, 0, 0, 255]);
}

#[test]
fn sixteen_bit_colors_match_the_full_reader() {
    let header = "ply\nformat ascii 1.0\nelement vertex 2\n\
        property float x\nproperty float y\nproperty float z\n\
        property ushort red\nproperty ushort green\nproperty ushort blue\nend_header\n";
    for (rows, expected) in [
        ("0 0 0 0 255 0\n1 0 0 65535 32896 257\n", [255, 128, 1, 255]),
        ("0 0 0 0 255 0\n1 0 0 255 128 7\n", [255, 128, 7, 255]),
    ] {
        let text = format!("{header}{rows}");
        let fast = fast_ply_thumbnail_mesh(text.as_bytes()).expect("fast PLY");
        let full = occluview_formats::ply::read(text.as_bytes()).expect("full PLY");
        assert_eq!(fast.vertices()[1].color, expected);
        for (fast, full) in fast.vertices().iter().zip(full.vertices()) {
            assert_eq!(fast.color, full.color);
        }
    }
}

#[test]
fn ply_ascii_fast_path_refuses_rows_with_wrong_field_counts() {
    for (properties, vertex_row) in [
        (
            "property float x\nproperty float y\nproperty float z\nproperty uchar red\n",
            "0 0 0",
        ),
        (
            "property float x\nproperty float y\nproperty float z\n",
            "0 0 0 1",
        ),
    ] {
        let bytes = format!(
            "ply\nformat ascii 1.0\nelement vertex 1\n{properties}end_header\n{vertex_row}\n"
        );
        assert!(
            matches!(
                fast_ply_thumbnail_mesh(bytes.as_bytes()),
                Err(FormatError::Malformed { .. })
            ),
            "accepted vertex row {vertex_row:?}"
        );
    }
}

#[test]
fn ply_ascii_point_cloud_fast_path_skips_non_finite_positions() {
    let bytes = br"ply
format ascii 1.0
element vertex 3
property float x
property float y
property float z
end_header
0 0 0
nan 0 0
1 0 0
";

    let mesh = fast_ply_thumbnail_mesh(bytes).expect("fast PLY point cloud");

    assert_eq!(mesh.vertices().len(), 2);
    assert!(
        mesh.vertices()
            .iter()
            .all(|vertex| vertex.position.iter().all(|value| value.is_finite()))
    );
}

#[test]
fn ply_binary_fast_path_scales_unit_float_colors() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\nelement vertex 1\n\
property float x\nproperty float y\nproperty float z\n\
property float red\nproperty float green\nproperty float blue\nend_header\n"
        .to_vec();
    for value in [0.0_f32, 0.0, 0.0, 0.5, 0.25, 0.0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }

    let mesh = fast_ply_thumbnail_mesh(&bytes).expect("fast binary unit-float PLY");

    assert_eq!(mesh.vertices()[0].color, [128, 64, 0, 255]);
}

#[test]
fn ply_binary_point_cloud_fast_path_skips_non_finite_positions() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\nelement vertex 3\n\
property float x\nproperty float y\nproperty float z\nend_header\n"
        .to_vec();
    for position in [[f32::NAN, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]] {
        for component in position {
            bytes.extend_from_slice(&component.to_le_bytes());
        }
    }

    let mesh = fast_ply_thumbnail_mesh(&bytes).expect("fast binary PLY point cloud");

    assert_eq!(mesh.vertices().len(), 2);
    assert!(
        mesh.vertices()
            .iter()
            .all(|vertex| vertex.position.iter().all(|value| value.is_finite()))
    );
}

#[test]
fn ply_binary_big_endian_point_cloud_decodes_positions_and_colors() {
    let mut bytes = b"ply\nformat binary_big_endian 1.0\nelement vertex 1\n\
property float x\nproperty float y\nproperty float z\n\
property uchar red\nproperty uchar green\nproperty uchar blue\nend_header\n"
        .to_vec();
    for value in [1.0_f32, 2.0, 3.0] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    bytes.extend_from_slice(&[10, 20, 30]);

    let mesh = fast_ply_thumbnail_mesh(&bytes).expect("fast big-endian PLY point cloud");

    assert!(mesh.is_point_cloud());
    assert_eq!(mesh.vertices()[0].position, [1.0, 2.0, 3.0]);
    assert_eq!(mesh.vertices()[0].color, [10, 20, 30, 255]);
}

#[test]
fn ply_point_cloud_fast_path_rejects_bytes_after_the_declared_vertices() {
    let ascii = b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n1 0 0\n";
    assert!(matches!(
        fast_ply_thumbnail_mesh(ascii),
        Err(FormatError::Malformed { .. })
    ));
    assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Ply, ascii).is_none());

    let mut binary = b"ply\nformat binary_little_endian 1.0\nelement vertex 1\n\
property float x\nproperty float y\nproperty float z\nend_header\n"
        .to_vec();
    for value in [0.0_f32, 0.0, 0.0] {
        binary.extend_from_slice(&value.to_le_bytes());
    }
    binary.push(0);
    assert!(matches!(
        fast_ply_thumbnail_mesh(&binary),
        Err(FormatError::Malformed { .. })
    ));
    assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Ply, &binary).is_none());
}

#[test]
fn ply_surface_fast_path_declines_so_full_reader_renders_a_surface() {
    let bytes = br"ply
format ascii 1.0
element vertex 3
property float x
property float y
property float z
property uchar red
property uchar green
property uchar blue
element face 1
property list uchar int vertex_indices
end_header
0 0 0 255 220 180
1 0 0 200 180 120
0 1 0 150 120 90
3 0 1 2
";

    assert!(matches!(
        fast_ply_thumbnail_mesh(bytes),
        Err(FormatError::Deferred { .. })
    ));
    assert!(
        try_read_fast_thumbnail_mesh_for_kind(FormatKind::Ply, bytes).is_none(),
        "the fast PLY path must decline surface PLYs so the full reader renders a real surface"
    );

    let mesh = occluview_formats::ply::read(bytes).expect("full PLY reader");
    assert!(
        !mesh.is_point_cloud(),
        "a surface PLY must thumbnail as a surface, not a point splat"
    );
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn ply_extra_element_fast_path_defers_to_the_full_reader() {
    let bytes = b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nelement edge 1\nproperty int vertex1\nend_header\n0 0 0\n0\n";
    assert!(matches!(
        fast_ply_thumbnail_mesh(bytes),
        Err(FormatError::Deferred { .. })
    ));
    assert!(
        try_read_fast_thumbnail_mesh_for_kind(FormatKind::Ply, bytes).is_none(),
        "extra elements must not be dropped from the preview point cloud"
    );
    let mesh = occluview_formats::ply::read(bytes).expect("full PLY reader");
    assert!(mesh.is_point_cloud());
    assert_eq!(mesh.vertices().len(), 1);
}

#[test]
fn try_read_fast_thumbnail_mesh_from_file_handles_real_file_extensions() {
    let dir = std::env::temp_dir().join(format!(
        "occluview-fast-thumb-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join("scan.obj");
    let mut file = std::fs::File::create(&path).expect("create temp obj");
    writeln!(file, "v 0 0 0").expect("write");
    writeln!(file, "v 1 0 0").expect("write");
    writeln!(file, "v 0 1 0").expect("write");

    let mesh = try_read_fast_thumbnail_mesh_from_file(&path).expect("fast path");

    assert!(mesh.is_point_cloud());
    assert_eq!(mesh.vertices().len(), 3);
    drop(std::fs::remove_file(&path));
    drop(std::fs::remove_dir(&dir));
}

#[test]
fn ply_fast_path_rejects_non_finite_float_colors() {
    let ascii = br"ply
format ascii 1.0
element vertex 1
property float x
property float y
property float z
property float red
property float green
property float blue
end_header
0 0 0 nan 0.25 0.5
";
    assert!(matches!(
        fast_ply_thumbnail_mesh(ascii),
        Err(FormatError::Malformed { .. })
    ));
    assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Ply, ascii).is_none());

    let mut binary = b"ply\nformat binary_little_endian 1.0\nelement vertex 1\n\
property float x\nproperty float y\nproperty float z\n\
property float red\nproperty float green\nproperty float blue\nend_header\n"
        .to_vec();
    for value in [0.0_f32, 0.0, 0.0, f32::NAN, 0.25, 0.5] {
        binary.extend_from_slice(&value.to_le_bytes());
    }
    assert!(matches!(
        fast_ply_thumbnail_mesh(&binary),
        Err(FormatError::Malformed { .. })
    ));
    assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Ply, &binary).is_none());
}

#[test]
fn ply_ascii_integer_color_field_rejects_fractional_token() {
    let bytes = br"ply
format ascii 1.0
element vertex 1
property float x
property float y
property float z
property uchar red
property uchar green
property uchar blue
end_header
0 0 0 0.5 0 0
";

    assert!(matches!(
        fast_ply_thumbnail_mesh(bytes),
        Err(FormatError::Malformed { .. })
    ));
    assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Ply, bytes).is_none());
}

#[test]
fn ply_fast_path_preserves_short_color_property_names() {
    let bytes = br"ply
format ascii 1.0
element vertex 1
property float x
property float y
property float z
property uchar r
property uchar g
property uchar b
end_header
0 0 0 10 20 30
";

    let mesh = fast_ply_thumbnail_mesh(bytes).expect("short color properties");

    assert_eq!(mesh.vertices()[0].color, [10, 20, 30, 255]);
}

#[test]
fn ply_fast_path_fills_missing_color_channels_white() {
    let ascii = br"ply
format ascii 1.0
element vertex 1
property float x
property float y
property float z
property uchar red
property uchar blue
end_header
0 0 0 7 9
";
    let mesh = fast_ply_thumbnail_mesh(ascii).expect("ascii partial colors");
    assert_eq!(mesh.vertices()[0].color, [7, 255, 9, 255]);

    let mut binary = b"ply\nformat binary_little_endian 1.0\nelement vertex 1\n\
property float x\nproperty float y\nproperty float z\n\
property uchar red\nproperty uchar blue\nend_header\n"
        .to_vec();
    for value in [0.0_f32, 0.0, 0.0] {
        binary.extend_from_slice(&value.to_le_bytes());
    }
    binary.extend_from_slice(&[7, 9]);
    let mesh = fast_ply_thumbnail_mesh(&binary).expect("binary partial colors");
    assert_eq!(mesh.vertices()[0].color, [7, 255, 9, 255]);
}

#[test]
fn ply_fast_path_keeps_authored_vertex_normals() {
    let bytes = br"ply
format ascii 1.0
element vertex 1
property float x
property float y
property float z
property float nx
property float ny
property float nz
end_header
0 0 0 1 0 0
";
    match fast_ply_thumbnail_mesh(bytes) {
        Ok(mesh) => {
            assert_eq!(mesh.vertices().len(), 1);
            assert_eq!(
                mesh.vertices()[0].normal,
                [1.0, 0.0, 0.0],
                "the PLY nx ny nz properties must reach the fast point-cloud mesh"
            );
        }
        Err(FormatError::Deferred { .. }) => {}
        Err(error) => panic!("unexpected PLY error: {error}"),
    }
}

#[test]
fn ply_fast_path_keeps_vertex_alpha() {
    let bytes = br"ply
format ascii 1.0
element vertex 1
property float x
property float y
property float z
property uchar red
property uchar green
property uchar blue
property uchar alpha
end_header
0 0 0 10 20 30 128
";
    match fast_ply_thumbnail_mesh(bytes) {
        Ok(mesh) => {
            assert_eq!(mesh.vertices().len(), 1);
            assert_eq!(
                mesh.vertices()[0].color,
                [10, 20, 30, 128],
                "the PLY alpha property must not be replaced with opaque 255"
            );
        }
        Err(FormatError::Deferred { .. }) => {}
        Err(error) => panic!("unexpected PLY error: {error}"),
    }
}

#[test]
fn byte_scaled_float_colors_match_the_full_reader() {
    let text = "ply\nformat ascii 1.0\nelement vertex 2\n\
        property float x\nproperty float y\nproperty float z\n\
        property float red\nproperty float green\nproperty float blue\nend_header\n\
        0 0 0 1 0 0\n1 0 0 200 100.4 0\n";
    let fast = fast_ply_thumbnail_mesh(text.as_bytes()).expect("fast PLY");
    let full = occluview_formats::ply::read(text.as_bytes()).expect("full PLY");
    assert_eq!(fast.vertices()[1].color, [200, 100, 0, 255]);
    for (fast, full) in fast.vertices().iter().zip(full.vertices()) {
        assert_eq!(fast.color, full.color);
    }
}
