//! Shared sculpt-session mesh fixtures and assertions for kernel tests.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::sculpt_session::kernel::*;

macro_rules! ray_step {
    ($origin:expr, $dir:expr, $radius:expr, $strength:expr, $mode:expr, $hold:expr $(,)?) => {
        crate::BrushStep {
            origin: $origin,
            dir: $dir,
            radius: $radius,
            strength: $strength,
            mode: $mode,
            hold: $hold,
        }
    };
}
pub(super) use ray_step;

/// Square XY grid of `half_cells` cells from center to edge with one center
/// vertex raised by `spike_height`.
pub(super) fn grid_session(half_cells: usize, spacing: f64, spike_height: f64) -> SculptSession {
    grid_session_with_offset_spike(half_cells, spacing, spike_height, 0)
}

pub(super) fn grid_session_with_offset_spike(
    half_cells: usize,
    spacing: f64,
    spike_height: f64,
    spike_offset_x: isize,
) -> SculptSession {
    let side = half_cells * 2 + 1;
    let spike_x = half_cells as isize + spike_offset_x;
    let mut verts = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            let px = (x as f64 - half_cells as f64) * spacing;
            let py = (y as f64 - half_cells as f64) * spacing;
            let height = if x as isize == spike_x && y == half_cells {
                spike_height
            } else {
                0.0
            };
            verts.extend_from_slice(&[px as f32, py as f32, height as f32]);
        }
    }
    let mut tris = Vec::with_capacity((side - 1) * (side - 1) * 6);
    let index = |x: usize, y: usize| (y * side + x) as u32;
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
    SculptSession::new(verts, tris).expect("valid mesh fixture")
}

/// Wavy sheet in the XY plane for brush tests on non-planar geometry.
pub(super) fn irregular_sheet_session() -> SculptSession {
    let side = 17;
    let spacing = 0.8;
    let mut verts = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            let px = (x as f64 - (side as f64 - 1.0) * 0.5) * spacing;
            let py = (y as f64 - (side as f64 - 1.0) * 0.5) * spacing;
            let height = 0.18 * (0.9 * px).sin() * (0.7 * py).cos() + 0.01 * px * py;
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
    SculptSession::new(verts, tris).expect("valid mesh fixture")
}

pub(super) fn assert_live_normal_buffers_match(
    session: &SculptSession,
    expected_brush: &[f32],
    expected_display: &[f32],
    context: &str,
) {
    let mut live = vec![false; session.vertex_count()];
    for &vertex in session.tris.iter().take(session.live_tris as usize * 3) {
        live[vertex as usize] = true;
    }
    for (vertex, is_live) in live.into_iter().enumerate() {
        if !is_live {
            continue;
        }
        let offset = vertex * 3;
        assert_eq!(
            &expected_brush[offset..offset + 3],
            &session.brush_normals[offset..offset + 3],
            "{context}: brush normal at live vertex {vertex}"
        );
        assert_eq!(
            &expected_display[offset..offset + 3],
            &session.display_normals[offset..offset + 3],
            "{context}: display normal at live vertex {vertex}"
        );
    }
}

/// Square XY grid whose height is `slope * x`.
pub(super) fn tilted_grid_session(half_cells: usize, spacing: f64, slope: f64) -> SculptSession {
    let side = half_cells * 2 + 1;
    let mut verts = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            let px = (x as f64 - half_cells as f64) * spacing;
            let py = (y as f64 - half_cells as f64) * spacing;
            verts.extend_from_slice(&[px as f32, py as f32, (px * slope) as f32]);
        }
    }
    let mut tris = Vec::with_capacity((side - 1) * (side - 1) * 6);
    let index = |x: usize, y: usize| (y * side + x) as u32;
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
    SculptSession::new(verts, tris).expect("valid mesh fixture")
}

