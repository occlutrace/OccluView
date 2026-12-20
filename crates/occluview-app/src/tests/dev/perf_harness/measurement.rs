//! Session, repair and hold measurement cases for the performance harness.

use super::*;

#[test]
#[ignore = "perf harness: run with --ignored --nocapture"]
fn perf_session_prepare() {
    let mesh = grid_mesh(150, 150, 1.0);
    let buffers = mesh_edit_buffers_from_mesh(&mesh);
    let start = Instant::now();
    let brush = BrushSession::prepare(&buffers, 1.0).expect("prepare");
    let elapsed = start.elapsed();
    drop(brush);
    println!(
        "perf session-prepare: {} verts took {elapsed:?}",
        mesh.vertices().len()
    );
    assert_perf_ceiling(elapsed, "perf_session_prepare");
}

#[test]
#[ignore = "perf harness: run with --ignored --nocapture"]
fn perf_repair_dirty_tetrahedron() {
    use glam::Vec3;
    use occluview_mesh_edit::RepairOptions;
    let mesh = Mesh::new(
        Some("perf-dirty-tetra".to_string()),
        vec![
            Vertex::at(Vec3::new(0.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 0.0, 1.0)),
        ],
        vec![0, 2, 1, 0, 1, 3, 1, 2, 3, 0, 3, 2, 0, 2, 1],
    )
    .expect("dirty tetra builds");
    let start = Instant::now();
    let result = occluview_mesh_edit::repair_mesh_in_mesh(&mesh, RepairOptions::default());
    let elapsed = start.elapsed();
    assert!(result.is_ok(), "the dirty tetrahedron must repair");
    println!("perf repair-dirty-tetra: took {elapsed:?}");
    assert_perf_ceiling(elapsed, "perf_repair_dirty_tetrahedron");
}

/// A held brush lays an even layer: bounded lift and cut, no pit on the axis.
#[test]
#[ignore = "private scan acceptance: run with OCCLUVIEW_SCULPT_PERF_SCAN"]
fn sculpt_private_scan_hold_lays_an_even_layer() {
    let mesh = private_scan_mesh();
    let source: Vec<Vertex> = mesh.vertices().to_vec();
    let before = surface_edges(&source, mesh.indices());

    let add = held_stroke(&mesh, BrushMode::Add, &before);
    let remove = held_stroke(&mesh, BrushMode::Remove, &before);

    println!(
        "UPPER 4 mm hold 1 s: Add lift={:.4} mm against-axis={:.4} mm, Remove depth={:.4} mm, minted={} / {}, source single-use edges={}",
        add.peak,
        add.deepest,
        remove.deepest,
        add.minted,
        remove.minted,
        before.boundary.len()
    );
    assert!(add.peak > 0.0, "a held Add brush must lift the surface");
    assert!(
        remove.deepest < 0.0,
        "a held Remove brush must lower the surface"
    );
    // A full dose per frame would move the surface several times as far.
    assert!(
        add.peak < 2.5,
        "one second of a 4 mm half-strength Add hold lifted {:.4} mm, past the measured layer",
        add.peak
    );
    assert!(
        remove.deepest > -2.2,
        "one second of a 4 mm half-strength Remove hold cut {:.4} mm deep, past the measured layer",
        remove.deepest
    );
    // The denoise field is clamped to the dab's dose, so only remesh projection
    // moves vertices against the brush.
    assert!(
        add.deepest >= -0.1,
        "a held Add brush dug {:.4} mm against its own axis",
        add.deepest
    );
    assert!(
        remove.peak <= 0.1,
        "a held Remove brush raised {:.4} mm against its own axis",
        remove.peak
    );
}

struct HoldResult {
    /// Farthest displacement along the brush axis, in millimeters.
    peak: f32,
    /// Deepest displacement against the brush axis, in millimeters.
    deepest: f32,
    minted: usize,
}

