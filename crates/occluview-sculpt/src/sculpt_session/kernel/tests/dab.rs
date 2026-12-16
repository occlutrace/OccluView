//! Brush dab tests for deposit, erode, flatten, motion limits, and Taubin filtering.

use glam::Vec3;

use super::fixtures::*;
use crate::DWELL_FULL_DOSE_MS;
use crate::sculpt_session::kernel::dose::layer_depth_mm;
use crate::sculpt_session::kernel::*;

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
            first_children.extend_from_slice(session.dab_added_parents());
        }
    }

    assert!(
        !first_children.is_empty(),
        "the held stroke must exercise live remesh splits"
    );
    let epoch = session.stroke_epoch;
    let mut checked_inheritance = false;
    for &(child, parent_a, parent_b) in &first_children {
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
    assert!(
        checked_inheritance,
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
fn flatten_skirt_reports_every_moved_vertex() {
    let radius = 4.0;
    let mut session = irregular_sheet_session();
    session.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
    session.start_stroke();
    session.set_remesh_armed(false);
    session.set_preserve_skirt(true);
    let before = session.verts.clone();
    let moved = session.dab(&Dab {
        center: DVec3::ZERO,
        radius,
        strength: 0.6,
        view: -DVec3::Z,
        mode: BrushMode::Flatten,
    });
    let mut moved_outside = false;
    for vertex in 0..before.len() / 3 {
        let offset = vertex * 3;
        if session.verts[offset..offset + 3] == before[offset..offset + 3] {
            continue;
        }
        let group = session.topology.group_of(vertex as u32);
        assert!(
            moved.contains(&group),
            "skirt vertex {vertex} moved but is missing from the dab's report"
        );
        let position = DVec3::new(
            f64::from(before[offset]),
            f64::from(before[offset + 1]),
            f64::from(before[offset + 2]),
        );
        if position.length() > radius {
            moved_outside = true;
        }
    }
    assert!(
        moved_outside,
        "the fixture must move a skirt vertex beyond the brush radius"
    );
}

#[test]
fn knife_displacement_follows_its_stroke_axis() {
    let mut session = grid_session(10, 0.5, 0.0);
    session.set_brush_tip(TipStamp::Knife);
    session.set_dab_axis(Some(DVec3::X));
    let changed = session.dab(&centered_dab(4.0, BrushMode::Deposit, 1.0));
    assert!(!changed.is_empty());
    let along = session
        .group_v(session.topology.group_of(grid_vertex(10, 4, 0)))
        .z;
    let across = session
        .group_v(session.topology.group_of(grid_vertex(10, 0, 4)))
        .z;
    assert!(
        along > across + 0.04,
        "axis lift={along}, cross lift={across}"
    );
}

#[test]
fn cylinder_tip_makes_a_flat_deposit_plateau() {
    let mut session = grid_session(16, 0.25, 0.0);
    session.set_brush_tip(TipStamp::Cylinder);
    assert!(
        !session
            .dab(&centered_dab(3.5, BrushMode::Deposit, 1.0))
            .is_empty()
    );
    let center = session
        .group_v(session.topology.group_of(grid_vertex(16, 0, 0)))
        .z;
    let plateau = session
        .group_v(session.topology.group_of(grid_vertex(16, 10, 0)))
        .z;
    let rim = session
        .group_v(session.topology.group_of(grid_vertex(16, 13, 0)))
        .z;
    assert!(
        (center - plateau).abs() < 0.025,
        "center={center}, plateau={plateau}"
    );
    assert!(plateau > rim + 0.02, "plateau={plateau}, rim={rim}");
}

#[test]
fn sculpt_dab_preserves_split_shading_normals_on_a_cube_crease() {
    let mut session = cube_crease_session();
    let top_corner = 2;
    let side_corner = 6;
    assert_eq!(
        session.topology.group_of(top_corner),
        session.topology.group_of(side_corner),
        "the two face corners share one welded sculpt position"
    );
    session.start_stroke();
    let changed = session.dab(&Dab {
        center: DVec3::new(0.0, 0.0, 1.0),
        radius: 2.5,
        strength: 0.8,
        view: DVec3::new(0.0, 0.0, -1.0),
        mode: BrushMode::Deposit,
    });
    assert!(!changed.is_empty(), "the cube crease accepts the dab");

    let normals = session.normals();
    let top = Vec3::from_slice(&normals[top_corner as usize * 3..top_corner as usize * 3 + 3]);
    let side = Vec3::from_slice(&normals[side_corner as usize * 3..side_corner as usize * 3 + 3]);
    assert!(top.dot(Vec3::Z) > 0.7, "top normal was {top:?}");
    assert!(side.dot(Vec3::Y) > 0.7, "side normal was {side:?}");
    assert!(
        top.dot(side) < 0.6,
        "crease normals were {top:?} and {side:?}"
    );
    let record = session.end_stroke();
    let top_slot = record
        .normal_indices
        .iter()
        .position(|&vertex| vertex == top_corner)
        .expect("the moved top corner has a display-normal record");
    assert_eq!(
        &record.normal_values[top_slot * 3..top_slot * 3 + 3],
        &top.to_array()
    );
}

#[test]
fn non_finite_dab_input_is_refused_without_geometry_changes() {
    let mut session = grid_session(4, 1.0, 0.0);
    let original_verts = session.verts.clone();
    let original_faces = session.faces().to_vec();
    let base = centered_dab(2.0, BrushMode::Deposit, 1.0);
    for invalid in [
        Dab {
            center: DVec3::splat(f64::NAN),
            ..base
        },
        Dab {
            view: DVec3::new(f64::INFINITY, 0.0, 0.0),
            ..base
        },
        Dab {
            radius: f64::INFINITY,
            ..base
        },
        Dab {
            strength: f64::NAN,
            ..base
        },
    ] {
        assert!(session.dab(&invalid).is_empty());
        assert_eq!(session.verts, original_verts);
        assert_eq!(session.faces(), original_faces);
    }
}

#[test]
fn zero_or_overflowing_view_is_refused_even_with_a_current_seed() {
    let base = centered_dab(2.0, BrushMode::Deposit, 1.0);
    let mut session = grid_session(4, 1.0, 0.0);
    assert!(!session.dab(&base).is_empty(), "the setup dab must land");
    let original_verts = session.verts.clone();
    let original_faces = session.faces().to_vec();
    for view in [DVec3::ZERO, DVec3::splat(f64::MAX)] {
        let invalid = Dab { view, ..base };
        assert!(session.dab(&invalid).is_empty());
        assert_eq!(session.verts, original_verts);
        assert_eq!(session.faces(), original_faces);
    }
}

#[test]
fn non_positive_radius_or_strength_is_refused_without_geometry_changes() {
    let mut session = grid_session(4, 1.0, 0.0);
    let original_verts = session.verts.clone();
    let original_faces = session.faces().to_vec();
    let base = centered_dab(2.0, BrushMode::Deposit, 1.0);
    for invalid in [
        Dab {
            radius: 0.0,
            ..base
        },
        Dab {
            radius: -1.0,
            ..base
        },
        Dab {
            strength: 0.0,
            ..base
        },
        Dab {
            strength: -0.5,
            ..base
        },
    ] {
        assert!(session.dab(&invalid).is_empty());
        assert_eq!(session.verts, original_verts);
        assert_eq!(session.faces(), original_faces);
    }
}

#[test]
fn rejected_dab_clears_previous_footprint() {
    let mut session = grid_session(4, 1.0, 0.0);
    let moved = session.dab(&centered_dab(2.0, BrushMode::Deposit, 1.0));
    assert!(!moved.is_empty(), "the setup dab must move the surface");
    assert!(!session.region_points.is_empty());
    assert!(!session.dab_groups.is_empty());
    let invalid = Dab {
        radius: 0.0,
        ..centered_dab(2.0, BrushMode::Deposit, 1.0)
    };
    assert!(session.dab(&invalid).is_empty());
    assert!(
        session.region_points.is_empty(),
        "a rejected dab must clear the previous footprint"
    );
    assert!(
        session.dab_groups.is_empty(),
        "a rejected dab must clear the previous group list"
    );
}

#[test]
fn add_dose_tracks_elapsed_brush_time_and_caps_a_stall() {
    let center = grid_vertex(8, 0, 0);
    let dab = centered_dab(1.0, BrushMode::Deposit, 0.25);
    let mut half = grid_session(8, 0.5, 0.0);
    let mut full = grid_session(8, 0.5, 0.0);
    let mut delayed = grid_session(8, 0.5, 0.0);
    for session in [&mut half, &mut full, &mut delayed] {
        session.set_remesh_armed(false);
    }
    half.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS * 0.5);
    full.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
    delayed.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS * 4.0);
    let _ = half.dab(&dab);
    let _ = full.dab(&dab);
    let _ = delayed.dab(&dab);
    let half_lift = half.group_v(half.topology.group_of(center)).z;
    let full_lift = full.group_v(full.topology.group_of(center)).z;
    let delayed_lift = delayed.group_v(delayed.topology.group_of(center)).z;
    assert!(half_lift > 0.0 && full_lift > half_lift);
    assert!((full_lift / half_lift - 2.0).abs() < 0.08);
    assert_eq!(delayed_lift, full_lift, "a stall is capped at one dose");
}

