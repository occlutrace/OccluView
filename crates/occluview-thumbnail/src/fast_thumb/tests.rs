//! Fast thumbnail parser, clustering, and bounds tests.

#![allow(
    clippy::float_cmp,
    reason = "fast thumbnail tests compare exact fixture coordinates"
)]

use std::io::Write;

use glam::Vec3;
use occluview_formats::FormatError;

use super::cluster::{CLUSTER_GRID_CELLS, RobustBoundsSampler, robust_axis_range};
use super::stl::{FORMAT_NAME, STL_FIRST_TRIANGLE_OFFSET, STL_HEADER_SIZE};
use super::*;

#[test]
fn fast_obj_refuses_the_minimum_signed_face_index_without_panicking() {
    let bytes = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf -2147483648 2 3\n";
    assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Obj, bytes).is_none());
}

#[test]
fn fast_obj_keeps_positive_forward_face_references() {
    let bytes = b"f 1 2 3\nv 0 0 0\nv 1 0 0\nv 0 1 0\n";
    let mesh = fast_obj_thumbnail_mesh(bytes).expect("forward OBJ face");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn fast_obj_relative_faces_use_the_vertices_defined_at_the_face() {
    let bytes = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\nv 100 0 0\n";
    let mesh = fast_obj_thumbnail_mesh(bytes).expect("interleaved OBJ");
    assert!(
        mesh.vertices()
            .iter()
            .all(|vertex| vertex.position[0] <= 1.0),
        "later vertices must not change an earlier relative face"
    );
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn fast_ascii_ply_refuses_a_truncated_vertex_body() {
    let bytes = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n1 0 0\n";
    assert!(
        try_read_fast_thumbnail_mesh_for_kind(FormatKind::Ply, bytes).is_none(),
        "a partial point cloud must not become a successful thumbnail"
    );
}

#[test]
fn malformed_obj_lines_report_their_byte_offset() {
    let vertex_text = b"v 0 0 0\nv x 1 1\n";
    let vertex_start = std::str::from_utf8(vertex_text)
        .expect("ascii")
        .find("v x 1 1")
        .expect("line");
    assert!(matches!(
        fast_obj_thumbnail_mesh(vertex_text),
        Err(FormatError::Malformed { offset, .. }) if offset == vertex_start
    ));

    let face_text = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 x\n";
    let face_start = std::str::from_utf8(face_text)
        .expect("ascii")
        .find("f 1 2 x")
        .expect("line");
    assert!(matches!(
        fast_obj_thumbnail_mesh(face_text),
        Err(FormatError::Malformed { offset, .. }) if offset == face_start
    ));
}

#[test]
fn malformed_obj_vertex_offset_indexes_the_original_file_bytes() {
    let bytes = b"\xff\nv x 1 1\n";
    assert!(matches!(
        fast_obj_thumbnail_mesh(bytes),
        Err(FormatError::Malformed { offset, .. }) if offset == 2
    ));
}

#[test]
fn binary_stl_fast_path_clusters_dense_surface_into_a_solid_reduced_mesh() {
    const CELLS: usize = 400; // 400x400 quads -> 320,000 triangles
    let span = 10.0_f32;
    let step = span / CELLS as f32;
    let triangle_count = (CELLS * CELLS * 2) as u32;

    let mut bytes = vec![0u8; STL_FIRST_TRIANGLE_OFFSET];
    bytes[STL_HEADER_SIZE..STL_FIRST_TRIANGLE_OFFSET]
        .copy_from_slice(&triangle_count.to_le_bytes());
    for row in 0..CELLS {
        for col in 0..CELLS {
            let x0 = col as f32 * step;
            let x1 = x0 + step;
            let z0 = row as f32 * step;
            let z1 = z0 + step;
            for tri in [
                [x0, 0.0, z0, x1, 0.0, z0, x1, 0.0, z1],
                [x0, 0.0, z0, x1, 0.0, z1, x0, 0.0, z1],
            ] {
                occluview_core::test_support::append_binary_stl_facet(
                    &mut bytes,
                    [0.0, 1.0, 0.0],
                    [tri[0], tri[1], tri[2]],
                    [tri[3], tri[4], tri[5]],
                    [tri[6], tri[7], tri[8]],
                );
            }
        }
    }

    let mesh = fast_binary_stl_thumbnail_mesh(&bytes).expect("fast STL thumbnail");

    assert!(!mesh.is_point_cloud(), "a dense STL must stay a surface");
    assert!(mesh.triangle_count() > 0);
    assert!(
        mesh.triangle_count() < triangle_count as usize,
        "clustering must reduce a dense surface (got {} of {triangle_count})",
        mesh.triangle_count()
    );
    let grid = CLUSTER_GRID_CELLS as usize;
    assert!(
        mesh.vertices().len() <= grid * grid,
        "clustered vertex count {} exceeded grid bound {}",
        mesh.vertices().len(),
        grid * grid
    );
}

/// Build a binary STL from `(a, b, c)` corner triples.
fn binary_stl_from_triangles(triangles: &[([f32; 3], [f32; 3], [f32; 3])]) -> Vec<u8> {
    let mut bytes = vec![0u8; STL_FIRST_TRIANGLE_OFFSET];
    bytes[STL_HEADER_SIZE..STL_FIRST_TRIANGLE_OFFSET]
        .copy_from_slice(&(triangles.len() as u32).to_le_bytes());
    for (a, b, c) in triangles {
        occluview_core::test_support::append_binary_stl_facet(
            &mut bytes,
            [0.0, 0.0, 1.0],
            *a,
            *b,
            *c,
        );
    }
    bytes
}

#[test]
fn robust_axis_range_trims_a_lone_far_outlier() {
    let mut values: Vec<f32> = (0..400).map(|i| i as f32 / 400.0).collect();
    values.push(1.0e6);
    let (min, max) = robust_axis_range(&mut values).expect("non-empty");
    assert!(
        min >= 0.0 && max <= 1.0,
        "outlier not trimmed: ({min}, {max})"
    );
}

#[test]
fn robust_bounds_sampler_ignores_non_finite_positions() {
    let mut sampler = RobustBoundsSampler::with_capacity(8);
    sampler.push([0.0, 0.0, 0.0]);
    sampler.push([f32::NAN, 1.0, 2.0]);
    sampler.push([f32::INFINITY, 0.0, 0.0]);
    sampler.push([2.0, 2.0, 2.0]);
    let (min, max) = sampler.finish().expect("two finite samples");
    assert!(min.is_finite() && max.is_finite());
    assert_eq!(min, Vec3::ZERO);
    assert_eq!(max, Vec3::splat(2.0));
}

#[test]
fn binary_stl_fast_path_drops_non_finite_triangles() {
    let nan = [f32::NAN; 3];
    let bytes = binary_stl_from_triangles(&[
        ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        (nan, nan, nan),
    ]);
    let mesh = fast_binary_stl_thumbnail_mesh(&bytes).expect("valid triangle survives");
    assert_eq!(mesh.triangle_count(), 1);
    assert!(
        mesh.vertices()
            .iter()
            .all(|v| Vec3::from_array(v.position).is_finite())
    );
}

#[test]
fn binary_stl_fast_path_drops_non_finite_normals() {
    let mut bytes = vec![0u8; STL_FIRST_TRIANGLE_OFFSET];
    bytes[STL_HEADER_SIZE..STL_FIRST_TRIANGLE_OFFSET].copy_from_slice(&1u32.to_le_bytes());
    occluview_core::test_support::append_binary_stl_facet(
        &mut bytes,
        [f32::NAN, 0.0, 0.0],
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    );
    assert!(matches!(
        fast_binary_stl_thumbnail_mesh(&bytes),
        Err(FormatError::Deferred { .. })
    ));
    assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Stl, &bytes).is_none());
}

