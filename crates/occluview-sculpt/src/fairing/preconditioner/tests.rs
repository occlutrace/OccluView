use super::*;
use glam::DVec3;

#[test]
fn apply_solves_the_two_row_system() {
    let operator = FreeOperator {
        row_start: vec![0, 1, 2],
        column: vec![1, 0],
        weight: vec![1.0, 1.0],
    };
    let preconditioner = ModifiedIncompleteCholesky::new(&operator, &[2.0, 2.0]);
    let residual = [DVec3::X, DVec3::ZERO];
    let mut solution = Vec::new();
    preconditioner.apply(&residual, &mut solution);
    assert!((solution[0] - DVec3::X * (2.0 / 3.0)).length() < 1e-12);
    assert!((solution[1] - DVec3::X * (1.0 / 3.0)).length() < 1e-12);
}

#[test]
fn apply_drops_a_missing_fill_into_both_pivots_on_a_three_row_star() {
    let operator = FreeOperator {
        row_start: vec![0, 2, 3, 4],
        column: vec![1, 2, 0, 0],
        weight: vec![1.0, 1.0, 1.0, 1.0],
    };
    let preconditioner = ModifiedIncompleteCholesky::new(&operator, &[2.0, 2.0, 2.0]);
    let residual = [DVec3::X, DVec3::ZERO, DVec3::ZERO];
    let mut solution = Vec::new();
    preconditioner.apply(&residual, &mut solution);
    assert!((solution[0] - DVec3::X).length() < 1e-12);
    assert!((solution[1] - DVec3::X * 0.5).length() < 1e-12);
    assert!((solution[2] - DVec3::X * 0.5).length() < 1e-12);
}
