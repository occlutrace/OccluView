//! Stroke sweep tests for cancellation, clipping, path handling, and step reach.

use std::cell::Cell;
use std::sync::atomic::AtomicBool;

use glam::DVec3;

use crate::SculptRayConstraints;
use crate::sculpt_session::{BrushMode, DWELL_FULL_DOSE_MS, SculptSession, TipStamp};

use super::*;

macro_rules! step {
    ($origin:expr, $dir:expr, $radius:expr, $strength:expr, $mode:expr, $hold:expr $(,)?) => {
        BrushStep {
            origin: $origin,
            dir: $dir,
            radius: $radius,
            strength: $strength,
            mode: $mode,
            hold: $hold,
        }
    };
}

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

pub(super) fn flat_grid() -> SculptSession {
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

fn stroke_ready_grid() -> SculptSession {
    let mut session = flat_grid();
    session.start_stroke();
    session.set_remesh_armed(false);
    session.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
    session
}

#[test]
fn cancellable_path_cancels_between_path_raycasts_without_a_returned_journal() {
    let mut session = stroke_ready_grid();
    session
        .dab_at_ray_visible_with_cancel(
            step!(
                DVec3::new(0.0, 0.0, 5.0),
                -DVec3::Z,
                1.0,
                0.0,
                BrushMode::Deposit,
                false,
            ),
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
        step!(
            DVec3::new(1.5, 0.0, 5.0),
            -DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
        ),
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
    let mut session = flat_grid();
    let cancelled = AtomicBool::new(true);
    let outcome = session.dab_at_ray_visible_cancellable(
        step!(
            DVec3::new(0.0, 0.0, 5.0),
            -DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
        ),
        SculptRayConstraints::default(),
        &cancelled,
    );
    assert!(
        outcome.is_none(),
        "a cancellation must not look like a successful empty ray miss"
    );

    let mut session = flat_grid();
    let live = AtomicBool::new(false);
    let outcome = session
        .dab_at_ray_visible_cancellable(
            step!(
                DVec3::new(0.0, 0.0, 5.0),
                DVec3::Z,
                1.0,
                0.5,
                BrushMode::Deposit,
                false,
            ),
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
    let mut kept = stroke_ready_grid();
    let centre_before = kept.group_v(centre);
    let _ = kept.dab_at_ray_visible(
        step!(
            DVec3::new(-1.5, 0.5, 5.0),
            -DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
        ),
        planes_a,
    );
    let _swept = kept.dab_at_ray_visible(
        step!(
            DVec3::new(1.5, 0.5, 5.0),
            -DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
        ),
        planes_a,
    );
    assert!(
        kept.group_v(centre) != centre_before,
        "unchanged planes must sweep through the centre vertex"
    );

    let mut dropped = stroke_ready_grid();
    let centre_before = dropped.group_v(centre);
    let _ = dropped.dab_at_ray_visible(
        step!(
            DVec3::new(-1.5, 0.5, 5.0),
            -DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
        ),
        planes_a,
    );
    let _pressed = dropped.dab_at_ray_visible(
        step!(
            DVec3::new(1.5, 0.5, 5.0),
            -DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
        ),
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
    let mut session = stroke_ready_grid();
    let centre = 12;
    let centre_before = session.group_v(centre);
    let _ = session.dab_at_ray_visible(
        step!(
            DVec3::new(-1.5, 0.5, 5.0),
            -DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
        ),
        planes,
    );
    let _ = session.dab_at_ray_visible(
        step!(
            DVec3::new(1.5, 0.5, 5.0),
            -DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
        ),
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
fn a_miss_drops_the_carried_sweep_path() {
    let mut session = stroke_ready_grid();
    let _ = session.dab_at_ray_visible(
        step!(
            DVec3::new(-1.5, 0.5, 5.0),
            -DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
        ),
        SculptRayConstraints::default(),
    );
    let swept = session.dab_at_ray_visible(
        step!(
            DVec3::new(-0.5, 0.5, 5.0),
            -DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
        ),
        SculptRayConstraints::default(),
    );
    assert!(swept.hit.is_some());
    assert!(session.stroke_path.is_some());
    assert!(session.dab_axis.is_some());
    let miss = session.dab_at_ray_visible(
        step!(
            DVec3::new(-0.5, 0.5, 5.0),
            DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
        ),
        SculptRayConstraints::default(),
    );
    assert!(miss.hit.is_none());
    assert!(miss.moved.is_empty());
    assert!(session.stroke_path.is_none());
    assert!(session.dab_axis.is_none());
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
    let mut session = stroke_ready_grid();
    let _ = session
        .dab_at_ray_visible_with_cancel(
            step!(
                DVec3::new(-1.5, 0.5, 5.0),
                -DVec3::Z,
                1.0,
                0.5,
                BrushMode::Deposit,
                false,
            ),
            SculptRayConstraints::default(),
            &NoCancellation,
        )
        .expect("the first ray establishes a path");
    let before = session.verts.clone();

    let outcome = session.dab_at_ray_visible_with_cancel(
        step!(
            DVec3::new(0.5, 0.5, 5.0),
            -DVec3::Z,
            1.0,
            0.5,
            BrushMode::Deposit,
            false,
        ),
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
        let mut session = stroke_ready_grid();
        let before = session.verts.clone();
        let result = session.dab_at_ray_visible(
            step!(
                DVec3::new(0.0, 0.0, 5.0),
                -DVec3::Z,
                radius,
                strength,
                BrushMode::Deposit,
                false,
            ),
            SculptRayConstraints::default(),
        );
        assert!(result.moved.is_empty());
        assert_eq!(session.verts, before);
    }
}

#[test]
fn knife_hold_step_uses_the_set_bearing() {
    let mut session = stroke_ready_grid();
    session.set_brush_tip(TipStamp::Knife);
    session.set_dab_axis(Some(DVec3::X));
    let result = session.dab_at_ray(step!(
        DVec3::new(0.0, 0.0, 5.0),
        -DVec3::Z,
        1.5,
        1.0,
        BrushMode::Deposit,
        true,
    ));
    assert!(result.applied, "the hold press must apply a dab");
    assert!(result.hit.is_some(), "the hold press must hit the surface");
    // Vertex 17 of the 5x5 fixture grid is 1.0 mm from the center on the
    // transverse axis; the knife half-width at radius 1.5 is 0.825 mm.
    let transverse = session.topology.group_of(17);
    assert_eq!(
        session.group_v(transverse).z,
        0.0,
        "a knife bearing along X must not lift a point off its transverse axis"
    );
}

#[test]
fn audit_sculpt_098_2_rejected_brush_arguments_report_not_applied() {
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
        let mut session = stroke_ready_grid();
        let result = session.dab_at_ray_visible(
            step!(
                DVec3::new(0.0, 0.0, 5.0),
                -DVec3::Z,
                radius,
                strength,
                BrushMode::Deposit,
                false,
            ),
            SculptRayConstraints::default(),
        );
        assert!(
            result.moved.is_empty(),
            "radius={radius} strength={strength} changed vertices"
        );
        assert!(
            !result.applied,
            "radius={radius} strength={strength} reported an applied dab"
        );
    }
}
