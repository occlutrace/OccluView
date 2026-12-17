use super::*;

#[test]
fn midpoint_weld_matches_signed_zero_coordinates() {
    let session = SculptSession::new(
        vec![-1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 2, 3, 2, 1, 3],
    )
    .expect("valid mesh fixture");
    assert_eq!(
        session.grid_snapped_group(DVec3::new(-0.0, 0.0, 0.0), 0, 1),
        Some(2)
    );
}

#[test]
fn split_refuses_non_manifold_edge_without_partial_rewires() {
    for faces in [3u32, 9] {
        let mut verts = vec![-1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let mut tris = Vec::new();
        for face in 0..faces {
            let angle = f64::from(face) * std::f64::consts::TAU / f64::from(faces);
            verts.extend_from_slice(&[0.0, angle.cos() as f32, angle.sin() as f32]);
            tris.extend_from_slice(&[0, 1, face + 2]);
        }
        let mut session =
            SculptSession::new(verts.clone(), tris.clone()).expect("valid mesh fixture");
        session.start_stroke();
        let mut journal = std::mem::take(&mut session.topo_journal);
        let mut added_faces = Vec::new();
        let mut fresh_groups = Vec::new();
        let mut outputs = SplitOutputs {
            new_tris: &mut added_faces,
            fresh_groups: &mut fresh_groups,
        };
        assert_eq!(
            session.split_welded_edge(
                &mut journal,
                &HashMap::default(),
                EdgeEnds {
                    a_group: 0,
                    b_group: 1,
                },
                &mut outputs,
            ),
            None,
            "an edge with {faces} faces must remain untouched",
        );
        assert_eq!(session.verts, verts);
        assert_eq!(session.faces(), tris);
        assert!(journal.is_empty());
        assert!(added_faces.is_empty());
        assert!(fresh_groups.is_empty());
    }
}

#[test]
fn midpoint_that_rounds_onto_an_endpoint_is_refused() {
    let a = DVec3::new(1.0, 0.0, 0.0);
    let next = f64::from(f32::from_bits(1.0f32.to_bits() + 1));
    assert_eq!(midpoint_f32(a, DVec3::new(next, 0.0, 0.0)), None);
    assert_eq!(
        midpoint_f32(a, DVec3::new(1.5, 0.0, 0.0)),
        Some(DVec3::new(1.25, 0.0, 0.0))
    );
}

#[test]
fn split_reuse_refuses_a_neighbor_vertex_that_would_break_manifold_links() {
    // Edge 0-1 has a third common neighbor at its midpoint: the vertex fan around it is
    // already closed, so rewiring the edge through it would create duplicate edges.
    let mut session = SculptSession::new(
        vec![
            0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, -1.0, 1.0,
        ],
        vec![0, 1, 3, 1, 0, 4, 3, 1, 2, 3, 2, 0, 0, 2, 4, 1, 4, 2],
    )
    .expect("valid bipyramid fixture");
    let existing = session.topology.group_of(2);
    session.start_stroke();
    let mut journal = std::mem::take(&mut session.topo_journal);
    let mut added_faces = Vec::new();
    let mut fresh_groups = Vec::new();
    let mut outputs = SplitOutputs {
        new_tris: &mut added_faces,
        fresh_groups: &mut fresh_groups,
    };

    let split = session.split_welded_edge(
        &mut journal,
        &HashMap::default(),
        EdgeEnds {
            a_group: 0,
            b_group: 1,
        },
        &mut outputs,
    );

    let split = split.expect("a fresh midpoint splits the edge");
    assert_ne!(split, existing, "the closed fan vertex must not be reused");
    assert_eq!(session.verts.len() / 3, 6);
    assert_eq!(session.faces().len() / 3, 8);
    assert_eq!(fresh_groups.len(), 1);
    let mut edges = HashMap::default();
    for triangle in session.faces().as_chunks::<3>().0 {
        for side in 0..3 {
            let (from, to) = (triangle[side], triangle[(side + 1) % 3]);
            let key = if from < to { (from, to) } else { (to, from) };
            *edges.entry(key).or_insert(0usize) += 1;
        }
    }
    assert!(
        edges.values().all(|&count| count == 2),
        "split children must keep every edge two-face manifold: {edges:?}"
    );
    session.topo_journal = journal;
}
