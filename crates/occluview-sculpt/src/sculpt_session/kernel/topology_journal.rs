//! Ordered, reversible topology edits for one stroke and their published slices.

use super::*;

mod codec;
mod replay;
mod slice;

pub use slice::{TopoSlice, TopoSliceBase, TopoSliceMark};

/// One rewired triangle, journaled both ways. Corners are vertex ids, not group ids.
#[derive(Clone, Debug)]
pub(crate) struct TopoRewire {
    pub(crate) tri: u32,
    pub(crate) before: [u32; 3],
    pub(crate) after: [u32; 3],
}

/// One appended vertex with everything a redo needs to reproduce it.
#[derive(Clone, Debug)]
pub(crate) struct TopoAddedVert {
    pub(crate) vertex: u32,
    pub(crate) group: u32,
    pub(crate) component: u32,
    pub(crate) pos: [f32; 3],
    pub(crate) nrm: [f32; 3],
    pub(crate) ref_nrm: [f32; 3],
    /// Position on the opening surface, which is not the live pose after undo/redo.
    pub(crate) reference: [f32; 3],
    pub(crate) budget: f32,
    pub(crate) area: f32,
}

/// One swap-deleted face, journaled both ways. The last live face moves into the
/// removed slot; undo writes both slots back and extends the live prefix.
#[derive(Clone, Debug)]
pub(crate) struct TopoCollapsedSlot {
    pub(crate) removed: u32,
    pub(crate) last: u32,
    pub(crate) at_removed_corners: [u32; 3],
    pub(crate) at_removed_origin: u32,
    pub(crate) at_last_corners: [u32; 3],
    pub(crate) at_last_origin: u32,
}

/// A material coordinate the stroke moved, before and after.
#[derive(Clone, Debug)]
pub(crate) struct MaterialEdit {
    pub(crate) vertex: u32,
    pub(crate) before: [f32; 3],
    pub(crate) after: [f32; 3],
}

/// Everything one stroke changed in live topology, plus the material coordinates it moved.
#[derive(Clone, Debug, Default)]
pub struct TopoJournal {
    pub(crate) base_verts: usize,
    pub(crate) base_tris: usize,
    pub(crate) base_groups: u32,
    pub(crate) base_live_tris: usize,
    pub(crate) live_tris: u32,
    /// Session topology revision when the stroke started; undo expects `next_revision`, redo expects `base`.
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
    /// Material coordinates the remesh moved, unordered. Written after the topology replay.
    pub(crate) material: Vec<MaterialEdit>,
}

/// Where a record sits in the stroke's order; `index` names it inside its own vector.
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
