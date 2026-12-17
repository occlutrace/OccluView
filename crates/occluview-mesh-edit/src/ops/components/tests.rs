use super::*;
use crate::model::types::{EditVertex, MeshTopology};

fn grid(cols: usize, rows: usize) -> MeshEditBuffers {
    let stride = (cols + 1) as u32;
    let mut vertices = Vec::new();
    for y in 0..=rows {
        for x in 0..=cols {
            vertices.push(EditVertex::at([x as f32, y as f32, 0.0]));
        }
    }
    let mut indices = Vec::new();
    for y in 0..rows as u32 {
        for x in 0..cols as u32 {
            let a = y * stride + x;
            indices.extend_from_slice(&[a, a + 1, a + stride, a + 1, a + stride + 1, a + stride]);
        }
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

fn mask(len: usize, predicate: impl Fn(usize) -> bool) -> FaceSelection {
    FaceSelection::new((0..len).map(predicate).collect())
}

#[test]
fn a_texture_seam_does_not_split_an_object() {
    let mut mesh = grid(2, 1);
    let copies: Vec<u32> = [1_u32, 4]
        .iter()
        .map(|&source| {
            let mut copy = mesh.vertices[source as usize];
            copy.uv = [0.75, 0.25];
            mesh.vertices.push(copy);
            u32::try_from(mesh.vertices.len() - 1).expect("small mesh")
        })
        .collect();
    for index in &mut mesh.indices[6..] {
        if *index == 1 {
            *index = copies[0];
        } else if *index == 4 {
            *index = copies[1];
        }
    }
    let everything = mask(mesh.triangle_count(), |_| true);
    let components = selected_connected_components(&mesh, &everything).expect("components");
    assert_eq!(components.len(), 1, "one surface, not one piece per chart");
}

#[test]
fn fragmented_selection_yields_ascending_ordered_components() {
    let mesh = grid(4, 4);
    let tris_per_row = 8;
    let selection = mask(mesh.triangle_count(), |t| (t / tris_per_row) % 2 == 0);
    let components = selected_connected_components(&mesh, &selection).expect("components computed");

    assert_eq!(components.len(), 2, "two disconnected selected rows");
    assert_eq!(components[0], (0..8).collect::<Vec<_>>());
    assert_eq!(components[1], (16..24).collect::<Vec<_>>());
    let mut flat: Vec<usize> = components.iter().flatten().copied().collect();
    flat.sort_unstable();
    assert_eq!(flat, (0..8).chain(16..24).collect::<Vec<_>>());
}

#[test]
fn edge_connected_run_merges_into_one_component() {
    let mesh = grid(5, 1);
    let selection = mask(mesh.triangle_count(), |_| true);
    let components = selected_connected_components(&mesh, &selection).expect("components computed");
    assert_eq!(components.len(), 1);
    assert_eq!(
        components[0],
        (0..mesh.triangle_count()).collect::<Vec<_>>()
    );
}

#[test]
fn triangles_sharing_only_a_vertex_stay_separate() {
    let mesh = MeshEditBuffers {
        vertices: (0..5)
            .map(|i| EditVertex::at([i as f32, 0.0, 0.0]))
            .collect(),
        indices: vec![0, 1, 2, 2, 3, 4],
        topology: MeshTopology::TriangleMesh,
    };
    let components = selected_connected_components(&mesh, &mask(2, |_| true)).expect("computed");
    assert_eq!(components, vec![vec![0], vec![1]]);
}

#[test]
fn empty_selection_returns_no_components() {
    let mesh = grid(2, 2);
    let components = selected_connected_components(&mesh, &mask(mesh.triangle_count(), |_| false))
        .expect("computed");
    assert!(components.is_empty());
}

fn explode_to_soup(mesh: &MeshEditBuffers) -> MeshEditBuffers {
    let mut vertices = Vec::with_capacity(mesh.indices.len());
    let mut indices = Vec::with_capacity(mesh.indices.len());
    for &vi in &mesh.indices {
        indices.push(vertices.len() as u32);
        vertices.push(mesh.vertices[vi as usize]);
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

#[test]
fn soup_selection_welds_to_one_component_not_confetti() {
    let welded = grid(5, 5);
    let soup = explode_to_soup(&welded);
    assert_eq!(
        soup.vertices.len(),
        soup.indices.len(),
        "soup has no shared vertices"
    );
    let selection = mask(soup.triangle_count(), |_| true);
    let components = selected_connected_components(&soup, &selection).expect("components computed");
    assert_eq!(
        components.len(),
        1,
        "a connected soup patch is one island, never one-per-triangle"
    );
    assert_eq!(components[0].len(), soup.triangle_count());
}

#[test]
fn soup_two_disjoint_walls_yield_two_components_in_order() {
    let welded = grid(4, 4);
    let soup = explode_to_soup(&welded);
    let tris_per_row = 8;
    let selection = mask(soup.triangle_count(), |t| (t / tris_per_row) % 2 == 0);
    let components = selected_connected_components(&soup, &selection).expect("components computed");
    assert_eq!(components.len(), 2, "two disjoint walls -> two islands");
    assert_eq!(components[0], (0..8).collect::<Vec<_>>());
    assert_eq!(components[1], (16..24).collect::<Vec<_>>());
}

#[test]
fn mixed_soup_and_welded_input_recovers_true_topology() {
    let welded = grid(4, 1);
    let mut mesh = welded.clone();
    let base = mesh.vertices.len() as u32;
    let tri0 = [mesh.indices[0], mesh.indices[1], mesh.indices[2]];
    for &c in &tri0 {
        mesh.vertices.push(mesh.vertices[c as usize]);
    }
    mesh.indices[0] = base;
    mesh.indices[1] = base + 1;
    mesh.indices[2] = base + 2;
    let selection = mask(mesh.triangle_count(), |_| true);
    let components = selected_connected_components(&mesh, &selection).expect("components computed");
    assert_eq!(
        components.len(),
        1,
        "duplicated corners weld back; the strip stays one island"
    );
}

#[test]
fn signed_zero_soup_keeps_connected_selection() {
    let source = grid(4, 3);
    let selection = mask(source.triangle_count(), |_| true);
    let expected = selected_connected_components(&source, &selection).unwrap();
    let mut seed = 0x83a7_1c59_u32;
    for _ in 0..32 {
        let mut soup = explode_to_soup(&source);
        for vertex in &mut soup.vertices {
            for coordinate in &mut vertex.position {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if *coordinate == 0.0 && seed & 0x8000_0000 != 0 {
                    *coordinate = -0.0;
                }
            }
        }
        assert_eq!(
            selected_connected_components(&soup, &selection).unwrap(),
            expected,
            "zero sign cannot disconnect a geometrically shared edge"
        );
    }
}

#[test]
fn single_triangle_soup_island_is_a_valid_component() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: vec![0, 1, 2],
        topology: MeshTopology::TriangleMesh,
    };
    let components = selected_connected_components(&mesh, &mask(1, |_| true)).expect("computed");
    assert_eq!(components, vec![vec![0]]);
}

#[test]
fn duplicate_and_nan_vertices_do_not_panic() {
    let nan = f32::NAN;
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
            EditVertex::at([nan, 0.0, 0.0]),
            EditVertex::at([nan, 1.0, 0.0]),
            EditVertex::at([nan, 0.0, 1.0]),
        ],
        indices: vec![0, 1, 2, 3, 4, 5, 6, 7, 8],
        topology: MeshTopology::TriangleMesh,
    };
    let components =
        selected_connected_components(&mesh, &mask(3, |_| true)).expect("must not panic");
    assert!(!components.is_empty());
    let mut flat: Vec<usize> = components.iter().flatten().copied().collect();
    flat.sort_unstable();
    assert_eq!(flat, vec![0, 1, 2]);
}
