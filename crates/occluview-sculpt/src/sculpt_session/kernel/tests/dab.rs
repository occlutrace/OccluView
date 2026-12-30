//! Brush dab tests for deposit, erode, flatten, motion limits, and Taubin filtering.

use super::fixtures::*;
use crate::DWELL_FULL_DOSE_MS;
use crate::sculpt_session::kernel::dose::layer_depth_mm;
use crate::sculpt_session::kernel::*;

mod dose_and_amplitudes;

#[test]
fn deposit_geometry_is_identical_from_normal_and_grazing_camera_angles() {
    fn deposit(view: DVec3) -> (Vec<f32>, Vec<u32>) {
        let mut session = grid_session(3, 0.5, 0.0);
        session.start_stroke();
        let _ = session.dab(&Dab {
            center: DVec3::ZERO,
            radius: 1.5,
            strength: 0.8,
            view: view.normalize_or_zero(),
            mode: BrushMode::Deposit,
        });
        (session.verts, session.tris)
    }

    let normal_view = deposit(DVec3::new(0.0, 0.0, -1.0));
    let grazing_view = deposit(DVec3::new(0.8, 0.0, -0.6));
    assert_eq!(normal_view.0, grazing_view.0);
    assert_eq!(normal_view.1, grazing_view.1);
}

#[test]
fn sheet_weight_keeps_side_surface_at_a_grazing_view() {
    let mut session = cube_crease_session();
    session.start_stroke();
    let dab = Dab {
        center: DVec3::new(0.0, 0.0, 1.0),
        radius: 2.5,
        strength: 0.8,
        view: DVec3::new(0.0, 0.98, -0.2).normalize_or_zero(),
        mode: BrushMode::Deposit,
    };
    assert!(session.prepare_dab(&dab));
    let region = std::mem::take(&mut session.region_points);
    session.assign_sheet_axes(&dab, &region);
    let side_group = session.topology.group_of(4);
    let side_point = region
        .iter()
        .find(|point| point.group == side_group)
        .copied()
        .expect("the brush footprint reaches the orthogonal side");
    assert!(session.sheet_share(side_group) > 0.0);
    assert!(session.weight(side_point, &dab) > 0.0);
}

#[test]
fn motion_limits_preserve_identity_and_requested_direction_after_compression() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    session.write_group_position(1, DVec3::new(0.1, 0.0, 0.0));
    let here = session.group_v(0);
    assert_eq!(session.clamp_step_at(0, here, here), here);
    let request = DVec3::new(0.2, 0.0, 0.0);
    let limited = session.clamp_step_at(0, here, request);
    assert!(limited.x > 0.0 && limited.x < 0.1);
    assert_eq!(limited.y, 0.0);
    assert_eq!(limited.z, 0.0);
    // The clamp only shortens a step, so this tangential request passes through unchanged.
    let sideways = DVec3::new(0.0, 0.02, 0.0);
    assert_eq!(session.clamp_step_at(0, here, sideways), sideways);
}

#[test]
fn non_finite_motion_request_is_ignored() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    session.write_group_position(1, DVec3::new(0.1, 0.0, 0.0));
    let here = session.group_v(0);
    assert_eq!(
        session.clamp_step_at(0, here, DVec3::new(f64::NAN, 0.0, 0.0)),
        here
    );
    assert_eq!(
        session.clamp_step_at(0, here, DVec3::new(f64::INFINITY, 0.0, 0.0)),
        here
    );
}

#[test]
fn add_and_remove_keep_the_taubin_field_within_one_full_brush_dose() {
    let center = grid_vertex(8, 0, 0);
    let dab = centered_dab(2.0, BrushMode::Deposit, 1.0);
    let mut raised = grid_session(8, 0.5, 0.0);
    assert!(!raised.dab(&dab).is_empty());
    let lift = raised.group_v(raised.topology.group_of(center)).z;
    let expected = layer_depth_mm(dab.radius, dab.strength);
    assert!(
        lift > 0.0 && lift <= expected + 1e-6,
        "Taubin may redistribute the center lift {lift}, but must cap it at {expected}"
    );

    let mut lowered = grid_session(8, 0.5, 0.0);
    let remove = Dab {
        mode: BrushMode::Erode,
        ..dab
    };
    assert!(!lowered.dab(&remove).is_empty());
    let cut = lowered.group_v(lowered.topology.group_of(center)).z;
    assert!(
        cut < 0.0 && cut >= -expected - 1e-6,
        "Taubin may redistribute the center cut {cut}, but must cap it at {}",
        -expected
    );
}

