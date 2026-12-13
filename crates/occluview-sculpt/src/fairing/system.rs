use glam::DVec3;

use super::job::FairingJob;
use super::{MAX_SOLVE_STEPS, MIN_VERTEX_AREA_MM2, SMOOTH_SCALE_FRACTION};

/// The millimetre scale the dab levels at: `SMOOTH_SCALE_FRACTION` of the
/// brush radius. `strength` is ignored here; the caller scales the
/// correction by it.
pub fn smoothing_scale_mm(radius_mm: f64, _strength: f64) -> f64 {
    radius_mm * SMOOTH_SCALE_FRACTION
}

/// The surface under a selection, in the caller's own vertex index space:
/// positions in mm, per-vertex area in mm² and one-ring adjacency.
pub trait FairingSurface {
    /// Highest addressable vertex id plus one; the row map is sized from it.
    fn vertex_count(&self) -> usize;
    /// Position of a vertex in the caller's own index space.
    fn position(&self, vertex: u32) -> DVec3;
    /// The vertex's own share of surface area, mm² - the mass matrix diagonal.
    fn vertex_area(&self, vertex: u32) -> f64;
    /// One-ring neighbours of a vertex in the caller's index space.
    fn neighbors(&self, vertex: u32) -> &[u32];
}

/// Reusable row map and solver state, owned by the caller's session. General
/// jobs keep a warm start for the same feature size; brush jobs reuse row
/// storage only.
#[derive(Default)]
pub struct FairingScratch {
    slot_of: Vec<u32>,
    touched: Vec<u32>,
    pub(super) warm_feature_size_mm: Option<f64>,
    pub(super) warm_start: Vec<(u32, DVec3)>,
    pub(super) recycled: Option<FairingSystem>,
}

/// Sparse symmetric system for one selection: a row per selected vertex, one
/// uniform weight per edge; held rows are marked and folded into the right-hand
/// side.
#[derive(Default)]
pub(super) struct FairingSystem {
    row_start: Vec<u32>,
    /// Column index into the selection's rows (a fixed neighbour is one whose
    /// `free_row` is `u32::MAX`).
    column: Vec<u32>,
    weight: Vec<f64>,
    /// Positions of every slot, fixed ones included.
    pub(super) position: Vec<DVec3>,
    /// `false` marks the held rim.
    pub(super) free: Vec<bool>,
    mass: Vec<f64>,
    /// Row index among the free rows, or `u32::MAX`.
    pub(super) free_row: Vec<u32>,
}

#[derive(Clone, Copy)]
pub(super) enum FairingSolvePolicy {
    /// Reorder and warm-start long-running shared fairing jobs.
    General,
    /// Preserve brush selection order and start each bounded solve at the
    /// current surface, matching the sculpt brush's finite-iteration contract.
    Brush,
}

/// Free-row operator: held rows dropped, columns remapped and weights scaled
/// by the diffusion time, built once per solve.
pub(super) struct FreeOperator {
    pub(super) row_start: Vec<usize>,
    pub(super) column: Vec<usize>,
    pub(super) weight: Vec<f64>,
}

impl FreeOperator {
    pub(super) fn new(system: &FairingSystem, time: f64) -> Self {
        let mut operator = Self {
            row_start: vec![0],
            column: Vec::with_capacity(system.column.len()),
            weight: Vec::with_capacity(system.weight.len()),
        };
        for row in 0..system.free.len() {
            if !system.free[row] {
                continue;
            }
            for entry in system.row_start[row] as usize..system.row_start[row + 1] as usize {
                let column = system.free_row[system.column[entry] as usize];
                if column != u32::MAX {
                    operator.column.push(column as usize);
                    operator.weight.push(time * system.weight[entry]);
                }
            }
            operator.row_start.push(operator.column.len());
        }
        operator
    }

    pub(super) fn multiply(&self, diagonal: &[f64], x: &[DVec3], out: &mut Vec<DVec3>) {
        out.resize(diagonal.len(), DVec3::ZERO);
        #[cfg(feature = "parallel")]
        if diagonal.len() >= crate::sculpt_session::PAR_FLOOR {
            use rayon::prelude::*;
            out.par_iter_mut().enumerate().for_each(|(row, value)| {
                *value = self.multiply_row(diagonal, x, row);
            });
            return;
        }
        for (row, value) in out.iter_mut().enumerate() {
            *value = self.multiply_row(diagonal, x, row);
        }
    }

