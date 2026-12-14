//! Per-vertex probe, settings, diagnostics, and the assembled field. The sign
//! convention and units are defined on [`compute_contact_field`].

use std::time::Instant;

use glam::DVec3;
use occluview_geometry::surface::{
    CancelFlag, GeometryControl, QueryOutcome, Soup, SurfaceIndex, SurfaceQueryScratch,
};
use rayon::prelude::*;

use crate::narrow::{to_f32, to_u32};
use crate::stats::{self, ContactStats};
use crate::{NO_CONTACT_MM, PENETRATION_EPS_MM, SEARCH_RADIUS_MM};

/// Tuning for one contact measurement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactSettings {
    /// Largest gap reported, in millimeters; farther gaps read as
    /// [`NO_CONTACT_MM`]. A smaller positive value narrows only this gap gate;
    /// penetration is searched to at least [`SEARCH_RADIUS_MM`]. Non-positive
    /// or non-finite values use [`SEARCH_RADIUS_MM`], and a value above it also
    /// widens the penetration search.
    pub search_radius_mm: f64,
    /// Replace each penetration patch with the signed value of its deepest
    /// vertex when true.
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
    /// Subject vertices with a finite value: a gap at or inside the gap gate,
    /// or a penetration within the search reach.
    pub subject_measured: u32,
    /// Antagonist vertices with a finite value: a gap at or inside the gap gate,
    /// or a penetration within the search reach.
    pub antagonist_measured: u32,
    /// Subject vertices penetrating past `PENETRATION_EPS_MM`.
    pub subject_penetrating: u32,
    /// Antagonist vertices penetrating past `PENETRATION_EPS_MM`.
    pub antagonist_penetrating: u32,
    /// Contact clusters counted by the statistics pass.
    pub contacts: u32,
    /// A spatial index could not be built for one side, so the field probed
    /// through it is all [`NO_CONTACT_MM`] and the reading is incomplete.
    pub index_failed: bool,
}

/// Signed contact measurements for both surfaces of one pair.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactField {
    /// Per subject vertex: gap in millimeters, negative for penetration,
    /// [`NO_CONTACT_MM`] when unmeasured.
    pub subject_signed_mm: Vec<f32>,
    /// Per antagonist vertex, encoded like `subject_signed_mm`.
    pub antagonist_signed_mm: Vec<f32>,
    /// Aggregate contact statistics for the subject surface.
    pub stats: ContactStats,
    /// Per-run counters and timing.
    pub diagnostics: ContactDiagnostics,
}

/// Measure `subject` against `antagonist`, both already posed into world space.
/// Normals come from triangle winding, not imported vertex normals. Reversing
/// the winding of the opposing surface reverses the normal that signs
/// penetration, so the same overlap then reports its Euclidean gap, not a
/// negated depth.
///
/// `Soup::mask` drops any triangle with an excluded vertex from the index
/// built from that soup. It does not remove that soup's vertices from probing,
/// or the subject's triangles from the statistics pass.
///
/// Cancellation is advisory. A run cancelled before it starts measures
/// nothing; a run cancelled during probing returns whatever was measured,
/// sometimes a complete field, and statistics cover only finite values.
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
        if let Some(index) = SurfaceIndex::build(antagonist) {
            subject_signed_mm = probe(subject.positions, &index, settings.search_radius_mm, cancel);
        } else {
            index_failed = true;
        }
        if !cancel.is_cancelled() {
            // The first index is dropped by now, so only one grid is held at a time.
            if let Some(index) = SurfaceIndex::build(subject) {
                antagonist_signed_mm = probe(
                    antagonist.positions,
                    &index,
                    settings.search_radius_mm,
                    cancel,
                );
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

/// Vertex-index interval at which a probe item consults the cancellation flag.
const CANCEL_CHECK_STRIDE: usize = 4096;

/// Measure every vertex of `positions` against `index`; slots are independent.
/// Only vertex indices divisible by [`CANCEL_CHECK_STRIDE`] consult the flag,
/// so most probes still run after cancellation; a probe that returns leaves its
/// slot at [`NO_CONTACT_MM`].
fn probe(
    positions: &[f32],
    index: &SurfaceIndex,
    search_radius_mm: f64,
    cancel: &CancelFlag,
) -> Vec<f32> {
    let vertex_count = positions.len() / 3;
    let mut values = vec![NO_CONTACT_MM; vertex_count];
    let reach = search_reach(search_radius_mm);
    let gap_gate = gap_gate(search_radius_mm);
    values
        .par_iter_mut()
        .enumerate()
        .for_each_init(
            || {
                let control = index
                    .query_control()
                    .cloned()
                    .unwrap_or_else(GeometryControl::unlimited);
                SurfaceQueryScratch::new(&control).ok()
            },
            |scratch, (vertex, slot)| {
                if vertex % CANCEL_CHECK_STRIDE == 0 && cancel.is_cancelled() {
                    return;
                }
                let offset = vertex * 3;
                let (Some(x), Some(y), Some(z)) = (
                    positions.get(offset),
                    positions.get(offset + 1),
                    positions.get(offset + 2),
                ) else {
                    return;
                };
                let point = DVec3::new(f64::from(*x), f64::from(*y), f64::from(*z));
                if !point.is_finite() {
                    return;
                }
                let hit = if let Some(scratch) = scratch {
                    match index.nearest_with_scratch(point, reach, scratch) {
                        QueryOutcome::Complete(hit) => hit,
                        QueryOutcome::Interrupted { .. } => None,
                    }
                } else {
                    index.nearest(point, reach)
                };
                if let Some(hit) = hit {
                    *slot = classify(point - hit.point, hit.normal, gap_gate);
                }
            },
        );
    values
}

/// The signed value of one probe, or [`NO_CONTACT_MM`].
fn classify(delta: DVec3, normal: DVec3, gap_gate_mm: f64) -> f32 {
    let signed = delta.dot(normal);
    if signed < -f64::from(PENETRATION_EPS_MM) {
        return to_f32(signed);
    }
    let gap = delta.length();
    if gap <= gap_gate_mm {
        to_f32(gap)
    } else {
        NO_CONTACT_MM
    }
}

/// The radius the spatial index is asked for; never less than [`SEARCH_RADIUS_MM`].
fn search_reach(search_radius_mm: f64) -> f64 {
    if search_radius_mm.is_finite() && search_radius_mm > SEARCH_RADIUS_MM {
        search_radius_mm
    } else {
        SEARCH_RADIUS_MM
    }
}

/// The gap limit: `search_radius_mm` when positive and finite, otherwise
/// [`SEARCH_RADIUS_MM`].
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
mod tests {
    use super::*;

    #[test]
    fn oblique_edge_displacement_uses_normal_depth_for_penetration() {
        let normal = DVec3::Z;
        let penetration = classify(DVec3::new(0.4, 0.0, -0.3), normal, 1.0);
        let gap = classify(DVec3::new(0.4, 0.0, 0.3), normal, 1.0);
        assert!((penetration + 0.3).abs() < 1e-6);
        assert!((gap - 0.5).abs() < 1e-6);
    }
}