/// Closed slab with its top layer on the origin plane and vertical rim walls.
pub(super) fn closed_slab_session(
    half_cells: usize,
    spacing: f64,
    thickness: f64,
) -> SculptSession {
    let side = half_cells * 2 + 1;
    let mut verts = Vec::with_capacity(2 * side * side * 3);
    for layer in 0..2 {
        let z = if layer == 0 { -thickness } else { 0.0 };
        for y in 0..side {
            for x in 0..side {
                let px = (x as f64 - half_cells as f64) * spacing;
                let py = (y as f64 - half_cells as f64) * spacing;
                verts.extend_from_slice(&[px as f32, py as f32, z as f32]);
            }
        }
    }
    let index =
        |layer: usize, x: usize, y: usize| -> u32 { (layer * side * side + y * side + x) as u32 };
    let mut tris = Vec::new();
    for y in 0..side - 1 {
        for x in 0..side - 1 {
            let (ba, bb, bc, bd) = (
                index(0, x, y),
                index(0, x + 1, y),
                index(0, x, y + 1),
                index(0, x + 1, y + 1),
            );
            let (ta, tb, tc, td) = (
                index(1, x, y),
                index(1, x + 1, y),
                index(1, x, y + 1),
                index(1, x + 1, y + 1),
            );
            // Top faces point out of +Z and bottom faces out of -Z.
            tris.extend_from_slice(&[ta, tb, td, ta, td, tc]);
            tris.extend_from_slice(&[ba, bd, bb, ba, bc, bd]);
        }
    }
    for x in 0..side - 1 {
        let (a, b, c, d) = (
            index(0, x, 0),
            index(0, x + 1, 0),
            index(1, x + 1, 0),
            index(1, x, 0),
        );
        tris.extend_from_slice(&[a, b, c, a, c, d]);
        let (a, b, c, d) = (
            index(0, x + 1, side - 1),
            index(0, x, side - 1),
            index(1, x, side - 1),
            index(1, x + 1, side - 1),
        );
        tris.extend_from_slice(&[a, b, c, a, c, d]);
    }
    for y in 0..side - 1 {
        let (a, b, c, d) = (
            index(0, 0, y + 1),
            index(0, 0, y),
            index(1, 0, y),
            index(1, 0, y + 1),
        );
        tris.extend_from_slice(&[a, b, c, a, c, d]);
        let (a, b, c, d) = (
            index(0, side - 1, y),
            index(0, side - 1, y + 1),
            index(1, side - 1, y + 1),
            index(1, side - 1, y),
        );
        tris.extend_from_slice(&[a, b, c, a, c, d]);
    }
    SculptSession::new(verts, tris).expect("valid mesh fixture")
}

/// Raw vertex id at cell offset `(x, y)` from the grid center.
pub(super) fn grid_vertex(half_cells: usize, x: usize, y: usize) -> u32 {
    ((y + half_cells) * (half_cells * 2 + 1) + x + half_cells) as u32
}

pub(super) fn four_by_four_grid_mesh() -> (Vec<f32>, Vec<u32>) {
    let mut verts = Vec::new();
    let mut tris = Vec::new();
    for y in 0..4 {
        for x in 0..4 {
            verts.extend_from_slice(&[x as f32, y as f32, 0.0]);
        }
    }
    for y in 0..3 {
        for x in 0..3 {
            let a = y * 4 + x;
            tris.extend_from_slice(&[a, a + 1, a + 5, a, a + 5, a + 4]);
        }
    }
    (verts, tris)
}

/// Two perpendicular square faces sharing one welded edge, forming a cube crease.
pub(super) fn cube_crease_session() -> SculptSession {
    let faces = [
        [
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, 1.0],
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, 1.0],
        ],
        [
            [-1.0, 1.0, -1.0],
            [-1.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, -1.0],
        ],
    ];
    let mut verts = Vec::with_capacity(24);
    let mut tris = Vec::with_capacity(12);
    for (face_index, face) in faces.into_iter().enumerate() {
        verts.extend(face.into_iter().flatten());
        let base = (face_index * 4) as u32;
        tris.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    SculptSession::new(verts, tris).expect("valid mesh fixture")
}

