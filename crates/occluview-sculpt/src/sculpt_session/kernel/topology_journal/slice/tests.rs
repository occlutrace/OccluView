//! Topology journal slice tests for rebasing records and header publication.

use super::super::{TopoAddedVert, TopoCollapsedSlot, TopoEvent, TopoJournal, TopoRewire};
use super::*;

#[test]
fn published_slice_decodes_as_a_journal_based_at_the_mark() {
    let mut journal = TopoJournal {
        base_verts: 3,
        base_tris: 2,
        base_groups: 3,
        base_live_tris: 2,
        live_tris: 2,
        base_revision: 4,
        ..TopoJournal::default()
    };
    journal.push_rewire(TopoRewire {
        tri: 0,
        before: [0, 1, 2],
        after: [1, 0, 2],
    });
    let mark = TopoSliceMark {
        rewired: 1,
        added_verts: 0,
        added_tris: 0,
        collapsed: 0,
        retired: 0,
        event_offset: 1,
    };
    let base = TopoSliceBase {
        vertex_count: 3,
        live_tris: 2,
        groups: 3,
        revision: 4,
    };
    journal.push_rewire(TopoRewire {
        tri: 1,
        before: [0, 2, 1],
        after: [2, 0, 1],
    });
    let decoded = TopoJournal::decode(
        &journal.encode_slice_u32(&mark, &base, 2, 5),
        &journal.encode_slice_f32(&mark),
    )
    .expect("published slice must decode");
    assert_eq!(decoded.rewired.len(), 1);
    assert_eq!(decoded.rewired[0].tri, 1);
    assert_eq!(decoded.events, vec![TopoEvent::Rewire(0)]);
    assert_eq!(
        (decoded.base_verts, decoded.base_tris, decoded.base_groups),
        (3, 2, 3)
    );
    assert_eq!((decoded.base_live_tris, decoded.live_tris), (2, 2));
    assert_eq!((decoded.base_revision, decoded.next_revision), (4, 5));
}

#[test]
fn revision_change_alone_publishes_a_header_with_empty_floats() {
    let journal = TopoJournal::default();
    let mark = TopoSliceMark::default();
    let base = TopoSliceBase {
        vertex_count: 3,
        live_tris: 2,
        groups: 3,
        revision: 7,
    };
    assert!(journal.encode_slice_u32(&mark, &base, 2, 7).is_empty());
    let slice = TopoSlice {
        words: journal.encode_slice_u32(&mark, &base, 2, 8),
        floats: journal.encode_slice_f32(&mark),
    };
    assert!(!slice.is_empty());
    assert!(slice.floats.is_empty());
    let decoded = TopoJournal::decode(&slice.words, &slice.floats).expect("header must decode");
    assert_eq!((decoded.base_revision, decoded.next_revision), (7, 8));
}

fn journal_before_mark() -> TopoJournal {
    let mut journal = TopoJournal {
        base_verts: 3,
        base_tris: 2,
        base_groups: 3,
        base_live_tris: 2,
        live_tris: 3,
        base_revision: 1,
        ..TopoJournal::default()
    };
    journal.push_rewire(TopoRewire {
        tri: 0,
        before: [0, 1, 2],
        after: [0, 2, 1],
    });
    journal.push_added_vert(TopoAddedVert {
        vertex: 3,
        group: 3,
        component: 0,
        pos: [0.5, 0.0, 0.0],
        nrm: [0.0, 0.0, 1.0],
        ref_nrm: [0.0, 0.0, 1.0],
        reference: [0.5, 0.0, 0.0],
        budget: 1.0,
        area: 1.0,
    });
    journal.push_added_tri([0, 1, 2]);
    journal.added_origins.push(0);
    journal.push_collapse(TopoCollapsedSlot {
        removed: 0,
        last: 1,
        at_removed_corners: [0, 1, 2],
        at_removed_origin: 0,
        at_last_corners: [0, 2, 1],
        at_last_origin: 0,
    });
    journal.push_retired(0);
    journal
}

fn append_records_after_mark(journal: &mut TopoJournal) {
    journal.push_rewire(TopoRewire {
        tri: 1,
        before: [0, 2, 1],
        after: [2, 0, 1],
    });
    journal.push_added_vert(TopoAddedVert {
        vertex: 4,
        group: 4,
        component: 0,
        pos: [0.25, 0.5, 0.0],
        nrm: [0.0, 0.0, 1.0],
        ref_nrm: [0.0, 0.0, 1.0],
        reference: [0.25, 0.5, 0.0],
        budget: 1.0,
        area: 1.0,
    });
    journal.push_added_tri([0, 2, 1]);
    journal.added_origins.push(1);
    journal.push_collapse(TopoCollapsedSlot {
        removed: 0,
        last: 2,
        at_removed_corners: [0, 1, 2],
        at_removed_origin: 0,
        at_last_corners: [2, 0, 1],
        at_last_origin: 1,
    });
    journal.push_retired(0);
}

#[test]
fn slice_rebases_each_record_kind_onto_the_mark() {
    let mut journal = journal_before_mark();
    let mark = TopoSliceMark {
        rewired: 1,
        added_verts: 1,
        added_tris: 1,
        collapsed: 1,
        retired: 1,
        event_offset: 5,
    };
    let base = TopoSliceBase {
        vertex_count: 4,
        live_tris: 2,
        groups: 4,
        revision: 1,
    };
    append_records_after_mark(&mut journal);
    let decoded = TopoJournal::decode(
        &journal.encode_slice_u32(&mark, &base, 3, 2),
        &journal.encode_slice_f32(&mark),
    )
    .expect("published slice must decode");
    assert_eq!(
        decoded.events,
        vec![
            TopoEvent::Rewire(0),
            TopoEvent::AddedVert(0),
            TopoEvent::AddedTri(0),
            TopoEvent::Collapse(0),
            TopoEvent::Retire(0),
        ]
    );
    assert_eq!(decoded.rewired[0].tri, 1);
    assert_eq!(
        (decoded.added_verts[0].vertex, decoded.added_verts[0].group),
        (4, 4)
    );
    assert_eq!(decoded.added_tris, vec![[0, 2, 1]]);
    assert_eq!(decoded.added_origins, vec![1]);
    assert_eq!(
        (decoded.collapsed[0].removed, decoded.collapsed[0].last),
        (0, 2)
    );
    assert_eq!(decoded.retired, vec![0]);
}