#[test]
fn binary_stl_fast_path_declines_all_degenerate_soup() {
    let triangles: Vec<_> = (0..16)
        .map(|i| {
            let p = [i as f32 * 0.1, 0.0, 0.0];
            (p, p, p)
        })
        .collect();
    let bytes = binary_stl_from_triangles(&triangles);
    assert!(matches!(
        fast_binary_stl_thumbnail_mesh(&bytes),
        Err(FormatError::Deferred { .. })
    ));
}

#[test]
fn binary_stl_fast_path_defers_an_empty_zero_triangle_file() {
    let bytes = binary_stl_from_triangles(&[]);
    assert!(matches!(
        fast_binary_stl_thumbnail_mesh(&bytes),
        Err(FormatError::Deferred { .. })
    ));
    assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Stl, &bytes).is_none());
}

#[test]
fn binary_stl_fast_path_rejects_a_partial_trailing_record() {
    let mut bytes =
        binary_stl_from_triangles(&[([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])]);
    bytes.pop();

    assert!(matches!(
        fast_binary_stl_thumbnail_mesh(&bytes),
        Err(FormatError::Truncated { .. })
    ));
    assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Stl, &bytes).is_none());
}

#[test]
fn binary_stl_fast_path_rejects_bytes_after_the_declared_triangle_count() {
    let mut bytes =
        binary_stl_from_triangles(&[([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])]);
    let declared_end = bytes.len();
    bytes.push(0);
    assert!(matches!(
        fast_binary_stl_thumbnail_mesh(&bytes),
        Err(FormatError::Malformed { format: FORMAT_NAME, offset, .. })
            if offset == declared_end
    ));
    assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Stl, &bytes).is_none());
}

#[test]
fn fast_stl_path_declines_ascii_stl_for_the_canonical_reader() {
    let bytes = b"solid tri\nfacet normal 0 0 1\nouter loop\n\
vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid tri\n";
    assert!(
        try_read_fast_thumbnail_mesh_for_kind(FormatKind::Stl, bytes).is_none(),
        "ASCII STL must be read by the canonical reader"
    );
}

