//! Tests for contact-constrained fairing, active sets, and obstacle sliding.

use glam::DVec3;

use crate::fair_selection;

use super::*;

fn pair() -> FreeOperator {
    FreeOperator {
        row_start: vec![0, 1, 2],
        column: vec![1, 0],
        weight: vec![1.0, 1.0],
    }
}

fn plane(p: DVec3, normal: DVec3) -> FairingContact {
    let side = p.dot(normal);
    let mut contact = FairingContact::free(p);
    if side < 0.0 {
        contact.position = p - normal * side;
        contact.block_normal(normal);
    }
    contact
}

fn solve(
    operator: &FreeOperator,
    rhs: &[DVec3],
    positions: &mut [DVec3],
    mut project: impl FnMut(usize, DVec3) -> FairingContact,
) {
    let diagonal = vec![2.0; positions.len()];
    continue_active_set(operator, &diagonal, rhs, positions, &mut |row, p| {
        Some(project(row, p))
    });
}

#[test]
fn block_normal_drops_a_near_parallel_direction() {
    let mut contact = FairingContact::free(DVec3::ZERO);
    contact.block_normal(DVec3::X);
    contact.block_normal(DVec3::X + DVec3::Y * 1e-9);
    assert_eq!(contact.normal_count, 1);
    assert_eq!(contact.tangent(DVec3::Y).length(), 1.0);
}

#[test]
fn block_normal_drops_a_scaled_near_parallel_direction() {
    let mut contact = FairingContact::free(DVec3::ZERO);
    contact.block_normal(DVec3::X);
    contact.block_normal(DVec3::new(1.0e12, 1.0e3, 0.0));
    assert_eq!(contact.normal_count, 1);
    assert_eq!(contact.tangent(DVec3::Y).length(), 1.0);
}

#[test]
fn block_normal_ignores_directions_after_three_normals() {
    let mut contact = FairingContact::free(DVec3::ZERO);
    for normal in [DVec3::X, DVec3::Y, DVec3::Z] {
        contact.block_normal(normal);
    }
    contact.block_normal(DVec3::new(1.0, 1.0, 1.0));
    assert_eq!(contact.normal_count, 3);
    assert_eq!(contact.tangent(DVec3::new(1.0, 1.0, 1.0)).length(), 0.0);
}

#[test]
fn block_normal_drops_non_finite_and_zero_directions() {
    let mut contact = FairingContact::free(DVec3::ZERO);
    for normal in [
        DVec3::ZERO,
        DVec3::new(f64::NAN, 0.0, 0.0),
        DVec3::new(f64::INFINITY, 0.0, 0.0),
    ] {
        contact.block_normal(normal);
    }
    assert_eq!(contact.normal_count, 0);
    assert_eq!(contact.tangent(DVec3::X), DVec3::X);
}

#[test]
fn audit_sculpt_087_1_block_normal_accepts_finite_scaled_directions() {
    let mut tiny = FairingContact::free(DVec3::ZERO);
    tiny.block_normal(DVec3::X * 1.0e-7);
    assert_eq!(tiny.normal_count, 1);
    assert!(tiny.tangent(DVec3::X).length() < 1.0e-12);

    let mut huge = FairingContact::free(DVec3::ZERO);
    huge.block_normal(DVec3::new(1.0e200, 1.0e200, 0.0));
    assert_eq!(huge.normal_count, 1);
    assert!(huge.tangent(DVec3::new(1.0, 1.0, 0.0)).length() < 1.0e-12);
}

struct Segment;

impl FairingSurface for Segment {
    fn vertex_count(&self) -> usize {
        2
    }

    fn position(&self, vertex: u32) -> DVec3 {
        DVec3::new(f64::from(vertex), 0.0, 0.0)
    }

    fn vertex_area(&self, _vertex: u32) -> f64 {
        1.0
    }

    fn neighbors(&self, vertex: u32) -> &[u32] {
        if vertex == 0 { &[1] } else { &[0] }
    }
}