    fn multiply_row(&self, diagonal: &[f64], x: &[DVec3], row: usize) -> DVec3 {
        let mut sum = DVec3::ZERO;
        for entry in self.row_start[row]..self.row_start[row + 1] {
            sum += x[self.column[entry]] * self.weight[entry];
        }
        (x[row] * diagonal[row]) - sum
    }
}

pub(super) fn update_solution_row(x: &mut DVec3, r: &mut DVec3, p: DVec3, ap: DVec3, alpha: f64) {
    *x += p * alpha;
    *r -= ap * alpha;
}

pub(super) fn update_direction_row(p: &mut DVec3, z: DVec3, beta: f64) {
    *p = z + (*p * beta);
}

impl FairingSystem {
    /// Right-hand side `b = M p` with the fixed rim folded in, and the
    /// free-row diagonal of `M - t L`.
    pub(super) fn right_hand_side(&self, time: f64) -> (Vec<DVec3>, Vec<f64>) {
        let mut b = Vec::new();
        let mut diagonal = Vec::new();
        for row in 0..self.free.len() {
            if !self.free[row] {
                continue;
            }
            let start = self.row_start[row] as usize;
            let end = self.row_start[row + 1] as usize;
            let mut value = self.position[row] * self.mass[row];
            let mut own = self.mass[row];
            for entry in start..end {
                let w = self.weight[entry];
                own += time * w;
                let column = self.column[entry] as usize;
                if self.free_row[column] == u32::MAX {
                    value += self.position[column] * (time * w);
                }
            }
            b.push(value);
            diagonal.push(own);
        }
        (b, diagonal)
    }
}

pub(super) fn dot(a: &[DVec3], b: &[DVec3]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x.dot(*y)).sum()
}

/// Fair one selection and report where each vertex should land.
///
/// `selection` pairs a vertex id with its 0..1 share of the correction: zero
/// holds the vertex as the system's boundary, one takes it all the way to the
/// solved surface. `feature_size_mm` is the SIZE of the detail removed, not a
/// gain and not a pass count.
///
/// `out` receives `(vertex, target)` for every vertex that moves; refusing
/// unsafe targets is the caller's job.
pub fn fair_selection<S: FairingSurface + ?Sized>(
    surface: &S,
    selection: &[(u32, f64)],
    feature_size_mm: f64,
    scratch: &mut FairingScratch,
    out: &mut Vec<(u32, DVec3)>,
) {
    out.clear();
    let Some(mut job) = FairingJob::new(surface, selection, feature_size_mm, scratch) else {
        return;
    };
    job.advance(MAX_SOLVE_STEPS);
    job.targets(out);
    job.recycle(scratch);
}

/// Relative residual `||r|| / ||r0||` at which the solve stops, and the
/// iteration cap (clamped to `MAX_SOLVE_STEPS`).
#[derive(Clone, Copy)]
pub(crate) struct FairingSolveBounds {
    /// Stop when `||r|| <= tolerance * ||r0||`.
    pub(crate) tolerance: f64,
    /// Maximum CG iterations for this call.
    pub(crate) steps: usize,
}

/// Fair one selection with `bounds`, keeping input order and starting cold.
pub(crate) fn fair_selection_bounded<S: FairingSurface + ?Sized>(
    surface: &S,
    selection: &[(u32, f64)],
    feature_size_mm: f64,
    scratch: &mut FairingScratch,
    bounds: FairingSolveBounds,
) -> Vec<(u32, DVec3)> {
    let mut out = Vec::new();
    let Some(mut job) = FairingJob::new_with_policy(
        surface,
        selection,
        feature_size_mm,
        scratch,
        FairingSolvePolicy::Brush,
    ) else {
        return out;
    };
    job.target = dot(&job.r, &job.r) * bounds.tolerance * bounds.tolerance;
    job.advance(bounds.steps.min(MAX_SOLVE_STEPS));
    job.targets(&mut out);
    job.recycle(scratch);
    out
}

pub(super) fn selection_is_valid<S: FairingSurface + ?Sized>(surface: &S, selection: &[(u32, f64)]) -> bool {
    !selection.is_empty()
        && selection.iter().all(|&(vertex, weight)| {
            (vertex as usize) < surface.vertex_count()
                && weight.is_finite()
                && (0.0..=1.0).contains(&weight)
                && surface
                    .neighbors(vertex)
                    .iter()
                    .all(|&neighbor| (neighbor as usize) < surface.vertex_count())
        })
}

