//! Wall-thickness guard tests for smooth, erode, and remesh histories.

use super::fixtures::*;
use crate::sculpt_session::kernel::*;

#[test]
fn smooth_brings_a_post_wall_down_instead_of_leaving_a_well() {
    let (mut session, rim, centre) = post_session(12, 3, 0.25, 2.0);
    let height =
        |session: &SculptSession, vertex: u32| session.group_v(session.topology.group_of(vertex)).z;
    let (rim_before, centre_before) = (height(&session, rim), height(&session, centre));
    let dab = Dab {
        center: DVec3::new(0.0, 0.0, 2.0),
        ..centered_dab(2.0, BrushMode::Smooth, 1.0)
    };
    for _ in 0..18 {
        assert!(!session.dab(&dab).is_empty());
    }
    let (rim_after, centre_after) = (height(&session, rim), height(&session, centre));
    assert!(
        rim_after < rim_before - 0.5,
        "the post's top rim stayed at {rim_after} (was {rim_before}); the walls did not come down"
    );
    assert!(
        centre_after > rim_after - 0.5,
        "a well: the centre fell to {centre_after} under a rim at {rim_after}"
    );
    assert!(centre_before > centre_after);
}

#[test]
fn remove_wall_guard_keeps_tangent_motion_for_a_sub_epsilon_support_gap() {
    let mut session = grid_session(4, 1.0, 0.0);
    let group = session.topology.group_of(grid_vertex(4, 0, 0));
    let reference = session.reference_group_v(group);
    let anchor = [reference.x as f32, reference.y as f32, reference.z as f32];
    session.reference_wall_mm[group as usize] = 1.2;
    session.reference_wall_at[group as usize] = anchor;
    session.wall_facing = Some(1.0);

    let axis = session.sheet_push(group, 1.0).normalize_or_zero();
    assert_eq!(axis, DVec3::Z);
    let wall = session.reference_group_wall_mm(group);
    let minimum_support = -((wall - 0.8) * 0.5).max(0.0);
    // The current support sits 8 epsilon steps above the reserve floor and the
    // candidate 2 below it, so the guard must shorten the step but keep the tangential share.
    let epsilon_step = f64::EPSILON * minimum_support.abs();
    let current_support = minimum_support + 8.0 * epsilon_step;
    let candidate_support = minimum_support - 2.0 * epsilon_step;
    let tangent = DVec3::X;
    let current = reference + axis * current_support;
    let candidate = reference + axis * candidate_support + tangent * 0.02;

    let measured_current = (current - reference).dot(axis);
    let measured_candidate = (candidate - reference).dot(axis);
    let denominator = measured_current - measured_candidate;
    assert!(measured_candidate < minimum_support);
    assert!(denominator > 0.0 && denominator < 1e-15);

    let guarded = session.guard_remove_wall(group, current, candidate);
    let guarded_support = (guarded - reference).dot(axis);
    let guarded_tangent = (guarded - current).dot(tangent);
    let expected_fraction = (measured_current - minimum_support) / denominator;
    assert!((guarded_support - minimum_support).abs() < 1e-14);
    assert!((guarded_tangent - 0.02 * expected_fraction).abs() < 1e-12);
    assert!(guarded_tangent > 0.01, "guard discarded tangent motion");
}

#[test]
fn public_erode_respects_an_opposing_wall_once_the_caller_prepared_the_probe() {
    let half_cells = 4;
    let mut session = closed_slab_session(half_cells, 1.0, 1.2);
    let top_raw = (2 * half_cells + 1).pow(2) as u32 + grid_vertex(half_cells, 0, 0);
    let group = session.topology.group_of(top_raw);
    // The guard reads only a prepared probe; the caller builds it before painting.
    session.prepare_wall_probe();
    session.start_stroke();
    session.set_remesh_armed(false);
    let dab = centered_dab(2.0, BrushMode::Erode, 1.0);

    let _ = session.dab(&dab);
    assert!(
        session.wall_probe.is_some(),
        "the caller prepared the probe"
    );
    let wall = session.reference_group_wall_mm(group);
    assert!((1.1..=1.3).contains(&wall), "measured wall was {wall} mm");
    assert!(!session.reference_wall_mm[group as usize].is_nan());

    for _ in 0..24 {
        let _ = session.dab(&dab);
    }
    let reference = session.reference_group_v(group);
    let support = (session.group_v(group) - reference).dot(DVec3::Z);
    let reserve = (wall - 0.8) * 0.5;
    assert!(support < -0.1, "the brush removed material by {support} mm");
    assert!(
        support >= -reserve - 0.03,
        "Erode crossed its opposing-wall reserve: {support} mm vs {reserve} mm"
    );
    assert!(session.is_apply_safe());
}

#[test]
fn open_sheet_erode_keeps_the_probe_cap_and_remains_editable() {
    let half_cells = 4;
    let mut session = grid_session(half_cells, 0.5, 0.0);
    let raw = grid_vertex(half_cells, 0, 0);
    let group = session.topology.group_of(raw);
    session.start_stroke();
    session.set_remesh_armed(false);
    let _ = session.dab(&centered_dab(1.5, BrushMode::Erode, 1.0));
    // Without a probe the opposing-wall reading is `WALL_PROBE_CAP_MM` (10 mm).
    assert_eq!(session.reference_group_wall_mm(group), 10.0);
    assert!(
        session.group_v(group).z < -1e-3,
        "open surface remains removable"
    );
}

#[test]
fn erode_after_smooth_remesh_undo_and_redo_retains_wall_protection() {
    let half_cells = 3;
    let mut session = closed_slab_session(half_cells, 1.0, 1.2);
    let base_groups = session.topology.group_count();
    let raw = (2 * half_cells + 1).pow(2) as u32 + grid_vertex(half_cells, 0, 0);
    let group = session.topology.group_of(raw);
    session.prepare_wall_probe();
    assert!(session.prime_wall_region(DVec3::ZERO, 2.0, 64) > 0);

    session.start_stroke();
    let _ = session.dab(&Dab {
        center: DVec3::ZERO,
        radius: 1.8,
        strength: 0.4,
        view: DVec3::new(0.0, 0.0, -1.0),
        mode: BrushMode::Smooth,
    });
    let smooth = session.end_stroke();
    assert!(
        !smooth.journal.added_verts.is_empty(),
        "Smooth exercised remesh"
    );
    assert!(session.reference_wall_mm[group as usize].is_finite());

    assert!(
        session
            .restore_topo(&smooth.indices, &smooth.before, false, &smooth.journal)
            .is_some()
    );
    assert_eq!(session.reference_wall_mm.len(), base_groups);
    assert!(
        session
            .restore_topo(&smooth.indices, &smooth.after, true, &smooth.journal)
            .is_some()
    );
    assert_eq!(
        session.reference_wall_mm.len(),
        base_groups + smooth.journal.added_verts.len()
    );
    assert!(
        session
            .restore_topo(&smooth.indices, &smooth.before, false, &smooth.journal)
            .is_some()
    );

    session.start_stroke();
    let _ = session.dab(&centered_dab(2.0, BrushMode::Erode, 1.0));
    let wall = session.reference_group_wall_mm(group);
    let support = (session.group_v(group) - session.reference_group_v(group)).dot(DVec3::Z);
    let reserve = (wall - 0.8) * 0.5;
    assert!(wall < 1.3, "wall reading survived topology history: {wall}");
    assert!(
        support >= -reserve - 0.03,
        "first post-undo Remove crossed its wall"
    );
}
