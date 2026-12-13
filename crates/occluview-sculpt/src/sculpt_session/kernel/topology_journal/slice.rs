use super::*;

/// Record counts the mirror has already received.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TopoSliceMark {
    pub rewired: usize,
    pub added_verts: usize,
    pub added_tris: usize,
    pub collapsed: usize,
    pub retired: usize,
    /// Journal event offset; slice encoding reads from here.
    pub event_offset: usize,
}

/// The mirror's state when a slice starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TopoSliceBase {
    pub vertex_count: u32,
    pub live_tris: u32,
    pub groups: u32,
    pub revision: u32,
}

/// An ordered journal slice taking a mirror from `base` to the current state.
#[derive(Clone, Debug, Default)]
pub struct TopoSlice {
    pub words: Vec<u32>,
    pub floats: Vec<f32>,
}

impl TopoSlice {
    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.floats.is_empty()
    }
}

impl SculptSession {
    /// The slice mark and base for the session's current state.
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

    /// Publish the records since `mark` as an ordered slice.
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
