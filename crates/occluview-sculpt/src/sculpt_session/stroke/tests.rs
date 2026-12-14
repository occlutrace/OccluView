use std::cell::Cell;

use super::*;

struct CancelAfterPathRaycasts {
    seen: Cell<usize>,
    cancel_on: usize,
}

impl Cancellation for CancelAfterPathRaycasts {
    type Error = Cancelled;

    fn is_cancelled(&self, point: CancelCheckpoint) -> Option<Self::Error> {
        if point != CancelCheckpoint::PathRaycast {
            return None;
        }
        let seen = self.seen.get();
        self.seen.set(seen + 1);
        (seen >= self.cancel_on).then_some(Cancelled)
    }
}

fn cancellable_path_grid() -> SculptSession {
    let side = 5usize;
    let spacing = 1.0f64;
    let half = (side - 1) as f64 * spacing * 0.5;
    let mut verts = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            verts.extend_from_slice(&[
                (x as f64 * spacing - half) as f32,
                (y as f64 * spacing - half) as f32,
                0.0,
            ]);
        }
    }
    let index = |x: usize, y: usize| (y * side + x) as u32;
    let mut tris = Vec::with_capacity((side - 1) * (side - 1) * 6);
    for y in 0..side - 1 {
        for x in 0..side - 1 {
            let (a, b, c, d) = (
                index(x, y),
                index(x + 1, y),
                index(x, y + 1),
                index(x + 1, y + 1),
            );
            tris.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    SculptSession::new(verts, tris).expect("valid grid fixture")
}

#[test]
fn cancellable_path_cancels_between_path_raycasts_without_a_returned_journal() {
    let mut session = cancellable_path_grid();
    session.start_stroke();
    session.remesh_armed = false;
    session.set_dab_elapsed_ms(crate::DWELL_FULL_DOSE_MS);
    session
        .dab_at_ray_visible_with_cancel(
            DVec3::new(0.0, 0.0, 5.0),
            -DVec3::Z,
            1.0,
            0.0,
            BrushMode::Deposit,
            false,
            SculptRayConstraints::default(),
            &NoCancellation,
        )
        .expect("the first ray establishes a path");
    let journal_before = (
        session.topo_journal.added_verts.len(),
        session.topo_journal.added_tris.len(),
        session.topo_journal.rewired.len(),
        session.topo_journal.collapsed.len(),
    );
    let cancel = CancelAfterPathRaycasts {
        seen: Cell::new(0),
        cancel_on: 2,
    };
    let outcome = session.dab_at_ray_visible_with_cancel(
        DVec3::new(1.5, 0.0, 5.0),
        -DVec3::Z,
        1.0,
        0.5,
        BrushMode::Deposit,
        false,
        SculptRayConstraints::default(),
        &cancel,
    );
    assert!(
        outcome.is_err(),
        "cancellation between path raycasts must be reported, not a miss"
    );
    assert!(
        cancel.seen.get() >= 3,
        "the fixture must reach the second path raycast before cancellation"
    );
    let journal_after = (
        session.topo_journal.added_verts.len(),
        session.topo_journal.added_tris.len(),
        session.topo_journal.rewired.len(),
        session.topo_journal.collapsed.len(),
    );
    assert_eq!(
        journal_before, journal_after,
        "a cancelled path step must not publish a topology journal slice"
    );
}

#[test]
fn cancellable_ray_call_separates_cancellation_from_a_true_miss() {
    let mut session = cancellable_path_grid();
    let cancelled = std::sync::atomic::AtomicBool::new(true);
    let outcome = session.dab_at_ray_visible_cancellable(
        DVec3::new(0.0, 0.0, 5.0),
        -DVec3::Z,
        1.0,
        0.5,
        BrushMode::Deposit,
        false,
        SculptRayConstraints::default(),
        &cancelled,
    );
    assert!(
        outcome.is_none(),
        "a cancellation must not look like a successful empty ray miss"
    );

    let mut session = cancellable_path_grid();
    let live = std::sync::atomic::AtomicBool::new(false);
    let outcome = session
        .dab_at_ray_visible_cancellable(
            DVec3::new(0.0, 0.0, 5.0),
            DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
            SculptRayConstraints::default(),
            &live,
        )
        .expect("an uncancelled ray call returns a result");
    assert!(
        outcome.hit.is_none(),
        "a true miss stays a completed empty result"
    );
}

#[test]
fn ray_grid_walk_does_not_overflow_at_the_cell_index_limit() {
    let mut session = SculptSession::new(
        vec![
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            0.0,
            1.0,
            -4_294_967_296.0,
            0.0,
            0.0,
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        session.raycast(DVec3::new(1.0, 0.25, 0.25), -DVec3::X)
    }));
    assert!(
        outcome.is_ok(),
        "an isolated distant vertex must not overflow ray bounds"
    );
    let (hit, _) = outcome.expect("no panic").expect("visible triangle");
    assert!((hit - DVec3::new(0.0, 0.25, 0.25)).length() < 1e-9);
}