#[test]
fn non_finite_constraint_discards_the_initial_result() {
    let surface = Segment;
    let mut scratch = FairingScratch::default();
    let mut out = Vec::new();
    let stats = fair_selection_with_constraint(
        FairingContactRequest {
            surface: &surface,
            selection: &[(0, 1.0), (1, 1.0)],
            feature_size_mm: 1.0,
            scratch: &mut scratch,
            out: &mut out,
        },
        |_, _, proposed| {
            let mut contact = FairingContact::free(proposed);
            contact.position.x = f64::NAN;
            contact
        },
    );
    assert!(out.is_empty());
    assert_eq!(stats.outer_steps, 0);
}

#[test]
fn constraint_receives_the_weighted_target_unchanged() {
    let surface = Segment;
    let selection = [(0, 1.0), (1, 0.5)];
    let mut unconstrained = Vec::new();
    fair_selection(
        &surface,
        &selection,
        1.0,
        &mut FairingScratch::default(),
        &mut unconstrained,
    );
    let mut seen = Vec::new();
    let mut constrained = Vec::new();
    let stats = fair_selection_with_constraint(
        FairingContactRequest {
            surface: &surface,
            selection: &selection,
            feature_size_mm: 1.0,
            scratch: &mut FairingScratch::default(),
            out: &mut constrained,
        },
        |vertex, _original, proposed| {
            seen.push((vertex, proposed));
            FairingContact::free(proposed)
        },
    );
    assert_eq!(constrained, unconstrained);
    assert_eq!(stats.outer_steps, 0);
    let expected = unconstrained
        .iter()
        .find(|&&(vertex, _)| vertex == 1)
        .expect("the unconstrained solve moves the weighted vertex")
        .1;
    let proposed = seen
        .iter()
        .find(|&&(vertex, _)| vertex == 1)
        .expect("the constraint sees the weighted vertex")
        .1;
    assert_eq!(proposed, expected);
}

#[test]
fn contacting_rows_slide_along_different_obstacles() {
    // Freezing both contacts at the origin leaves tangent motion and a crease.
    let rhs = [DVec3::new(-2.0, 1.0, 0.0), DVec3::new(1.0, -2.0, 0.0)];
    let mut positions = [DVec3::ZERO; 2];
    solve(&pair(), &rhs, &mut positions, |row, p| {
        plane(
            p,
            if row == 0 {
                DVec3::new(1.0, 0.0, 0.0)
            } else {
                DVec3::new(0.0, 1.0, 0.0)
            },
        )
    });
    assert_eq!(positions[0].x, 0.0);
    assert_eq!(positions[1].y, 0.0);
    assert!((positions[0].y - 0.5).abs() < 1e-7);
    assert!((positions[1].x - 0.5).abs() < 1e-7);
}

#[test]
fn contacting_row_can_release_when_neighbours_move() {
    let rhs = [DVec3::new(-1.0, 0.0, 0.0), DVec3::new(4.0, 0.0, 0.0)];
    let mut positions = [DVec3::ZERO; 2];
    solve(&pair(), &rhs, &mut positions, |_, p| {
        plane(p, DVec3::new(1.0, 0.0, 0.0))
    });
    assert!((positions[0].x - 2.0 / 3.0).abs() < 1e-7);
    assert!((positions[1].x - 7.0 / 3.0).abs() < 1e-7);
}

#[test]
fn multiple_contacts_leave_the_edge_tangent_free() {
    let rhs = [DVec3::new(-2.0, -3.0, 1.0), DVec3::new(0.0, 0.0, 2.0)];
    let mut positions = [DVec3::ZERO; 2];
    solve(&pair(), &rhs, &mut positions, |row, p| {
        if row == 1 {
            return FairingContact::free(p);
        }
        let mut c = plane(p, DVec3::new(1.0, 0.0, 0.0));
        if c.position.y < 0.0 {
            c.position.y = 0.0;
            c.block_normal(DVec3::new(0.0, 1.0, 0.0));
        }
        c
    });
    assert!((positions[0] - DVec3::new(0.0, 0.0, 4.0 / 3.0)).length() < 1e-7);
    assert!((positions[1] - DVec3::new(0.0, 0.0, 5.0 / 3.0)).length() < 1e-7);
}

