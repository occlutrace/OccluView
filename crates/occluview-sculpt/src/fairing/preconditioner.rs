//! Modified incomplete Cholesky preconditioner for the free-row system.

use glam::DVec3;

use super::system::FreeOperator;

pub(super) struct ModifiedIncompleteCholesky {
    row_start: Vec<usize>,
    column: Vec<usize>,
    lower: Vec<f64>,
    pivot: Vec<f64>,
}

impl ModifiedIncompleteCholesky {
    /// Factor `operator` with `diagonal`; each pivot square is floored at `1e-12` of its diagonal.
    pub(super) fn new(operator: &FreeOperator, diagonal: &[f64]) -> Self {
        let mut factor = Self {
            row_start: Vec::with_capacity(diagonal.len() + 1),
            column: Vec::with_capacity(operator.column.len() / 2),
            lower: Vec::with_capacity(operator.weight.len() / 2),
            pivot: diagonal.to_vec(),
        };
        let mut row = Vec::new();
        factor.row_start.push(0);
        for i in 0..diagonal.len() {
            row.clear();
            for entry in operator.row_start[i]..operator.row_start[i + 1] {
                let j = operator.column[entry];
                if j < i && operator.weight[entry] > 0.0 {
                    row.push((j, -operator.weight[entry]));
                }
            }
            row.sort_unstable_by_key(|&(j, _)| j);
            for &(j, value) in &row {
                factor.column.push(j);
                factor.lower.push(value);
            }
            factor.row_start.push(factor.lower.len());
        }
        let mut column_start = vec![0usize; diagonal.len() + 1];
        for &j in &factor.column {
            column_start[j + 1] += 1;
        }
        for i in 0..diagonal.len() {
            column_start[i + 1] += column_start[i];
        }
        let mut cursor = column_start.clone();
        let mut by_column = vec![(0usize, 0usize); factor.lower.len()];
        for i in 0..diagonal.len() {
            for entry in factor.row_start[i]..factor.row_start[i + 1] {
                let j = factor.column[entry];
                by_column[cursor[j]] = (i, entry);
                cursor[j] += 1;
            }
        }
        for k in 0..diagonal.len() {
            // Row-sum preserving: dropped entries go to both diagonals; the
            // floor touches the factor only.
            let pivot = factor.pivot[k].max(diagonal[k] * 1e-12).sqrt();
            factor.pivot[k] = pivot;
            let column = &by_column[column_start[k]..column_start[k + 1]];
            for &(i, entry) in column {
                factor.lower[entry] /= pivot;
                factor.pivot[i] -= factor.lower[entry] * factor.lower[entry];
            }
            for left in 0..column.len() {
                let (i, i_entry) = column[left];
                for &(j, j_entry) in &column[left + 1..] {
                    let product = factor.lower[i_entry] * factor.lower[j_entry];
                    let start = factor.row_start[j];
                    let end = factor.row_start[j + 1];
                    if let Ok(slot) = factor.column[start..end].binary_search(&i) {
                        factor.lower[start + slot] -= product;
                    } else {
                        factor.pivot[i] -= product;
                        factor.pivot[j] -= product;
                    }
                }
            }
        }
        factor
    }

    /// Solve `L L^T z = r` into `out` by forward then back substitution.
    pub(super) fn apply(&self, residual: &[DVec3], out: &mut Vec<DVec3>) {
        out.clear();
        out.extend_from_slice(residual);
        for i in 0..out.len() {
            let mut value = out[i];
            for entry in self.row_start[i]..self.row_start[i + 1] {
                value -= out[self.column[entry]] * self.lower[entry];
            }
            out[i] = value * (1.0 / self.pivot[i]);
        }
        for i in (0..out.len()).rev() {
            let value = out[i] * (1.0 / self.pivot[i]);
            out[i] = value;
            for entry in self.row_start[i]..self.row_start[i + 1] {
                let j = self.column[entry];
                out[j] -= value * self.lower[entry];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
