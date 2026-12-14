use glam::DVec3;

use super::preconditioner::ModifiedIncompleteCholesky;
use super::system::{
    build_system, dot, graph_order_rows, selection_is_valid, FairingSystem, FairingScratch,
    FairingSolvePolicy, FairingSurface, FreeOperator,
};
use super::{MAX_SOLVE_STEPS, SOLVE_SETTLED_MM, SOLVE_TOLERANCE, TIME_PER_SCALE_SQUARED};

/// One fairing solve, advanced in steps over persistent CG state.
pub(super) struct FairingJob {
    pub(super) system: FairingSystem,
    pub(super) operator: FreeOperator,
    preconditioner: ModifiedIncompleteCholesky,
    pub(super) selection: Vec<(u32, f64)>,
    pub(super) rhs: Vec<DVec3>,
    pub(super) diagonal: Vec<f64>,
    pub(super) x: Vec<DVec3>,
    pub(super) r: Vec<DVec3>,
    z: Vec<DVec3>,
    p: Vec<DVec3>,
    ap: Vec<DVec3>,
    rz: f64,
    pub(super) target: f64,
    settled: f64,
    steps: usize,
    done: bool,
    feature_size_mm: f64,
    persist_warm_start: bool,
}

fn update_solution_row(x: &mut DVec3, r: &mut DVec3, p: DVec3, ap: DVec3, alpha: f64) {
    *x += p * alpha;
    *r -= ap * alpha;
}

fn update_direction_row(p: &mut DVec3, z: DVec3, beta: f64) {
    *p = z + (*p * beta);
}

impl FairingJob {
    /// Returns `None` for an empty selection, a non-finite or out-of-range
    /// weight, an out-of-range selected or neighbor id, a non-positive or
    /// non-finite feature size, or a selection with no movable row.
    pub(super) fn new<S: FairingSurface + ?Sized>(
        surface: &S,
        selection: &[(u32, f64)],
        feature_size_mm: f64,
        scratch: &mut FairingScratch,
    ) -> Option<Self> {
        Self::new_with_policy(
            surface,
            selection,
            feature_size_mm,
            scratch,
            FairingSolvePolicy::General,
        )
    }

    /// [`new`] with an explicit row order and warm-start policy.
    pub(super) fn new_with_policy<S: FairingSurface + ?Sized>(
        surface: &S,
        selection: &[(u32, f64)],
        feature_size_mm: f64,
        scratch: &mut FairingScratch,
        policy: FairingSolvePolicy,
    ) -> Option<Self> {
        if !feature_size_mm.is_finite()
            || feature_size_mm <= 0.0
            || !selection_is_valid(surface, selection)
        {
            return None;
        }
        let (ordered_selection, persist_warm_start) = match policy {
            FairingSolvePolicy::General => (graph_order_rows(surface, selection, scratch), true),
            FairingSolvePolicy::Brush => (selection.to_vec(), false),
        };
        let system = build_system(surface, &ordered_selection, scratch)?;
        let time = TIME_PER_SCALE_SQUARED * feature_size_mm * feature_size_mm;
        let (b, diagonal) = system.right_hand_side(time);
        let operator = FreeOperator::new(&system, time);
        let preconditioner = ModifiedIncompleteCholesky::new(&operator, &diagonal);
        let mut x: Vec<DVec3> = system
            .position
            .iter()
            .zip(&system.free)
            .filter_map(|(&p, &free)| free.then_some(p))
            .collect();
        if persist_warm_start
            && scratch
                .warm_feature_size_mm
                .is_some_and(|previous| previous.to_bits() == feature_size_mm.to_bits())
        {
            for (row, &(vertex, _)) in ordered_selection.iter().enumerate() {
                if !system.free[row] {
                    continue;
                }
                if let Ok(index) = scratch
                    .warm_start
                    .binary_search_by_key(&vertex, |&(id, _)| id)
                {
                    let free_row = system.free_row[row] as usize;
                    x[free_row] += scratch.warm_start[index].1;
                }
            }
        }
        let mut ap = Vec::with_capacity(x.len());
        operator.multiply(&diagonal, &x, &mut ap);
        let r: Vec<DVec3> = b.iter().zip(&ap).map(|(b, a)| b - (*a)).collect();
        let settled = r
            .iter()
            .zip(&diagonal)
            .fold(0.0f64, |m, (r, d)| m.max(r.length() / d.max(1e-30)));
        let mut z = Vec::with_capacity(r.len());
        preconditioner.apply(&r, &mut z);
        let rz = dot(&r, &z);
        let target = dot(&r, &r) * SOLVE_TOLERANCE * SOLVE_TOLERANCE;
        let p = z.clone();
        Some(Self {
            system,
            operator,
            preconditioner,
            selection: ordered_selection,
            rhs: b,
            diagonal,
            x,
            r,
            z,
            p,
            ap,
            rz,
            target,
            settled,
            steps: 0,
            done: false,
            feature_size_mm,
            persist_warm_start,
        })
    }

