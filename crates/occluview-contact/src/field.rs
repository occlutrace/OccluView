//! Per-vertex probe, settings, diagnostics, and the assembled field they produce.

use std::time::Instant;

use glam::{DAffine3, DVec3};
use occluview_geometry::surface::{
    BuildOutcome, CancelFlag, GeometryControl, QueryOutcome, Soup, SurfaceHit, SurfaceIndex,
    SurfaceQueryScratch,
};
use rayon::prelude::*;

use crate::narrow::{to_f32, to_u32};
use crate::stats::{self, ContactStats};
use crate::winding::Winding;
use crate::{NO_CONTACT_MM, PENETRATION_EPS_MM, SEARCH_RADIUS_MM};

/// Winding number from which a point counts as inside the opposing surface: the value under a
/// straight open rim. A solid gives 1 inside and 0 outside.
const MIN_INSIDE_WINDING: f64 = 0.25;

/// How far from the middle of the opposing surface a point can lie and still reach
/// [`MIN_INSIDE_WINDING`], in radii of the ball around its bounds. A single layer fills at most the
/// solid angle of that ball, `2π(1 - sqrt(1 - (r/d)²))`, which falls below `π` past `2/√3`.
const INSIDE_REACH_RADII: f64 = 1.155;

/// Edge of the cells that share one winding number, in millimeters. The vertices left to probe
/// are farther than [`SEARCH_RADIUS_MM`] from the surface and a cell diagonal is shorter than
/// that, so the surface does not pass between two of them.
const INSIDE_CELL_MM: f64 = 0.3;

/// Tuning for one contact measurement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactSettings {
    /// Largest gap reported, in millimeters; non-positive or non-finite values use
    /// [`SEARCH_RADIUS_MM`]. Penetration is reported at any depth.
    pub search_radius_mm: f64,
    /// Replace each penetration patch with its deepest vertex value.
    pub flatten_patches: bool,
}

impl Default for ContactSettings {
    fn default() -> Self {
        Self {
            search_radius_mm: SEARCH_RADIUS_MM,
            flatten_patches: false,
        }
    }
}

/// Per-run counters and timing for one measurement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactDiagnostics {
    /// Wall-clock time of the whole measurement, in milliseconds.
    pub worker_ms: f64,
    /// Vertex count of the subject surface.
    pub subject_verts: usize,
    /// Vertex count of the antagonist surface.
    pub antagonist_verts: usize,
    /// Subject vertices with a finite reading.
    pub subject_measured: u32,
    /// Antagonist vertices with a finite reading.
    pub antagonist_measured: u32,
    /// Subject vertices deeper than the penetration epsilon.
    pub subject_penetrating: u32,
    /// Antagonist vertices deeper than the penetration epsilon.
    pub antagonist_penetrating: u32,
    /// Touching clusters counted by the stats pass.
    pub contacts: u32,
    /// A spatial index failed to build, so the reading is incomplete.
    pub index_failed: bool,
}

/// Signed contact measurements for both surfaces of one pair.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactField {
    /// Per subject vertex: signed gap in millimeters; [`NO_CONTACT_MM`] when unmeasured.
    pub subject_signed_mm: Vec<f32>,
    /// Per antagonist vertex, encoded like `subject_signed_mm`.
    pub antagonist_signed_mm: Vec<f32>,
    /// Aggregate contact statistics over the subject surface.
    pub stats: ContactStats,
    /// Counters and timing recorded during this run.
    pub diagnostics: ContactDiagnostics,
}

