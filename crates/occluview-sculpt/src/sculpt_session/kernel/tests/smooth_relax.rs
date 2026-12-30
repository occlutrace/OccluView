//! Smooth and relax tests for convexity, motion limits, and stroke bounds.

use super::fixtures::*;
use crate::DWELL_FULL_DOSE_MS;
use crate::sculpt_session::kernel::*;

#[test]
fn smooth_keeps_an_irregular_planar_fan_in_place() {
    let verts = vec![
        0.2, 0.1, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, -1.0, 0.0,
    ];
    let mut session = SculptSession::new(verts.clone(), vec![0, 1, 2, 0, 2, 3, 0, 3, 4, 0, 4, 1])
        .expect("valid mesh fixture");
    session.start_stroke();
    select_all(&mut session);
    let region = session.region_points.clone();
    session.dab_smooth(
        &Dab {
            center: DVec3::ZERO,
            radius: 2.0,
            strength: 0.5,
            view: DVec3::new(0.0, 0.0, -1.0),
            mode: BrushMode::Smooth,
        },
        &region,
    );
    assert!(!session.weights.is_empty(), "exercise the shape solve");
    assert_eq!(session.verts, verts, "spacing changes belong to remesh");
}

#[test]
fn gentle_relax_moves_a_cusp_far_less_than_smooth() {
    let center = grid_vertex(6, 0, 0);
    // A low cusp: a tall one is held by the face guard for both brushes.
    let mut smooth = grid_session(6, 0.5, 0.5);
    let mut relax = grid_session(6, 0.5, 0.5);
    let smooth_start = smooth.group_v(smooth.topology.group_of(center));
    let relax_start = relax.group_v(relax.topology.group_of(center));
    let smooth_dab = centered_dab(2.5, BrushMode::Smooth, 1.0);
    let relax_dab = centered_dab(2.5, BrushMode::Relax, 1.0);
    for _ in 0..2 {
        let _ = smooth.dab(&smooth_dab);
        let _ = relax.dab(&relax_dab);
    }
    let smooth_move = (smooth.group_v(smooth.topology.group_of(center)) - smooth_start).length();
    let relax_move = (relax.group_v(relax.topology.group_of(center)) - relax_start).length();
    assert!(smooth_move > 0.05, "Smooth moved the cusp {smooth_move} mm");
    assert!(
        relax_move < smooth_move * 0.5,
        "Relax moved the cusp {relax_move} mm; Smooth moved it {smooth_move} mm"
    );
}

#[test]
fn single_relax_step_applies_one_bilaplacian_pair() {
    let mut session = grid_session(1, 1.0, 0.1);
    let center = grid_vertex(1, 0, 0);
    let before = session.v(center);
    let dab = Dab {
        center: before,
        ..centered_dab(3.0, BrushMode::Relax, 1.0)
    };
    let _ = session.dab(&dab);
    // Full dose: share 0.55 at strength 1.0; the two Relax passes move the
    // vertex 0.25 of the offset.
    let expected_z = before.z * (1.0 - 0.55 * 0.25);
    let after = session.v(center);
    assert!((after.z - expected_z).abs() < 1e-8);
    assert_eq!(after.x, before.x);
    assert_eq!(after.y, before.y);
    for vertex in 0..session.vertex_count() as u32 {
        if vertex != center {
            assert_eq!(session.v(vertex).z, 0.0);
        }
    }
}

#[test]
fn long_low_strength_relax_reduces_a_cusp_with_a_bounded_swept_stamp() {
    let center = grid_vertex(8, 0, 0);
    let radius = 2.5;
    let strength = 0.35;
    let mut session = grid_session(8, 0.5, 1.5);
    session.start_stroke();
    let first = session.dab_at_ray(ray_step!(
        DVec3::new(-1.5, 0.0, 4.0),
        -DVec3::Z,
        radius,
        strength,
        BrushMode::Relax,
        false,
    ));
    assert!(first.complete && first.hit.is_some());
    let before = session.group_v(session.topology.group_of(center)).z;

    let swept = session.dab_at_ray(ray_step!(
        DVec3::new(1.5, 0.0, 4.0),
        -DVec3::Z,
        radius,
        strength,
        BrushMode::Relax,
        false,
    ));
    assert!(swept.complete && swept.hit.is_some());
    let peak_stamp_weight = session
        .weights
        .iter()
        .map(|&(_, weight)| weight)
        .fold(0.0, f64::max);
    assert!(
        peak_stamp_weight > 0.0 && peak_stamp_weight <= 1.0 + 1e-12,
        "fixture must exercise a bounded swept mean stamp, got {peak_stamp_weight}"
    );
    let after = session.group_v(session.topology.group_of(center)).z;
    assert!(
        after < before,
        "swept Relax did not reduce the central cusp"
    );
}

#[test]
fn smooth_reduces_the_curvature_of_a_synthetic_spike() {
    let center = grid_vertex(6, 0, 0);
    let mut session = grid_session(6, 0.5, 2.0);
    let before = center_curvature(&session, center).abs();
    let dab = centered_dab(2.5, BrushMode::Smooth, 1.0);
    for _ in 0..18 {
        assert!(!session.dab(&dab).is_empty());
    }
    let after = center_curvature(&session, center).abs();
    assert!(
        after < before * 0.90,
        "curvature changed from {before} to {after}"
    );
}

#[test]
fn smooth_reports_its_committed_proposals() {
    let mut session = grid_session(6, 0.5, 2.0);
    session.start_stroke();
    session.proposals.clear();
    let moved = session.dab(&centered_dab(2.5, BrushMode::Smooth, 1.0));
    assert!(!moved.is_empty(), "the spike accepts the Smooth dab");
    assert!(
        !session.proposals.is_empty(),
        "the Smooth dab keeps its committed proposals"
    );
}

