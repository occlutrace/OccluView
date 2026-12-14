//! Ordered, reversible topology edits for one stroke and their published slices.

use super::*;

mod codec;
mod replay;
mod slice;

pub use slice::TopoSlice;

/// One rewired triangle, journaled both ways. Corners are vertex ids, not group ids.
#[derive(Clone, Debug)]
pub(crate) struct TopoRewire {
    pub(crate) tri: u32,
    pub(crate) before: [u32; 3],
    pub(crate) after: [u32; 3],
}

/// One appended vertex and the per-group state redo restores for it. The position
/// and reference fields are mesh-local millimeters; `component` is the sheet component id.
#[derive(Clone, Debug)]
pub(crate) struct TopoAddedVert {
    pub(crate) vertex: u32,
    pub(crate) group: u32,
    pub(crate) component: u32,
    pub(crate) pos: [f32; 3],
    pub(crate) nrm: [f32; 3],
    pub(crate) ref_nrm: [f32; 3],
    pub(crate) reference: [f32; 3],
    pub(crate) budget: f32,
    pub(crate) area: f32,
}

/// One swap-deleted face; the last live face moves into the removed slot.
/// `at_removed_origin` and `at_last_origin` are the recorded face origins.
#[derive(Clone, Debug)]
pub(crate) struct TopoCollapsedSlot {
    pub(crate) removed: u32,
    pub(crate) last: u32,
    pub(crate) at_removed_corners: [u32; 3],
    pub(crate) at_removed_origin: u32,
    pub(crate) at_last_corners: [u32; 3],
    pub(crate) at_last_origin: u32,
}

/// Opening-surface point of one vertex before and after, in mesh-local millimeters.
#[derive(Clone, Debug)]
pub(crate) struct MaterialEdit {
    pub(crate) vertex: u32,
    pub(crate) before: [f32; 3],
    pub(crate) after: [f32; 3],
}

/// Topology edits for one stroke, replayed forward for redo and backward for undo.
#[derive(Clone, Debug, Default)]
pub struct TopoJournal {
    pub(crate) base_verts: usize,
    pub(crate) base_tris: usize,
    pub(crate) base_groups: u32,
    pub(crate) base_live_tris: usize,
    /// Live face count at the journal end.
    pub(crate) live_tris: u32,
    /// Topology revision at the journal start; redo requires it and undo
    /// requires `next_revision`.
    pub(crate) base_revision: u32,
    pub(crate) next_revision: u32,
    pub(crate) rewired: Vec<TopoRewire>,
    pub(crate) added_verts: Vec<TopoAddedVert>,
    pub(crate) added_tris: Vec<[u32; 3]>,
    pub(crate) added_origins: Vec<u32>,
    pub(crate) collapsed: Vec<TopoCollapsedSlot>,
    pub(crate) retired: Vec<u32>,
    /// Chronological order of the records above; replay follows it so reused face slots keep their ids.
    pub(crate) events: Vec<TopoEvent>,
    pub(crate) material: Vec<MaterialEdit>,
}

/// One journal record: a kind and an index into the matching vector. The
/// `KIND_*` constants are the ids written to the encoded stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TopoEvent {
    AddedVert(u32),
    AddedTri(u32),
    Rewire(u32),
    Collapse(u32),
    Retire(u32),
}

impl TopoEvent {
    const KIND_ADDED_VERT: u32 = 0;
    const KIND_ADDED_TRI: u32 = 1;
    const KIND_REWIRE: u32 = 2;
    const KIND_COLLAPSE: u32 = 3;
    const KIND_RETIRE: u32 = 4;

    fn encode(self) -> (u32, u32) {
        match self {
            TopoEvent::AddedVert(index) => (Self::KIND_ADDED_VERT, index),
            TopoEvent::AddedTri(index) => (Self::KIND_ADDED_TRI, index),
            TopoEvent::Rewire(index) => (Self::KIND_REWIRE, index),
            TopoEvent::Collapse(index) => (Self::KIND_COLLAPSE, index),
            TopoEvent::Retire(index) => (Self::KIND_RETIRE, index),
        }
    }

