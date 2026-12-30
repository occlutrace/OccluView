//! Scalar fairing over one axis of an area-weighted surface patch.

use glam::DVec3;

use super::MAX_SOLVE_STEPS;
use super::MIN_VERTEX_AREA_MM2;
use super::intrinsic::IntrinsicOperator;
use super::job::FairingJob;
use super::system::{FairingScratch, FairingSurface, fair_selection};

/// Reused between local brush solves.
#[derive(Default)]
pub struct HeightFairingScratch {
    solver: FairingScratch,
    heights: Vec<f64>,
    filtered_heights: Vec<f64>,
    combined: Vec<f64>,
    shares: Vec<f64>,
    selection: Vec<(u32, f64)>,
    targets: Vec<(u32, DVec3)>,
    delta: Vec<(u32, f64)>,
}

struct HeightSurface<'a> {
    operator: &'a IntrinsicOperator,
    heights: &'a [f64],
    shares: &'a [f64],
}

impl FairingSurface for HeightSurface<'_> {
    fn vertex_count(&self) -> usize {
        self.heights.len()
    }

    fn position(&self, vertex: u32) -> DVec3 {
        DVec3::new(self.heights[vertex as usize], 0.0, 0.0)
    }

    fn vertex_area(&self, vertex: u32) -> f64 {
        let share = self.shares[vertex as usize];
        self.operator.vertex_area(vertex).max(MIN_VERTEX_AREA_MM2)
            / (if share > 0.0 { share } else { 1.0 })
    }

    fn neighbors(&self, vertex: u32) -> &[u32] {
        self.operator.neighbors(vertex)
    }

    fn neighbor_weight(&self, vertex: u32, slot: usize) -> f64 {
        self.operator.weight(vertex, slot)
    }
}

/// Return signed height displacements along a unit patch axis. Every face
/// incident to a movable vertex must be supplied, including the held outer
/// ring. Unselected vertices are fixed boundary conditions.
///
/// Compose implicit passes on one intrinsic stencil. For H = (I + time L)^-1,
/// the filter is 10H^3 - 15H^4 + 6H^5. Its gain stays in [0, 1]. The first two
/// derivatives vanish at either end, preserving broad shape and damping fine ridges.
/// Filter the relief around the patch's fitted quadratic surface so that a
/// smooth cusp or convex wall can retain its curvature even during repeated dabs.
#[allow(
    clippy::too_many_arguments,
    reason = "the height-field contract takes the patch, axis, time and reusable scratch"
)]
pub fn smooth_height_field<'a>(
    positions: &[DVec3],
    faces: &[[u32; 3]],
    selection: &[(u32, f64)],
    axis: DVec3,
    time: f64,
    scratch: &'a mut HeightFairingScratch,
) -> &'a [(u32, f64)] {
    scratch.delta.clear();
    if !height_input_is_valid(positions, faces, selection, axis, time) {
        return &scratch.delta;
    }
    let axis = axis / axis.length();
    load_patch(scratch, positions, selection, axis);
    let folded = patch_is_folded(positions, faces, axis);
    if folded {
        for share in &mut scratch.shares {
            if *share > 0.0 {
                *share = 1.0;
            }
        }
    }
    let operator = IntrinsicOperator::new(positions.len(), |v| positions[v as usize], faces);
    if !folded {
        subtract_local_shape(
            positions,
            axis,
            &operator,
            &scratch.shares,
            &mut scratch.heights,
        );
    }
    compose_passes(&operator, selection, time, scratch);
    membrane_step_if_unresolved(&operator, selection, time, scratch);
    collect_height_deltas(scratch, selection);
    &scratch.delta
}

/// Heights of the patch along `axis`, and the share of each vertex in the filter.
fn load_patch(
    scratch: &mut HeightFairingScratch,
    positions: &[DVec3],
    selection: &[(u32, f64)],
    axis: DVec3,
) {
    let origin = positions[0];
    scratch.heights.clear();
    scratch
        .heights
        .extend(positions.iter().map(|point| (*point - origin).dot(axis)));
    scratch.shares.clear();
    scratch.shares.resize(positions.len(), 0.0);
    for &(vertex, share) in selection {
        scratch.shares[vertex as usize] = share.clamp(0.0, 1.0);
    }
    scratch.selection.clear();
    scratch.selection.extend(
        scratch
            .shares
            .iter()
            .enumerate()
            .map(|(vertex, &share)| (vertex as u32, if share > 0.0 { 1.0 } else { 0.0 })),
    );
}

