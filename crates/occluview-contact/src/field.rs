//! Per-vertex probe, settings, diagnostics, and the assembled field they produce.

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
    /// Largest gap reported, in millimeters; non-positive or non-finite values use
    /// [`SEARCH_RADIUS_MM`].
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
        if let Some(index) = SurfaceIndex::build(antagonist) {
            subject_signed_mm = probe(subject.positions, &index, settings.search_radius_mm, cancel);
        } else {
            index_failed = true;
        }
        if !cancel.is_cancelled() {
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
    values.par_iter_mut().enumerate().for_each_init(
        || {
            let control = index
                .query_control()
                .cloned()
                .unwrap_or_else(GeometryControl::unlimited);
            SurfaceQueryScratch::new(&control).ok()
        },
        |scratch, (vertex, slot)| {
            if cancel.is_cancelled() {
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

fn classify(delta: DVec3, normal: DVec3, gap_gate_mm: f64) -> f32 {
    let signed = delta.dot(normal);
    let value = if signed < -f64::from(PENETRATION_EPS_MM) {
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

    #[test]
    fn a_penetration_beyond_the_f32_range_is_unmeasured() {
        let value = classify(DVec3::new(0.0, 0.0, -f64::MAX), DVec3::Z, 1.0);
        assert_eq!(value.to_bits(), NO_CONTACT_MM.to_bits());
    }

    #[test]
    fn penetration_starts_only_below_the_penetration_epsilon() {
        let normal = DVec3::Z;
        let at_epsilon = classify(
            DVec3::new(0.0, 0.0, -f64::from(PENETRATION_EPS_MM)),
            normal,
            1.0,
        );
        let below = classify(
            DVec3::new(0.0, 0.0, -f64::from(PENETRATION_EPS_MM) * 1.001),
            normal,
            1.0,
        );
        assert!((f64::from(at_epsilon) - f64::from(PENETRATION_EPS_MM)).abs() < 1e-9);
        assert!((f64::from(below) + f64::from(PENETRATION_EPS_MM) * 1.001).abs() < 1e-9);
    }

    #[test]
    fn a_cancelled_probe_skips_every_vertex_query() {
        let target = [0.0_f32, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 10.0, 0.0];
        let index = SurfaceIndex::build(Soup {
            positions: &target,
            indices: &[0, 1, 2],
            mask: None,
        })
        .unwrap();
        let positions = [
            2.0_f32, 2.0, 0.1, 3.0, 3.0, 0.1, 4.0, 4.0, 0.1, 5.0, 5.0, 0.1,
        ];
        let cancel = CancelFlag::new();
        cancel.cancel();
        let measured = probe(&positions, &index, SEARCH_RADIUS_MM, &cancel);
        assert!(
            measured.iter().all(|value| *value == NO_CONTACT_MM),
            "a cancelled probe must not measure vertices: {measured:?}"
        );
    }
}
