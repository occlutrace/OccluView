//! Raycast and ray-walk tests for sculpt sessions.

use super::fixtures::*;
use crate::SculptRayConstraints;
use crate::sculpt_session::kernel::*;

#[test]
fn dab_snapshot_survives_scratch_traversal_and_relocates_raycast() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    session.start_stroke();
    select_all(&mut session);
    for group in 0..3 {
        let before = session.group_v(group);
        session.write_group_position(group, before + DVec3::new(10.0, 0.0, 0.0));
    }
    let _ = session.collect_normal_scope(&[0, 1, 2]);
    assert_eq!(session.pre_group(0), DVec3::ZERO);
    assert!(!session.after_dab_maintenance().is_empty());
    assert!(
        session
            .raycast(DVec3::new(10.2, 0.2, 1.0), DVec3::new(0.0, 0.0, -1.0))
            .is_some()
    );
    assert!(
        session
            .raycast(DVec3::new(0.2, 0.2, 1.0), DVec3::new(0.0, 0.0, -1.0))
            .is_none()
    );
}

#[test]
fn long_ray_jump_sweeps_only_its_reachable_tail_and_records_exact_history() {
    let half_cells = 12;
    // The target lies in the jump's reachable tail but outside the previous footprint.
    let target = grid_vertex(half_cells, 1, 0);
    let untouched = grid_vertex(half_cells, 0, 0);
    let radius = 1.0;
    let strength = 1.0;
    let mut endpoint_only = grid_session_with_offset_spike(half_cells, 0.5, 0.5, 1);
    let target_group = endpoint_only.topology.group_of(target);
    let initial_target = endpoint_only.group_v(target_group);
    endpoint_only.start_stroke();
    endpoint_only.set_remesh_armed(false);
    let endpoint = endpoint_only.dab_at_ray(ray_step!(
        DVec3::new(4.0, 0.0, 4.0),
        -DVec3::Z,
        radius,
        strength,
        BrushMode::Deposit,
        false,
    ));
    assert!(endpoint.complete && endpoint.hit.is_some());
    assert_eq!(endpoint_only.group_v(target_group), initial_target);

    let mut session = grid_session_with_offset_spike(half_cells, 0.5, 0.5, 1);
    let original_verts = session.verts.clone();
    let original_tris = session.tris.clone();
    let target_group = session.topology.group_of(target);
    let untouched_group = session.topology.group_of(untouched);
    session.start_stroke();
    // Disable remeshing so the assertion isolates the ray path's dose.
    session.set_remesh_armed(false);
    let first = session.dab_at_ray(ray_step!(
        DVec3::new(-4.0, 0.0, 4.0),
        -DVec3::Z,
        radius,
        strength,
        BrushMode::Deposit,
        false,
    ));
    assert!(first.complete && first.hit.is_some());
    let jump = session.dab_at_ray(ray_step!(
        DVec3::new(4.0, 0.0, 4.0),
        -DVec3::Z,
        radius,
        strength,
        BrushMode::Deposit,
        false,
    ));
    assert!(jump.complete && jump.hit.is_some());

    let target_after = session.group_v(target_group);
    assert!(
        target_after.z > initial_target.z + 1e-3,
        "reachable tail did not touch the spike: {target_after:?}"
    );
    assert_eq!(
        session.group_v(untouched_group).z,
        0.0,
        "the long gap before the reachable tail must not be caught up"
    );
    let record = session.end_stroke();
    assert!(record.indices.contains(&target));
    let after_verts = session.verts.clone();
    let after_tris = session.tris.clone();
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
}

