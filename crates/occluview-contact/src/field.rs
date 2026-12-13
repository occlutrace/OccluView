//! The measurement: every vertex of one surface against the other.
//!
//! Positive is the Euclidean gap in millimetres, zero is touch, negative is
//! penetration onto the triangle normal, and [`NO_CONTACT_MM`] means nothing
//! was in reach. An overlap below [`PENETRATION_EPS_MM`] reads as a gap.
//!
//! One index exists at a time: the opposing index is dropped before the second
//! is built. Cancellation is checked between sides and every
//! [`CANCEL_CHECK_STRIDE`] vertices; a cancelled call returns partial values.

use std::time::Instant;

use glam::DVec3;
use occluview_geometry::surface::{CancelFlag, Soup, SurfaceIndex};
use rayon::prelude::*;

use crate::stats::{self, ContactStats};
use crate::{CANCEL_CHECK_STRIDE, NO_CONTACT_MM, PENETRATION_EPS_MM, SEARCH_RADIUS_MM};

/// What to measure and how the result is post-processed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactSettings {
    /// Farthest a vertex may look for the opposing surface, in millimetres.
    ///
    /// The gap side is gated at this value. Penetration is never searched to
    /// less than [`SEARCH_RADIUS_MM`]; a larger value widens both sides. A
    /// non-finite or non-positive value falls back to [`SEARCH_RADIUS_MM`].
    pub search_radius_mm: f64,
    /// Collapse each connected penetration patch to its peak depth.
    ///
    /// Default false. True suits a multi-hue ramp, where intermediate depths
    /// would otherwise paint a ring around the painted peak; false keeps the
    /// depth variation inside a mark. Neither mode measures physical force.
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

/// Cost and coverage of one measurement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactDiagnostics {
    /// Wall time for the whole measurement, in milliseconds.
    pub worker_ms: f64,
    /// Vertices on the side the marks are painted on.
    pub subject_verts: usize,
    /// Vertices on the surface it is measured against.
    pub antagonist_verts: usize,
    /// Subject vertices that carry a measurement.
    pub subject_measured: u32,
    /// Antagonist vertices that carry a measurement.
    pub antagonist_measured: u32,
    /// Subject vertices in penetration (deeper than the sign dead-band).
    pub subject_penetrating: u32,
    /// Antagonist vertices in penetration.
    pub antagonist_penetrating: u32,
    /// Connected contact patches on the subject surface.
    pub contacts: u32,
}

/// One measurement: both signed fields, contact statistics, and diagnostics.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactField {
    /// Signed millimetres per subject vertex, in subject vertex order.
    pub subject_signed_mm: Vec<f32>,
    /// Signed millimetres per antagonist vertex, in antagonist vertex order.
    pub antagonist_signed_mm: Vec<f32>,
    /// What the subject surface's own field counted.
    pub stats: ContactStats,
    /// Cost and coverage of this measurement.
    pub diagnostics: ContactDiagnostics,
}

/// Measure `subject` against `antagonist`, both already posed into world space.
///
/// Inputs are indexed triangles and normals come from winding, not from imported
/// vertex normals, so the sign describes the geometry on screen. The caller
/// composes layer transforms itself, as the align job does: this crate never
/// sees a layer, so it cannot disagree with the renderer about where a scan is.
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

    if !cancel.is_cancelled() {
        if let Some(index) = SurfaceIndex::build(antagonist) {
            subject_signed_mm = probe(subject.positions, &index, settings.search_radius_mm, cancel);
        }
        if !cancel.is_cancelled() {
            // The first index is dropped by now: holding two grids from a
            // million-vertex pair is the memory peak that decides whether this fits on a laptop.
            if let Some(index) = SurfaceIndex::build(subject) {
                antagonist_signed_mm = probe(
                    antagonist.positions,
                    &index,
                    settings.search_radius_mm,
                    cancel,
                );
            }
        }
    }

    if settings.flatten_patches {
        crate::components::flatten_penetration_patches(subject.positions, &mut subject_signed_mm);
        crate::components::flatten_penetration_patches(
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
    diagnostics.worker_ms = started.elapsed().as_secs_f64() * 1000.0;

    ContactField {
        subject_signed_mm,
        antagonist_signed_mm,
        stats,
        diagnostics,
    }
}

/// Measure every vertex of `positions` against `index`.
///
/// Parallel and deterministic: each slot is written by exactly one task, so the
/// result does not depend on how the work was split or how many threads ran it.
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
        .for_each(|(vertex, slot)| {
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
            if let Some(hit) = index.nearest(point, reach) {
                *slot = classify(point - hit.point, hit.normal, gap_gate);
            }
        });
    values
}

/// The signed value of one probe, or [`NO_CONTACT_MM`].
fn classify(delta: DVec3, normal: DVec3, gap_gate_mm: f64) -> f32 {
    let signed = delta.dot(normal);
    if signed < -f64::from(PENETRATION_EPS_MM) {
        return narrow_to_f32(signed);
    }
    let gap = delta.length();
    if gap <= gap_gate_mm {
        narrow_to_f32(gap)
    } else {
        NO_CONTACT_MM
    }
}

/// The radius the spatial index is asked for.
///
/// Never less than [`SEARCH_RADIUS_MM`]: penetration must reach past the deepest
/// paintable depth, or a strong interference renders as a clean tooth in the
/// middle of its own mark.
fn search_reach(search_radius_mm: f64) -> f64 {
    if search_radius_mm.is_finite() && search_radius_mm > SEARCH_RADIUS_MM {
        search_radius_mm
    } else {
        SEARCH_RADIUS_MM
    }
}

/// The gate the gap side is reported through.
fn gap_gate(search_radius_mm: f64) -> f64 {
    if search_radius_mm.is_finite() && search_radius_mm > 0.0 {
        search_radius_mm
    } else {
        SEARCH_RADIUS_MM
    }
}

/// How many vertices carry a measurement.
fn measured_count(values: &[f32]) -> u32 {
    to_u32(values.iter().filter(|value| value.is_finite()).count())
}

/// How many vertices are measurably inside the opposing surface.
fn penetrating_count(values: &[f32]) -> u32 {
    to_u32(
        values
            .iter()
            .filter(|value| value.is_finite() && **value < -PENETRATION_EPS_MM)
            .count(),
    )
}

/// A signed measurement narrowed to `f32` for the field. Out-of-range values
/// become infinite.
#[allow(clippy::cast_possible_truncation)]
fn narrow_to_f32(value: f64) -> f32 {
    value as f32
}

/// A count narrowed for the diagnostics, saturating rather than wrapping.
#[allow(clippy::cast_possible_truncation)]
fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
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
