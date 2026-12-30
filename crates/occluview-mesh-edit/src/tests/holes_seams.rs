//! Close Holes on a textured scan: the faces around a hole keep their own UVs, whether the
//! texture seam is elsewhere in the region, touches the hole, or meets a healed rim.

use std::collections::BTreeMap;

use crate::holes::fill_holes;
use crate::topology::canonical_position_key;
use crate::{
    EditVertex, FaceSelection, MeshEditBuffers, MeshEditOptions, MeshEditResult, MeshTopology,
};

const SIDE: usize = 11;

/// An 11 x 11 sheet of 1 mm quads without the `missing` ones. Every chart owns its vertices;
/// the UV of a vertex is its chart plus a tenth of its x, and its y.
fn sheet(missing: &[(usize, usize)], chart_of: impl Fn(usize, usize) -> usize) -> MeshEditBuffers {
    let mut slots = BTreeMap::new();
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (x, y) in (0..SIDE * SIDE).map(|quad| (quad % SIDE, quad / SIDE)) {
        if missing.contains(&(x, y)) {
            continue;
        }
        let chart = chart_of(x, y);
        let [a, b, c, d] = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)].map(|(px, py)| {
            *slots.entry((chart, px, py)).or_insert_with(|| {
                vertices.push(EditVertex {
                    uv: [chart as f32 + px as f32 * 0.05, py as f32],
                    ..EditVertex::at([px as f32, py as f32, 0.0])
                });
                (vertices.len() - 1) as u32
            })
        });
        indices.extend([a, b, c, a, c, d]);
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

fn corner_uvs(mesh: &MeshEditBuffers) -> Vec<[f32; 2]> {
    mesh.indices
        .iter()
        .map(|&index| mesh.vertices[index as usize].uv)
        .collect()
}

/// Close the hole held by the faces within `reach` quads of the middle, or every hole.
fn close(mesh: &MeshEditBuffers, reach: Option<f32>) -> MeshEditResult {
    let selection = reach.map(|reach| {
        let near = |index: u32| {
            let [x, y, _] = mesh.vertices[index as usize].position;
            (x - 6.0).abs() <= reach && (y - 5.5).abs() <= reach
        };
        FaceSelection::new(
            mesh.indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|triangle| triangle.iter().all(|&index| near(index)))
                .collect(),
        )
    });
    let options = MeshEditOptions {
        compact_vertices: true,
        heal_boundary_rims: true,
        ..MeshEditOptions::default()
    };
    fill_holes(mesh, selection.as_ref(), options).expect("close holes")
}

/// Edges used by one face when vertices at the same point count as one.
fn open_edges(mesh: &MeshEditBuffers) -> usize {
    let mut faces_at = BTreeMap::new();
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] =
            triangle.map(|index| canonical_position_key(mesh.vertices[index as usize].position));
        for (from, to) in [(a, b), (b, c), (c, a)] {
            *faces_at.entry((from.min(to), from.max(to))).or_insert(0) += 1;
        }
    }
    faces_at.values().filter(|&&faces| faces == 1).count()
}

#[test]
fn a_seam_near_the_hole_keeps_both_charts() {
    // The hole is inside chart 1; the seam runs one quad to the left of it.
    let scan = sheet(&[(5, 5), (6, 5)], |x, _| usize::from(x >= 4));
    for reach in [Some(3.0), None] {
        let closed = close(&scan, reach);
        assert_eq!(closed.report.filled_holes, 1, "{reach:?}");
        let (before, after) = (corner_uvs(&scan), corner_uvs(&closed.mesh));
        assert_eq!(
            after[..before.len()],
            before,
            "{reach:?}: a scan face lost its UV"
        );
        for uv in &after[before.len()..] {
            assert!(
                (1.25..=1.35).contains(&uv[0]) && (5.0..=6.0).contains(&uv[1]),
                "{reach:?}: the cap is inside chart 1, got {uv:?}"
            );
        }
        assert_eq!(open_edges(&closed.mesh), 4 * SIDE, "{reach:?}");
    }
}

#[test]
fn a_hole_across_a_seam_keeps_the_uvs_around_it() {
    let scan = sheet(&[(5, 5), (6, 5)], |x, _| usize::from(x >= 6));
    for reach in [Some(3.0), None] {
        let closed = close(&scan, reach);
        assert_eq!(closed.report.filled_holes, 1, "{reach:?}");
        let before = corner_uvs(&scan);
        assert_eq!(
            corner_uvs(&closed.mesh)[..before.len()],
            before,
            "{reach:?}"
        );
        assert_eq!(open_edges(&closed.mesh), 4 * SIDE, "{reach:?}");
    }
}

#[test]
fn a_healed_rim_keeps_the_uvs_of_the_faces_it_joins() {
    // Quad (7, 5) starts 0.01 mm past the hole corner (7, 5): Close Holes joins the two points.
    let mut scan = sheet(&[(5, 5), (6, 5)], |x, _| usize::from(x >= 7));
    let corner = scan
        .vertices
        .iter()
        .position(|vertex| vertex.position == [7.0, 5.0, 0.0] && vertex.uv[0] > 1.0)
        .expect("chart 1 starts at x = 7");
    let mut moved = scan.vertices[corner];
    moved.position[1] += 0.01;
    let detached = scan.vertices.len() as u32;
    scan.vertices.push(moved);
    let faces = scan.indices.as_chunks_mut::<3>().0;
    for triangle in faces {
        let owns_quad = triangle.contains(&(corner as u32))
            && triangle
                .iter()
                .all(|&index| scan.vertices[index as usize].position[1] >= 5.0);
        if owns_quad {
            for index in triangle {
                if *index == corner as u32 {
                    *index = detached;
                }
            }
        }
    }

    let closed = close(&scan, Some(3.0));

    assert_eq!(closed.report.filled_holes, 1);
    assert!(closed.report.healed_rims > 0);
    let before = corner_uvs(&scan);
    assert_eq!(corner_uvs(&closed.mesh)[..before.len()], before);
    assert_eq!(
        open_edges(&closed.mesh),
        4 * SIDE,
        "the joined rim has no slit"
    );
}
