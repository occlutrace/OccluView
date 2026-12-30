//! Remesh and topology history tests for flips, splits, collapses, and determinism.

use super::fixtures::*;
use crate::sculpt_session::kernel::*;

#[test]
fn flip_uses_group_ids_then_journals_raw_vertices() {
    // The duplicate unused corners offset every live group from its raw id.
    let verts = vec![
        10.0, 10.0, 0.0, 10.0, 10.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 1.0, 0.0, 0.0, 2.0,
        0.0,
    ];
    let tris = vec![2, 3, 5, 3, 4, 5];
    let mut session = SculptSession::new(verts.clone(), tris.clone()).expect("valid mesh fixture");
    session.start_stroke();
    select_all(&mut session);
    let tolerance = SculptSession::tolerance_for_target_mm(1.0);
    let mut journal = std::mem::take(&mut session.topo_journal);
    assert!(session.try_flip_edge(
        2,
        4,
        FlipLimits {
            diagonal_limit_mm: 4.0,
            tolerance_mm: tolerance,
        },
        &mut journal,
    ));
    session.topo_journal = journal;
    assert_rows(&session);
    let after = session.tris.clone();
    assert_ne!(after, tris);
    let record = session.end_stroke();
    assert_eq!(session.tris, after, "release must not edit geometry");
    assert_eq!(
        record.journal.encoded_size_words(),
        record.journal.encode_u32().len() + record.journal.encode_f32().len()
    );
    session
        .restore_topo(&record.indices, &record.before, false, &record.journal)
        .unwrap();
    assert_eq!(session.tris, tris);
    assert_eq!(session.verts, verts);
    assert_rows(&session);
    session
        .restore_topo(&record.indices, &record.after, true, &record.journal)
        .unwrap();
    assert_eq!(session.tris, after);
    assert_rows(&session);
}

#[test]
fn a_stood_down_dab_reports_zero_remesh_ops() {
    let mut session = grid_session(8, 0.5, 0.0);
    session.start_stroke();
    select_all(&mut session);
    let cycle_dab = centered_dab(2.4, BrushMode::Smooth, 0.0);
    session.isotropic_cycle(&cycle_dab, &RemeshPolicy::standard(), 0.3);
    assert!(session.dab_topo_ops > 0, "the setup cycle must split");
    session.set_topo_budget_open(false);
    session.dab(&centered_dab(2.4, BrushMode::Smooth, 0.2));
    assert_eq!(session.dab_topo_ops, 0);
}

#[test]
fn split_and_collapse_keep_rows_and_exact_history() {
    let (verts, tris) = four_by_four_grid_mesh();
    let mut session = SculptSession::new(verts.clone(), tris.clone()).expect("valid mesh fixture");
    session.start_stroke();
    select_all(&mut session);
    let dab = Dab {
        center: DVec3::new(1.5, 1.5, 0.0),
        radius: 2.4,
        strength: 0.0,
        view: DVec3::new(0.0, 0.0, -1.0),
        mode: BrushMode::Smooth,
    };
    let policy = RemeshPolicy::standard();
    session.isotropic_cycle(&dab, &policy, 0.4);
    assert!(
        !session.topo_journal.added_verts.is_empty(),
        "exercise a real split"
    );
    assert!(session.dab_topo_ops <= policy.max_operations_per_dab);
    assert_rows(&session);
    // A larger target edge length must allow removal of surplus samples in the same session.
    session.dab_topo_ops = 0;
    select_all(&mut session);
    let tolerance = SculptSession::tolerance_for_target_mm(1.5);
    let mut journal = std::mem::take(&mut session.topo_journal);
    let region = session.region_points.clone();
    session.collapse_footprint(
        &region,
        CollapseLimits {
            policy: &policy,
            target: 1.5,
            append_base: session.live_tris,
            tolerance_mm: tolerance,
        },
        &mut journal,
    );
    assert!(!journal.collapsed.is_empty(), "exercise a real collapse");
    session.topo_journal = journal;
    assert_rows(&session);
    let base_groups = session.topology.base_group_count();
    assert!(
        (base_groups..session.topology.group_count() as u32).any(|group| session
            .topology
            .incident_triangles_or_empty(group)
            .is_empty()),
        "the stroke leaves an appended group without live faces"
    );
    let after = (
        session.verts.clone(),
        session.tris.clone(),
        session.face_origins(),
    );
    let record = session.end_stroke();
    assert_eq!(
        record.journal.encoded_size_words(),
        record.journal.encode_u32().len() + record.journal.encode_f32().len()
    );
    session
        .restore_topo(&record.indices, &record.before, false, &record.journal)
        .unwrap();
    assert_eq!((&session.verts, &session.tris), (&verts, &tris));
    assert_rows(&session);
    session
        .restore_topo(&record.indices, &record.after, true, &record.journal)
        .unwrap();
    assert_eq!(
        (
            session.verts.clone(),
            session.tris.clone(),
            session.face_origins()
        ),
        after
    );
    assert_rows(&session);
}

