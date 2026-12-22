use super::*;

impl SurfaceTopology {
    /// Test helper: expand `vertices` over exactly `rings` one-rings into welded groups.
    fn vertex_ring_groups(&self, vertices: &[u32], rings: u32) -> Option<Vec<u32>> {
        let mut selected = vec![false; self.group_count()];
        let mut frontier = Vec::new();
        for &vertex in vertices {
            let &group = self.vertex_group.get(vertex as usize)?;
            if !selected[group as usize] {
                selected[group as usize] = true;
                frontier.push(group);
            }
        }
        for _ in 0..rings {
            let mut next = Vec::new();
            for &group in &frontier {
                for &neighbor in self.neighbors(group) {
                    if !selected[neighbor as usize] {
                        selected[neighbor as usize] = true;
                        next.push(neighbor);
                    }
                }
            }
            frontier = next;
            if frontier.is_empty() {
                break;
            }
        }
        Some(
            selected
                .into_iter()
                .enumerate()
                .filter_map(|(group, included)| included.then_some(group as u32))
                .collect(),
        )
    }
}

#[test]
fn signed_zero_corners_share_welded_adjacency_and_protection_rings() {
    let verts = [
        -0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -0.0, 0.0, 0.0, 1.0, -0.0, -1.0, 0.0,
        0.0,
    ];
    let topology = SurfaceTopology::new(&verts, &[0, 1, 2, 3, 4, 5]).expect("valid mesh fixture");
    assert_eq!(topology.group_count(), 4);
    assert_eq!(topology.group_of(0), topology.group_of(3));
    assert_eq!(topology.group_of(2), topology.group_of(4));
    assert_eq!(topology.members(topology.group_of(0)), &[0, 3]);
    assert_eq!(topology.incident_triangles(topology.group_of(0)), &[0, 1]);
    assert_eq!(
        topology.vertex_ring_groups(&[0], 0),
        topology.vertex_ring_groups(&[3], 0),
    );
    assert_eq!(topology.vertex_ring_groups(&[0], 1), Some(vec![0, 1, 2, 3]));
}

#[test]
fn appended_group_without_overlay_rows_has_no_base_neighbors_or_faces() {
    let verts = [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let mut topology = SurfaceTopology::new(&verts, &[0, 1, 2]).expect("valid mesh fixture");
    let appended = topology.append_group(3);
    topology.set_neighbors(0, vec![1, 2]);
    topology.set_incident(0, vec![0]);
    assert_eq!(topology.neighbors(0), [1, 2].as_slice());
    assert_eq!(topology.incident_triangles(0), [0].as_slice());

    assert!(topology.neighbors(appended).is_empty());
    assert!(topology.incident_triangles(appended).is_empty());
}

#[test]
fn repeated_welded_corners_list_a_face_once() {
    let verts = [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let topology = SurfaceTopology::new(&verts, &[0, 1, 2]).expect("valid mesh fixture");
    let repeated = topology.group_of(0);
    assert_eq!(topology.group_of(2), repeated);
    assert_eq!(topology.incident_triangles(repeated), &[0]);
    assert_eq!(topology.neighbors(repeated), &[topology.group_of(1)]);
}

#[test]
fn truncate_appended_drops_the_triangle_tail_to_the_requested_base() {
    let verts = [
        0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0,
    ];
    let tris = [0_u32, 1, 2, 1, 3, 2];
    let mut topology = SurfaceTopology::new(&verts, &tris).expect("valid mesh fixture");
    assert_eq!(topology.base_group_count(), 4);
    topology.truncate_triangles(1);
    assert_eq!(topology.append_triangle([0, 1, 2]), 1);
    assert_eq!(topology.triangle_len(), 2);
    topology.truncate_appended(4, 1);
    assert_eq!(
        topology.triangle_len(),
        1,
        "the appended triangle tail must be dropped to base_triangles"
    );
}