    /// Advance the conjugate-gradient solve by at most `steps` iterations; returns
    /// true when the solve is complete or cannot progress further.
    pub(super) fn advance(&mut self, steps: usize) -> bool {
        for _ in 0..steps {
            if self.done {
                break;
            }
            if self.steps >= MAX_SOLVE_STEPS
                || self.rz <= 0.0
                || dot(&self.r, &self.r) <= self.target
                || self.settled <= SOLVE_SETTLED_MM
            {
                self.done = true;
                break;
            }
            self.operator
                .multiply(&self.diagonal, &self.p, &mut self.ap);
            let denominator = dot(&self.p, &self.ap);
            if !denominator.is_finite() || denominator <= 1e-30 {
                self.done = true;
                break;
            }
            let alpha = self.rz / denominator;
            #[cfg(feature = "parallel")]
            if self.x.len() >= crate::sculpt_session::PAR_FLOOR {
                use rayon::prelude::*;
                self.x
                    .par_iter_mut()
                    .zip(self.p.par_iter())
                    .zip(self.r.par_iter_mut())
                    .zip(self.ap.par_iter())
                    .for_each(|(((x, &p), r), &ap)| {
                        update_solution_row(x, r, p, ap, alpha);
                    });
            } else {
                for (((x, &p), r), &ap) in self
                    .x
                    .iter_mut()
                    .zip(&self.p)
                    .zip(&mut self.r)
                    .zip(&self.ap)
                {
                    update_solution_row(x, r, p, ap, alpha);
                }
            }
            #[cfg(not(feature = "parallel"))]
            for i in 0..self.x.len() {
                update_solution_row(&mut self.x[i], &mut self.r[i], self.p[i], self.ap[i], alpha);
            }
            self.settled = 0.0;
            self.preconditioner.apply(&self.r, &mut self.z);
            for i in 0..self.x.len() {
                self.settled = self
                    .settled
                    .max(self.r[i].length() / self.diagonal[i].max(1e-30));
            }
            let next = dot(&self.r, &self.z);
            let beta = next / self.rz;
            #[cfg(feature = "parallel")]
            if self.x.len() >= crate::sculpt_session::PAR_FLOOR {
                use rayon::prelude::*;
                self.p
                    .par_iter_mut()
                    .zip(self.z.par_iter())
                    .for_each(|(p, &z)| update_direction_row(p, z, beta));
            } else {
                for (p, &z) in self.p.iter_mut().zip(&self.z) {
                    update_direction_row(p, z, beta);
                }
            }
            #[cfg(not(feature = "parallel"))]
            for i in 0..self.x.len() {
                update_direction_row(&mut self.p[i], self.z[i], beta);
            }
            self.rz = next;
            self.steps += 1;
        }
        self.done |= self.steps >= MAX_SOLVE_STEPS;
        self.done
    }

    /// Recycle row storage; general jobs keep a warm start, brush jobs drop it.
    pub(super) fn recycle(self, scratch: &mut FairingScratch) {
        if self.persist_warm_start {
            scratch.warm_start.clear();
            for (row, &(vertex, _)) in self.selection.iter().enumerate() {
                if self.system.free_row[row] == u32::MAX {
                    continue;
                }
                let free_row = self.system.free_row[row] as usize;
                scratch
                    .warm_start
                    .push((vertex, self.x[free_row] - self.system.position[row]));
            }
            scratch
                .warm_start
                .sort_unstable_by_key(|&(vertex, _)| vertex);
            scratch.warm_feature_size_mm = Some(self.feature_size_mm);
        } else {
            scratch.warm_start.clear();
            scratch.warm_feature_size_mm = None;
        }
        scratch.recycled = Some(self.system);
    }

    /// Targets are relative to the surface passed to `new`, never an intermediate iterate.
    pub(super) fn targets(&self, out: &mut Vec<(u32, DVec3)>) {
        out.clear();
        for (row, &(vertex, weight)) in self.selection.iter().enumerate() {
            if !self.system.free[row] {
                continue;
            }
            let here = self.system.position[row];
            let target = here + ((self.x[self.system.free_row[row] as usize] - here) * weight);
            if target.x.is_finite()
                && target.y.is_finite()
                && target.z.is_finite()
                && (target - here).length() > 1e-15
            {
                out.push((vertex, target));
            }
        }
    }
}