#[test]
fn smooth_and_relax_have_a_shared_full_time_rate() {
    let center = grid_vertex(6, 0, 0);
    for mode in [BrushMode::Smooth, BrushMode::Relax] {
        let mut partial_session = grid_session(6, 0.5, 1.5);
        let mut full_session = grid_session(6, 0.5, 1.5);
        partial_session.set_remesh_armed(false);
        full_session.set_remesh_armed(false);
        let dab = centered_dab(2.5, mode, 0.4);
        partial_session.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS * 0.5);
        full_session.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
        let _ = partial_session.dab(&dab);
        let _ = full_session.dab(&dab);
        let partial = partial_session
            .group_v(partial_session.topology.group_of(center))
            .z;
        let full = full_session
            .group_v(full_session.topology.group_of(center))
            .z;
        assert!(
            full < partial && partial < 1.5,
            "{mode:?} must scale with time"
        );
        let time_ratio = (1.5 - full) / (1.5 - partial);
        // Smooth takes the time share before its response curve, so a short dab
        // weighs more than its share; Relax stays linear.
        let expected = if mode == BrushMode::Smooth {
            1.05..=1.5
        } else {
            1.5..=2.5
        };
        assert!(
            expected.contains(&time_ratio),
            "{mode:?} full time moved {time_ratio} times the half-dose step"
        );
    }
}

#[test]
fn smooth_settles_a_tall_peak_without_a_stroke_travel_cap() {
    let center = grid_vertex(6, 0, 0);
    let radius = 2.5;
    let strength = 1.0;
    let mut session = grid_session(6, 0.5, 2.0);
    session.start_stroke();
    session.set_remesh_armed(false);
    let group = session.topology.group_of(center);
    let start = session.group_v(group);
    let per_dab = 0.2_f64.min(radius * 0.15);
    for _ in 0..40 {
        let before = session.group_v(group);
        let dab = Dab {
            center: before,
            radius,
            strength,
            view: DVec3::new(0.0, 0.0, -1.0),
            mode: BrushMode::Smooth,
        };
        let _ = session.dab(&dab);
        let moved = (session.group_v(group) - before).length();
        assert!(
            moved <= per_dab + 1e-6,
            "one Smooth dab moved {moved} mm past its {per_dab} mm cap"
        );
    }
    let travel = (session.group_v(group) - start).length();
    let old_stroke_cap = 2.0 * crate::smoothing_scale_mm(radius, strength);
    assert!(
        travel > old_stroke_cap,
        "stroke travel {travel} mm stayed inside the old {old_stroke_cap} mm cap"
    );
}

#[test]
fn smooth_moves_the_center_and_holds_its_one_ring() {
    let mut session = grid_session(6, 0.5, 2.0);
    let center = grid_vertex(6, 0, 0);
    let center_group = session.topology.group_of(center);
    let center_before = session.group_v(center_group);
    let ring: Vec<(u32, DVec3)> = session
        .topology
        .neighbors(center_group)
        .iter()
        .map(|&group| (group, session.group_v(group)))
        .collect();
    let moved = session.dab(&Dab {
        center: center_before,
        radius: 0.1,
        strength: 1.0,
        view: DVec3::new(0.0, 0.0, -1.0),
        mode: BrushMode::Smooth,
    });
    assert!(!moved.is_empty(), "the center group accepts the Smooth dab");
    assert_ne!(session.group_v(center_group), center_before);
    for (group, position) in ring {
        assert_eq!(session.group_v(group), position);
    }
}

#[test]
fn smooth_holds_the_sheet_boundary_groups() {
    let mut session = irregular_sheet_session();
    let boundary_group = session.topology.group_of(0);
    let boundary_before = session.group_v(boundary_group);
    let surface_before = session.verts.clone();
    let moved = session.dab(&Dab {
        center: DVec3::ZERO,
        radius: 10.0,
        strength: 1.0,
        view: DVec3::new(0.0, 0.0, -1.0),
        mode: BrushMode::Smooth,
    });
    assert!(
        !moved.is_empty(),
        "the sheet interior accepts the Smooth dab"
    );
    assert_ne!(session.verts, surface_before);
    assert_eq!(session.group_v(boundary_group), boundary_before);
}

#[test]
fn smooth_skips_a_sheet_with_zero_share() {
    let half_cells = 4;
    let spacing = 0.5;
    let thickness = 0.5;
    let mut session = closed_slab_session(half_cells, spacing, thickness);
    let bottom_group = session.topology.group_of(grid_vertex(half_cells, 0, 0));
    session.write_group_position(bottom_group, DVec3::new(0.0, 0.0, -thickness - 0.4));
    let before = session.group_v(bottom_group);

    session.start_stroke();
    session.set_remesh_armed(false);
    session.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
    let moved = session.dab(&Dab {
        center: DVec3::ZERO,
        radius: 4.0,
        strength: 1.0,
        view: DVec3::new(0.0, 0.0, -1.0),
        mode: BrushMode::Smooth,
    });
    assert!(!moved.is_empty(), "the top sheet accepts the Smooth dab");
    assert!(
        session.sheet_share(bottom_group).abs() <= f64::EPSILON,
        "the underside sheet must have zero brush share"
    );
    assert_eq!(
        session.group_v(bottom_group),
        before,
        "a zero-share sheet must not be smoothed"
    );
}

pub(super) fn smooth_dab_at(center: DVec3, radius: f64, strength: f64) -> Dab {
    Dab {
        center,
        radius,
        strength,
        view: DVec3::new(0.0, 0.0, -1.0),
        mode: BrushMode::Smooth,
    }
}