#[test]
fn split_inherits_material_depth_across_strokes_and_history() {
    let (verts, tris) = four_by_four_grid_mesh();
    let mut session = SculptSession::new(verts, tris).expect("valid mesh fixture");
    for group in 0..16 {
        let point = session.group_v(group) + DVec3::new(0.0, 0.0, -0.6);
        session.write_group_position(group, point);
    }
    let dab = Dab {
        center: DVec3::new(1.5, 1.5, -0.6),
        radius: 2.4,
        strength: 0.2,
        view: DVec3::new(0.0, 0.0, -1.0),
        mode: BrushMode::Smooth,
    };
    for _ in 0..4 {
        session.start_stroke();
        select_all(&mut session);
        session.dab_topo_ops = 0;
        session.isotropic_cycle(&dab, &RemeshPolicy::standard(), 0.4);
        assert!(
            !session.topo_journal.added_verts.is_empty(),
            "split in each new stroke"
        );
        assert_rows(&session);
        for group in 0..session.topology.group_count() as u32 {
            assert_eq!(session.reference_group_v(group).z, 0.0);
            assert_eq!(session.reference_group_n(group), DVec3::new(0.0, 0.0, 1.0));
        }
        let reference = session.reference_verts.clone();
        let reference_normals = session.reference_normals.clone();
        let record = session.end_stroke();
        session
            .restore_topo(&record.indices, &record.before, false, &record.journal)
            .unwrap();
        session
            .restore_topo(&record.indices, &record.after, true, &record.journal)
            .unwrap();
        assert_eq!(session.reference_verts, reference);
        assert_eq!(session.reference_normals, reference_normals);
        assert_rows(&session);
    }
}

#[test]
fn long_remeshing_stroke_stays_manifold_and_restores_exact_history() {
    let mut session = grid_session(2, 4.0, 0.0);
    let before_verts = session.verts.clone();
    let before_tris = session.faces().to_vec();
    run_long_remesh_stroke(&mut session);
    assert!(session.topology_revision() > 0, "the stroke must remesh");
    assert_flat_sheet_invariants(&session, 2.0);
    let after_verts = session.verts.clone();
    let after_tris = session.faces().to_vec();
    let record = session.end_stroke();
    assert!(
        session
            .restore_topo(&record.indices, &record.before, false, &record.journal)
            .is_some()
    );
    assert_eq!(session.verts, before_verts);
    assert_eq!(session.faces(), before_tris);
    assert!(
        session
            .restore_topo(&record.indices, &record.after, true, &record.journal)
            .is_some()
    );
    assert_eq!(session.verts, after_verts);
    assert_eq!(session.faces(), after_tris);
}

#[test]
fn identical_remeshing_strokes_are_bit_deterministic() {
    let mut first = grid_session(2, 4.0, 0.0);
    let mut second = grid_session(2, 4.0, 0.0);
    run_long_remesh_stroke(&mut first);
    run_long_remesh_stroke(&mut second);
    assert_eq!(first.verts, second.verts);
    assert_eq!(first.faces(), second.faces());
    assert_eq!(first.normals(), second.normals());
    assert_eq!(first.topology_revision(), second.topology_revision());
}

