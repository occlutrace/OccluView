//! Contact-aware continuation of the shared uniform-weight fairing system.

use glam::DVec3;

use super::system::{dot, FreeOperator};
use super::*;

/// A feasible position and the independent normal directions blocked by its
/// active contacts. The owner supplies normals in the same frame as positions.
/// Tangential degrees of freedom remain in the coupled fairing system.
#[derive(Clone, Copy, Debug)]
pub struct FairingContact {
    /// The feasible position of this control.
    pub position: DVec3,
    normals: [DVec3; 3],
    normal_count: usize,
}

impl FairingContact {
    /// A control that blocks no normal direction.
    pub fn free(position: DVec3) -> Self {
        Self {
            position,
            normals: [DVec3::ZERO; 3],
            normal_count: 0,
        }
    }

    /// Block motion along `normal`. Ignored once three normals are held, and
    /// when the new normal is nearly parallel to those already blocked.
    pub fn block_normal(&mut self, normal: DVec3) {
        if self.normal_count == 3 {
            return;
        }
        let mut normal = normal;
        // Reorthogonalize: almost parallel contacts must not leak normal
        // motion through the projected preconditioner.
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

/// Counters for one constrained fairing solve.
#[derive(Default, Debug)]
pub struct FairingContactStats {
    /// Outer contact-projection iterations.
    pub outer_steps: usize,
    /// Inner linear-system iterations.
    pub linear_steps: usize,
    /// Line-search backtracks.
    pub backtracks: usize,
    /// Projected residual at exit, millimetres.
    pub projected_residual_mm: f64,
}

/// Fair one selection subject to a caller-owned position constraint.
/// Contact removes forbidden motion, not the vertex's remaining degrees of
/// freedom. Revisit every row after its neighbours move so contact may slide
/// or release. The matrix, mass, right-hand side and selection stay frozen;
/// continuation solves the same fairing problem without applying another dose.
///
/// `constrain` receives `(vertex, original, proposed)` and returns the feasible
/// `FairingContact`. A vertex the constraint does not touch must come back with
/// its proposed position unchanged, so the unconstrained solve stays bit-exact.
#[allow(clippy::too_many_arguments)]
pub fn fair_selection_with_constraint<S, F>(
    surface: &S,
    selection: &[(u32, f64)],
    feature_size_mm: f64,
    scratch: &mut FairingScratch,
    out: &mut Vec<(u32, DVec3)>,
    mut constrain: F,
) -> FairingContactStats
where
    S: FairingSurface + ?Sized,
    F: FnMut(u32, DVec3, DVec3) -> FairingContact,
{
    let mut stats = FairingContactStats::default();
    out.clear();
    let Some(mut job) = FairingJob::new(surface, selection, feature_size_mm, scratch) else {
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
            // Preserve the unconstrained solve exactly, including its f64
            // coordinate. Inverting an unchanged selection adds roundoff.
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
        // Contact has its own bounded continuation. Exhausting CG must not
        // turn this operation into an isolated projection of each vertex.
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

/// Active-set solution of the original quadratic. Exact contact queries are
/// outside CG: each linear solve keeps only normal constraints, while all free
/// and tangential coordinates remain coupled. The owner's next projection can
/// change a normal or release a contact. No contact plane or active set
/// survives the call; the resumable correction stays in the caller's scratch.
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
            // The local quadratic minimizer decides the active set. Testing
            // the current feasible position alone would never release contact.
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
                operator,
                diagonal,
                rhs,
                &contacts,
                &mut candidate,
                MAX_SOLVE_STEPS,
            );
            stats.linear_steps += steps;
        }
        // Curved obstacles invalidate a frozen tangent plane away from its
        // anchor. Reproject and accept only a decrease of the same quadratic.
        // Backtracking changes the step, never the smoothing scale or RHS.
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
            // A projected gradient step globalizes the active-set method at
            // changing contacts. It uses the same operator and exact projector.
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

impl ContactSolveScratch {
    /// Symmetric Gauss-Seidel on P*A*P, not P*A^-1*P. Restricting only the
    /// ends of an unconstrained inverse retains propagation through blocked
    /// normal coordinates and is a poor preconditioner near held margins.
    /// The triangular factors below stay in each row's tangent subspace.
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

    #[allow(clippy::too_many_arguments)]
    fn solve(
        &mut self,
        operator: &FreeOperator,
        diagonal: &[f64],
        rhs: &[DVec3],
        contacts: &[FairingContact],
        positions: &mut [DVec3],
        budget: usize,
    ) -> usize {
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
