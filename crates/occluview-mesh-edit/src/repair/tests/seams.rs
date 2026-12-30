//! Texture seams: a chart border is neither a rim nor a component border.

use super::*;

/// `source` with each triangle's corners split per chart; the chart shifts the UV by one.
fn charted(source: &MeshEditBuffers, chart_of: impl Fn(usize) -> usize) -> MeshEditBuffers {
    let mut slots = std::collections::BTreeMap::new();
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (triangle, tri) in source.indices.as_chunks::<3>().0.iter().enumerate() {
        let chart = chart_of(triangle);
        for &index in tri {
            let slot = *slots.entry((chart, index)).or_insert_with(|| {
                let mut vertex = source.vertices[index as usize];
                vertex.uv = [chart as f32 + 0.25, vertex.position[0]];
                vertices.push(vertex);
                vertices.len() - 1
            });
            indices.push(slot as u32);
        }
    }
    mesh(vertices, indices)
}

/// Charts of a triangle, read back from the UVs [`charted`] writes.
#[expect(clippy::cast_sign_loss, reason = "chart UVs are never negative")]
fn charts(buffers: &MeshEditBuffers, triangle: usize) -> [usize; 3] {
    [0, 1, 2].map(|corner| {
        let index = buffers.indices[triangle * 3 + corner];
        buffers.vertices[index as usize].uv[0] as usize
    })
}

#[test]
fn a_clean_cube_with_one_chart_per_side_is_unchanged() {
    let cube = charted(&cube(), |triangle| triangle / 2);
    assert_eq!(cube.vertices.len(), 24);
    let result = repair(&cube);
    assert!(!result.report.changed_content(), "{:?}", result.report);
    assert_eq!(result.report.open_rims_left, 0);
    assert_eq!(result.mesh, cube);
}

#[test]
fn a_small_chart_survives_while_a_loose_textured_speck_is_dropped() {
    // Quad (10, 10) of a 40 x 40 sheet is its own chart: 2 faces, under 2 % of 3198.
    let quad = 10 * 40 + 10;
    let mut sheet = charted(&grid(41), |triangle| usize::from(triangle / 2 == quad));
    let base = sheet.vertices.len() as u32;
    for position in [[60.0, 0.0, 0.0], [60.1, 0.0, 0.0], [60.0, 0.1, 0.0]] {
        let mut vertex = v(position);
        vertex.uv = [0.5, 0.5];
        sheet.vertices.push(vertex);
    }
    sheet.indices.extend([base, base + 1, base + 2]);

    let result = repair(&sheet);

    assert_eq!(result.report.removed_debris_components, 1);
    assert_eq!(result.report.removed_debris_triangles, 1);
    assert_eq!(result.report.removed_unreferenced_vertices, 3);
    assert_eq!(result.report.filled_holes, 0);
    assert_eq!(result.mesh.triangle_count(), 3200);
    assert_eq!(result.mesh.vertices.len(), 41 * 41 + 4);
    assert_eq!(charts(&result.mesh, quad * 2), [1; 3]);
    assert_eq!(charts(&result.mesh, quad * 2 + 1), [1; 3]);
}

#[test]
fn a_flipped_chart_is_oriented_with_its_neighbours() {
    let mut cube = charted(&cube(), |triangle| triangle / 2);
    flip_triangle(&mut cube, 4);
    flip_triangle(&mut cube, 5);
    let result = repair(&cube);
    assert_eq!(result.report.reoriented_triangles, 2);
    assert_eq!(result.report.filled_holes, 0);
    assert_eq!(result.mesh.vertices.len(), 24);
    assert!((signed_volume(&result.mesh) - 1.0).abs() < 1e-12);
    for triangle in 0..12 {
        assert_eq!(charts(&result.mesh, triangle), [triangle / 2; 3]);
    }
}

#[test]
fn a_pinhole_inside_a_chart_is_capped_with_the_uvs_of_that_chart() {
    // Chart 1 covers quads 3..8 squared of an 11 x 11 sheet; its middle quad is missing.
    let mut sheet = grid(12);
    let hole = (5 * 11 + 5) * 6;
    sheet.indices.drain(hole..hole + 6);
    let faces = sheet.indices.as_chunks::<3>().0.to_vec();
    let in_chart = |triangle: usize| {
        let corner = faces[triangle][0] as usize;
        (3..8).contains(&(corner % 12)) && (3..8).contains(&(corner / 12))
    };
    let textured = charted(&sheet, |triangle| usize::from(in_chart(triangle)));

    let result = repair(&textured);

    assert_eq!(result.report.filled_holes, 1);
    // The 44-edge outer rim is over the 32-edge limit.
    assert_eq!(result.report.open_rims_left, 1);
    assert_eq!(result.report.removed_debris_components, 0);
    assert_eq!(result.mesh.triangle_count(), 242);
    assert_eq!(result.mesh.vertices.len(), textured.vertices.len());
    for triangle in 0..240 {
        assert_eq!(
            charts(&result.mesh, triangle),
            [usize::from(in_chart(triangle)); 3]
        );
    }
    assert_eq!(charts(&result.mesh, 240), [1; 3]);
    assert_eq!(charts(&result.mesh, 241), [1; 3]);
    assert!(!repair(&result.mesh).report.changed_content());
}

#[test]
fn an_edge_with_three_textured_faces_is_split_and_keeps_each_uv() {
    // Two unit triangles share edge 0-1 across a seam; a third, smaller one hangs on it.
    let fan = mesh(
        vec![
            v([0.0, 0.0, 0.0]),
            v([1.0, 0.0, 0.0]),
            v([0.5, 1.0, 0.0]),
            v([0.5, -1.0, 0.0]),
            v([0.5, 0.0, 0.5]),
        ],
        vec![0, 1, 2, 1, 0, 3, 0, 1, 4],
    );
    // The three- and four-edge rims of the pieces stay open, so only the split is measured.
    let options = RepairOptions {
        tiny_hole_max_edges: 2,
        ..RepairOptions::default()
    };
    let result = repair_mesh(&charted(&fan, |triangle| triangle), options).expect("repair");
    assert_eq!(result.report.split_nonmanifold_edges, 1);
    assert_eq!(result.mesh.triangle_count(), 3);
    for triangle in 0..3 {
        assert_eq!(charts(&result.mesh, triangle), [triangle; 3]);
    }
}