/// Measure `subject` against `antagonist` in world space; cancellation is advisory and a
/// cancelled run may return a partial field.
///
/// Reversing an antagonist triangle's winding reverses the normal used for penetration
/// classification.
pub fn compute_contact_field(
    subject: Soup<'_>,
    antagonist: Soup<'_>,
    settings: ContactSettings,
    cancel: &CancelFlag,
) -> ContactField {
    let started = Instant::now();
    let mut diagnostics = ContactDiagnostics {
        subject_verts: subject.vertex_count(),
        antagonist_verts: antagonist.vertex_count(),
        ..ContactDiagnostics::default()
    };

    let mut subject_signed_mm = vec![NO_CONTACT_MM; subject.vertex_count()];
    let mut antagonist_signed_mm = vec![NO_CONTACT_MM; antagonist.vertex_count()];
    let mut index_failed = false;

    if !cancel.is_cancelled() {
        if let Some(index) = build_index(antagonist, cancel) {
            subject_signed_mm = measure(subject.positions, &index, settings, cancel);
        } else {
            index_failed = true;
        }
        if !cancel.is_cancelled() {
            if let Some(index) = build_index(subject, cancel) {
                antagonist_signed_mm = measure(antagonist.positions, &index, settings, cancel);
            } else {
                index_failed = true;
            }
        }
    }

    if settings.flatten_patches {
        crate::flatten::flatten_penetration_patches(subject.positions, &mut subject_signed_mm);
        crate::flatten::flatten_penetration_patches(
            antagonist.positions,
            &mut antagonist_signed_mm,
        );
    }

    let stats =
        stats::compute_contact_stats(subject.positions, subject.indices, &subject_signed_mm);
    diagnostics.subject_measured = measured_count(&subject_signed_mm);
    diagnostics.antagonist_measured = measured_count(&antagonist_signed_mm);
    diagnostics.subject_penetrating = penetrating_count(&subject_signed_mm);
    diagnostics.antagonist_penetrating = penetrating_count(&antagonist_signed_mm);
    diagnostics.contacts = stats.contacts;
    diagnostics.index_failed = index_failed;
    diagnostics.worker_ms = started.elapsed().as_secs_f64() * 1000.0;

    ContactField {
        subject_signed_mm,
        antagonist_signed_mm,
        stats,
        diagnostics,
    }
}

fn build_index(soup: Soup<'_>, cancel: &CancelFlag) -> Option<SurfaceIndex> {
    let control = GeometryControl::cancellable(cancel.clone());
    match SurfaceIndex::build_controlled(soup, DAffine3::IDENTITY, &control) {
        BuildOutcome::Complete(index) => Some(index),
        BuildOutcome::Partial { .. } | BuildOutcome::Empty => None,
    }
}

/// Read every vertex within the search radius, then the ones buried deeper than that.
fn measure(
    positions: &[f32],
    opposing: &SurfaceIndex,
    settings: ContactSettings,
    cancel: &CancelFlag,
) -> Vec<f32> {
    let mut values = probe(positions, opposing, settings.search_radius_mm, cancel);
    probe_deep(&mut values, positions, opposing, cancel);
    values
}

fn probe(
    positions: &[f32],
    index: &SurfaceIndex,
    search_radius_mm: f64,
    cancel: &CancelFlag,
) -> Vec<f32> {
    let mut values = vec![NO_CONTACT_MM; positions.len() / 3];
    let reach = search_reach(search_radius_mm);
    let gap_gate = gap_gate(search_radius_mm);
    values.par_iter_mut().enumerate().for_each_init(
        || query_scratch(index),
        |scratch, (vertex, slot)| {
            if cancel.is_cancelled() {
                return;
            }
            if let Some(point) = vertex_position(positions, vertex)
                && let Some(hit) = nearest(index, point, reach, scratch.as_mut())
            {
                *slot = classify(point, &hit, gap_gate);
            }
        },
    );
    values
}