pub(super) fn centered_dab(radius: f64, mode: BrushMode, strength: f64) -> Dab {
    Dab {
        center: DVec3::ZERO,
        radius,
        strength,
        view: DVec3::new(0.0, 0.0, -1.0),
        mode,
    }
}

/// Signed height of `center_vertex` above its one-ring mean along Z, in millimeters.
pub(super) fn center_curvature(session: &SculptSession, center_vertex: u32) -> f64 {
    let group = session.topology.group_of(center_vertex);
    let neighbors = session.topology.neighbors(group);
    let neighbor_mean = neighbors
        .iter()
        .map(|&neighbor| session.group_v(neighbor).z)
        .sum::<f64>()
        / neighbors.len() as f64;
    session.group_v(group).z - neighbor_mean
}

pub(super) fn select_all(session: &mut SculptSession) {
    session.region_points = (0..session.topology.group_count() as u32)
        .filter(|&group| session.group_is_live(group))
        .map(|group| SurfacePoint {
            group,
            distance: 0.0,
        })
        .collect();
    session.snapshot_region();
}

/// Check the triangle, neighbor, incident-triangle and edge rows against the raw index buffer.
pub(super) fn assert_rows(session: &SculptSession) {
    let faces: Vec<[u32; 3]> = session
        .tris
        .as_chunks::<3>()
        .0
        .iter()
        .map(|face| (*face).map(|v| session.topology.group_of(v)))
        .collect();
    assert_eq!(session.live_tris as usize, faces.len());
    for (id, face) in faces.iter().enumerate() {
        assert_eq!(session.topology.triangle(id as u32), Some(*face));
    }
    for group in 0..session.topology.group_count() as u32 {
        let incident: BTreeSet<u32> = faces
            .iter()
            .enumerate()
            .filter(|(_, face)| face.contains(&group))
            .map(|(id, _)| id as u32)
            .collect();
        assert_eq!(
            session
                .topology
                .incident_triangles(group)
                .iter()
                .copied()
                .collect::<BTreeSet<_>>(),
            incident
        );
        let neighbors: BTreeSet<u32> = incident
            .iter()
            .flat_map(|&id| faces[id as usize])
            .filter(|&corner| corner != group)
            .collect();
        assert_eq!(
            session
                .topology
                .neighbors(group)
                .iter()
                .copied()
                .collect::<BTreeSet<_>>(),
            neighbors
        );
        // Include absent edges: stale rows must be empty after a collapse/flip.
        for other in 0..session.topology.group_count() as u32 {
            if other == group {
                continue;
            }
            let expected: BTreeSet<u32> = incident
                .iter()
                .copied()
                .filter(|&id| faces[id as usize].contains(&other))
                .collect();
            assert_eq!(
                session
                    .topology
                    .edge_triangles(group, other)
                    .iter()
                    .copied()
                    .collect::<BTreeSet<_>>(),
                expected,
                "edge {group}-{other}"
            );
        }
    }
}