#[test]
fn add_uses_the_sheet_axis_from_a_tilted_view() {
    let mut session = grid_session(8, 0.5, 0.0);
    let view = DVec3::new(0.6, 0.0, -0.8);
    let dab = Dab {
        view,
        ..centered_dab(2.0, BrushMode::Deposit, 1.0)
    };
    let center = grid_vertex(8, 0, 0);
    let before = session.v(center);
    let moved = session.dab(&dab);
    let delta = session.group_v(session.topology.group_of(center)) - before;
    let expected = layer_depth_mm(dab.radius, dab.strength);
    assert!(!moved.is_empty());
    assert!(
        delta.x.abs() < 1e-6 && delta.z > 0.0 && delta.z <= expected + 1e-6,
        "surface-normal move was {delta:?}"
    );
    assert!(
        delta.normalize().dot(DVec3::Z) > 0.99,
        "the lift was not parallel to the sheet axis: {delta:?}"
    );
}

#[test]
fn held_add_keeps_its_stroke_axis_through_remesh_and_history() {
    let mut session = tilted_grid_session(4, 0.75, 0.4);
    let center_vertex = grid_vertex(4, 0, 0);
    let center_group = session.topology.group_of(center_vertex);
    let stroke_axis = session.group_n(center_group).normalize_or_zero();
    assert!(stroke_axis.length_squared() > 0.99);
    session.start_stroke();

    let radius = 2.4;
    let mut first_children = Vec::new();
    for step in 0..3 {
        let added = hold_axis_deposit_step(&mut session, center_group, stroke_axis, radius, step);
        first_children.extend(added);
    }

    assert!(
        !first_children.is_empty(),
        "the held stroke must exercise live remesh splits"
    );
    assert!(
        stroke_normal_inheritance_is_recorded(&session, &first_children),
        "a split child must inherit its parents' stroke normals"
    );

    let record = session.end_stroke();
    assert!(!record.journal.is_empty());
    assert!(
        session
            .restore_topo(&record.indices, &record.before, false, &record.journal)
            .is_some()
    );
    assert!(
        session
            .stroke_normal_mark
            .iter()
            .all(|&mark| mark == u32::MAX)
    );
    assert!(session.spine.is_empty());
    assert!(
        session
            .restore_topo(&record.indices, &record.after, true, &record.journal)
            .is_some()
    );
    assert!(
        session
            .stroke_normal_mark
            .iter()
            .all(|&mark| mark == u32::MAX)
    );
    assert!(session.spine.is_empty());
}

fn hold_axis_deposit_step(
    session: &mut SculptSession,
    center_group: u32,
    stroke_axis: DVec3,
    radius: f64,
    step: usize,
) -> Vec<(u32, u32, u32)> {
    session.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
    let center = session.group_v(center_group);
    let view = if step == 1 {
        (-stroke_axis + DVec3::Y * 0.35).normalize_or_zero()
    } else {
        -stroke_axis
    };
    let before = center;
    let moved = session.dab(&Dab {
        center,
        radius,
        strength: 0.8,
        view,
        mode: BrushMode::Deposit,
    });
    assert!(
        !moved.is_empty(),
        "held deposit {step} must move the surface"
    );
    let delta = session.group_v(center_group) - before;
    assert!(
        delta.dot(stroke_axis) > 0.01,
        "held deposit {step} lost its original sheet axis: {delta:?}"
    );
    assert!(
        (delta - stroke_axis * delta.dot(stroke_axis)).length() < 1e-4,
        "held deposit {step} slid across the sheet: {delta:?}"
    );
    if step == 0 {
        session.dab_added_parents().to_vec()
    } else {
        Vec::new()
    }
}

fn stroke_normal_inheritance_is_recorded(
    session: &SculptSession,
    first_children: &[(u32, u32, u32)],
) -> bool {
    let epoch = session.stroke_epoch;
    let mut checked_inheritance = false;
    for &(child, parent_a, parent_b) in first_children {
        let child = session.topology.group_of(child);
        let parent_a = session.topology.group_of(parent_a);
        let parent_b = session.topology.group_of(parent_b);
        if session.stroke_normal_mark[parent_a as usize] != epoch
            || session.stroke_normal_mark[parent_b as usize] != epoch
        {
            continue;
        }
        let read =
            |group: u32| DVec3::from_array(session.stroke_normal[group as usize].map(f64::from));
        let expected = (read(parent_a) + read(parent_b)).normalize_or_zero();
        assert_eq!(session.stroke_normal_mark[child as usize], epoch);
        let actual = read(child);
        assert!((actual - expected).length() < 1e-6);
        checked_inheritance = true;
        break;
    }
    checked_inheritance
}