/// Give a depth to the vertices of `values` without a reading that are inside `opposing`.
/// No gap is added: a vertex in front of the surface keeps [`NO_CONTACT_MM`].
fn probe_deep(values: &mut [f32], positions: &[f32], opposing: &SurfaceIndex, cancel: &CancelFlag) {
    let (low, high) = opposing.bounds();
    let middle = low.midpoint(high);
    let inside_reach = INSIDE_REACH_RADII * low.distance(high) * 0.5;
    let mut deep: Vec<([i64; 3], usize)> = values
        .par_iter()
        .enumerate()
        .filter(|&(_, &value)| value == NO_CONTACT_MM)
        .filter_map(|(vertex, _)| {
            let point = vertex_position(positions, vertex)?;
            (point.distance(middle) <= inside_reach).then(|| (inside_cell(point), vertex))
        })
        .collect();
    if deep.is_empty() || cancel.is_cancelled() {
        return;
    }
    deep.par_sort_unstable();
    let winding = Winding::build(opposing.triangles().map(|(_, facet, _)| facet).collect());
    let reach = inside_reach + low.distance(high);
    let depths: Vec<(usize, f32)> = deep
        .par_chunk_by(|a, b| a.0 == b.0)
        .filter(|cell| {
            !cancel.is_cancelled()
                && cell
                    .first()
                    .and_then(|&(_, vertex)| vertex_position(positions, vertex))
                    .is_some_and(|point| winding.at(point) >= MIN_INSIDE_WINDING)
        })
        .flat_map_iter(|cell| cell.iter().map(|&(_, vertex)| vertex))
        .map_init(
            || query_scratch(opposing),
            |scratch, vertex| {
                if cancel.is_cancelled() {
                    return None;
                }
                let point = vertex_position(positions, vertex)?;
                let hit = nearest(opposing, point, reach, scratch.as_mut())?;
                let value = classify(point, &hit, 0.0);
                (value < -PENETRATION_EPS_MM).then_some((vertex, value))
            },
        )
        .flatten()
        .collect();
    for (vertex, value) in depths {
        values[vertex] = value;
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "The cast saturates, and a coordinate that large leaves the cell to itself or its row."
)]
fn inside_cell(point: DVec3) -> [i64; 3] {
    (point / INSIDE_CELL_MM)
        .to_array()
        .map(|value| value.floor() as i64)
}

fn query_scratch(index: &SurfaceIndex) -> Option<SurfaceQueryScratch> {
    let control = index
        .query_control()
        .cloned()
        .unwrap_or_else(GeometryControl::unlimited);
    SurfaceQueryScratch::new(&control).ok()
}

/// The finite position of `vertex`.
fn vertex_position(positions: &[f32], vertex: usize) -> Option<DVec3> {
    let &[x, y, z] = positions.as_chunks::<3>().0.get(vertex)?;
    let point = DVec3::new(f64::from(x), f64::from(y), f64::from(z));
    point.is_finite().then_some(point)
}

fn nearest(
    index: &SurfaceIndex,
    point: DVec3,
    reach: f64,
    scratch: Option<&mut SurfaceQueryScratch>,
) -> Option<SurfaceHit> {
    let Some(scratch) = scratch else {
        return index.nearest(point, reach);
    };
    match index.nearest_with_scratch(point, reach, scratch) {
        QueryOutcome::Complete(hit) => hit,
        QueryOutcome::Interrupted { .. } => None,
    }
}

/// Signed gap of `point`: depth along the pseudonormal inside the surface, distance outside.
/// Behind the plane but past an open border there is no surface, so that reads as no contact.
fn classify(point: DVec3, hit: &SurfaceHit, gap_gate_mm: f64) -> f32 {
    let delta = point - hit.point;
    let signed = delta.dot(hit.pseudo_normal);
    let value = if signed < -f64::from(PENETRATION_EPS_MM) {
        if hit.is_beyond_border(point) {
            return NO_CONTACT_MM;
        }
        to_f32(signed)
    } else {
        let gap = delta.length();
        if gap <= gap_gate_mm {
            to_f32(gap)
        } else {
            NO_CONTACT_MM
        }
    };
    if value.is_finite() {
        value
    } else {
        NO_CONTACT_MM
    }
}

fn search_reach(search_radius_mm: f64) -> f64 {
    if search_radius_mm.is_finite() && search_radius_mm > SEARCH_RADIUS_MM {
        search_radius_mm
    } else {
        SEARCH_RADIUS_MM
    }
}

fn gap_gate(search_radius_mm: f64) -> f64 {
    if search_radius_mm.is_finite() && search_radius_mm > 0.0 {
        search_radius_mm
    } else {
        SEARCH_RADIUS_MM
    }
}

fn measured_count(values: &[f32]) -> u32 {
    to_u32(values.iter().filter(|value| value.is_finite()).count())
}

fn penetrating_count(values: &[f32]) -> u32 {
    to_u32(
        values
            .iter()
            .filter(|value| value.is_finite() && **value < -PENETRATION_EPS_MM)
            .count(),
    )
}

#[cfg(test)]
mod tests;
