//! Fairing job state, iteration, target extraction, and solver reuse.

use glam::DVec3;

use super::preconditioner::ModifiedIncompleteCholesky;
use super::system::{
    FairingScratch, FairingSurface, FairingSystem, FreeOperator, Unknown, build_system, dot,
    graph_order_rows, selection_is_valid,
};
use super::{MAX_SOLVE_STEPS, SOLVE_SETTLED_MM, SOLVE_TOLERANCE, TIME_PER_SCALE_SQUARED};

pub(super) struct FairingJob<V: Unknown = DVec3> {
    pub(super) system: FairingSystem,
    pub(super) operator: FreeOperator,
    preconditioner: ModifiedIncompleteCholesky,
    pub(super) selection: Vec<(u32, f64)>,
    pub(super) rhs: Vec<V>,
    pub(super) diagonal: Vec<f64>,
    pub(super) x: Vec<V>,
    pub(super) r: Vec<V>,
    z: Vec<V>,
    p: Vec<V>,
    ap: Vec<V>,
    rz: f64,
    pub(super) target: f64,
    settled: f64,
    steps: usize,
    time: f64,
    feature_size_mm: f64,
}

fn update_solution_row<V: Unknown>(x: &mut V, r: &mut V, p: V, ap: V, alpha: f64) {
    *x += p * alpha;
    *r -= ap * alpha;
}

fn update_direction_row<V: Unknown>(p: &mut V, z: V, beta: f64) {
    *p = z + (*p * beta);
}

impl<V: Unknown> FairingJob<V> {
    /// Returns `None` for an invalid selection, weight, vertex id or feature size,
    /// or no movable row.
    pub(super) fn new<S: FairingSurface + ?Sized>(
        surface: &S,
        selection: &[(u32, f64)],
        feature_size_mm: f64,
        scratch: &mut FairingScratch,
    ) -> Option<Self> {
        if !feature_size_mm.is_finite()
            || feature_size_mm <= 0.0
            || !selection_is_valid(surface, selection)
        {
            return None;
        }
        let time = TIME_PER_SCALE_SQUARED * feature_size_mm * feature_size_mm;
        if !time.is_finite() || time <= 0.0 {
            return None;
        }
        let ordered_selection = graph_order_rows(surface, selection, scratch);
        let system = build_system(surface, &ordered_selection, scratch)?;
        let (b, diagonal) = system.right_hand_side(time);
        let b: Vec<V> = b.into_iter().map(V::of).collect();
        let operator = FreeOperator::new(&system, time);
        let preconditioner = ModifiedIncompleteCholesky::new(&operator, &diagonal);
        let mut x: Vec<V> = system
            .position
            .iter()
            .zip(&system.free)
            .filter_map(|(&p, &free)| free.then_some(V::of(p)))
            .collect();
        if scratch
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
                    x[free_row] += V::of(scratch.warm_start[index].1);
                }
            }
        }
        let mut job = Self {
            system,
            operator,
            preconditioner,
            selection: ordered_selection,
            rhs: b,
            diagonal,
            x,
            r: Vec::new(),
            z: Vec::new(),
            p: Vec::new(),
            ap: Vec::new(),
            rz: 0.0,
            target: 0.0,
            settled: 0.0,
            steps: 0,
            time,
            feature_size_mm,
        };
        job.begin();
        Some(job)
    }

    /// Solve again from the positions `surface` has now, without a warm start. Its
    /// neighbours, weights and areas must be those the job was built from: the row order and
    /// the factorization are kept, which gives the same result as a new job.
    pub(super) fn restart<S: FairingSurface + ?Sized>(&mut self, surface: &S) {
        for (position, &(vertex, _)) in self.system.position.iter_mut().zip(&self.selection) {
            *position = surface.position(vertex);
        }
        self.rhs.clear();
        self.rhs.extend(
            self.system
                .right_hand_side(self.time)
                .0
                .into_iter()
                .map(V::of),
        );
        self.x.clear();
        self.x.extend(
            self.system
                .position
                .iter()
                .zip(&self.system.free)
                .filter_map(|(&p, &free)| free.then_some(V::of(p))),
        );
        self.begin();
    }

    /// The residual and search direction of the first iteration, from `x` and `rhs`.
    fn begin(&mut self) {
        self.operator
            .multiply(&self.diagonal, &self.x, &mut self.ap);
        self.r.clear();
        self.r
            .extend(self.rhs.iter().zip(&self.ap).map(|(&b, &a)| b - a));
        self.settled = self
            .r
            .iter()
            .zip(&self.diagonal)
            .fold(0.0f64, |m, (r, d)| m.max(r.norm() / d.max(1e-30)));
        self.preconditioner.apply(&self.r, &mut self.z);
        self.rz = dot(&self.r, &self.z);
        self.target = dot(&self.r, &self.r) * SOLVE_TOLERANCE * SOLVE_TOLERANCE;
        self.p.clone_from(&self.z);
        self.steps = 0;
    }

    /// Advance the solve by at most `steps` iterations; stops at convergence,
    /// breakdown or `MAX_SOLVE_STEPS`.
    pub(super) fn advance(&mut self, steps: usize) {
        for _ in 0..steps {
            if self.steps >= MAX_SOLVE_STEPS
                || self.rz <= 0.0
                || dot(&self.r, &self.r) <= self.target
                || self.settled <= SOLVE_SETTLED_MM
            {
                break;
            }
            self.operator
                .multiply(&self.diagonal, &self.p, &mut self.ap);
            let denominator = dot(&self.p, &self.ap);
            if !denominator.is_finite() || denominator <= 1e-30 {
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
                    .max(self.r[i].norm() / self.diagonal[i].max(1e-30));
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
    }

    pub(super) fn recycle(self, scratch: &mut FairingScratch) {
        scratch.warm_start.clear();
        for (row, &(vertex, _)) in self.selection.iter().enumerate() {
            if self.system.free_row[row] == u32::MAX {
                continue;
            }
            let free_row = self.system.free_row[row] as usize;
            scratch.warm_start.push((
                vertex,
                self.x[free_row].position() - self.system.position[row],
            ));
        }
        scratch
            .warm_start
            .sort_unstable_by_key(|&(vertex, _)| vertex);
        scratch.warm_feature_size_mm = Some(self.feature_size_mm);
        scratch.recycled = Some(self.system);
    }

    /// Targets are relative to the surface passed to `new`; zero-weight rows,
    /// non-finite results and moves not longer than `1e-15` mm are omitted.
    pub(super) fn targets(&self, out: &mut Vec<(u32, DVec3)>) {
        out.clear();
        for (row, &(vertex, weight)) in self.selection.iter().enumerate() {
            if !self.system.free[row] {
                continue;
            }
            let here = self.system.position[row];
            let solved = self.x[self.system.free_row[row] as usize].position();
            let target = here + ((solved - here) * weight);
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
