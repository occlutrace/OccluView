//! Topology journal codec tests for round trips and malformed encodings.

use crate::sculpt_session::SculptSession;

use super::*;

#[test]
fn decoded_vertex_payload_refuses_fractional_component_ids() {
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
        pos: [0.5, 0.0, 0.0],
        nrm: [0.0, 0.0, 1.0],
        ref_nrm: [0.0, 0.0, 1.0],
        reference: [0.5, 0.0, 0.0],
        budget: 1.0,
        area: 1.0,
    });
    let words = journal.encode_u32();
    let mut floats = journal.encode_f32();
    for valid in [0.0, 1.0, 16_777_215.0] {
        floats[14] = valid;
        assert!(TopoJournal::decode(&words, &floats).is_some());
    }
    for invalid in [0.5, 1.25, -0.5, 16_777_216.0] {
        floats[14] = invalid;
        assert!(TopoJournal::decode(&words, &floats).is_none());
    }
}

#[test]
fn decoded_history_refuses_overflowing_vertex_and_group_counts() {
    let mut words = [
        u32::MAX,
        0,
        u32::MAX,
        0,
        0,
        2,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        2,
        0,
        0,
        0,
        1,
    ];
    let floats = [0.0; 30];
    for (vertices, groups) in [(u32::MAX, 3), (3, u32::MAX)] {
        words[0] = vertices;
        words[2] = groups;
        assert!(TopoJournal::decode(&words, &floats).is_none());
    }
    words[0] = 3;
    words[2] = 3;
    assert!(TopoJournal::decode(&words, &floats).is_some());
}

#[test]
fn decoded_vertex_payload_refuses_non_finite_geometry() {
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
        pos: [0.5, 0.0, 0.0],
        nrm: [0.0, 0.0, 1.0],
        ref_nrm: [0.0, 0.0, 1.0],
        reference: [0.5, 0.0, 0.0],
        budget: 1.0,
        area: 1.0,
    });
    let words = journal.encode_u32();
    let valid = journal.encode_f32();
    assert!(TopoJournal::decode(&words, &valid).is_some());
    for field in 0..15 {
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut floats = valid.clone();
            floats[field] = invalid;
            assert!(
                TopoJournal::decode(&words, &floats).is_none(),
                "non-finite vertex field {field} must refuse the journal",
            );
        }
    }
}

#[test]
fn decoded_collapse_refuses_a_removed_slot_past_the_tail() {
    let mut journal = TopoJournal {
        base_verts: 3,
        base_tris: 2,
        base_groups: 3,
        base_live_tris: 2,
        live_tris: 1,
        ..TopoJournal::default()
    };
    journal.push_collapse(TopoCollapsedSlot {
        removed: 2,
        last: 1,
        at_removed_corners: [0, 1, 2],
        at_removed_origin: 0,
        at_last_corners: [0, 1, 2],
        at_last_origin: 1,
    });
    assert!(TopoJournal::decode(&journal.encode_u32(), &journal.encode_f32()).is_none());
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    assert!(session.restore_topo(&[], &[], false, &journal).is_none());
    assert_eq!(session.faces(), &[0, 1, 2]);
    assert_eq!(session.vertex_count(), 3);
    journal.collapsed[0].removed = 1;
    assert!(TopoJournal::decode(&journal.encode_u32(), &journal.encode_f32()).is_some());
}

#[test]
fn encoded_journal_round_trips_every_record_kind() {
    let journal = build_journal_with_every_record_kind();
    let words = journal.encode_u32();
    let floats = journal.encode_f32();
    assert_eq!(journal.encoded_size_words(), words.len() + floats.len());
    let decoded = TopoJournal::decode(&words, &floats).expect("encoded journal must decode");
    assert_encoded_journal_header(&decoded);
    assert_encoded_journal_records(decoded, journal);
}

