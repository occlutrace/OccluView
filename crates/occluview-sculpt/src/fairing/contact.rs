//! Contact-aware continuation of the shared uniform-weight fairing system.

use glam::DVec3;

use super::job::FairingJob;
use super::system::{FairingScratch, FairingSurface, FreeOperator, dot};
use super::{MAX_SOLVE_STEPS, SOLVE_SETTLED_MM, SOLVE_TOLERANCE};

/// A feasible position in millimeters and the directions its contacts block.
#[derive(Clone, Copy, Debug)]
pub struct FairingContact {
    /// Feasible position in millimeters.
    pub position: DVec3,
    normals: [DVec3; 3],
    normal_count: usize,
}

impl FairingContact {
    /// A contact at `position` that blocks no direction.
    pub fn free(position: DVec3) -> Self {
        Self {
            position,
            normals: [DVec3::ZERO; 3],
            normal_count: 0,
        }
    }

    /// Block motion along `normal`; near-parallel directions are dropped, at most three kept.
    pub fn block_normal(&mut self, normal: DVec3) {
        if self.normal_count == 3 {
            return;
        }
        if !normal.is_finite() {
            return;
        }
        // Only the direction counts; dividing by the largest part first keeps any length.
        let largest = normal.abs().max_element();
        if largest <= 0.0 {
            return;
        }
        let mut normal = (normal / largest).normalize();
        for _ in 0..2 {
            normal = self.tangent(normal);
        }
        let length = normal.length();
        if length.is_finite() && length > 1e-6 {
            self.normals[self.normal_count] = normal * (1.0 / length);
            self.normal_count += 1;
        }
    }

    fn tangent(&self, direction: DVec3) -> DVec3 {
        let mut result = direction;
        for &normal in &self.normals[..self.normal_count] {
            result -= normal * normal.dot(direction);
        }
        result
    }
}

/// Counters and last projected step of a contact-aware solve.
#[derive(Default, Debug)]
pub struct FairingContactStats {
    /// Passes over the full active set.
    pub outer_steps: usize,
    /// Projected conjugate-gradient steps taken across all passes.
    pub linear_steps: usize,
    /// Step halvings rejected before a pass made progress.
    pub backtracks: usize,
    /// Largest unweighted position residual after projection in the last outer
    /// iteration, in millimeters.
    pub projected_residual_mm: f64,
}

/// Surface, selection, scale and output buffers for a contact-aware fairing solve.
pub struct FairingContactRequest<'a, 'b, S: ?Sized> {
    /// Surface the solve reads.
    pub surface: &'a S,
    /// Selected vertices with weights in `0..=1`.
    pub selection: &'a [(u32, f64)],
    /// Detail size in millimeters.
    pub feature_size_mm: f64,
    /// Reusable solve buffers.
    pub scratch: &'b mut FairingScratch,
    /// Receives moved weighted targets in graph row order.
    pub out: &'b mut Vec<(u32, DVec3)>,
}

/// Fair one selection under `constrain(vertex, original, proposed)`; `out`
/// receives moved weighted targets in graph row order.
pub fn fair_selection_with_constraint<S, F>(
    request: FairingContactRequest<'_, '_, S>,
    mut constrain: F,
) -> FairingContactStats
where
    S: FairingSurface + ?Sized,
    F: FnMut(u32, DVec3, DVec3) -> FairingContact,
{
    let FairingContactRequest {
        surface,
        selection,
        feature_size_mm,
        scratch,
        out,
    } = request;
    let mut stats = FairingContactStats::default();
    out.clear();
    let Some(mut job) = FairingJob::<DVec3>::new(surface, selection, feature_size_mm, scratch)
    else {
        return stats;
    };
    job.advance(MAX_SOLVE_STEPS);
    let rows = job
        .selection
        .iter()
        .enumerate()
        .filter_map(|(row, &(vertex, weight))| {
            job.system.free[row].then_some((vertex, weight, job.system.position[row]))
        })
        .collect::<Vec<_>>();
    let mut project = |row: usize, target: DVec3| {
        let (vertex, weight, original) = rows[row];
        let proposed = original + ((target - original) * weight);
        let accepted = constrain(vertex, original, proposed);
        if accepted.position == proposed {
            Some(FairingContact {
                position: target,
                ..accepted
            })
        } else {
            let target = original + ((accepted.position - original) * (1.0 / weight));
            target.is_finite().then_some(FairingContact {
                position: target,
                ..accepted
            })
        }
    };
    let projected = job
        .x
        .iter()
        .enumerate()
        .map(|(row, &target)| project(row, target))
        .collect::<Option<Vec<_>>>();
    let Some(projected) = projected else {
        job.recycle(scratch);
        return stats;
    };
    if projected.iter().zip(&job.x).any(|(p, &x)| p.position != x) {
        for (x, p) in job.x.iter_mut().zip(projected) {
            *x = p.position;
        }
        stats = continue_active_set(
            &job.operator,
            &job.diagonal,
            &job.rhs,
            &mut job.x,
            &mut project,
        );
    }
    job.targets(out);
    job.recycle(scratch);
    stats
}