#[test]
fn add_strength_scales_the_dab_dose_linearly() {
    let center = grid_vertex(8, 0, 0);
    let mut half = grid_session(8, 0.5, 0.0);
    let mut full = grid_session(8, 0.5, 0.0);
    let dab = centered_dab(2.0, BrushMode::Deposit, 0.5);
    let _ = half.dab(&dab);
    let _ = full.dab(&Dab {
        strength: 1.0,
        ..dab
    });
    let half_lift = half.group_v(half.topology.group_of(center)).z;
    let full_lift = full.group_v(full.topology.group_of(center)).z;
    let ratio = full_lift / half_lift;
    assert!(
        (1.8..=2.2).contains(&ratio),
        "strength 0.5 lifted {half_lift} and strength 1.0 lifted {full_lift} ({ratio}x)"
    );
}

#[test]
fn preserve_skirt_knife_keeps_incremental_normals_current_through_history() {
    let mut session = irregular_sheet_session();
    let original_verts = session.verts.clone();
    let original_tris = session.tris.clone();
    session.set_brush_tip(TipStamp::Knife);
    session.start_stroke();

    for (x, hold) in [(-0.8, false), (-0.8, true), (0.9, false)] {
        session.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
        session.set_preserve_skirt(true);
        let result = session.dab_at_ray(ray_step!(
            DVec3::new(x, 0.0, 10.0),
            -DVec3::Z,
            2.4,
            0.35,
            BrushMode::Deposit,
            hold,
        ));
        assert!(result.complete && result.hit.is_some());
    }

    let record = session.end_stroke();
    assert!(!record.indices.is_empty());
    assert!(record.journal.encoded_size_words() > 0);
    let after_verts = session.verts.clone();
    let after_tris = session.tris.clone();
    let incremental_brush = session.brush_normals().to_vec();
    let incremental_display = session.normals().to_vec();

    session.refresh_all_normals();
    assert_live_normal_buffers_match(
        &session,
        &incremental_brush,
        &incremental_display,
        "stroke-final cache versus full refresh",
    );
    let expected_brush = session.brush_normals().to_vec();
    let expected_display = session.normals().to_vec();

    session
        .restore_topo(&record.indices, &record.before, false, &record.journal)
        .expect("undo accepts the current stroke revision");
    assert_eq!(session.verts, original_verts);
    assert_eq!(session.tris, original_tris);
    session
        .restore_topo(&record.indices, &record.after, true, &record.journal)
        .expect("redo accepts the restored base revision");
    assert_eq!(session.verts, after_verts);
    assert_eq!(session.tris, after_tris);
    assert_live_normal_buffers_match(
        &session,
        &expected_brush,
        &expected_display,
        "redo cache versus full refresh",
    );
}

#[test]
fn audit_sculpt_090_1_footprint_axis_falls_back_to_pointer_below_floor() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    session.hit_triangle = Some(0);
    let dab = Dab {
        center: DVec3::new(0.25, 0.25, 0.0),
        radius: 2.0,
        strength: 1.0,
        view: DVec3::new(0.0, 0.0, -1.0),
        mode: BrushMode::Flatten,
    };
    session.assign_sheet_axes(&dab, &[]);
    assert_eq!(session.pointer_sheet_axis(), DVec3::Z);

    session.sheet_axis[0] = [1.0, 0.0, 0.0];
    session.sheet_axis[1] = [-1.0, 0.0, 0.0];
    let epoch = session.sheet_axis_epoch;
    session.sheet_axis_mark[0] = epoch;
    session.sheet_axis_mark[1] = epoch;
    session.group_area[0] = 1.0;
    session.group_area[1] = 1.0;

    // 1.0 * X + (1.0 + 1e-13) * (-X) = -1e-13 * X, squared length 1e-26.
    let axis = session.footprint_axis(&[(0, 1.0), (1, 1.0 + 1e-13)]);

    assert_eq!(
        axis,
        DVec3::Z,
        "a footprint axis sum below the 1e-24 floor must fall back to the pointer axis"
    );
}
