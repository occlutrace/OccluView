use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TopoSliceMark {
    pub rewired: usize,
    pub added_verts: usize,
    pub added_tris: usize,
    pub collapsed: usize,
    pub retired: usize,
    /// Journal event offset where the slice starts.
    pub event_offset: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TopoSliceBase {
    pub vertex_count: u32,
    pub live_tris: u32,
    pub groups: u32,
    pub revision: u32,
}

/// Journal records past a mark, packed into integer and float streams.
#[derive(Clone, Debug, Default)]
pub struct TopoSlice {
    /// Integer stream: slice header plus rewrite, face, collapse, retire and event records.
    pub words: Vec<u32>,
    /// Fifteen floats per appended vertex: position, normals, reference, budget, area and component.
    pub floats: Vec<f32>,
}

impl TopoSlice {
    /// Return whether both streams carry no records.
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