fn build_journal_with_every_record_kind() -> TopoJournal {
    let mut journal = TopoJournal {
        base_verts: 3,
        base_tris: 2,
        base_groups: 3,
        base_live_tris: 2,
        live_tris: 2,
        base_revision: 7,
        next_revision: 9,
        ..TopoJournal::default()
    };
    journal.push_added_vert(TopoAddedVert {
        vertex: 3,
        group: 3,
        component: 1,
        pos: [0.5, 0.0, 0.0],
        nrm: [0.0, 0.0, 1.0],
        ref_nrm: [0.0, 0.0, 1.0],
        reference: [0.5, 0.0, 0.0],
        budget: 0.25,
        area: 0.5,
    });
    journal.push_rewire(TopoRewire {
        tri: 0,
        before: [0, 1, 2],
        after: [0, 3, 2],
    });
    journal.push_added_tri([0, 3, 2]);
    journal.added_origins.push(1);
    journal.push_collapse(TopoCollapsedSlot {
        removed: 0,
        last: 2,
        at_removed_corners: [0, 1, 2],
        at_removed_origin: 0,
        at_last_corners: [0, 3, 2],
        at_last_origin: 1,
    });
    journal.push_retired(1);
    journal.push_material(MaterialEdit {
        vertex: 1,
        before: [0.0, 0.0, 0.0],
        after: [0.1, 0.2, 0.3],
        normal_before: [0.0, 0.0, 1.0],
        normal_after: [0.0, 0.6, 0.8],
    });
    journal
}

fn assert_encoded_journal_header(decoded: &TopoJournal) {
    assert_eq!(
        (decoded.base_verts, decoded.base_tris, decoded.base_groups),
        (3, 2, 3)
    );
    assert_eq!((decoded.base_live_tris, decoded.live_tris), (2, 2));
    assert_eq!((decoded.base_revision, decoded.next_revision), (7, 9));
}

fn assert_encoded_journal_records(decoded: TopoJournal, journal: TopoJournal) {
    assert_eq!(
        (
            decoded.rewired[0].tri,
            decoded.rewired[0].before,
            decoded.rewired[0].after
        ),
        (0, [0, 1, 2], [0, 3, 2])
    );
    assert_eq!(decoded.added_tris, vec![[0, 3, 2]]);
    assert_eq!(decoded.added_origins, vec![1]);
    let added = &decoded.added_verts[0];
    assert_eq!((added.vertex, added.group, added.component), (3, 3, 1));
    assert_eq!(
        (added.pos, added.nrm, added.ref_nrm, added.reference),
        (
            [0.5, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [0.5, 0.0, 0.0]
        )
    );
    assert_eq!((added.budget, added.area), (0.25, 0.5));
    assert_eq!(
        (decoded.collapsed[0].removed, decoded.collapsed[0].last),
        (0, 2)
    );
    assert_eq!((decoded.retired, decoded.events), (vec![1], journal.events));
    assert_eq!(
        (
            decoded.material[0].vertex,
            decoded.material[0].before,
            decoded.material[0].after
        ),
        (1, [0.0, 0.0, 0.0], [0.1, 0.2, 0.3])
    );
}

fn one_added_vertex_streams() -> (Vec<u32>, Vec<f32>) {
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
        pos: [0.5, 0.0, 0.0],
        nrm: [0.0, 0.0, 1.0],
        ref_nrm: [0.0, 0.0, 1.0],
        reference: [0.5, 0.0, 0.0],
        budget: 1.0,
        area: 1.0,
    });
    (journal.encode_u32(), journal.encode_f32())
}

#[test]
fn decoded_journal_refuses_a_nonzero_reserved_header_word() {
    let mut words = [3u32, 1, 3, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0];
    assert!(TopoJournal::decode(&words, &[]).is_some());
    words[4] = 1;
    assert!(TopoJournal::decode(&words, &[]).is_none());
}

#[test]
fn decoded_journal_refuses_truncated_words() {
    let (words, floats) = one_added_vertex_streams();
    assert!(TopoJournal::decode(&words[..words.len() - 1], &floats).is_none());
}

#[test]
fn decoded_journal_refuses_truncated_floats() {
    let (words, floats) = one_added_vertex_streams();
    assert!(TopoJournal::decode(&words, &floats[..floats.len() - 1]).is_none());
}

#[test]
fn decoded_journal_refuses_extra_trailing_words() {
    let (words, floats) = one_added_vertex_streams();
    let mut trailing = words.clone();
    trailing.push(0);
    assert!(TopoJournal::decode(&trailing, &floats).is_none());
}

#[test]
fn decoded_journal_refuses_events_that_do_not_cover_each_record_once() {
    let (words, floats) = one_added_vertex_streams();
    let mut index_past_count = words.clone();
    index_past_count[15] = 1;
    assert!(TopoJournal::decode(&index_past_count, &floats).is_none());
    let mut kind_without_record = words.clone();
    kind_without_record[14] = 2;
    assert!(TopoJournal::decode(&kind_without_record, &floats).is_none());
}