#[test]
fn travel_shares_one_time_dose_over_its_average_stamp() {
    let center = grid_vertex(8, 0, 0);
    let radius = 1.0;
    let strength = 0.25;
    let mut stationary = grid_session(8, 0.5, 0.0);
    stationary.set_remesh_armed(false);
    stationary.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
    let _ = stationary.dab(&centered_dab(radius, BrushMode::Deposit, strength));
    let stationary_lift = stationary.group_v(stationary.topology.group_of(center)).z;

    let mut traveling = grid_session(8, 0.5, 0.0);
    traveling.start_stroke();
    traveling.set_remesh_armed(false);
    traveling.set_dab_elapsed_ms(0.0);
    let first = traveling.dab_at_ray(ray_step!(
        DVec3::new(-1.5, 0.0, 4.0),
        -DVec3::Z,
        radius,
        strength,
        BrushMode::Deposit,
        false,
    ));
    assert!(first.complete && first.hit.is_some());
    traveling.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
    let swept = traveling.dab_at_ray(ray_step!(
        DVec3::new(1.5, 0.0, 4.0),
        -DVec3::Z,
        radius,
        strength,
        BrushMode::Deposit,
        false,
    ));
    assert!(swept.complete && swept.hit.is_some());
    let traveled_lift = traveling.group_v(traveling.topology.group_of(center)).z;
    let peak_stamp = traveling
        .weights
        .iter()
        .map(|&(_, weight)| weight)
        .fold(0.0, f64::max);
    assert!(traveled_lift > 0.0);
    assert!(traveled_lift < stationary_lift);
    assert!(peak_stamp > 0.0 && peak_stamp <= 1.0 + 1e-12);
}