/// Reverse breadth-first order per component, ties by (degree, vertex id), so
/// sparse factors and solver vectors stay local. Deterministic; the order
/// fixes the float summation order of the solve.
pub(super) fn graph_order_rows<S: FairingSurface + ?Sized>(
    surface: &S,
    selection: &[(u32, f64)],
    scratch: &mut FairingScratch,
) -> Vec<(u32, f64)> {
    for &vertex in &scratch.touched {
        if let Some(slot) = scratch.slot_of.get_mut(vertex as usize) {
            *slot = u32::MAX;
        }
    }
    scratch.slot_of.resize(surface.vertex_count(), u32::MAX);
    scratch.touched.clear();
    for (row, &(vertex, _)) in selection.iter().enumerate() {
        scratch.slot_of[vertex as usize] = row as u32;
        scratch.touched.push(vertex);
    }

    let mut degree = vec![0usize; selection.len()];
    for (row, &(vertex, weight)) in selection.iter().enumerate() {
        if weight <= 0.0 {
            continue;
        }
        degree[row] = surface
            .neighbors(vertex)
            .iter()
            .filter(|&&neighbor| {
                let slot = scratch.slot_of[neighbor as usize];
                slot != u32::MAX && selection[slot as usize].1 > 0.0
            })
            .count();
    }

    let mut visited = vec![false; selection.len()];
    let mut queue = Vec::with_capacity(selection.len());
    let mut adjacent = Vec::with_capacity(8);
    let mut rows = Vec::with_capacity(selection.len());
    loop {
        let start = (0..selection.len())
            .filter(|&row| selection[row].1 > 0.0 && !visited[row])
            .min_by_key(|&row| (degree[row], selection[row].0));
        let Some(start) = start else {
            break;
        };
        let component_start = rows.len();
        visited[start] = true;
        queue.push(start);
        let mut cursor = 0;
        while cursor < queue.len() {
            let row = queue[cursor];
            cursor += 1;
            rows.push(row);
            adjacent.clear();
            for &neighbor in surface.neighbors(selection[row].0) {
                let slot = scratch.slot_of[neighbor as usize];
                if slot != u32::MAX {
                    let neighbor_row = slot as usize;
                    if selection[neighbor_row].1 > 0.0 && !visited[neighbor_row] {
                        adjacent.push(neighbor_row);
                    }
                }
            }
            adjacent.sort_unstable_by_key(|&row| (degree[row], selection[row].0));
            for &neighbor_row in &adjacent {
                if !visited[neighbor_row] {
                    visited[neighbor_row] = true;
                    queue.push(neighbor_row);
                }
            }
        }
        rows[component_start..].reverse();
        queue.clear();
    }

    let mut ordered = Vec::with_capacity(selection.len());
    ordered.extend(rows.into_iter().map(|row| selection[row]));
    ordered.extend(
        selection
            .iter()
            .copied()
            .filter(|&(_, weight)| weight <= 0.0),
    );
    ordered
}

/// Assemble the selection's uniform-adjacency system (area mass, weight 1 per
/// edge). `None` when no vertex is free to move.
pub(super) fn build_system<S: FairingSurface + ?Sized>(
    surface: &S,
    selection: &[(u32, f64)],
    scratch: &mut FairingScratch,
) -> Option<FairingSystem> {
    let count = selection.len();
    let vertex_count = surface.vertex_count();
    // Remeshing changes the vertex count between dabs. Preserve the untouched
    // slots instead of clearing the whole mesh whenever one vertex is added.
    for &vertex in &scratch.touched {
        if let Some(slot) = scratch.slot_of.get_mut(vertex as usize) {
            *slot = u32::MAX;
        }
    }
    scratch.slot_of.resize(vertex_count, u32::MAX);
    scratch.touched.clear();
    for (row, &(vertex, _)) in selection.iter().enumerate() {
        scratch.slot_of[vertex as usize] = row as u32;
        scratch.touched.push(vertex);
    }
    let FairingSystem {
        mut row_start,
        mut column,
        mut weight,
        mut position,
        mut mass,
        mut free_row,
        mut free,
    } = scratch.recycled.take().unwrap_or_default();
    free_row.clear();
    free_row.resize(count, u32::MAX);
    free.clear();
    let mut free_count = 0u32;
    for &(_, weight) in selection {
        let movable = weight > 0.0;
        free.push(movable);
        free_count += u32::from(movable);
    }
    if free_count == 0 {
        return None;
    }
    let mut next_free = 0u32;
    for (row, movable) in free.iter().enumerate() {
        if *movable {
            free_row[row] = next_free;
            next_free += 1;
        }
    }

    row_start.clear();
    column.clear();
    weight.clear();
    position.clear();
    mass.clear();
    row_start.push(0u32);
    for &(vertex, _) in selection {
        let here = surface.position(vertex);
        position.push(here);
        mass.push(surface.vertex_area(vertex).max(MIN_VERTEX_AREA_MM2));
        for &neighbor in surface.neighbors(vertex) {
            let slot = scratch.slot_of[neighbor as usize];
            if slot == u32::MAX {
                continue;
            }
            column.push(slot);
            // Equal positive weights keep adjacency coefficients symmetric and
            // independent of live coordinates; area mass carries the physical scale.
            weight.push(1.0);
        }
        row_start.push(column.len() as u32);
    }
    Some(FairingSystem {
        row_start,
        column,
        weight,
        position,
        free,
        mass,
        free_row,
    })
}