#[test]
fn decoded_journal_refuses_a_recorded_vertex_without_an_events_section() {
    let (words, floats) = one_added_vertex_streams();
    assert!(TopoJournal::decode(&words[..13], &floats).is_none());
}

#[test]
fn decoded_journal_refuses_an_empty_material_section() {
    let (mut words, floats) = one_added_vertex_streams();
    words.push(0);
    assert!(TopoJournal::decode(&words, &floats).is_none());
}

#[test]
fn decoded_journal_refuses_out_of_range_corners_and_slots() {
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
        before: [0, 1, 2],
        after: [0, 1, 2],
    });
    let words = journal.encode_u32();
    let floats = journal.encode_f32();
    assert!(TopoJournal::decode(&words, &floats).is_some());

    journal.rewired[0].after[0] = 3;
    assert!(TopoJournal::decode(&journal.encode_u32(), &floats).is_none());
    journal.rewired[0].after[0] = 0;
    journal.rewired[0].tri = 1;
    assert!(TopoJournal::decode(&journal.encode_u32(), &floats).is_none());
}

#[test]
fn decoded_header_refuses_live_tris_past_face_slots() {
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
        before: [0, 1, 2],
        after: [0, 1, 2],
    });
    let mut words = journal.encode_u32();
    let floats = journal.encode_f32();
    assert!(TopoJournal::decode(&words, &floats).is_some());
    words[8] = 2;
    assert!(
        TopoJournal::decode(&words, &floats).is_none(),
        "live_tris 2 exceeds the one face slot in base_tris + n_added_tris"
    );
}

#[test]
fn decoded_header_refuses_base_live_mismatch() {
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
        before: [0, 1, 2],
        after: [0, 1, 2],
    });
    let mut words = journal.encode_u32();
    let floats = journal.encode_f32();
    assert!(TopoJournal::decode(&words, &floats).is_some());
    words[7] = 0;
    assert!(
        TopoJournal::decode(&words, &floats).is_none(),
        "base_live_tris must equal base_tris in a valid journal"
    );
}

#[test]
fn decoded_collapse_refuses_conflicting_single_slot_corners() {
    let mut journal = TopoJournal {
        base_verts: 3,
        base_tris: 1,
        base_groups: 3,
        base_live_tris: 1,
        live_tris: 0,
        ..TopoJournal::default()
    };
    journal.push_collapse(TopoCollapsedSlot {
        removed: 0,
        last: 0,
        at_removed_corners: [0, 1, 2],
        at_removed_origin: 0,
        at_last_corners: [2, 1, 0],
        at_last_origin: 0,
    });
    assert!(
        TopoJournal::decode(&journal.encode_u32(), &journal.encode_f32()).is_none(),
        "removed == last names one face slot, so both corner records must agree"
    );
}

#[test]
fn a_seam_twin_keeps_its_group_through_the_codec() {
    let mut journal = TopoJournal {
        base_verts: 4,
        base_tris: 2,
        base_groups: 4,
        base_live_tris: 2,
        live_tris: 2,
        ..TopoJournal::default()
    };
    // Vertices 5 and 6 share group 5; vertices 4 and 7 stand alone.
    for (vertex, group, component) in [(4, 4, 0), (5, 5, 0), (6, 5, 0), (7, 6, 2)] {
        journal.push_added_vert(TopoAddedVert {
            vertex,
            group,
            component,
            pos: [0.5, 0.0, 0.0],
            nrm: [0.0, 0.0, 1.0],
            ref_nrm: [0.0, 0.0, 1.0],
            reference: [0.5, 0.0, 0.0],
            budget: 1.0,
            area: 1.0,
        });
    }
    assert_eq!(journal.end_groups(), Some(7));

    let words = journal.encode_u32();
    let mut floats = journal.encode_f32();
    let decoded = TopoJournal::decode(&words, &floats).expect("a twin round-trips");
    let rows: Vec<_> = decoded
        .added_verts
        .iter()
        .map(|added| (added.vertex, added.group, added.component))
        .collect();
    assert_eq!(rows, [(4, 4, 0), (5, 5, 0), (6, 5, 0), (7, 6, 2)]);

    floats[14] = -1.0;
    assert!(
        TopoJournal::decode(&words, &floats).is_none(),
        "the first vertex has no group to join"
    );
}