/// Square, vertical-walled post sheet. Returns the session and the raw vertex ids
/// of the rim and center.
pub(super) fn post_session(
    half: isize,
    post: isize,
    spacing: f64,
    height: f64,
) -> (SculptSession, u32, u32) {
    fn vertex(
        ids: &mut HashMap<(isize, isize, bool), u32>,
        verts: &mut Vec<f32>,
        key: (isize, isize, bool),
        spacing: f64,
        height: f64,
    ) -> u32 {
        *ids.entry(key).or_insert_with(|| {
            let (i, j, top) = key;
            let z = if top { height } else { 0.0 };
            let id = (verts.len() / 3) as u32;
            verts.extend_from_slice(&[
                (i as f64 * spacing) as f32,
                (j as f64 * spacing) as f32,
                z as f32,
            ]);
            id
        })
    }
    let inside = |i: isize, j: isize| (-post..post).contains(&i) && (-post..post).contains(&j);
    let mut ids = HashMap::new();
    let mut verts = Vec::new();
    let mut tris = Vec::new();
    for j in -half..half {
        for i in -half..half {
            let top = inside(i, j);
            let a = vertex(&mut ids, &mut verts, (i, j, top), spacing, height);
            let b = vertex(&mut ids, &mut verts, (i + 1, j, top), spacing, height);
            let c = vertex(&mut ids, &mut verts, (i, j + 1, top), spacing, height);
            let d = vertex(&mut ids, &mut verts, (i + 1, j + 1, top), spacing, height);
            tris.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    let mut walls = Vec::new();
    for k in -post..post {
        walls.push(((k, -post), (k + 1, -post), (0.0, -1.0)));
        walls.push(((k + 1, post), (k, post), (0.0, 1.0)));
        walls.push(((-post, k + 1), (-post, k), (-1.0, 0.0)));
        walls.push(((post, k), (post, k + 1), (1.0, 0.0)));
    }
    for (p, q, outward) in walls {
        let bp = vertex(&mut ids, &mut verts, (p.0, p.1, false), spacing, height);
        let bq = vertex(&mut ids, &mut verts, (q.0, q.1, false), spacing, height);
        let tp = vertex(&mut ids, &mut verts, (p.0, p.1, true), spacing, height);
        let tq = vertex(&mut ids, &mut verts, (q.0, q.1, true), spacing, height);
        let (dx, dy) = ((q.0 - p.0) as f64, (q.1 - p.1) as f64);
        let facing = dy * outward.0 - dx * outward.1;
        if facing >= 0.0 {
            tris.extend_from_slice(&[bp, bq, tq, bp, tq, tp]);
        } else {
            tris.extend_from_slice(&[bp, tq, bq, bp, tp, tq]);
        }
    }
    let rim = ids[&(post, 0, true)];
    let centre = ids[&(0, 0, true)];
    let session = SculptSession::new(verts, tris).expect("valid post fixture");
    (session, rim, centre)
}

/// Full-dose Smooth dabs at a wide radius, enough to trigger live remeshing.
pub(super) fn run_long_remesh_stroke(session: &mut SculptSession) {
    session.start_stroke();
    let dab = centered_dab(12.0, BrushMode::Smooth, 0.5);
    for _ in 0..12 {
        let _ = session.dab(&dab);
    }
}

/// Upward-facing and manifold check for a flat sheet in the XY plane; also bounds
/// every edge loosely around `target`, the remesh edge length in millimeters.
pub(super) fn assert_flat_sheet_invariants(session: &SculptSession, target: f64) {
    let mut edges: BTreeMap<(u32, u32), (usize, i32)> = BTreeMap::new();
    let mut min_edge = f64::INFINITY;
    let mut max_edge = 0.0_f64;
    for face in session.faces().as_chunks::<3>().0 {
        let [a, b, c] = *face;
        assert!(a != b && b != c && c != a);
        let points = [
            session.group_v(session.topology.group_of(a)),
            session.group_v(session.topology.group_of(b)),
            session.group_v(session.topology.group_of(c)),
        ];
        let normal = (points[1] - points[0]).cross(points[2] - points[0]);
        assert!(normal.length() > 1e-8, "a live triangle is degenerate");
        assert!(normal.z > 0.0, "a live triangle is inverted");
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let (key, direction) = if from < to {
                ((from, to), 1)
            } else {
                ((to, from), -1)
            };
            let edge = (session.group_v(session.topology.group_of(from))
                - session.group_v(session.topology.group_of(to)))
            .length();
            min_edge = min_edge.min(edge);
            max_edge = max_edge.max(edge);
            let incidence = edges.entry(key).or_default();
            incidence.0 += 1;
            incidence.1 += direction;
        }
    }
    assert!(
        edges
            .values()
            .all(|&(count, direction)| count <= 2 && (count == 1 || direction == 0))
    );
    let policy = RemeshPolicy::standard();
    assert!(
        min_edge >= target * policy.collapse_hysteresis * 0.3,
        "short edge {min_edge} fell below the remesh band"
    );
    assert!(
        max_edge <= target * policy.split_hysteresis * 1.5,
        "long edge {max_edge} exceeded the remesh band"
    );
}