/// Run the implicit passes over the heights and leave their weighted sum in `combined`.
fn compose_passes(
    operator: &IntrinsicOperator,
    selection: &[(u32, f64)],
    time: f64,
    scratch: &mut HeightFairingScratch,
) {
    scratch.filtered_heights.clone_from(&scratch.heights);
    scratch.combined.resize(scratch.heights.len(), 0.0);
    scratch.combined.fill(0.0);
    // Only the heights differ between the five solves, so one job serves them all.
    let mut job: Option<FairingJob<f64>> = None;
    for coefficient in [0.0, 0.0, 10.0, -15.0, 6.0] {
        {
            let surface = HeightSurface {
                operator,
                heights: &scratch.filtered_heights,
                shares: &scratch.shares,
            };
            if let Some(job) = &mut job {
                job.restart(&surface);
            } else {
                scratch.solver.clear_warm_start();
                job = FairingJob::new(
                    &surface,
                    &scratch.selection,
                    time.sqrt(),
                    &mut scratch.solver,
                );
            }
            scratch.targets.clear();
            if let Some(job) = &mut job {
                job.advance(MAX_SOLVE_STEPS);
                job.targets(&mut scratch.targets);
            }
        }
        for &(vertex, target) in &scratch.targets {
            scratch.filtered_heights[vertex as usize] = target.x;
        }
        if coefficient == 0.0 {
            continue;
        }
        for &(vertex, _) in selection {
            let slot = vertex as usize;
            scratch.combined[slot] +=
                coefficient * (scratch.filtered_heights[slot] - scratch.heights[slot]);
        }
    }
    if let Some(job) = job {
        job.recycle(&mut scratch.solver);
    }
}

/// A gain below the resolution of the filter still takes one membrane step, so
/// a dab on a single vertex moves it.
fn membrane_step_if_unresolved(
    operator: &IntrinsicOperator,
    selection: &[(u32, f64)],
    time: f64,
    scratch: &mut HeightFairingScratch,
) {
    let largest = selection
        .iter()
        .map(|&(vertex, _)| scratch.combined[vertex as usize].abs())
        .fold(0.0_f64, f64::max);
    if !(largest > 0.0 && largest <= 1e-7) {
        return;
    }
    scratch.filtered_heights.clone_from(&scratch.heights);
    let surface = HeightSurface {
        operator,
        heights: &scratch.filtered_heights,
        shares: &scratch.shares,
    };
    scratch.solver.clear_warm_start();
    fair_selection(
        &surface,
        &scratch.selection,
        time.sqrt(),
        &mut scratch.solver,
        &mut scratch.targets,
    );
    scratch.combined.fill(0.0);
    for &(vertex, target) in &scratch.targets {
        let slot = vertex as usize;
        scratch.combined[slot] = target.x - scratch.heights[slot];
    }
}

/// A patch with a wall edge cannot be represented by one scalar height field.
fn patch_is_folded(positions: &[DVec3], faces: &[[u32; 3]], axis: DVec3) -> bool {
    faces.iter().any(|face| {
        (0..3).any(|corner| {
            let a = positions[face[corner] as usize];
            let b = positions[face[(corner + 1) % 3] as usize];
            let offset = b - a;
            let axial = offset.dot(axis);
            let lateral = (offset - axis * axial).length();
            lateral * 4.0 < axial.abs()
        })
    })
}

/// Fit height in a normalized tangent frame, using surface area and exposure
/// as weights. The held rim supplies the same residual boundary to every pass.
fn subtract_local_shape(
    positions: &[DVec3],
    axis: DVec3,
    operator: &IntrinsicOperator,
    shares: &[f64],
    heights: &mut [f64],
) {
    let origin = positions[0];
    let extent_squared = positions
        .iter()
        .map(|point| {
            let offset = *point - origin;
            offset.dot(offset)
        })
        .fold(0.0_f64, f64::max);
    if extent_squared <= 1e-12 {
        return;
    }
    let (u, v) = plane_basis(axis);
    let scale = extent_squared.sqrt().recip();
    let basis = |point: DVec3| {
        let offset = (point - origin) * scale;
        let x = offset.dot(u);
        let y = offset.dot(v);
        [1.0, x, y, x * x, x * y, y * y]
    };
    let mut gram = [[0.0; 6]; 6];
    let mut rhs = [0.0; 6];
    for (vertex, &point) in positions.iter().enumerate() {
        let weight = operator.vertex_area(vertex as u32) * shares[vertex];
        let row = basis(point);
        for i in 0..6 {
            rhs[i] += weight * row[i] * heights[vertex];
            for j in 0..=i {
                gram[i][j] += weight * row[i] * row[j];
            }
        }
    }
    let Some(lower) = cholesky_lower(&gram, 6, gram[0][0] * 1e-10) else {
        return;
    };
    let fit = cholesky_solve(&lower, 6, &rhs);
    for (&point, height) in positions.iter().zip(heights) {
        *height -= basis(point)
            .iter()
            .zip(fit)
            .map(|(term, coefficient)| term * coefficient)
            .sum::<f64>();
    }
}