#[cfg(all(test, feature = "parallel"))]
mod tests {
    use super::*;

    struct GridSurface {
        positions: Vec<DVec3>,
        neighbors: Vec<Vec<u32>>,
    }

    impl FairingSurface for GridSurface {
        fn vertex_count(&self) -> usize {
            self.positions.len()
        }

        fn position(&self, vertex: u32) -> DVec3 {
            self.positions[vertex as usize]
        }

        fn vertex_area(&self, _vertex: u32) -> f64 {
            1.0
        }

        fn neighbors(&self, vertex: u32) -> &[u32] {
            &self.neighbors[vertex as usize]
        }
    }

    fn grid_surface(side: usize) -> GridSurface {
        let side_u32 = u32::try_from(side).expect("grid side fits the vertex index");
        let mut positions = Vec::with_capacity(side * side);
        let mut neighbors = Vec::with_capacity(side * side);
        for y in 0..side_u32 {
            for x in 0..side_u32 {
                let id = y * side_u32 + x;
                positions.push(DVec3::new(
                    f64::from(x),
                    f64::from(y),
                    f64::from((x * 17 + y * 31) % 23) / 23.0,
                ));
                let mut row = Vec::with_capacity(4);
                if y > 0 {
                    row.push(id - side_u32);
                }
                if x > 0 {
                    row.push(id - 1);
                }
                if x + 1 < side_u32 {
                    row.push(id + 1);
                }
                if y + 1 < side_u32 {
                    row.push(id + side_u32);
                }
                neighbors.push(row);
            }
        }
        GridSurface {
            positions,
            neighbors,
        }
    }

    #[test]
    fn fairing_refuses_unaddressable_neighbors_before_building_rows() {
        let surface = GridSurface {
            positions: vec![DVec3::ZERO],
            neighbors: vec![vec![u32::MAX]],
        };
        let mut scratch = FairingScratch::default();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            FairingJob::new(&surface, &[(0, 1.0)], 1.0, &mut scratch)
        }));
        assert!(result.is_ok(), "invalid adjacency must not panic");
        assert!(result.ok().flatten().is_none());
        assert!(
            scratch.touched.is_empty(),
            "refusal must not populate scratch rows"
        );
    }

    #[test]
    fn sparse_fairing_is_bit_identical_across_worker_counts_and_selection_order() {
        let surface = grid_surface(93);
        let vertex_count =
            u32::try_from(surface.vertex_count()).expect("grid fits the vertex index");
        let selection: Vec<(u32, f64)> = (0..vertex_count).map(|vertex| (vertex, 1.0)).collect();
        let reversed: Vec<(u32, f64)> = selection.iter().copied().rev().collect();
        let one_worker = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("one-worker pool builds");
        let four_workers = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .expect("four-worker pool builds");
        let mut one_scratch = FairingScratch::default();
        let mut four_scratch = FairingScratch::default();
        let mut first = Vec::new();
        let mut second = Vec::new();
        for _ in 0..2 {
            one_worker.install(|| {
                fair_selection(&surface, &reversed, 1.0, &mut one_scratch, &mut first);
            });
            four_workers.install(|| {
                fair_selection(&surface, &selection, 1.0, &mut four_scratch, &mut second);
            });
            assert!(!first.is_empty());
            assert_eq!(first, second);
        }
    }
}