#[cfg(feature = "parallel")]
#[test]
fn large_layer_commit_is_bit_identical_across_worker_counts() {
    fn commit(pool: &rayon::ThreadPool) -> (Vec<f32>, Vec<f32>) {
        let mut session = grid_session(46, 0.14, 0.8);
        session.start_stroke();
        select_all(&mut session);
        let before_normals = session.normals().to_vec();
        let proposals: Vec<(u32, DVec3)> = (0..session.topology.group_count() as u32)
            .map(|group| {
                let here = session.group_v(group);
                let normal = session.group_n(group).normalize_or_zero();
                (group, here + (normal * 0.001))
            })
            .collect();
        let groups: Vec<u32> = (0..session.topology.group_count() as u32).collect();
        pool.install(|| {
            session.commit_even_layer(&proposals, BrushMode::Smooth);
            let scope = session.collect_normal_scope(&groups);
            session.refresh_scope_normals(&scope);
        });
        let normals = session.normals().to_vec();
        assert_ne!(normals, before_normals);
        (session.verts, normals)
    }

    let one_worker = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("one-worker pool builds");
    let four_workers = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .expect("four-worker pool builds");
    let one = commit(&one_worker);
    let four = commit(&four_workers);
    assert_ne!(one.0, grid_session(46, 0.14, 0.8).verts);
    assert_eq!(one, four);
}

#[test]
fn same_cycle_collapse_skips_split_faces() {
    let verts = vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.5, 0.1, 0.0, 0.5, -0.1, 0.0];
    let tris = vec![0, 1, 2, 1, 0, 3];
    let mut session = SculptSession::new(verts, tris).expect("valid mesh fixture");
    session.start_stroke();
    select_all(&mut session);
    let dab = centered_dab(3.0, BrushMode::Smooth, 0.0);
    session.isotropic_cycle(&dab, &RemeshPolicy::standard(), 0.5);
    assert!(!session.topo_journal.added_tris.is_empty());
    assert!(
        session.topo_journal.collapsed.is_empty(),
        "the split cycle must not collapse faces appended by split"
    );
}

