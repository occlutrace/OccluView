//! Captures topology journal changes since a mark as u32 words and f32 vertex data.
//! Material edits are excluded from the encoded slice.

use crate::sculpt_session::SculptSession;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TopoSliceMark {
    pub rewired: usize,
    pub added_verts: usize,
    pub added_tris: usize,
    pub collapsed: usize,
    pub retired: usize,
    pub event_offset: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TopoSliceBase {
    pub vertex_count: u32,
    pub live_tris: u32,
    pub groups: u32,
    pub revision: u32,
}

/// Topology journal records past a mark; material edits are not included.
#[derive(Clone, Debug, Default)]
pub struct TopoSlice {
    /// Integer stream: header, rewires, added corners and origins, collapses, retires, events.
    pub words: Vec<u32>,
    /// Fifteen floats per appended vertex: position, normals, reference, budget, area, component.
    /// A component of `-1 - c` marks a seam twin welded into the previous vertex's group.
    pub floats: Vec<f32>,
}

impl TopoSlice {
    /// True when both streams are empty.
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
mod tests;
