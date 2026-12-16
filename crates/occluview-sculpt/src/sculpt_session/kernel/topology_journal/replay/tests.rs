//! Topology journal replay tests for atomic validation and redo readiness.

use super::super::{TopoAddedVert, TopoRewire};
use super::*;

#[test]
fn history_refuses_invalid_corners_in_either_half_of_a_rewire() {
    for redo in [true, false] {
        let mut session = SculptSession::new(
            vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            vec![0, 1, 2],
        )
        .expect("valid mesh fixture");
        let before = session.faces().to_vec();
        session.set_remesh_armed(true);
        let mut journal = TopoJournal {
            base_verts: 3,
            base_tris: 1,
            base_groups: 3,
            base_live_tris: 1,
            live_tris: 1,
            ..TopoJournal::default()
        };
        journal.push_rewire(TopoRewire {
            tri: 0,
            before: if redo { [0, 1, u32::MAX] } else { [2, 1, 0] },
            after: if redo { [2, 1, 0] } else { [0, 1, u32::MAX] },
        });
        assert!(
            session.restore_topo(&[], &[], redo, &journal).is_none(),
            "invalid corners must refuse even in the opposite direction's payload"
        );
        assert_eq!(session.faces(), before);
        assert!(
            session.remesh_is_armed(),
            "refusal must preserve session state"
        );
    }
}

#[test]
fn history_refuses_a_rewire_that_does_not_match_the_current_face() {
    for redo in [true, false] {
        let mut session = SculptSession::new(
            vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            vec![0, 1, 2],
        )
        .expect("valid mesh fixture");
        let before = session.faces().to_vec();
        session.set_remesh_armed(true);
        let mut journal = TopoJournal {
            base_verts: 3,
            base_tris: 1,
            base_groups: 3,
            base_live_tris: 1,
            live_tris: 1,
            ..TopoJournal::default()
        };
        journal.push_rewire(TopoRewire {
            tri: 0,
            before: if redo { [1, 0, 2] } else { [0, 1, 2] },
            after: if redo { [0, 1, 2] } else { [1, 0, 2] },
        });
        assert!(
            session.restore_topo(&[], &[], redo, &journal).is_none(),
            "a rewire must match the face in its replay direction"
        );
        assert_eq!(session.faces(), before);
        assert!(session.remesh_is_armed());
    }
}

#[test]
fn invalid_topology_history_is_refused_atomically_in_both_directions() {
    for redo in [true, false] {
        let faces = if redo {
            vec![0, 1, 2]
        } else {
            vec![0, 1, 2, 0, 1, 2, 0, 1, 2]
        };
        let mut session =
            SculptSession::new(vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0], faces)
                .expect("valid mesh fixture");
        let before = session.faces().to_vec();
        let mut journal = TopoJournal {
            base_verts: 3,
            base_tris: 1,
            base_groups: 3,
            base_live_tris: 1,
            live_tris: if redo { 2 } else { 3 },
            ..TopoJournal::default()
        };
        if redo {
            journal.push_rewire(TopoRewire {
                tri: 0,
                before: [0, 1, 2],
                after: [2, 1, 0],
            });
            journal.push_added_tri([0, 1, u32::MAX]);
            journal.added_origins.push(0);
        } else {
            journal.push_added_tri([0, 2, 1]);
            journal.push_added_tri([0, 1, 2]);
            journal.added_origins.extend_from_slice(&[0, 0]);
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            session.restore_topo(&[], &[], redo, &journal)
        }));
        assert!(
            result.is_ok(),
            "malformed topology must not panic (redo={redo})"
        );
        assert!(
            result.ok().flatten().is_none(),
            "malformed topology must refuse"
        );
        assert_eq!(
            session.faces(),
            before,
            "a refused history record must leave every face intact"
        );
        assert_eq!(session.vertex_count(), 3);
    }
}

#[test]
fn redo_refuses_an_appended_face_without_its_origin_record() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    let faces = session.faces().to_vec();
    let origins = session.face_origins();
    let mut journal = TopoJournal {
        base_verts: 3,
        base_tris: 1,
        base_groups: 3,
        base_live_tris: 1,
        live_tris: 2,
        ..TopoJournal::default()
    };
    journal.push_added_tri([0, 1, 2]);

    assert!(session.restore_topo(&[], &[], true, &journal).is_none());
    assert_eq!(session.faces(), faces);
    assert_eq!(session.face_origins(), origins);

    journal.added_origins.push(0);
    assert!(session.restore_topo(&[], &[], true, &journal).is_some());
}

#[test]
fn appended_vertex_replay_keeps_display_normals_aligned() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    let mut journal = TopoJournal {
        base_verts: 3,
        base_tris: 1,
        base_groups: 3,
        base_live_tris: 1,
        live_tris: 1,
        ..TopoJournal::default()
    };
    journal.push_added_vert(TopoAddedVert {
        vertex: 3,
        group: 3,
        component: 0,
        pos: [0.5, 0.5, 0.25],
        nrm: [0.0, 0.0, 1.0],
        ref_nrm: [0.0, 0.0, 1.0],
        reference: [0.5, 0.5, 0.0],
        budget: 0.25,
        area: 0.125,
    });

    assert!(session.restore_topo(&[], &[], true, &journal).is_some());
    assert_eq!(session.vertex_count(), 4);
    assert_eq!(session.normals().len(), session.vertex_count() * 3);
    assert!(session.restore_topo(&[], &[], false, &journal).is_some());
    assert_eq!(session.vertex_count(), 3);
    assert_eq!(session.normals().len(), session.vertex_count() * 3);
}