#[test]
fn raycast_interpolates_the_display_normals_across_a_face() {
    let verts = vec![
        0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 1.0,
    ];
    let mut session =
        SculptSession::new(verts, vec![0, 1, 2, 1, 0, 3]).expect("valid mesh fixture");
    let (hit, normal) = session
        .raycast(DVec3::new(0.2, 0.2, 1.0), -DVec3::Z)
        .expect("the ray hits the front face");
    // Barycentric weights of the hit at (0.2, 0.2) in the unit right triangle.
    let expected =
        (session.display_n(0) * 0.6 + session.display_n(1) * 0.2 + session.display_n(2) * 0.2)
            .normalize_or_zero();
    assert!((hit - DVec3::new(0.2, 0.2, 0.0)).length() < 1e-12);
    assert!((normal - expected).length() < 1e-12);
    assert!(normal.y > 0.1, "the shading normal was {normal:?}");
}

#[test]
fn stroke_ray_uses_welded_normals_while_public_ray_keeps_the_crease() {
    let mut session = cube_crease_session();
    let origin = DVec3::new(0.8, 0.8, 3.0);
    let direction = -DVec3::Z;
    let (display_hit, display_normal) = session
        .raycast(origin, direction)
        .expect("the public ray hits the top face");
    let triangle = session.hit_triangle.expect("public hit records its face");
    let corners = session.topology.triangle(triangle).expect("face is live");
    let (a, b, c) = (
        session.group_v(corners[0]),
        session.group_v(corners[1]),
        session.group_v(corners[2]),
    );
    let face = (b - a).cross(c - a);
    let area_squared = face.length_squared();
    let wa = (c - b).cross(display_hit - b).dot(face) / area_squared;
    let wb = (a - c).cross(display_hit - c).dot(face) / area_squared;
    let wc = 1.0 - wa - wb;
    let raw = &session.tris[triangle as usize * 3..triangle as usize * 3 + 3];
    let expected_display = (session.display_n(raw[0]) * wa
        + session.display_n(raw[1]) * wb
        + session.display_n(raw[2]) * wc)
        .normalize_or_zero();
    let expected_brush = (session.group_n(corners[0]) * wa
        + session.group_n(corners[1]) * wb
        + session.group_n(corners[2]) * wc)
        .normalize_or_zero();
    let (brush_hit, brush_normal) = session
        .raycast_visible_for_brush(origin, direction, SculptRayConstraints::default())
        .expect("the stroke ray hits the top face");

    assert!((display_hit - brush_hit).length() < 1e-12);
    assert!((display_normal - expected_display).length() < 1e-12);
    assert!((brush_normal - expected_brush).length() < 1e-12);
    assert!(display_normal.dot(DVec3::Z) > 0.99);
    assert!(brush_normal.dot(display_normal) < 0.95);

    session.start_stroke();
    session.set_remesh_armed(false);
    let stroke = session.dab_at_ray(ray_step!(
        origin,
        direction,
        2.5,
        0.2,
        BrushMode::Deposit,
        false,
    ));
    let (_, returned_normal) = stroke.hit.expect("the stroke still returns its ray hit");
    let (_, current_brush_normal) = session
        .raycast_visible_for_brush(origin, direction, SculptRayConstraints::default())
        .expect("the stroke ray remains on the edited surface");
    let (_, current_display_normal) = session
        .raycast(origin, direction)
        .expect("the public display ray remains available");
    assert!((returned_normal - current_brush_normal).length() < 1e-12);
    assert!(current_display_normal.dot(current_brush_normal) < 0.95);
}

#[test]
fn breaking_ray_continuity_keeps_the_current_stroke_open() {
    let mut session = grid_session(8, 0.5, 0.0);
    session.start_stroke();
    let result = session.dab_at_ray(ray_step!(
        DVec3::new(0.0, 0.0, 2.0),
        -DVec3::Z,
        1.5,
        0.2,
        BrushMode::Deposit,
        false,
    ));
    assert!(result.complete);
    assert!(result.hit.is_some());
    assert!(session.stroke_path.is_some());
    assert!(!session.stroke_indices.is_empty());

    session.break_stroke_path();

    assert!(session.stroke_path.is_none());
    assert!(session.dab_path.is_empty());
    assert!(!session.stroke_indices.is_empty());
    assert!(session.remesh_is_armed());
    assert!(!session.end_stroke().indices.is_empty());
}