#[test]
fn zero_or_invalid_brush_time_does_not_displace_the_surface() {
    for mode in [
        BrushMode::Deposit,
        BrushMode::Erode,
        BrushMode::Smooth,
        BrushMode::Relax,
        BrushMode::Flatten,
    ] {
        let dab = centered_dab(1.0, mode, 0.8);
        for elapsed in [0.0, f64::NAN, f64::INFINITY] {
            let mut session = grid_session(8, 0.5, 1.0);
            session.set_remesh_armed(false);
            let before = session.verts.clone();
            session.set_dab_elapsed_ms(elapsed);
            let moved = session.dab(&dab);
            assert!(moved.is_empty(), "{mode:?} moved with elapsed={elapsed}");
            assert_eq!(session.verts, before, "{mode:?} changed coordinates");
        }
    }
}

#[test]
fn add_remove_amplitude_is_radius_relative_and_time_scaled() {
    let radius = 2.5;
    let strength = 0.8;
    let center = grid_vertex(5, 0, 0);
    let lift_of = |session: &SculptSession| session.group_v(session.topology.group_of(center)).z;

    let mut full = grid_session(5, 0.5, 0.0);
    let _ = full.dab(&centered_dab(radius, BrushMode::Deposit, strength));
    let expected = layer_depth_mm(radius, strength);
    let full_lift = lift_of(&full);
    assert!(
        full_lift > 0.0 && full_lift <= expected + 1e-6,
        "full dose lifted {full_lift}, expected at most {expected}"
    );

    let mut half_radius = grid_session(5, 0.5, 0.0);
    let _ = half_radius.dab(&centered_dab(radius * 0.5, BrushMode::Deposit, strength));
    let radius_ratio = lift_of(&half_radius) / full_lift;
    assert!(
        (0.35..=0.65).contains(&radius_ratio),
        "half radius lifted {radius_ratio} of the full lift"
    );

    let mut erode = grid_session(5, 0.5, 0.0);
    let _ = erode.dab(&centered_dab(radius, BrushMode::Erode, strength));
    let erode_ratio = -lift_of(&erode) / full_lift;
    assert!(
        (0.75..=1.25).contains(&erode_ratio),
        "Remove cut {erode_ratio} of the Add lift"
    );

    let mut half_dose = grid_session(5, 0.5, 0.0);
    half_dose.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS * 0.5);
    let _ = half_dose.dab(&centered_dab(radius, BrushMode::Deposit, strength));
    let dose_ratio = lift_of(&half_dose) / full_lift;
    assert!(
        (0.3..=0.7).contains(&dose_ratio),
        "half brush time lifted {dose_ratio} of the full lift"
    );
}

#[test]
fn clay_denoise_ignores_scratch_from_an_earlier_dab() {
    let dab = centered_dab(2.0, BrushMode::Deposit, 1.0);
    let mut clean = grid_session(8, 0.5, 0.0);
    let mut dirty = grid_session(8, 0.5, 0.0);
    dirty.denoise_amount.fill(1000.0);
    assert!(!clean.dab(&dab).is_empty());
    assert!(!dirty.dab(&dab).is_empty());
    assert_eq!(dirty.verts, clean.verts);
}
