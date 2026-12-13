use super::fixtures::*;
use super::super::*;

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
    assert!(session.try_flip_edge(2, 4, 4.0, tolerance, &mut journal));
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
fn local_surface_accepts_a_flat_retriangulation_but_not_a_cut_across_a_ridge() {
    use super::super::remesh::LocalSurface;
    let (a, b) = (DVec3::new(0.0, 0.0, 0.0), DVec3::new(1.0, 1.0, 0.0));
    let (c, d) = (DVec3::new(1.0, 0.0, 0.0), DVec3::new(0.0, 1.0, 0.0));
    let tolerance = 0.01;
    // A flat square read one way covers the square read the other way.
    let mut flat = LocalSurface::new();
    assert!(flat.push(0, [a, c, b]));
    assert!(flat.push(1, [a, b, d]));
    assert!(flat.covers([c, d, a], tolerance, Some(0)));
    assert!(flat.covers([c, b, d], tolerance, Some(1)));
    // Raise the diagonal into a ridge: the other diagonal cuts under it by
    // half the ridge height at its midpoint, far past the tolerance.
    let (ridge_a, ridge_b) = (
        (a + DVec3::new(0.0, 0.0, 0.1)),
        (b + DVec3::new(0.0, 0.0, 0.1)),
    );
    let mut ridge = LocalSurface::new();
    assert!(ridge.push(0, [ridge_a, c, ridge_b]));
    assert!(ridge.push(1, [ridge_a, ridge_b, d]));
    assert!(!ridge.covers([c, d, ridge_a], tolerance, Some(0)));
    let (landing, distance) = ridge.nearest(DVec3::new(0.5, 0.5, 0.3)).unwrap();
    assert!((distance - 0.2).abs() < 1e-12);
    assert!((landing.z - 0.1).abs() < 1e-12);
}

#[test]
fn split_and_collapse_keep_rows_and_exact_history() {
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
    // A larger brush must allow removal of surplus samples in the same session.
    session.dab_topo_ops = 0;
    select_all(&mut session);
    let tolerance = SculptSession::tolerance_for_target_mm(1.5);
    let mut journal = std::mem::take(&mut session.topo_journal);
    let region = session.region_points.clone();
    session.collapse_footprint(
        &region,
        &policy,
        1.5,
        session.live_tris,
        tolerance,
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
fn appended_group_without_overlay_rows_has_no_base_neighbors_or_faces() {
    let verts = [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let mut topology = SurfaceTopology::new(&verts, &[0, 1, 2]).expect("valid mesh fixture");
    let appended = topology.append_group(3);
    topology.set_neighbors(0, Vec::new());
    topology.set_incident(0, Vec::new());

    assert!(topology.neighbors(appended).is_empty());
    assert!(topology.incident_triangles(appended).is_empty());
}

#[test]
fn long_remeshing_stroke_stays_manifold_and_restores_exact_history() {
    let mut session = grid_session(2, 4.0, 0.0);
    let before_verts = session.verts.clone();
    let before_tris = session.faces().to_vec();
    run_long_remesh_stroke(&mut session);
    assert!(session.topology_revision() > 0, "the stroke must remesh");
    assert_live_surface_invariants(&session, 2.0);
    let after_verts = session.verts.clone();
    let after_tris = session.faces().to_vec();
    let record = session.end_stroke();
    assert!(session
        .restore_topo(&record.indices, &record.before, false, &record.journal)
        .is_some());
    assert_eq!(session.verts, before_verts);
    assert_eq!(session.faces(), before_tris);
    assert!(session
        .restore_topo(&record.indices, &record.after, true, &record.journal)
        .is_some());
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