#[test]
fn empty_surface_rays_return_no_hit_without_overflow() {
    for verts in [Vec::new(), vec![0.0, 0.0, 0.0]] {
        let mut session = SculptSession::new(verts, Vec::new()).expect("valid mesh fixture");
        for direction in [DVec3::X, DVec3::Z, DVec3::ONE] {
            assert!(session.raycast(DVec3::ZERO, direction).is_none());
        }
    }
}

#[test]
fn spilled_broad_triangle_obeys_near_far_and_clip_constraints() {
    let mut session = SculptSession::new(
        vec![
            0.0, 0.0, 0.0, 20_000.0, 0.0, 0.0, 0.0, 20_000.0, 0.0,
            0.0, 0.0, 100.0, 1.0, 0.0, 100.0, 0.0, 1.0, 100.0,
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .expect("finite broad face remains a valid sculpt surface");
    assert_eq!(session.rays.spilled_triangles, vec![0]);
    assert!(!session.rays.cell_triangles.is_empty());
    let origin = DVec3::new(6_000.0, 6_000.0, 10.0);
    let direction = -DVec3::Z;

    let keep_x_from_five_thousand = [[1.0, 0.0, 0.0, -5_000.0]];
    let hit = session
        .raycast_visible(
            origin,
            direction,
            SculptRayConstraints {
                near: 9.0,
                far: 10.0,
                clip_planes: &keep_x_from_five_thousand,
            },
        )
        .expect("the spill scan keeps a hit on the visible ray interval");
    assert!((hit.0 - DVec3::new(6_000.0, 6_000.0, 0.0)).length() < 1e-9);

    assert!(session
        .raycast_visible(
            origin,
            direction,
            SculptRayConstraints {
                near: 0.0,
                far: 9.0,
                clip_planes: &[],
            },
        )
        .is_none());

    let clip_that_excludes_hit = [[1.0, 0.0, 0.0, -7_000.0]];
    assert!(session
        .raycast_visible(
            origin,
            direction,
            SculptRayConstraints {
                near: 0.0,
                far: 20.0,
                clip_planes: &clip_that_excludes_hit,
            },
        )
        .is_none());
}

#[test]
fn dda_cutover_exactly_checks_unvisited_regular_faces() {
    let mut session = SculptSession::new(
        vec![
            0.0, -1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 0.0, 1.0,
            1_000.0, -1.0, -1.0, 1_000.0, 1.0, -1.0, 1_000.0, 0.0, 1.0,
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .expect("valid sparse mesh fixture");
    assert!(session.rays.spilled_triangles.is_empty());

    let (hit, _) = session
        .raycast(DVec3::ZERO, DVec3::X)
        .expect("the distant regular face is found after DDA cutover");
    assert!((hit - DVec3::new(1_000.0, 0.0, 0.0)).length() < 1e-9);
    assert_eq!(session.hit_triangle, Some(1));
}

#[test]
fn opposite_normal_coincident_faces_choose_the_lower_triangle_id() {
    let mut session = SculptSession::new(
        vec![
            -1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 0.0, 1.0, 0.0,
            -1.0, -1.0, 0.0, 0.0, 1.0, 0.0, 1.0, -1.0, 0.0,
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .expect("opposite winding faces remain valid");
    for triangles in session.rays.cell_triangles.values_mut() {
        triangles.reverse();
    }
    let (_, normal) = session
        .raycast(DVec3::Z, -DVec3::Z)
        .expect("the coincident faces are hit");

    assert_eq!(session.hit_triangle, Some(0));
    assert!(normal.z > 0.9, "lower-id face normal should win: {normal:?}");
}

#[test]
fn raycast_visible_rejects_invalid_constraints() {
    let mut session = cancellable_path_grid();
    let origin = DVec3::new(0.0, 0.0, 5.0);
    let direction = -DVec3::Z;
    assert!(session
        .raycast_visible(origin, direction, SculptRayConstraints::default())
        .is_some());
    let inverted = SculptRayConstraints {
        near: 2.0,
        far: 1.0,
        clip_planes: &[],
    };
    assert!(session.raycast_visible(origin, direction, inverted).is_none());
    assert_eq!(
        session.hit_triangle, None,
        "an invalid interval must clear the recorded face"
    );
    assert!(session
        .raycast_visible(origin, DVec3::ZERO, SculptRayConstraints::default())
        .is_none());
    let nan_origin = DVec3::new(f64::NAN, 0.0, 5.0);
    assert!(session
        .raycast_visible(nan_origin, direction, SculptRayConstraints::default())
        .is_none());
}

#[test]
fn raycast_visible_rejects_invalid_planes_and_bounds() {
    let mut session = cancellable_path_grid();
    let origin = DVec3::new(0.0, 0.0, 5.0);
    let direction = -DVec3::Z;

    let zero_normal = [[0.0, 0.0, 0.0, 1.0]];
    assert!(session
        .raycast_visible(
            origin,
            direction,
            SculptRayConstraints {
                near: 0.0,
                far: f64::INFINITY,
                clip_planes: &zero_normal,
            },
        )
        .is_none());

    let non_finite_plane = [[f64::NAN, 0.0, 0.0, 0.0]];
    assert!(session
        .raycast_visible(
            origin,
            direction,
            SculptRayConstraints {
                near: 0.0,
                far: f64::INFINITY,
                clip_planes: &non_finite_plane,
            },
        )
        .is_none());

    assert!(session
        .raycast_visible(
            origin,
            direction,
            SculptRayConstraints {
                near: -1.0,
                far: 10.0,
                clip_planes: &[],
            },
        )
        .is_none());

    assert!(session
        .raycast_visible(
            origin,
            direction,
            SculptRayConstraints {
                near: 0.0,
                far: f64::NEG_INFINITY,
                clip_planes: &[],
            },
        )
        .is_none());

    let excluding_plane = [[0.0, 0.0, 1.0, -1.0]];
    assert!(session
        .raycast_visible(
            origin,
            direction,
            SculptRayConstraints {
                near: 0.0,
                far: f64::INFINITY,
                clip_planes: &excluding_plane,
            },
        )
        .is_none());
}

#[test]
fn raycast_visible_hits_the_surface_at_a_zero_length_interval() {
    let mut session = cancellable_path_grid();
    let hit = session
        .raycast_visible(
            DVec3::new(0.0, 0.0, 5.0),
            -DVec3::Z,
            SculptRayConstraints {
                near: 5.0,
                far: 5.0,
                clip_planes: &[],
            },
        )
        .expect("a hit on the near limit is visible");
    assert!((hit.0 - DVec3::ZERO).length() < 1e-9);
}

#[test]
fn changed_clip_planes_restart_the_sweep_at_the_endpoint() {
    let clip_a = [[0.0, 0.0, 1.0, 0.0]];
    let clip_b = [[0.0, 0.0, 2.0, 0.0]];
    let planes_a = SculptRayConstraints {
        near: 0.0,
        far: f64::INFINITY,
        clip_planes: &clip_a,
    };
    let planes_b = SculptRayConstraints {
        near: 0.0,
        far: f64::INFINITY,
        clip_planes: &clip_b,
    };
    // Row 2, column 2 of the 5x5 fixture grid sits at (0, 0, 0).
    let centre = 12;
    let mut kept = cancellable_path_grid();
    kept.start_stroke();
    kept.remesh_armed = false;
    kept.set_dab_elapsed_ms(crate::DWELL_FULL_DOSE_MS);
    let centre_before = kept.group_v(centre);
    let _ = kept.dab_at_ray_visible(
        DVec3::new(-1.5, 0.5, 5.0),
        -DVec3::Z,
        1.0,
        0.5,
        BrushMode::Deposit,
        false,
        planes_a,
    );
    let _swept = kept.dab_at_ray_visible(
        DVec3::new(1.5, 0.5, 5.0),
        -DVec3::Z,
        1.0,
        0.5,
        BrushMode::Deposit,
        false,
        planes_a,
    );
    assert!(
        kept.group_v(centre) != centre_before,
        "unchanged planes must sweep through the centre vertex"
    );

    let mut dropped = cancellable_path_grid();
    dropped.start_stroke();
    dropped.remesh_armed = false;
    dropped.set_dab_elapsed_ms(crate::DWELL_FULL_DOSE_MS);
    let centre_before = dropped.group_v(centre);
    let _ = dropped.dab_at_ray_visible(
        DVec3::new(-1.5, 0.5, 5.0),
        -DVec3::Z,
        1.0,
        0.5,
        BrushMode::Deposit,
        false,
        planes_a,
    );
    let _pressed = dropped.dab_at_ray_visible(
        DVec3::new(1.5, 0.5, 5.0),
        -DVec3::Z,
        1.0,
        0.5,
        BrushMode::Deposit,
        false,
        planes_b,
    );
    assert!(
        dropped.group_v(centre) == centre_before,
        "changed planes must restart as a press at the endpoint"
    );
}

#[test]
fn changed_near_with_an_infinite_far_restarts_the_sweep() {
    let planes = SculptRayConstraints {
        near: 0.0,
        far: f64::INFINITY,
        clip_planes: &[],
    };
    let mut session = cancellable_path_grid();
    session.start_stroke();
    session.remesh_armed = false;
    session.set_dab_elapsed_ms(crate::DWELL_FULL_DOSE_MS);
    let centre = 12;
    let centre_before = session.group_v(centre);
    let _ = session.dab_at_ray_visible(
        DVec3::new(-1.5, 0.5, 5.0),
        -DVec3::Z,
        1.0,
        0.5,
        BrushMode::Deposit,
        false,
        planes,
    );
    let _ = session.dab_at_ray_visible(
        DVec3::new(1.5, 0.5, 5.0),
        -DVec3::Z,
        1.0,
        0.5,
        BrushMode::Deposit,
        false,
        SculptRayConstraints {
            near: 1.0,
            far: f64::INFINITY,
            clip_planes: &[],
        },
    );
    assert!(
        session.group_v(centre) == centre_before,
        "a near change with an infinite far must restart as a press"
    );
}

#[test]
fn tip_spacing_scales_with_the_radius_magnitude() {
    assert_eq!(tip_dab_spacing_mm(TipStamp::Knife, 10.0), 1.0);
    assert_eq!(tip_dab_spacing_mm(TipStamp::Ball, 10.0), 1.5);
    assert_eq!(tip_dab_spacing_mm(TipStamp::Cylinder, 10.0), 1.5);
    assert_eq!(tip_dab_spacing_mm(TipStamp::Knife, -10.0), 1.0);
}

#[test]
fn tip_spacing_shares_one_floor_across_tips() {
    let floor = tip_dab_spacing_mm(TipStamp::Ball, 0.0);
    assert_eq!(tip_dab_spacing_mm(TipStamp::Knife, 0.0), floor);
    assert_eq!(tip_dab_spacing_mm(TipStamp::Cylinder, 0.0), floor);
}

#[test]
fn step_reach_caps_a_narrow_brush_at_three_millimeters() {
    assert_eq!(SculptSession::step_reach_mm(0.25), 1.0);
    assert_eq!(SculptSession::step_reach_mm(1.0), 3.0);
}

#[test]
fn step_reach_floors_a_wide_brush_at_two_radii() {
    assert_eq!(SculptSession::step_reach_mm(5.0), 10.0);
}

struct CancelAfterTheDab;

impl Cancellation for CancelAfterTheDab {
    type Error = Cancelled;

    fn is_cancelled(&self, point: CancelCheckpoint) -> Option<Self::Error> {
        (point == CancelCheckpoint::AfterDab).then_some(Cancelled)
    }
}

#[test]
fn a_stop_after_the_dab_reports_err_and_leaves_the_edit_unpublished() {
    let mut session = cancellable_path_grid();
    session.start_stroke();
    session.remesh_armed = false;
    session.set_dab_elapsed_ms(crate::DWELL_FULL_DOSE_MS);
    let _ = session
        .dab_at_ray_visible_with_cancel(
            DVec3::new(-1.5, 0.5, 5.0),
            -DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
            SculptRayConstraints::default(),
            &NoCancellation,
        )
        .expect("the first ray establishes a path");
    let before = session.verts.clone();

    let outcome = session.dab_at_ray_visible_with_cancel(
        DVec3::new(0.5, 0.5, 5.0),
        -DVec3::Z,
        1.0,
        0.5,
        BrushMode::Deposit,
        false,
        SculptRayConstraints::default(),
        &CancelAfterTheDab,
    );

    assert!(
        outcome.is_err(),
        "a stop after the dab must be reported, not hidden"
    );
    assert!(
        session.verts != before,
        "the dab moved the surface before the stop was observed"
    );
}

#[test]
fn non_positive_or_non_finite_brush_arguments_leave_the_surface_unchanged() {
    let cases: [(f64, f64); 8] = [
        (0.0, 0.5),
        (-1.0, 0.5),
        (f64::NAN, 0.5),
        (f64::INFINITY, 0.5),
        (1.0, 0.0),
        (1.0, -0.5),
        (1.0, f64::NAN),
        (1.0, f64::INFINITY),
    ];
    for (radius, strength) in cases {
        let mut session = cancellable_path_grid();
        session.start_stroke();
        session.remesh_armed = false;
        let before = session.verts.clone();
        let result = session.dab_at_ray_visible(
            DVec3::new(0.0, 0.0, 5.0),
            -DVec3::Z,
            radius,
            strength,
            BrushMode::Deposit,
            false,
            SculptRayConstraints::default(),
        );
        assert!(result.moved.is_empty());
        assert_eq!(session.verts, before);
    }
}
