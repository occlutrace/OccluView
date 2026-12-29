//! Brush mode, falloff, invalid input, dose and amplitude dab tests.

use glam::Vec3;

use super::super::fixtures::*;
use crate::DWELL_FULL_DOSE_MS;
use crate::sculpt_session::kernel::dose::layer_depth_mm;
use crate::sculpt_session::kernel::*;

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

#[test]
fn knife_bearing_does_not_leak_across_strokes() {
    let half_cells = 6;
    let spacing = 0.4;
    // Row offset 3 puts this vertex 3 * 0.4 = 1.2 mm from the centre along +Y.
    let offset_vertex = grid_vertex(half_cells, 0, 3);

    // Reference: a single knife press with no bearing and no travel. `knife_weight`
    // falls back to an equal-area ball of radius 2.0 * sqrt(0.55) = 1.48324 mm; the
    // press centre is (0.05, 0.02, 0), so the offset is (-0.05, 1.18, 0), 1.18106 mm
    // long. Its stamp weight is (1 - 1.18106 / 1.48324)^2 = 0.041506. With layer depth
    // 2.0 * 0.12 * 1.0 = 0.24 mm and the knife gain 2 the lift is
    // 0.041506 * 0.24 * 2 = 0.019923 mm.
    let mut fresh = grid_session(half_cells, spacing, 0.0);
    fresh.set_brush_tip(TipStamp::Knife);
    fresh.start_stroke();
    fresh.set_remesh_armed(false);
    fresh.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
    let fresh_press = fresh.dab_at_ray(ray_step!(
        DVec3::new(0.05, 0.02, 4.0),
        -DVec3::Z,
        2.0,
        1.0,
        BrushMode::Deposit,
        true,
    ));
    assert!(fresh_press.applied, "the reference press must apply");
    let fresh_group = fresh.topology.group_of(offset_vertex);
    let fresh_z = fresh.group_v(fresh_group).z;
    assert!(
        (fresh_z - 0.019_923).abs() < 0.002,
        "reference press lifted {fresh_z} mm, expected 0.019923 mm"
    );

    // A first stroke sweeps the knife along +X, then is undone so the mesh is flat
    // again. A fresh stroke with no travel and no bearing of its own must behave like
    // the reference press, not like a knife still bearing along the old stroke's X.
    let mut reused = grid_session(half_cells, spacing, 0.0);
    reused.set_brush_tip(TipStamp::Knife);
    reused.start_stroke();
    reused.set_remesh_armed(false);
    let _ = reused.dab_at_ray(ray_step!(
        DVec3::new(-0.8, 0.2, 4.0),
        -DVec3::Z,
        2.0,
        0.3,
        BrushMode::Deposit,
        false,
    ));
    let sweep = reused.dab_at_ray(ray_step!(
        DVec3::new(0.8, 0.2, 4.0),
        -DVec3::Z,
        2.0,
        0.3,
        BrushMode::Deposit,
        false,
    ));
    assert!(
        sweep.applied && sweep.hit.is_some(),
        "the setup stroke must sweep"
    );
    let record = reused.end_stroke();
    assert!(
        record.journal.is_empty(),
        "the setup stroke must not remesh"
    );
    reused
        .restore_topo(&record.indices, &record.before, false, &record.journal)
        .expect("undo restores the flat fixture");
    assert_eq!(
        reused.group_v(reused.topology.group_of(offset_vertex)).z,
        0.0
    );

    reused.start_stroke();
    reused.set_remesh_armed(false);
    reused.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
    let press = reused.dab_at_ray(ray_step!(
        DVec3::new(0.05, 0.02, 4.0),
        -DVec3::Z,
        2.0,
        1.0,
        BrushMode::Deposit,
        true,
    ));
    assert!(press.applied, "the second stroke press must apply");
    let reused_z = reused.group_v(reused.topology.group_of(offset_vertex)).z;
    assert!(
        (reused_z - fresh_z).abs() < 1e-6,
        "a new stroke reused the previous stroke's knife bearing: lifted {reused_z} mm, expected {fresh_z} mm"
    );
}