    fn decode(kind: u32, index: u32) -> Option<TopoEvent> {
        match kind {
            Self::KIND_ADDED_VERT => Some(TopoEvent::AddedVert(index)),
            Self::KIND_ADDED_TRI => Some(TopoEvent::AddedTri(index)),
            Self::KIND_REWIRE => Some(TopoEvent::Rewire(index)),
            Self::KIND_COLLAPSE => Some(TopoEvent::Collapse(index)),
            Self::KIND_RETIRE => Some(TopoEvent::Retire(index)),
            _ => None,
        }
    }
}

impl TopoJournal {
    pub(crate) fn push_added_vert(&mut self, added: TopoAddedVert) {
        let index = self.added_verts.len() as u32;
        self.added_verts.push(added);
        self.events.push(TopoEvent::AddedVert(index));
    }

    pub(crate) fn push_added_tri(&mut self, corners: [u32; 3]) {
        let index = self.added_tris.len() as u32;
        self.added_tris.push(corners);
        self.events.push(TopoEvent::AddedTri(index));
    }

    pub(crate) fn push_rewire(&mut self, rewire: TopoRewire) {
        let index = self.rewired.len() as u32;
        self.rewired.push(rewire);
        self.events.push(TopoEvent::Rewire(index));
    }

    pub(crate) fn push_collapse(&mut self, slot: TopoCollapsedSlot) {
        let index = self.collapsed.len() as u32;
        self.collapsed.push(slot);
        self.events.push(TopoEvent::Collapse(index));
    }

    pub(crate) fn push_retired(&mut self, group: u32) {
        let index = self.retired.len() as u32;
        self.retired.push(group);
        self.events.push(TopoEvent::Retire(index));
    }

    pub(crate) fn push_material(&mut self, edit: MaterialEdit) {
        self.material.push(edit);
    }

    /// No stored record; base counts and revisions alone do not make a journal non-empty.
    pub(crate) fn is_empty(&self) -> bool {
        self.rewired.is_empty()
            && self.added_verts.is_empty()
            && self.added_tris.is_empty()
            && self.collapsed.is_empty()
            && self.retired.is_empty()
            && self.events.is_empty()
            && self.material.is_empty()
    }

    pub(crate) fn clear_for_stroke(&mut self, verts: usize, tris: usize, groups: u32, live: u32) {
        self.base_verts = verts;
        self.base_tris = tris;
        self.base_groups = groups;
        self.base_live_tris = live as usize;
        self.live_tris = live;
        self.base_revision = 0;
        self.next_revision = 0;
        self.rewired.clear();
        self.added_verts.clear();
        self.added_tris.clear();
        self.added_origins.clear();
        self.collapsed.clear();
        self.retired.clear();
        self.events.clear();
        self.material.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_only_journal_restores_reference_points_on_undo_and_redo() {
        let mut session = SculptSession::new(
            vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            vec![0, 1, 2],
        )
        .expect("valid mesh fixture");
        session.start_stroke();
        let mut journal = std::mem::take(&mut session.topo_journal);
        session.set_group_material(&mut journal, 0, DVec3::new(0.25, 0.5, 0.75));
        session.topo_journal = journal;
        let record = session.end_stroke();
        assert!(!record.journal.is_empty());
        session
            .restore_topo(&record.indices, &record.before, false, &record.journal)
            .expect("material undo must apply");
        assert_eq!(session.reference_group_v(0), DVec3::ZERO);
        session
            .restore_topo(&record.indices, &record.after, true, &record.journal)
            .expect("material redo must apply");
        assert_eq!(session.reference_group_v(0), DVec3::new(0.25, 0.5, 0.75));
    }
}
