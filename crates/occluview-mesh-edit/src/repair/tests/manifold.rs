use super::*;

#[test]
fn nonmanifold_fin_is_split_to_border() {
    // Fin on an interior edge gives it three incident faces.
    let mut finned = grid(10);
    let apex = finned.vertices.len() as u32;
    finned.vertices.push(v([0.55, 0.45, 0.1]));
    finned.indices.extend_from_slice(&[0, 11, apex]);
    let result = repair(&finned);
    assert_eq!(result.report.split_nonmanifold_edges, 1);
    assert!(max_edge_face_count(&result.mesh) <= 2);
    assert!(result.report.output_vertices > result.report.input_vertices);
}

#[test]
fn bowtie_vertex_is_split_into_separable_fans() {
    let bowtie = mesh(
        vec![
            v([0.0, 0.0, 0.0]),
            v([1.0, 0.0, 0.0]),
            v([0.0, 1.0, 0.0]),
            v([-1.0, 0.0, 0.0]),
            v([0.0, -1.0, 0.0]),
        ],
        vec![0, 1, 2, 0, 3, 4],
    );
    let result = repair(&bowtie);
    assert_eq!(result.report.split_bowtie_vertices, 1);
    assert_eq!(component_count(&result.mesh), 2);
    let faces_on_split_vertex = result
        .mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|triangle| triangle.contains(&0))
        .count();
    assert_eq!(
        faces_on_split_vertex, 1,
        "each fan must own its copy of the split vertex"
    );
    assert!(result.report.output_vertices > result.report.input_vertices);
}