#[test]
fn collapse_interpolates_the_opening_normal() {
    // A 5x5 grid on the curved sheet z = 0.5 * px^2. At px = 0 the opening
    // normal is (0, 0, 1); at px = 1 it is (-1, 0, 1) / sqrt(2), so merging
    // those two opening points has the hand-calculated opening normal
    // (-0.38268343, 0, 0.92387953), the normalized sum of the parent normals.
    let side = 5usize;
    let mut verts = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            let px = x as f64 - 2.0;
            let py = y as f64 - 2.0;
            let pz = 0.5 * px * px;
            verts.extend_from_slice(&[px as f32, py as f32, pz as f32]);
        }
    }
    let mut tris = Vec::new();
    for y in 0..side - 1 {
        for x in 0..side - 1 {
            let a = (y * side + x) as u32;
            let b = (y * side + x + 1) as u32;
            let c = ((y + 1) * side + x) as u32;
            let d = ((y + 1) * side + x + 1) as u32;
            tris.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    let mut session = SculptSession::new(verts, tris).expect("valid mesh fixture");
    let raw_a = (2 * side + 2) as u32;
    let raw_b = (2 * side + 3) as u32;
    let group_a = session.topology.group_of(raw_a);
    let group_b = session.topology.group_of(raw_b);
    let normal_a = session.reference_group_n(group_a);
    let normal_b = session.reference_group_n(group_b);
    assert!(
        (normal_a - normal_b).length() > 0.5,
        "fixture needs distinct opening normals"
    );

    // Bring the second endpoint within 0.001 mm of the first along their
    // original edge direction so only that edge falls under the collapse
    // threshold; the opening coordinates and normals stay at the original
    // surface points.
    let a_pos = session.group_v(group_a);
    let b_pos = session.group_v(group_b);
    let direction = (b_pos - a_pos).normalize();
    session.write_group_position(group_b, a_pos + direction * 0.001);
    select_all(&mut session);
    let region = session.region_points.clone();
    let mut policy = RemeshPolicy::standard();
    policy.collapse_hysteresis = 0.001;
    policy.split_hysteresis = 1.0;
    let tolerance = SculptSession::tolerance_for_target_mm(4.0);
    let mut journal = std::mem::take(&mut session.topo_journal);
    session.collapse_footprint(
        &region,
        CollapseLimits {
            policy: &policy,
            target: 4.0,
            append_base: session.live_tris,
            tolerance_mm: tolerance,
        },
        &mut journal,
    );
    assert_eq!(
        journal.retired,
        vec![group_b],
        "the fixture must collapse the short edge into the lower id"
    );
    let expected = (normal_a + normal_b).normalize();
    let actual = session.reference_group_n(group_a);
    assert!(
        (actual - expected).length() < 1e-5,
        "collapse must interpolate the opening normal: got {actual:?}, expected {expected:?}"
    );
}

#[test]
fn respacing_uses_the_current_surface_normals() {
    // Fan on the XY plane. The ring centroid is 0.3 mm from the center on +X.
    let verts = vec![
        0.0, 0.0, 0.0, 1.3, 0.0, 0.0, 0.3, 1.0, 0.0, -0.7, 0.0, 0.0, 0.3, -1.0, 0.0,
    ];
    let tris = vec![0, 1, 2, 0, 2, 3, 0, 3, 4, 0, 4, 1];
    let mut session = SculptSession::new(verts, tris).expect("valid fan fixture");
    session.start_stroke();
    select_all(&mut session);
    // Rotate the fan onto x = 0 (local +X becomes -Z) without refreshing
    // normals, as a brush commit leaves the stored brush normals stale.
    let rotated = [
        (0_u32, DVec3::new(0.0, 0.0, 0.0)),
        (1_u32, DVec3::new(0.0, 0.0, -1.3)),
        (2_u32, DVec3::new(0.0, 1.0, -0.3)),
        (3_u32, DVec3::new(0.0, 0.0, 0.7)),
        (4_u32, DVec3::new(0.0, -1.0, -0.3)),
    ];
    for (raw, position) in rotated {
        let group = session.topology.group_of(raw);
        session.write_group_position(group, position);
    }
    let center = session.topology.group_of(0);
    let mut policy = RemeshPolicy::standard();
    policy.split_hysteresis = 1.0e9;
    policy.collapse_hysteresis = 0.0;
    policy.max_candidates_per_dab = 0;
    let dab = centered_dab(2.4, BrushMode::Smooth, 0.0);
    session.isotropic_cycle(&dab, &policy, 0.4);
    let z = session.group_v(center).z;
    // The current normal is +X. Each pass removes the centroid offset along
    // it by RESPACE_GAIN 0.5: 0.15 mm then 0.075 mm, total 0.225 mm toward -Z.
    assert!(
        (z + 0.225).abs() < 1e-4,
        "center z={z}, expected -0.225 mm over two tangential passes"
    );
}

#[test]
fn splitting_stops_at_the_group_growth_budget() {
    let (verts, tris) = four_by_four_grid_mesh();
    let mut session = SculptSession::new(verts, tris).expect("valid grid fixture");
    let base_groups = session.topology.base_group_count() as usize;
    session.start_stroke();
    select_all(&mut session);
    let mut policy = RemeshPolicy::standard();
    policy.max_added_groups_per_stroke = 1;
    policy.max_added_groups_per_session = 1;
    policy.max_operations_per_dab = 16;
    let dab = centered_dab(2.4, BrushMode::Smooth, 0.0);
    let mut journal = std::mem::take(&mut session.topo_journal);
    session.split_footprint_edges(&dab, &policy, &mut journal);
    let added = session.topology.group_count() - base_groups;
    assert!(
        added <= policy.max_added_groups_per_stroke,
        "split stage added {added} groups when the stroke cap is {}",
        policy.max_added_groups_per_stroke
    );
}

/// Two 2 x 4 cell charts that share the column x = 0; vertices 0..15 are the left one.
fn two_seamed_charts() -> (Vec<f32>, Vec<u32>) {
    let mut verts = Vec::new();
    let mut tris = Vec::new();
    for left in [-2.0_f32, 0.0] {
        let first = (verts.len() / 3) as u32;
        for y in 0..5 {
            for x in 0..3 {
                verts.extend_from_slice(&[left + x as f32, y as f32 - 2.0, 0.0]);
            }
        }
        for y in 0..4 {
            for x in 0..2 {
                let a = first + y * 3 + x;
                tris.extend_from_slice(&[a, a + 1, a + 4, a, a + 4, a + 3]);
            }
        }
    }
    (verts, tris)
}

/// Ends the stroke, then undoes and redoes it from the encoded journal.
fn assert_seam_history_is_exact(
    session: &mut SculptSession,
    verts: &[f32],
    tris: &[u32],
    twins: &[u32],
) {
    let after = (session.verts.clone(), session.tris.clone());
    let normals = session.brush_normals.clone();
    let record = session.end_stroke();
    let decoded = TopoJournal::decode(&record.journal.encode_u32(), &record.journal.encode_f32())
        .expect("the journal decodes");
    session
        .restore_topo(&record.indices, &record.before, false, &decoded)
        .unwrap();
    assert_eq!((&session.verts[..], &session.tris[..]), (verts, tris));
    assert_eq!(
        session.topology.group_count(),
        session.topology.base_group_count() as usize
    );
    assert_rows(session);
    session
        .restore_topo(&record.indices, &record.after, true, &decoded)
        .unwrap();
    assert_eq!((&session.verts, &session.tris), (&after.0, &after.1));
    assert_eq!(session.brush_normals, normals);
    for &group in twins {
        assert_eq!(session.topology.members(group).len(), 2);
    }
    assert_rows(session);
}

#[test]
fn a_split_on_an_attribute_seam_adds_a_vertex_per_side_and_keeps_exact_history() {
    let (verts, tris) = two_seamed_charts();
    let mut session = SculptSession::new(verts.clone(), tris.clone()).expect("valid mesh fixture");
    session.keep_attribute_seams(|left, right| (left < 15) == (right < 15));
    session.start_stroke();
    // One cycle spends its operations on the longer diagonals.
    for _ in 0..8 {
        session.dab_topo_ops = 0;
        select_all(&mut session);
        session.isotropic_cycle(
            &centered_dab(2.4, BrushMode::Smooth, 0.0),
            &RemeshPolicy::standard(),
            0.4,
        );
        assert_rows(&session);
    }

    let mut in_left_chart: Vec<bool> = (0..30).map(|vertex| vertex < 15).collect();
    for &(child, a, b) in session.dab_added_parents() {
        assert_eq!(child as usize, in_left_chart.len());
        assert_eq!(in_left_chart[a as usize], in_left_chart[b as usize]);
        in_left_chart.push(in_left_chart[a as usize]);
    }
    for face in session.tris.as_chunks::<3>().0 {
        let sides = face.map(|corner| in_left_chart[corner as usize]);
        assert!(sides[0] == sides[1] && sides[1] == sides[2], "{face:?}");
    }
    let first_added = session.topology.base_group_count();
    let twins: Vec<u32> = (first_added..session.topology.group_count() as u32)
        .filter(|&group| session.topology.members(group).len() == 2)
        .collect();
    assert!(!twins.is_empty(), "the cycle must split the seam");
    for &group in &twins {
        let [left, right] = session.topology.members(group) else {
            panic!("a seam point has one vertex per side");
        };
        assert_eq!(session.v(*left), session.v(*right));
        let normal = |vertex: u32| {
            let offset = vertex as usize * 3;
            &session.brush_normals[offset..offset + 3]
        };
        assert_eq!(normal(*left), normal(*right));
    }

    assert_seam_history_is_exact(&mut session, &verts, &tris, &twins);
}

#[test]
fn a_discarded_stroke_leaves_the_session_as_an_ended_one_does() {
    let stroke = |session: &mut SculptSession| {
        session.start_stroke();
        session.dab(&centered_dab(2.4, BrushMode::Deposit, 0.4));
        session.dab(&centered_dab(2.4, BrushMode::Smooth, 0.4));
    };
    let mut ended = grid_session(8, 0.5, 0.0);
    let mut discarded = grid_session(8, 0.5, 0.0);
    stroke(&mut ended);
    stroke(&mut discarded);
    let _ = ended.end_stroke();
    discarded.discard_stroke();

    stroke(&mut ended);
    stroke(&mut discarded);

    assert_eq!(ended.tris, discarded.tris);
    assert_eq!(ended.verts, discarded.verts);
    let (first, second) = (ended.end_stroke(), discarded.end_stroke());
    assert!(
        !first.indices.is_empty(),
        "the second stroke must move vertices"
    );
    assert_eq!(first.indices, second.indices);
    assert_eq!(first.before, second.before);
    assert_eq!(first.after, second.after);
}