/// Hold a 4 mm half-strength brush for one second at the 30 ms dwell cadence.
fn held_stroke(mesh: &Mesh, mode: BrushMode, before: &SurfaceEdges) -> HoldResult {
    use glam::Vec3;

    let (center, view) = upper_surface_sample(mesh);
    let radius_mm = 4.0;
    let mut session = session_for(mesh);
    let original: Vec<[f32; 3]> = mesh
        .vertices()
        .iter()
        .map(|vertex| vertex.position)
        .collect();
    let mut stroke = dab(center, radius_mm);
    stroke.strength = 0.5;
    stroke.view_dir = view;
    for index in 0..33 {
        let outcome = session
            .apply_dab_cancellable(
                stroke,
                mode,
                &std::sync::atomic::AtomicBool::new(false),
                crate::sculpt::tool::SculptTip::Ball,
                None,
                crate::sculpt::kernel::test_support::DabDose::dwell(
                    crate::sculpt::tool::HOLD_DAB_INTERVAL_SEC * 1000.0,
                ),
            )
            .expect("an uncancelled dab returns an outcome");
        assert!(outcome.failure.is_none(), "held dab {index} completes");
    }
    let push = -Vec3::from_array(view);
    let shadow = session.shadow.read().expect("shadow lock");
    assert!(
        shadow.len() >= original.len(),
        "a held stroke must not drop vertices"
    );
    let mut peak = f32::MIN;
    let mut deepest = f32::MAX;
    for (vertex, before) in shadow.iter().zip(&original) {
        assert!(
            vertex.position.iter().all(|value| value.is_finite()),
            "the held stroke leaves finite positions"
        );
        let delta = Vec3::from_array(vertex.position) - Vec3::from_array(*before);
        if delta.length() <= 1e-6 {
            continue;
        }
        let along = delta.dot(push);
        peak = peak.max(along);
        deepest = deepest.min(along);
    }
    for vertex in shadow.iter().skip(original.len()) {
        assert!(
            vertex.position.iter().all(|value| value.is_finite()),
            "a minted vertex has a finite position"
        );
    }
    let minted = shadow.len() - original.len();
    let live: Vec<Vertex> = shadow.clone();
    drop(shadow);

    let after = surface_edges(&live, session.session.sculpt_indices());
    assert_eq!(
        after.non_manifold, 0,
        "a held stroke must not leave a non-manifold edge"
    );
    // Scan rims can gain a few when the remesh retessellates, so print, do not assert.
    let new_boundary = after.boundary.difference(&before.boundary).count();
    println!(
        "  {mode:?}: {new_boundary} single-use edge(s) retessellated, total {}",
        after.boundary.len()
    );
    HoldResult {
        peak,
        deepest,
        minted,
    }
}

/// Single-use and non-manifold edges of a surface.
struct SurfaceEdges {
    boundary: std::collections::BTreeSet<(u32, u32)>,
    non_manifold: usize,
}

fn surface_edges(vertices: &[Vertex], indices: &[u32]) -> SurfaceEdges {
    use std::collections::HashMap;
    let mut welded: HashMap<[u32; 3], u32> = HashMap::new();
    let mut group_of = Vec::with_capacity(vertices.len());
    for vertex in vertices {
        let key = [
            vertex.position[0].to_bits(),
            vertex.position[1].to_bits(),
            vertex.position[2].to_bits(),
        ];
        let next = welded.len() as u32;
        let group = *welded.entry(key).or_insert(next);
        group_of.push(group);
    }
    let mut uses: HashMap<(u32, u32), u32> = HashMap::new();
    for face in indices.as_chunks::<3>().0 {
        let corners = [
            group_of[face[0] as usize],
            group_of[face[1] as usize],
            group_of[face[2] as usize],
        ];
        for (a, b) in [
            (corners[0], corners[1]),
            (corners[1], corners[2]),
            (corners[2], corners[0]),
        ] {
            assert!(a != b, "the sculpted mesh must not hold a degenerate edge");
            let key = if a < b { (a, b) } else { (b, a) };
            *uses.entry(key).or_insert(0) += 1;
        }
    }
    SurfaceEdges {
        boundary: uses
            .iter()
            .filter(|(_, count)| **count == 1)
            .map(|(edge, _)| *edge)
            .collect(),
        non_manifold: uses.values().filter(|count| **count > 2).count(),
    }
}
