use super::*;

fn use_along_edge(triangle: usize, from: u64, to: u64, opposite: u64) -> EdgeUse {
    EdgeUse {
        triangle,
        from,
        to,
        opposite,
    }
}

#[test]
fn symmetric_edge_fan_pairing_is_refused_as_ambiguous() {
    let positions = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.5, 1.0, 0.0],
        [0.5, 1.0, 0.0],
        [0.5, 1.0, 0.0],
        [0.5, 1.0, 0.0],
    ];
    let uses = [
        use_along_edge(0, 0, 1, 2),
        use_along_edge(1, 0, 1, 3),
        use_along_edge(2, 1, 0, 4),
        use_along_edge(3, 1, 0, 5),
    ];
    let mut components = DisjointSet::new(4);

    let error = pair_edge_fan((0, 1), &uses, &positions, &mut components)
        .expect_err("two equal-cost pairings must be refused");

    assert!(matches!(
        error,
        RobustCsgError::InvalidInput { reason }
            if reason == "non-manifold edge fan pairing is ambiguous"
    ));
}

#[test]
fn same_direction_edge_uses_are_refused_as_inconsistent_winding() {
    let mut components = DisjointSet::new(2);

    let error = pair_edge(
        &mut components,
        use_along_edge(0, 0, 1, 2),
        use_along_edge(1, 0, 1, 3),
    )
    .expect_err("same-direction uses must be refused");

    assert!(matches!(
        error,
        RobustCsgError::InvalidInput { reason }
            if reason == "shell winding is inconsistent across an edge"
    ));
    assert_ne!(components.root(0), components.root(1));
}

#[test]
fn unique_radial_costs_pair_each_forward_use_with_its_reverse_match() {
    let positions = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.5, 1.0, 0.0],
        [0.5, -1.0, 0.0],
        [0.5, 1.0, 0.0],
        [0.5, -1.0, 0.0],
    ];
    let uses = [
        use_along_edge(0, 0, 1, 2),
        use_along_edge(1, 0, 1, 3),
        use_along_edge(2, 1, 0, 4),
        use_along_edge(3, 1, 0, 5),
    ];
    let mut components = DisjointSet::new(4);

    pair_edge_fan((0, 1), &uses, &positions, &mut components).expect("unique radial pairing");

    assert_eq!(components.root(0), components.root(2));
    assert_eq!(components.root(1), components.root(3));
    assert_ne!(components.root(0), components.root(1));
}

#[test]
fn tiny_edge_fan_pairs_by_radial_cost_without_a_scale_gate() {
    let scale = 1.0e-12_f64;
    let positions = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.5, 1.0, 0.0],
        [0.5, -1.0, 0.0],
        [0.5, 1.0, 0.0],
        [0.5, -1.0, 0.0],
    ]
    .map(|point| point.map(|value| value * scale));
    let uses = [
        use_along_edge(0, 0, 1, 2),
        use_along_edge(1, 0, 1, 3),
        use_along_edge(2, 1, 0, 4),
        use_along_edge(3, 1, 0, 5),
    ];
    let mut components = DisjointSet::new(4);

    pair_edge_fan((0, 1), &uses, &positions, &mut components).expect("tiny unique radial pairing");

    assert_eq!(components.root(0), components.root(2));
    assert_eq!(components.root(1), components.root(3));
    assert_ne!(components.root(0), components.root(1));
}