#[test]
fn curved_contact_updates_normal_while_sliding() {
    let rhs = [DVec3::new(0.1, 0.2, 0.0), DVec3::new(0.0, 0.0, 0.4)];
    let mut positions = [DVec3::new(1.0, 0.0, 0.0), DVec3::new(0.0, 0.0, 0.2)];
    solve(&pair(), &rhs, &mut positions, |row, p| {
        let mut c = FairingContact::free(p);
        if row == 0 && p.length() < 1.0 {
            c.position = p * (1.0 / p.length());
            c.block_normal(c.position);
        }
        c
    });
    let expected = DVec3::new(1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0);
    assert!((positions[0] - expected).length() < 1e-6, "{positions:?}");
    assert!((positions[1] - ((expected + rhs[1]) * 0.5)).length() < 1e-6);
    assert!(positions[0].length() >= 1.0 - 1e-12);
}

#[test]
fn contact_search_is_outside_the_coupled_linear_iterations() {
    let n: usize = 96;
    let normal = DVec3::new(0.6, 0.8, 0.0);
    let tangent = DVec3::new(-0.8, 0.6, 0.0);
    let expected = (0..n)
        .map(|i| tangent * (i as f64 * 0.13).sin())
        .collect::<Vec<_>>();
    let mut operator = FreeOperator {
        row_start: vec![0],
        column: vec![],
        weight: vec![],
    };
    for i in 0..n {
        for j in [i.checked_sub(1), (i + 1 < n).then_some(i + 1)]
            .into_iter()
            .flatten()
        {
            operator.column.push(j);
            operator.weight.push(0.9);
        }
        operator.row_start.push(operator.column.len());
    }
    let mut rhs = Vec::new();
    operator.multiply(&vec![2.0; n], &expected, &mut rhs);
    for b in &mut rhs {
        *b -= normal;
    }
    let mut positions = vec![DVec3::ZERO; n];
    let mut queries = 0;
    solve(&operator, &rhs, &mut positions, |_, p| {
        queries += 1;
        plane(p, normal)
    });
    assert!(
        positions
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).length() < 1e-6)
    );
    assert!(
        queries < 12 * n,
        "{queries} exact contact queries for {n} rows"
    );
}

#[test]
fn constraint_clamps_the_public_solve_and_runs_the_active_set() {
    let mut out = Vec::new();
    let stats = fair_selection_with_constraint(
        FairingContactRequest {
            surface: &Segment,
            selection: &[(0, 1.0), (1, 1.0)],
            feature_size_mm: 1.0,
            scratch: &mut FairingScratch::default(),
            out: &mut out,
        },
        |_, _, proposed| {
            let mut contact = FairingContact::free(proposed);
            if proposed.x < 0.5 {
                contact.position.x = 0.5;
                contact.block_normal(DVec3::X);
            }
            contact
        },
    );
    assert!(stats.outer_steps > 0);
    let x0 = out
        .iter()
        .find(|&&(vertex, _)| vertex == 0)
        .expect("the clamped vertex moves")
        .1;
    let x1 = out
        .iter()
        .find(|&&(vertex, _)| vertex == 1)
        .expect("the free vertex moves")
        .1;
    assert!((x0.x - 0.5).abs() < 1e-12, "{x0:?}");
    assert!((x1.x - 0.75).abs() < 1e-7, "{x1:?}");
}

#[test]
fn constraint_clamp_respects_fractional_weight_scale() {
    let mut out = Vec::new();
    fair_selection_with_constraint(
        FairingContactRequest {
            surface: &Segment,
            selection: &[(0, 1.0), (1, 0.5)],
            feature_size_mm: 1.0,
            scratch: &mut FairingScratch::default(),
            out: &mut out,
        },
        |vertex, _, proposed| {
            let mut contact = FairingContact::free(proposed);
            if vertex == 1 && proposed.x < 0.9 {
                contact.position.x = 0.9;
                contact.block_normal(DVec3::X);
            }
            contact
        },
    );
    let x0 = out
        .iter()
        .find(|&&(vertex, _)| vertex == 0)
        .expect("the free vertex moves")
        .1;
    let x1 = out
        .iter()
        .find(|&&(vertex, _)| vertex == 1)
        .expect("the clamped vertex moves")
        .1;
    assert!((x0.x - 0.4).abs() < 1e-7, "{x0:?}");
    assert!((x1.x - 0.9).abs() < 1e-7, "{x1:?}");
}
