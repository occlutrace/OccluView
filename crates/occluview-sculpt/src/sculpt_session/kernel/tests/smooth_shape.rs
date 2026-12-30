//! Smooth tests on ridges, grooves, bumps and sheared patches: broad shape stays, narrow relief goes.

use super::fixtures::*;
use super::smooth_relax::smooth_dab_at;
use crate::sculpt_session::kernel::*;

fn ridge_groove_session(amplitude: f64) -> SculptSession {
    let half = 12usize;
    let spacing = 0.2f64;
    let side = half * 2 + 1;
    let mut verts = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            let px = (x as f64 - half as f64) * spacing;
            let py = (y as f64 - half as f64) * spacing;
            let height = amplitude
                * (px * std::f64::consts::TAU / 1.5).cos()
                * (-(px * px + py * py) / (2.0 * 0.7 * 0.7)).exp();
            verts.extend_from_slice(&[px as f32, py as f32, height as f32]);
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
    SculptSession::new(verts, tris).expect("valid ridge and groove fixture")
}

pub(super) fn sheared_sheet_session(amplitude: f64) -> SculptSession {
    let half = 14usize;
    let spacing = 0.15f64;
    let side = half * 2 + 1;
    let normalizer = 1.36_f64.sqrt();
    let mut verts = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            let px = (x as f64 - half as f64) * spacing;
            let py = (y as f64 - half as f64) * spacing;
            let u = (px + 0.6 * py) / normalizer;
            let v = (-0.6 * px + py) / normalizer;
            let height = amplitude
                * (u * std::f64::consts::TAU / 1.8).sin()
                * (-(u * u) / (2.0 * 0.55 * 0.55) - (v * v) / (2.0 * 0.55 * 0.55)).exp();
            let sheared = px + 0.1 * height;
            verts.extend_from_slice(&[sheared as f32, py as f32, height as f32]);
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
    SculptSession::new(verts, tris).expect("valid sheared fixture")
}

fn bump_sheet_session() -> SculptSession {
    let half = 14usize;
    let spacing = 0.15f64;
    let side = half * 2 + 1;
    let mut verts = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            let px = (x as f64 - half as f64) * spacing;
            let py = (y as f64 - half as f64) * spacing;
            let height = 0.8 * (-(px * px + py * py) / (2.0 * 0.5 * 0.5)).exp();
            verts.extend_from_slice(&[px as f32, py as f32, height as f32]);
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
    SculptSession::new(verts, tris).expect("valid bump fixture")
}

fn face_normal(session: &SculptSession, face: u32) -> Option<DVec3> {
    let corners = session.topology.triangle(face)?;
    let [a, b, c] = corners.map(|group| session.group_v(group));
    let normal = (b - a).cross(c - a);
    (normal.length_squared() > 1e-24).then_some(normal.normalize_or_zero())
}

fn neighbour_face_angles(session: &SculptSession) -> Vec<f64> {
    let mut angles = Vec::new();
    for face in 0..session.topology.triangle_len() {
        let Some(corners) = session.topology.triangle(face) else {
            continue;
        };
        let Some(normal) = face_normal(session, face) else {
            continue;
        };
        for (corner, &a) in corners.iter().enumerate() {
            let b = corners[(corner + 1) % 3];
            let edge = session.topology.edge_triangles(a, b);
            let other = edge.iter().copied().find(|&other| other != face);
            let Some(other) = other else {
                continue;
            };
            if other < face {
                continue;
            }
            let Some(other_normal) = face_normal(session, other) else {
                continue;
            };
            angles.push(normal.dot(other_normal).clamp(-1.0, 1.0).acos());
        }
    }
    angles
}

fn dihedral_spread(session: &SculptSession) -> (f64, f64) {
    let angles = neighbour_face_angles(session);
    let min = angles.iter().copied().fold(f64::INFINITY, f64::min);
    let max = angles.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (max - min, max)
}

fn inner_height_extremes(session: &SculptSession) -> (f64, f64) {
    let mut high = f64::NEG_INFINITY;
    let mut low = f64::INFINITY;
    for group in 0..session.topology.group_count() as u32 {
        let point = session.group_v(group);
        if point.x.hypot(point.y) < 1.2 {
            high = high.max(point.z);
            low = low.min(point.z);
        }
    }
    (high, low)
}

fn assert_no_folded_neighbours(session: &SculptSession) {
    for angle in neighbour_face_angles(session) {
        assert!(
            angle < std::f64::consts::FRAC_PI_2,
            "neighbouring faces folded to {angle} rad"
        );
    }
}

#[test]
fn smooth_settles_a_tall_narrow_ridge_and_a_deep_groove() {
    let mut session = ridge_groove_session(2.5);
    let group = session.topology.group_of(grid_vertex(12, 0, 0));
    let (ridge_before, groove_before) = inner_height_extremes(&session);
    assert!(
        ridge_before > 2.0 && groove_before < -1.0,
        "fixture heights {ridge_before} / {groove_before}"
    );
    session.start_stroke();
    session.set_remesh_armed(false);
    for _ in 0..80 {
        let _ = session.dab(&smooth_dab_at(session.group_v(group), 1.8, 1.0));
    }
    let (ridge_after, groove_after) = inner_height_extremes(&session);
    assert!(
        ridge_after < ridge_before * 0.4,
        "ridge stayed at {ridge_after} mm of {ridge_before} mm"
    );
    assert!(
        groove_after > groove_before * 0.4,
        "groove stayed at {groove_after} mm of {groove_before} mm"
    );
    assert_no_folded_neighbours(&session);
}