fn plane_basis(axis: DVec3) -> (DVec3, DVec3) {
    let helper = if axis.x.abs() < 0.9 {
        DVec3::X
    } else {
        DVec3::Y
    };
    let u = axis.cross(helper).normalize();
    let v = axis.cross(u).normalize();
    (u, v)
}

#[allow(
    clippy::needless_range_loop,
    reason = "fixed-size triangular loops keep the product operation order"
)]
fn cholesky_lower<const N: usize>(
    matrix: &[[f64; N]; N],
    size: usize,
    min_pivot: f64,
) -> Option<[[f64; N]; N]> {
    let size = size.min(N);
    let mut lower = [[0.0f64; N]; N];
    for row in 0..size {
        for col in 0..=row {
            let mut sum = matrix[row][col];
            for back in 0..col {
                sum -= lower[row][back] * lower[col][back];
            }
            if row == col {
                if !sum.is_finite() || sum <= min_pivot {
                    return None;
                }
                lower[row][col] = sum.sqrt();
            } else {
                lower[row][col] = sum / lower[col][col];
            }
        }
    }
    Some(lower)
}

#[allow(
    clippy::needless_range_loop,
    reason = "fixed-size triangular loops keep the product operation order"
)]
fn forward_substitute<const N: usize>(
    lower: &[[f64; N]; N],
    size: usize,
    rhs: &[f64; N],
) -> [f64; N] {
    let size = size.min(N);
    let mut out = [0.0f64; N];
    for row in 0..size {
        let mut sum = rhs[row];
        for inner in 0..row {
            sum -= lower[row][inner] * out[inner];
        }
        out[row] = sum / lower[row][row];
    }
    out
}

#[allow(
    clippy::needless_range_loop,
    reason = "fixed-size triangular loops keep the product operation order"
)]
fn back_substitute_transposed<const N: usize>(
    lower: &[[f64; N]; N],
    size: usize,
    rhs: &[f64; N],
) -> [f64; N] {
    let size = size.min(N);
    let mut out = *rhs;
    for row in (0..size).rev() {
        let mut sum = out[row];
        for inner in (row + 1)..size {
            sum -= lower[inner][row] * out[inner];
        }
        out[row] = sum / lower[row][row];
    }
    out
}

fn cholesky_solve<const N: usize>(lower: &[[f64; N]; N], size: usize, rhs: &[f64; N]) -> [f64; N] {
    back_substitute_transposed(lower, size, &forward_substitute(lower, size, rhs))
}

fn collect_height_deltas(scratch: &mut HeightFairingScratch, selection: &[(u32, f64)]) {
    for &(vertex, _) in selection {
        let delta = scratch.combined[vertex as usize];
        if delta.is_finite() && delta.abs() > 1e-15 {
            scratch.delta.push((vertex, delta));
        }
    }
}

fn height_input_is_valid(
    positions: &[DVec3],
    faces: &[[u32; 3]],
    selection: &[(u32, f64)],
    axis: DVec3,
    time: f64,
) -> bool {
    !positions.is_empty()
        && !faces.is_empty()
        && !selection.is_empty()
        && time.is_finite()
        && time > 0.0
        && axis.is_finite()
        && axis.length() > 1e-12
        && positions.iter().all(|position| position.is_finite())
        && faces.iter().all(|face| {
            face.iter().all(|&v| (v as usize) < positions.len())
                && face[0] != face[1]
                && face[1] != face[2]
                && face[2] != face[0]
        })
        && selection
            .iter()
            .all(|&(v, share)| (v as usize) < positions.len() && share.is_finite())
}
