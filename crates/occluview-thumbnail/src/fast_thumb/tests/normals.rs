//! The decimating readers must keep authored facet normals and skip the principal frame.

use super::super::FormatKind;
use super::super::*;

/// Flat 12x12 grid in the XZ plane (144 cluster cells, 242 triangles); every facet is authored
/// with the normal +X, so the authored normals disagree with the smoothed surface normals.
fn flat_xz_grid_with_x_normals() -> Vec<u8> {
    let side = 12_usize;
    let step = 0.08_f32;
    let point =
        |col: usize, row: usize| -> [f32; 3] { [col as f32 * step, 0.0, row as f32 * step] };
    let mut triangles: Vec<[f32; 12]> = Vec::new();
    for row in 0..side - 1 {
        for col in 0..side - 1 {
            let a = point(col, row);
            let b = point(col + 1, row);
            let c = point(col + 1, row + 1);
            let d = point(col, row + 1);
            for (p, q, r) in [(a, b, c), (a, c, d)] {
                triangles.push([
                    1.0, 0.0, 0.0, p[0], p[1], p[2], q[0], q[1], q[2], r[0], r[1], r[2],
                ]);
            }
        }
    }
    occluview_core::test_support::binary_stl(&triangles)
}

#[test]
fn fast_thumbnail_keeps_authored_normals_and_skips_principal_frame() {
    let bytes = flat_xz_grid_with_x_normals();
    let mesh = try_read_fast_thumbnail_mesh_for_kind(FormatKind::Stl, &bytes)
        .expect("a flat binary STL grid must load through the fast reader");

    assert!(
        mesh.vertices().len() > 100,
        "fixture must exceed the 100-vertex normal repair threshold: {}",
        mesh.vertices().len()
    );
    for vertex in mesh.vertices() {
        assert_eq!(
            vertex.normal,
            [1.0, 0.0, 0.0],
            "the thumbnail loader must keep the authored facet normal"
        );
    }
    assert!(
        mesh.principal_frame_cached().is_none(),
        "nothing that draws a thumbnail asks for a principal frame"
    );
}