fn continue_active_set<F>(
    operator: &FreeOperator,
    diagonal: &[f64],
    rhs: &[DVec3],
    positions: &mut [DVec3],
    project: &mut F,
) -> FairingContactStats
where
    F: FnMut(usize, DVec3) -> Option<FairingContact>,
{
    let mut stats = FairingContactStats::default();
    let mut ax = Vec::new();
    let mut residual = vec![DVec3::ZERO; positions.len()];
    let mut contacts = Vec::with_capacity(positions.len());
    let mut candidate = positions.to_vec();
    let mut trial = positions.to_vec();
    let mut direction = positions.to_vec();
    let mut ad = Vec::new();
    let mut work = ContactSolveScratch::default();
    for _ in 0..MAX_SOLVE_STEPS {
        stats.outer_steps += 1;
        operator.multiply(diagonal, positions, &mut ax);
        contacts.clear();
        let mut settled = 0.0f64;
        for row in 0..positions.len() {
            residual[row] = rhs[row] - ax[row];
            let Some(contact) = project(
                row,
                positions[row] + (residual[row] * (1.0 / diagonal[row])),
            ) else {
                return stats;
            };
            settled = settled.max((contact.position - positions[row]).length());
            candidate[row] = contact.position;
            contacts.push(contact);
        }
        stats.projected_residual_mm = settled;
        if settled <= SOLVE_SETTLED_MM {
            return stats;
        }
        {
            let steps = work.solve(
                &ContactSolveInput {
                    operator,
                    diagonal,
                    rhs,
                    contacts: &contacts,
                },
                &mut candidate,
                MAX_SOLVE_STEPS,
            );
            stats.linear_steps += steps;
        }
        let mut accepted = false;
        let mut fraction = 1.0;
        while fraction >= 1.0 / 1024.0 {
            for row in 0..positions.len() {
                let target = positions[row] + ((candidate[row] - positions[row]) * fraction);
                let Some(contact) = project(row, target) else {
                    return stats;
                };
                trial[row] = contact.position;
                direction[row] = trial[row] - positions[row];
            }
            operator.multiply(diagonal, &direction, &mut ad);
            let decrease = dot(&residual, &direction) - 0.5 * dot(&direction, &ad);
            if decrease > 0.0 {
                accepted = true;
                break;
            }
            stats.backtracks += 1;
            fraction *= 0.5;
        }
        if !accepted {
            for (row, contact) in contacts.iter().enumerate() {
                trial[row] = contact.position;
                direction[row] = trial[row] - positions[row];
            }
            operator.multiply(diagonal, &direction, &mut ad);
            if dot(&residual, &direction) - 0.5 * dot(&direction, &ad) <= 0.0 {
                return stats;
            }
        }
        positions.copy_from_slice(&trial);
    }
    stats
}

#[derive(Default)]
struct ContactSolveScratch {
    r: Vec<DVec3>,
    z: Vec<DVec3>,
    p: Vec<DVec3>,
    ap: Vec<DVec3>,
}

struct ContactSolveInput<'a> {
    operator: &'a FreeOperator,
    diagonal: &'a [f64],
    rhs: &'a [DVec3],
    contacts: &'a [FairingContact],
}

impl ContactSolveScratch {
    fn gauss_seidel_sweep(
        &mut self,
        operator: &FreeOperator,
        diagonal: &[f64],
        contacts: &[FairingContact],
    ) {
        self.z.resize(self.r.len(), DVec3::ZERO);
        for row in 0..self.r.len() {
            let mut value = self.r[row];
            for entry in operator.row_start[row]..operator.row_start[row + 1] {
                let column = operator.column[entry];
                if column < row {
                    value += self.z[column] * operator.weight[entry];
                }
            }
            self.z[row] = contacts[row].tangent(value) * (1.0 / diagonal[row]);
        }
        for row in (0..self.r.len()).rev() {
            let mut value = DVec3::ZERO;
            for entry in operator.row_start[row]..operator.row_start[row + 1] {
                let column = operator.column[entry];
                if column > row {
                    value += self.z[column] * operator.weight[entry];
                }
            }
            self.z[row] += contacts[row].tangent(value) * (1.0 / diagonal[row]);
        }
    }

    fn solve(
        &mut self,
        input: &ContactSolveInput<'_>,
        positions: &mut [DVec3],
        budget: usize,
    ) -> usize {
        let operator = input.operator;
        let diagonal = input.diagonal;
        let rhs = input.rhs;
        let contacts = input.contacts;
        operator.multiply(diagonal, positions, &mut self.ap);
        self.r.clear();
        self.r.extend(
            rhs.iter()
                .zip(&self.ap)
                .zip(contacts)
                .map(|((&b, &ax), c)| c.tangent(b - ax)),
        );
        self.gauss_seidel_sweep(operator, diagonal, contacts);
        self.p.clone_from(&self.z);
        let mut rz = dot(&self.r, &self.z);
        let tolerance = dot(&self.r, &self.r) * SOLVE_TOLERANCE * SOLVE_TOLERANCE;
        let mut steps = 0;
        while steps < budget && rz > 0.0 && dot(&self.r, &self.r) > tolerance {
            if self
                .r
                .iter()
                .zip(diagonal)
                .all(|(r, d)| r.length() / d <= SOLVE_SETTLED_MM)
            {
                break;
            }
            operator.multiply(diagonal, &self.p, &mut self.ap);
            for (ap, c) in self.ap.iter_mut().zip(contacts) {
                *ap = c.tangent(*ap);
            }
            let denominator = dot(&self.p, &self.ap);
            if !denominator.is_finite() || denominator <= 1e-30 {
                break;
            }
            let alpha = rz / denominator;
            for (row, position) in positions.iter_mut().enumerate() {
                *position += self.p[row] * alpha;
                self.r[row] = self.r[row] - self.ap[row] * alpha;
            }
            self.gauss_seidel_sweep(operator, diagonal, contacts);
            let next = dot(&self.r, &self.z);
            for row in 0..self.p.len() {
                self.p[row] = self.z[row] + (self.p[row] * (next / rz));
            }
            rz = next;
            steps += 1;
        }
        steps
    }
}

#[cfg(test)]
mod tests;
