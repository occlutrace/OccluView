use super::*;

/// Record counts in the stroke journal where a slice begins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TopoSliceMark {
    pub rewired: usize,
    pub added_verts: usize,
    pub added_tris: usize,
    pub collapsed: usize,
    pub retired: usize,
    /// Journal event offset where the slice starts.
    pub event_offset: usize,
}

/// Session counts and topology revision where a slice begins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TopoSliceBase {
    pub vertex_count: u32,
    pub live_tris: u32,
    pub groups: u32,
    pub revision: u32,
}

/// Journal records past a mark, packed into integer and float streams.
/// Material edits are not part of a slice; only the full journal carries them.
#[derive(Clone, Debug, Default)]
pub struct TopoSlice {
    /// Integer stream: journal header, rewired-triangle records, appended-triangle corners,
    /// appended origins, collapse slots, retired group ids and event records.
    pub words: Vec<u32>,
    /// Fifteen floats per appended vertex: position, brush and opening normals, opening
    /// point, step budget, area weight and sheet component; positions in millimeters.
    pub floats: Vec<f32>,
}

impl TopoSlice {
    /// Both streams are empty: the step published no topology record and no
    /// appended-vertex payload, so the topology revision did not change during the
    /// step.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.floats.is_empty()
    }
}

impl SculptSession {
    pub(crate) fn topo_slice_point(&self) -> (TopoSliceMark, TopoSliceBase) {
        let journal = &self.topo_journal;
        (
            TopoSliceMark {
                rewired: journal.rewired.len(),
                added_verts: journal.added_verts.len(),
                added_tris: journal.added_tris.len(),
                collapsed: journal.collapsed.len(),
                retired: journal.retired.len(),
                event_offset: journal.events.len(),
            },
            TopoSliceBase {
                vertex_count: (self.verts.len() / 3) as u32,
                live_tris: self.live_tris,
                groups: self.topology.group_count() as u32,
                revision: self.topo_revision.0,
            },
        )
    }

    /// Publish the records since `mark` as an ordered slice based at `base`; `decode`
    /// accepts the streams as a standalone journal. Both streams are empty only when no
    /// record lies past the mark and the revision is unchanged.
    pub(crate) fn publish_topology_slice(
        &self,
        mark: &TopoSliceMark,
        base: &TopoSliceBase,
    ) -> TopoSlice {
        TopoSlice {
            words: self.topo_journal.encode_slice_u32(
                mark,
                base,
                self.live_tris,
                self.topo_revision.0,
            ),
            floats: self.topo_journal.encode_slice_f32(mark),
        }
    }
}

#[cfg(test)]
mod tests {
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
        assert_eq!((decoded.base_verts, decoded.base_tris, decoded.base_groups), (3, 2, 3));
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

    #[test]
    fn slice_rebases_each_record_kind_onto_the_mark() {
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
}
