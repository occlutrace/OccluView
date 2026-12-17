use super::vertex_fan_clusters;

#[test]
fn point_touching_disconnected_faces_keep_first_seen_fan_order() {
    let indices: Vec<u32> = (0_u32..1024)
        .flat_map(|face| [0, face * 2 + 1, face * 2 + 2])
        .collect();
    let faces: Vec<usize> = (0..1024).rev().collect();
    let (clusters, count) = vertex_fan_clusters(&indices, 0, &faces);
    assert_eq!(count, faces.len());
    assert_eq!(clusters, (0..faces.len()).collect::<Vec<_>>());
}

#[test]
fn interleaved_faces_share_their_first_seen_fan_id() {
    let indices = [0, 1, 2, 0, 3, 4, 0, 2, 5, 0, 4, 6];
    let (clusters, count) = vertex_fan_clusters(&indices, 0, &[3, 0, 1, 2]);
    assert_eq!(count, 2);
    assert_eq!(clusters, vec![0, 1, 0, 1]);
}
