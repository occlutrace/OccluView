use super::cluster::robust_axis_range;
use super::*;
use std::io::Write;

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
fn binary_stl_fast_path_clusters_dense_surface_into_a_solid_reduced_mesh() {
    // A finely tessellated 10x10 plane with far more triangles than the
    // cluster grid can resolve. The output must stay a real triangle
    // surface, be meaningfully reduced, and stay bounded by the grid.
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
    // Grid-clustered: vertex count is bounded by the grid footprint, not by
    // the millions of input corners.
    let grid = CLUSTER_GRID_CELLS as usize;
    assert!(
        mesh.vertices().len() <= grid * grid,
        "clustered vertex count {} exceeded grid bound {}",
        mesh.vertices().len(),
        grid * grid
    );
}

/// Build a minimal binary STL from `(a, b, c)` corner triples.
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
    // 400 tightly-clustered samples in [0, 1] plus one outlier at 1e6. The
    // 1% trim must discard the outlier so the range stays ~[0, 1], not
    // [0, 1e6] (which would blow up the grid cell size).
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
    // One valid triangle plus one all-NaN triangle: the NaN corners must
    // never become representatives, so the output stays finite with exactly
    // the one real triangle.
    let nan = [f32::NAN; 3];
    let bytes = binary_stl_from_triangles(&[
        ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        (nan, nan, nan),
    ]);
    let mesh = fast_binary_stl_thumbnail_mesh(&bytes).expect("valid triangle survives");
    assert_eq!(mesh.triangle_count(), 1);
    assert!(mesh
        .vertices()
        .iter()
        .all(|v| Vec3::from_array(v.position).is_finite()));
}

#[test]
fn binary_stl_fast_path_declines_all_degenerate_soup() {
    // Every triangle is zero-area (three coincident corners): the clusterer
    // emits nothing, so the fast path declines (defers to the full reader)
    // instead of building a 0-triangle mesh that renders transparent.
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
fn byte_backed_fast_path_detects_binary_stl_without_extension() {
    let mut bytes = vec![0u8; STL_FIRST_TRIANGLE_OFFSET];
    bytes[80..84].copy_from_slice(&1u32.to_le_bytes());
    // One real (non-degenerate) triangle: normal + three distinct corners.
    // A zero-area triangle is culled by the grid clusterer, so use genuine
    // geometry; this test is about format detection.
    let floats: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    occluview_core::test_support::append_binary_stl_triangle(&mut bytes, &floats);

    let mesh = try_read_fast_thumbnail_mesh(None, &bytes).expect("fast stream STL path");

    assert_eq!(mesh.triangle_count(), 1);
    assert!(!mesh.is_point_cloud());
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
fn obj_fast_path_declines_when_declared_faces_are_all_degenerate() {
    // Faces are declared but every one is zero-area (a repeated vertex
    // index), so clustering emits nothing. Decline to the full reader rather
    // than splatting the surface file as a cloud of points.
    let bytes = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 1 1\nf 2 2 2\n";
    assert!(matches!(
        fast_obj_thumbnail_mesh(bytes),
        Err(FormatError::Deferred { .. })
    ));
}

#[test]
fn ply_ascii_fast_path_preserves_vertex_colors() {
    // A genuine faceless point cloud: the fast path handles this and keeps
    // its per-vertex colors.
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
fn ply_surface_fast_path_declines_so_full_reader_renders_a_surface() {
    // A PLY that declares faces is a surface. The fast reader must not
    // return it as a point cloud (a point soup); it declines
    // so `load_thumbnail_mesh_*` falls through to the full reader, which
    // triangulates the faces into a real surface.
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

    // The narrow fast reader declines (surface PLY defers to the full reader).
    assert!(matches!(
        fast_ply_thumbnail_mesh(bytes),
        Err(FormatError::Deferred { .. })
    ));
    assert!(
        try_read_fast_thumbnail_mesh_for_kind(FormatKind::Ply, bytes).is_none(),
        "the fast PLY path must decline surface PLYs so the full reader renders a real surface"
    );

    // The full reader that the caller falls through to yields a triangle
    // surface, never a point cloud, for this same surface PLY.
    let mesh = occluview_formats::ply::read(bytes).expect("full PLY reader");
    assert!(
        !mesh.is_point_cloud(),
        "a surface PLY must thumbnail as a surface, not a point splat"
    );
    assert_eq!(mesh.triangle_count(), 1);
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
