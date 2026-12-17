use super::{DirectedEdgeOwners, first_valid_coincident_pair, split_loop_at_coincident_positions};
use crate::{EditVertex, MeshEditBuffers};

const RIM_VERTICES: usize = 20_000;

fn nested_pair_mesh() -> MeshEditBuffers {
    let mut position_of: Vec<Option<usize>> = vec![None; RIM_VERTICES];
    let mut next_position = 0_usize;
    let order: Vec<usize> = (0..RIM_VERTICES).collect();
    assign_pairs(&order, &mut position_of, &mut next_position);
    let vertices = position_of
        .iter()
        .enumerate()
        .map(|(slot, position)| {
            let x = match position {
                Some(position) => *position as f32,
                None => -(slot as f32) - 0.5,
            };
            EditVertex::at([x, 0.0, 0.0])
        })
        .collect();
    MeshEditBuffers {
        vertices,
        ..MeshEditBuffers::default()
    }
}

fn assign_pairs(order: &[usize], position_of: &mut [Option<usize>], next_position: &mut usize) {
    let len = order.len();
    if len < 6 {
        return;
    }
    let mut chosen = None;
    for first in 1..len - 2 {
        if position_of[order[first]].is_some() {
            continue;
        }
        let mut second = (first + (len / 2).max(3)).min(len - 2);
        while second > first + 2 && position_of[order[second]].is_some() {
            second -= 1;
        }
        if second - first >= 3 && len - (second - first) >= 3 {
            chosen = Some((first, second));
            break;
        }
    }
    let Some((first, second)) = chosen else {
        return;
    };
    let position = *next_position;
    *next_position += 1;
    position_of[order[first]] = Some(position);
    position_of[order[second]] = Some(position);
    let inner = order[first..=second].to_vec();
    let mut outer = order[second..].to_vec();
    outer.extend_from_slice(&order[..=first]);
    assign_pairs(&inner, position_of, next_position);
    assign_pairs(&outer, position_of, next_position);
}

#[test]
fn split_loop_splits_every_coincident_pair_on_a_ceiling_sized_rim() {
    let mesh = nested_pair_mesh();
    let parts = split_loop_at_coincident_positions(&mesh, (0..RIM_VERTICES).collect());
    assert!(parts.len() > 1, "the fixture must reach the splitter");
    for part in &parts {
        assert!(
            first_valid_coincident_pair(&mesh, part).is_none(),
            "a returned part still holds a coincident pair"
        );
    }
}

#[test]
fn coincident_run_splits_on_non_adjacent_slots() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([4.0, 0.0, 0.0]),
            EditVertex::at([5.0, 0.0, 0.0]),
        ],
        ..MeshEditBuffers::default()
    };
    let boundary_loop = vec![0, 1, 2, 3, 4, 5];
    assert_eq!(
        first_valid_coincident_pair(&mesh, &boundary_loop),
        Some((0, 3))
    );
}

#[test]
fn coincident_pair_folds_signed_zero_positions() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([-0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([2.0, 0.0, 0.0]),
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([4.0, 0.0, 0.0]),
            EditVertex::at([5.0, 0.0, 0.0]),
        ],
        ..MeshEditBuffers::default()
    };
    let boundary_loop = vec![0, 1, 2, 3, 4, 5];
    assert_eq!(
        first_valid_coincident_pair(&mesh, &boundary_loop),
        Some((0, 3))
    );
}

#[test]
fn repeated_directed_edge_keeps_the_highest_triangle_owner() {
    let mesh = MeshEditBuffers {
        indices: vec![0, 1, 2, 0, 1, 3],
        ..MeshEditBuffers::default()
    };
    let owners = DirectedEdgeOwners::from_mesh(&mesh).expect("indices fit in usize");
    assert_eq!(owners.owner(0, 1), Some(1));
}
