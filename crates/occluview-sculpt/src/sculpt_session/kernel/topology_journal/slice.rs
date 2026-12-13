use super::*;

/// How many records of each kind the mirror has already received. Every
/// published topology slice is the journal past this mark, so the mirror
/// replays the same ordered operation stream the kernel ran.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TopoSliceMark {
    pub rewired: usize,
    pub added_verts: usize,
    pub added_tris: usize,
    pub collapsed: usize,
    pub retired: usize,
    /// Event offset for an append-only journal. Slice encoding reads the
    /// records at and after this offset.
    pub event_offset: usize,
}

/// The mirror's exact state when a slice starts. Replay depends on these
/// counts and the ordered records, so the base and slice form one contract.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TopoSliceBase {
    pub vertex_count: u32,
    pub live_tris: u32,
    pub groups: u32,
    pub revision: u32,
}

/// One self-contained, ordered journal slice: a valid standalone journal
/// that takes a mirror from `base` to the session's current state.
#[derive(Clone, Debug, Default)]
pub struct TopoSlice {
    /// Encoded integer records of the slice.
    pub words: Vec<u32>,
    /// Encoded float payloads of the slice.
    pub floats: Vec<f32>,
}

impl TopoSlice {
    /// Whether the slice carries no records.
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

    /// Publish every topology record recorded since `mark` as its own
    /// ordered journal. The full stroke journal is untouched; this is the
    /// slice the display mirror has not seen.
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