#[test]
fn smooth_irons_a_sideways_sheared_patch() {
    let mut session = sheared_sheet_session(2.0);
    let group = session.topology.group_of(grid_vertex(14, 0, 0));
    let (before_spread, before_max) = dihedral_spread(&session);
    assert!(
        before_spread > 0.2 && before_max > 0.1,
        "fixture angle spread {before_spread}, max {before_max}"
    );
    // Remeshing stays armed, as in the app: sideways shear needs it, a height
    // field alone cannot move vertices across the surface.
    session.start_stroke();
    for _ in 0..60 {
        let _ = session.dab(&smooth_dab_at(session.group_v(group), 1.8, 1.0));
    }
    let (after_spread, after_max) = dihedral_spread(&session);
    assert!(
        after_spread < before_spread * 0.25,
        "angle spread stayed {before_spread} -> {after_spread}"
    );
    assert!(
        after_max < std::f64::consts::FRAC_PI_2,
        "neighbouring faces folded at {after_max}"
    );
    assert_no_folded_neighbours(&session);
}

#[test]
fn smooth_never_folds_adjacent_faces_during_a_stroke() {
    let mut session = bump_sheet_session();
    let group = session.topology.group_of(grid_vertex(14, 0, 0));
    session.start_stroke();
    session.set_remesh_armed(false);
    assert_no_folded_neighbours(&session);
    for _ in 0..40 {
        let _ = session.dab(&smooth_dab_at(session.group_v(group), 1.5, 1.0));
        assert_no_folded_neighbours(&session);
    }
}

fn height_grid_session(
    half: usize,
    spacing: f64,
    height: impl Fn(f64, f64) -> f64,
) -> SculptSession {
    let side = half * 2 + 1;
    let mut verts = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            let px = (x as f64 - half as f64) * spacing;
            let py = (y as f64 - half as f64) * spacing;
            let pz = height(px, py);
            verts.extend_from_slice(&[px as f32, py as f32, pz as f32]);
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
    SculptSession::new(verts, tris).expect("valid height grid fixture")
}

#[test]
fn smooth_falloff_moves_the_brush_rim_less_than_its_centre() {
    let half = 16;
    let spacing = 0.25;
    let amplitude = 0.05;
    let mut session = height_grid_session(half, spacing, |x, y| {
        let cell = ((x + y) / spacing).round() as i64;
        if cell & 1 == 0 { amplitude } else { -amplitude }
    });
    let center = session.topology.group_of(grid_vertex(half, 0, 0));
    let rim = session.topology.group_of(grid_vertex(half, 11, 3));
    let center_before = session.group_v(center);
    let rim_before = session.group_v(rim);
    session.start_stroke();
    session.set_remesh_armed(false);
    let _ = session.dab(&smooth_dab_at(center_before, 3.0, 1.0));
    let center_move = (session.group_v(center) - center_before).length();
    let rim_move = (session.group_v(rim) - rim_before).length();
    assert!(
        center_move > 0.01,
        "the centre must move under the brush, moved {center_move} mm"
    );
    assert!(
        rim_move < center_move * 0.25,
        "rim vertex moved {rim_move} mm, centre moved {center_move} mm"
    );
}

#[test]
fn smooth_keeps_a_convex_cap_but_removes_a_narrow_ridge() {
    const HALF: usize = 30;
    const SPACING: f64 = 0.1;
    const BRUSH_RADIUS: f64 = 1.5;
    const CURVATURE_RADIUS: f64 = 3.0;
    const RIDGE_HEIGHT: f64 = 0.4;
    const RIDGE_HALF_WIDTH: f64 = 0.1;

    let cap_height = |x: f64, y: f64| -(x * x + y * y) / (2.0 * CURVATURE_RADIUS);
    let mut cap = height_grid_session(HALF, SPACING, cap_height);
    let cap_top = cap.topology.group_of(grid_vertex(HALF, 0, 0));
    let cap_before = cap.group_v(cap_top);
    cap.start_stroke();
    cap.set_remesh_armed(false);
    for _ in 0..20 {
        let _ = cap.dab(&smooth_dab_at(cap.group_v(cap_top), BRUSH_RADIUS, 1.0));
    }
    let cap_move = (cap.group_v(cap_top) - cap_before).length();
    assert!(
        cap_move < 0.005,
        "a smooth convex cap moved {cap_move} mm at its top"
    );

    let ridged_height =
        |x: f64, y: f64| cap_height(x, y) + RIDGE_HEIGHT * (-(x / RIDGE_HALF_WIDTH).powi(2)).exp();
    let mut ridged = height_grid_session(HALF, SPACING, ridged_height);
    let ridged_top = ridged.topology.group_of(grid_vertex(HALF, 0, 0));
    let ridge_before = ridged.group_v(ridged_top).z - cap_height(0.0, 0.0);
    ridged.start_stroke();
    ridged.set_remesh_armed(false);
    for _ in 0..20 {
        let _ = ridged.dab(&smooth_dab_at(
            ridged.group_v(ridged_top),
            BRUSH_RADIUS,
            1.0,
        ));
    }
    let ridge_after = ridged.group_v(ridged_top).z - cap_height(0.0, 0.0);
    assert!(
        ridge_after.abs() < ridge_before.abs() * 0.5,
        "ridge stayed at {ridge_after} mm of {ridge_before} mm"
    );
}
