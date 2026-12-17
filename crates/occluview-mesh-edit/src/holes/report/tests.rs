use super::surviving_vertex_indices;
use crate::MeshEditError;

#[test]
fn surviving_vertex_indices_rejects_an_index_past_vertex_count() {
    assert!(matches!(
        surviving_vertex_indices(&[0, 1], 1),
        Err(MeshEditError::MalformedMesh { .. })
    ));
}

#[test]
fn surviving_vertex_indices_lists_each_used_vertex_once_in_first_use_order() {
    let indices = [2_u32, 0, 2, 1, 0];
    assert_eq!(
        surviving_vertex_indices(&indices, 3).expect("valid indices"),
        vec![2, 0, 1]
    );
}