#[test]
fn byte_backed_fast_path_detects_binary_stl_without_extension() {
    let mut bytes = vec![0u8; STL_FIRST_TRIANGLE_OFFSET];
    bytes[STL_HEADER_SIZE..STL_FIRST_TRIANGLE_OFFSET].copy_from_slice(&1u32.to_le_bytes());
    let floats: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    occluview_core::test_support::append_binary_stl_triangle(&mut bytes, &floats);

    let mesh = try_read_fast_thumbnail_mesh(None, &bytes).expect("fast stream STL path");

    assert_eq!(mesh.triangle_count(), 1);
    assert!(!mesh.is_point_cloud());
}

#[test]
fn fast_binary_stl_accepts_a_utf8_bom() {
    let mut bytes = b"\xef\xbb\xbf".to_vec();
    bytes.extend_from_slice(&binary_stl_from_triangles(&[(
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    )]));
    let mesh = try_read_fast_thumbnail_mesh_for_kind(FormatKind::Stl, &bytes)
        .expect("BOM-prefixed binary STL");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn fast_binary_stl_accepts_a_header_starting_with_bom_bytes() {
    let mut bytes =
        binary_stl_from_triangles(&[([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])]);
    bytes[..3].copy_from_slice(&[0xEF, 0xBB, 0xBF]);

    let mesh = try_read_fast_thumbnail_mesh(Some("obj"), &bytes)
        .expect("binary header starting with BOM bytes");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn obj_fast_path_builds_triangle_mesh_with_vertex_colors_when_faces_exist() {
    let bytes = br"
v 0 0 0 255 200 100
v 1 0 0
v 0 1 0 0.5 0.25 0.0
f 1 2 3
";

    let mesh = fast_obj_thumbnail_mesh(bytes).expect("fast OBJ thumbnail");

    assert!(!mesh.is_point_cloud());
    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.vertices()[0].color, [255, 200, 100, 255]);
    assert_eq!(mesh.vertices()[2].color, [128, 64, 0, 255]);
}

#[test]
fn obj_fast_path_tolerates_bom_and_non_utf8_comment_metadata() {
    let mut bytes = Vec::from(&b"\xef\xbb\xbf# scanner metadata "[..]);
    bytes.extend_from_slice(&[0xff, 0xfe, b'\n']);
    bytes.extend_from_slice(
        br"mtllib scan.mtl
usemtl scan
v 0 0 0 255 200 100
v 1 0 0 210 170 120
v 0 1 0 240 220 180
f 1/1 2/2 3/3
",
    );

    let mesh = fast_obj_thumbnail_mesh(&bytes).expect("fast OBJ thumbnail");

    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.vertices()[0].color, [255, 200, 100, 255]);
}

#[test]
fn obj_fast_path_keeps_vertex_only_files_as_point_cloud() {
    let bytes = br"
v 0 0 0 255 200 100
v 1 0 0
v 0 1 0 0.5 0.25 0.0
";

    let mesh = fast_obj_thumbnail_mesh(bytes).expect("fast OBJ thumbnail");

    assert!(mesh.is_point_cloud());
    assert_eq!(mesh.vertices().len(), 3);
}

#[test]
fn obj_point_cloud_fast_path_skips_non_finite_positions() {
    let bytes = b"v 0 0 0\nv nan 0 0\nv 1 0 0\n";

    let mesh = fast_obj_thumbnail_mesh(bytes).expect("fast OBJ point cloud");

    assert!(mesh.is_point_cloud());
    assert_eq!(mesh.vertices().len(), 2);
    assert!(
        mesh.vertices()
            .iter()
            .all(|vertex| vertex.position.iter().all(|value| value.is_finite()))
    );
}

#[test]
fn fast_obj_refuses_non_finite_vertex_color_channels() {
    for channel in ["nan", "inf"] {
        let text = format!("v 0 0 0 {channel} 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
        assert!(matches!(
            fast_obj_thumbnail_mesh(text.as_bytes()),
            Err(FormatError::Malformed { .. })
        ));
        assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Obj, text.as_bytes()).is_none());
    }
}

#[test]
fn obj_fast_path_declines_a_point_cloud_with_no_finite_vertex() {
    let bytes = b"v nan 0 0\nv inf 0 0\n";

    assert!(try_read_fast_thumbnail_mesh_for_kind(FormatKind::Obj, bytes).is_none());
    assert!(
        fast_obj_thumbnail_mesh(bytes)
            .expect("empty point cloud")
            .vertices()
            .is_empty()
    );
}

#[test]
fn obj_fast_path_declines_when_declared_faces_are_all_degenerate() {
    let bytes = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 1 1\nf 2 2 2\n";
    assert!(matches!(
        fast_obj_thumbnail_mesh(bytes),
        Err(FormatError::Deferred { .. })
    ));
}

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
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_dir(&dir);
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
