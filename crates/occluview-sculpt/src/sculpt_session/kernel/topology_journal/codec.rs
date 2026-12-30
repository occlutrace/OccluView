//! Binary codec for topology journal records in word and float streams.

use super::slice::{TopoSliceBase, TopoSliceMark};
use super::{MaterialEdit, TopoAddedVert, TopoCollapsedSlot, TopoEvent, TopoJournal, TopoRewire};

fn push_rewire_words(out: &mut Vec<u32>, rewire: &TopoRewire) {
    out.push(rewire.tri);
    out.extend_from_slice(&rewire.before);
    out.extend_from_slice(&rewire.after);
}

fn push_collapsed_slot_words(out: &mut Vec<u32>, slot: &TopoCollapsedSlot) {
    out.push(slot.removed);
    out.push(slot.last);
    out.extend_from_slice(&slot.at_removed_corners);
    out.push(slot.at_removed_origin);
    out.extend_from_slice(&slot.at_last_corners);
    out.push(slot.at_last_origin);
}

/// A seam twin carries its component as `-1 - component`.
fn push_added_vert_floats(out: &mut Vec<f32>, added: &TopoAddedVert, twin: bool) {
    out.extend_from_slice(&added.pos);
    out.extend_from_slice(&added.nrm);
    out.extend_from_slice(&added.ref_nrm);
    out.extend_from_slice(&added.reference);
    out.push(added.budget);
    out.push(added.area);
    let component = added.component as f32;
    out.push(if twin { -1.0 - component } else { component });
}

/// Floats per material edit: opening point and normal, before and after.
const MATERIAL_EDIT_FLOATS: usize = 12;

impl TopoJournal {
    /// Word count of both encoded streams; zero for an empty journal.
    pub fn encoded_size_words(&self) -> usize {
        if self.is_empty() {
            return 0;
        }
        let rewired = self.rewired.len() * 7;
        let added_tris = self.added_tris.len() * 3;
        let origins = self.added_origins.len();
        let collapsed = 1 + self.collapsed.len() * 10;
        let retired = 1 + self.retired.len();
        let events = 1 + self.events.len() * 2;
        let material = if self.material.is_empty() {
            0
        } else {
            1 + self.material.len()
        };
        let u32_words =
            11 + rewired + added_tris + origins + collapsed + retired + events + material;
        let f32_words = self.added_verts.len() * 15 + self.material.len() * MATERIAL_EDIT_FLOATS;
        u32_words + f32_words
    }

    /// Wire layout in `u32` words; returns empty for an empty journal.
    pub fn encode_u32(&self) -> Vec<u32> {
        if self.is_empty() {
            return Vec::new();
        }
        let mut out = vec![
            self.base_verts as u32,
            self.base_tris as u32,
            self.base_groups,
            self.rewired.len() as u32,
            0,
            self.added_verts.len() as u32,
            self.added_tris.len() as u32,
            self.base_live_tris as u32,
            self.live_tris,
            self.base_revision,
            self.next_revision,
        ];
        for rewire in &self.rewired {
            push_rewire_words(&mut out, rewire);
        }
        for corners in &self.added_tris {
            out.extend_from_slice(corners);
        }
        for origin in &self.added_origins {
            out.push(*origin);
        }
        out.push(self.collapsed.len() as u32);
        for slot in &self.collapsed {
            push_collapsed_slot_words(&mut out, slot);
        }
        out.push(self.retired.len() as u32);
        out.extend_from_slice(&self.retired);
        out.push(self.events.len() as u32);
        for event in &self.events {
            let (kind, index) = event.encode();
            out.push(kind);
            out.push(index);
        }
        if !self.material.is_empty() {
            out.push(self.material.len() as u32);
            out.extend(self.material.iter().map(|edit| edit.vertex));
        }
        out
    }

    /// 15 floats per appended vertex, then 12 per material edit.
    pub fn encode_f32(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(
            self.added_verts.len() * 15 + self.material.len() * MATERIAL_EDIT_FLOATS,
        );
        for (index, added) in self.added_verts.iter().enumerate() {
            push_added_vert_floats(&mut out, added, self.is_seam_twin(index));
        }
        for edit in &self.material {
            out.extend_from_slice(&edit.before);
            out.extend_from_slice(&edit.after);
            out.extend_from_slice(&edit.normal_before);
            out.extend_from_slice(&edit.normal_after);
        }
        out
    }

    /// Encode the topology records past `mark` as a standalone journal based at `base`.
    pub(crate) fn encode_slice_u32(
        &self,
        mark: &TopoSliceMark,
        base: &TopoSliceBase,
        live_tris: u32,
        next_revision: u32,
    ) -> Vec<u32> {
        let rewired = self.rewired.len().saturating_sub(mark.rewired);
        let added_verts = self.added_verts.len().saturating_sub(mark.added_verts);
        let added_tris = self.added_tris.len().saturating_sub(mark.added_tris);
        let collapsed = self.collapsed.len().saturating_sub(mark.collapsed);
        let retired = self.retired.len().saturating_sub(mark.retired);
        if rewired + added_verts + added_tris + collapsed + retired == 0
            && base.revision == next_revision
        {
            return Vec::new();
        }
        let mut out = vec![
            base.vertex_count,
            base.live_tris,
            base.groups,
            rewired as u32,
            0,
            added_verts as u32,
            added_tris as u32,
            base.live_tris,
            live_tris,
            base.revision,
            next_revision,
        ];
        for rewire in &self.rewired[mark.rewired.min(self.rewired.len())..] {
            push_rewire_words(&mut out, rewire);
        }
        for corners in &self.added_tris[mark.added_tris.min(self.added_tris.len())..] {
            out.extend_from_slice(corners);
        }
        for origin in &self.added_origins[mark.added_tris.min(self.added_origins.len())..] {
            out.push(*origin);
        }
        out.push(collapsed as u32);
        for slot in &self.collapsed[mark.collapsed.min(self.collapsed.len())..] {
            push_collapsed_slot_words(&mut out, slot);
        }
        out.push(retired as u32);
        out.extend_from_slice(&self.retired[mark.retired.min(self.retired.len())..]);
        let tail = &self.events[mark.event_offset.min(self.events.len())..];
        let count_at = out.len();
        out.push(0);
        let mut count = 0u32;
        for event in tail {
            let (kind, index) = event.encode();
            let first = match kind {
                TopoEvent::KIND_ADDED_VERT => mark.added_verts,
                TopoEvent::KIND_ADDED_TRI => mark.added_tris,
                TopoEvent::KIND_REWIRE => mark.rewired,
                TopoEvent::KIND_COLLAPSE => mark.collapsed,
                _ => mark.retired,
            } as u32;
            out.push(kind);
            out.push(index - first);
            count += 1;
        }
        out[count_at] = count;
        out
    }

    /// The f32 half of a slice: 15 floats per appended vertex past `mark`.
    pub(crate) fn encode_slice_f32(&self, mark: &TopoSliceMark) -> Vec<f32> {
        let start = mark.added_verts.min(self.added_verts.len());
        let mut out = Vec::with_capacity((self.added_verts.len() - start) * 15);
        for (index, added) in self.added_verts.iter().enumerate().skip(start) {
            push_added_vert_floats(&mut out, added, self.is_seam_twin(index));
        }
        out
    }

    /// Decode one journal from its two streams; `None` on any structural mismatch.
    pub fn decode(words: &[u32], floats: &[f32]) -> Option<TopoJournal> {
        if floats.iter().any(|value| !value.is_finite()) {
            return None;
        }
        if words.is_empty() && floats.is_empty() {
            return Some(TopoJournal::default());
        }
        let header = DecodeHeader::parse(words)?;
        let mut journal = header.new_journal();
        let mut cursor = WordCursor {
            words,
            position: 11,
        };
        decode_rewires(&mut cursor, &header, &mut journal)?;
        if header.reserved_word != 0 {
            return None;
        }
        decode_added_tris(&mut cursor, &header, &mut journal)?;
        decode_added_origins(&mut cursor, &header, &mut journal)?;
        decode_collapsed(&mut cursor, &mut journal)?;
        let n_collapsed = journal.collapsed.len();
        let n_retired = decode_retired(&mut cursor, &mut journal)?;
        decode_events(&mut cursor, &mut journal)?;
        let material_vertices = decode_material_vertices(&mut cursor)?;
        if !cursor.is_exhausted()
            || floats.len()
                != header.n_added_verts * 15 + material_vertices.len() * MATERIAL_EDIT_FLOATS
        {
            return None;
        }
        validate_event_sequence(&journal, &header, n_collapsed, n_retired)?;
        decode_added_verts(floats, &header, &mut journal)?;
        decode_material(floats, &header, &material_vertices, &mut journal)?;
        validate_journal_ranges(&journal, &header, &material_vertices)?;
        Some(journal)
    }
}

struct DecodeHeader {
    base_verts: usize,
    base_tris: usize,
    base_groups: u32,
    end_vertices: u32,
    n_rewired: usize,
    reserved_word: usize,
    n_added_verts: usize,
    n_added_tris: usize,
    base_live_tris: usize,
    live_tris: u32,
    base_revision: u32,
    next_revision: u32,
}

impl DecodeHeader {
    fn parse(words: &[u32]) -> Option<Self> {
        if words.len() < 11 {
            return None;
        }
        let (base_verts, base_tris, base_groups) = (words[0] as usize, words[1] as usize, words[2]);
        let end_vertices = words[0].checked_add(words[5])?;
        base_groups.checked_add(words[5])?;
        let (n_rewired, reserved_word, n_added_verts, n_added_tris) = (
            words[3] as usize,
            words[4] as usize,
            words[5] as usize,
            words[6] as usize,
        );
        let (base_live_tris, live_tris) = (words[7] as usize, words[8]);
        let (base_revision, next_revision) = (words[9], words[10]);
        // Faces are dense: a stroke opens on `base_tris` live ones and appends the rest.
        if base_live_tris != base_tris
            || live_tris as usize > base_tris.checked_add(n_added_tris)?
        {
            return None;
        }
        Some(Self {
            base_verts,
            base_tris,
            base_groups,
            end_vertices,
            n_rewired,
            reserved_word,
            n_added_verts,
            n_added_tris,
            base_live_tris,
            live_tris,
            base_revision,
            next_revision,
        })
    }

    fn new_journal(&self) -> TopoJournal {
        TopoJournal {
            base_verts: self.base_verts,
            base_tris: self.base_tris,
            base_groups: self.base_groups,
            base_live_tris: self.base_live_tris,
            live_tris: self.live_tris,
            base_revision: self.base_revision,
            next_revision: self.next_revision,
            ..TopoJournal::default()
        }
    }
}

struct WordCursor<'a> {
    words: &'a [u32],
    position: usize,
}

impl WordCursor<'_> {
    fn take(&mut self, count: usize) -> Option<Vec<u32>> {
        let end = self.position.checked_add(count)?;
        if end > self.words.len() {
            return None;
        }
        let slice = self.words[self.position..end].to_vec();
        self.position = end;
        Some(slice)
    }

    fn is_exhausted(&self) -> bool {
        self.position == self.words.len()
    }
}

fn decode_rewires(
    cursor: &mut WordCursor<'_>,
    header: &DecodeHeader,
    journal: &mut TopoJournal,
) -> Option<()> {
    for _ in 0..header.n_rewired {
        let head = cursor.take(7)?;
        journal.rewired.push(TopoRewire {
            tri: head[0],
            before: [head[1], head[2], head[3]],
            after: [head[4], head[5], head[6]],
        });
    }
    Some(())
}

fn decode_added_tris(
    cursor: &mut WordCursor<'_>,
    header: &DecodeHeader,
    journal: &mut TopoJournal,
) -> Option<()> {
    for _ in 0..header.n_added_tris {
        let corners = cursor.take(3)?;
        journal
            .added_tris
            .push([corners[0], corners[1], corners[2]]);
    }
    Some(())
}

fn decode_added_origins(
    cursor: &mut WordCursor<'_>,
    header: &DecodeHeader,
    journal: &mut TopoJournal,
) -> Option<()> {
    for _ in 0..header.n_added_tris {
        journal.added_origins.push(*cursor.take(1)?.first()?);
    }
    Some(())
}

fn decode_collapsed(cursor: &mut WordCursor<'_>, journal: &mut TopoJournal) -> Option<()> {
    let n_collapsed = cursor.take(1)?[0] as usize;
    for _ in 0..n_collapsed {
        let head = cursor.take(10)?;
        // One slot holds one face, so both of its descriptions agree.
        if head[0] > head[1] || (head[0] == head[1] && head[2..5] != head[6..9]) {
            return None;
        }
        journal.collapsed.push(TopoCollapsedSlot {
            removed: head[0],
            last: head[1],
            at_removed_corners: [head[2], head[3], head[4]],
            at_removed_origin: head[5],
            at_last_corners: [head[6], head[7], head[8]],
            at_last_origin: head[9],
        });
    }
    Some(())
}

fn decode_retired(cursor: &mut WordCursor<'_>, journal: &mut TopoJournal) -> Option<usize> {
    let n_retired = cursor.take(1)?[0] as usize;
    journal.retired = cursor.take(n_retired)?;
    Some(n_retired)
}

fn decode_events(cursor: &mut WordCursor<'_>, journal: &mut TopoJournal) -> Option<()> {
    let n_events = cursor.take(1)?[0] as usize;
    for _ in 0..n_events {
        let head = cursor.take(2)?;
        journal.events.push(TopoEvent::decode(head[0], head[1])?);
    }
    Some(())
}

fn decode_material_vertices(cursor: &mut WordCursor<'_>) -> Option<Vec<u32>> {
    if cursor.position < cursor.words.len() {
        let n_material = cursor.take(1)?[0] as usize;
        if n_material == 0 {
            return None;
        }
        cursor.take(n_material)
    } else {
        Some(Vec::new())
    }
}

fn validate_event_sequence(
    journal: &TopoJournal,
    header: &DecodeHeader,
    n_collapsed: usize,
    n_retired: usize,
) -> Option<()> {
    let mut next = [0u32; 5];
    for event in &journal.events {
        let (kind, index) = event.encode();
        if next[kind as usize] != index {
            return None;
        }
        next[kind as usize] += 1;
    }
    if next[TopoEvent::KIND_ADDED_VERT as usize] as usize != header.n_added_verts
        || next[TopoEvent::KIND_ADDED_TRI as usize] as usize != header.n_added_tris
        || next[TopoEvent::KIND_REWIRE as usize] as usize != header.n_rewired
        || next[TopoEvent::KIND_COLLAPSE as usize] as usize != n_collapsed
        || next[TopoEvent::KIND_RETIRE as usize] as usize != n_retired
    {
        return None;
    }
    Some(())
}

fn decode_added_verts(
    floats: &[f32],
    header: &DecodeHeader,
    journal: &mut TopoJournal,
) -> Option<()> {
    let mut groups = header.base_groups;
    for index in 0..header.n_added_verts {
        let base = index * 15;
        let field = |offset: usize| floats[base + offset];
        let stored = field(14);
        let twin = stored < 0.0;
        let component = if twin { -1.0 - stored } else { stored };
        if !(0.0..16_777_216.0).contains(&component) || component.fract() != 0.0 {
            return None;
        }
        // A twin joins the group its predecessor opened.
        if twin {
            if groups == header.base_groups {
                return None;
            }
        } else {
            groups += 1;
        }
        journal.added_verts.push(TopoAddedVert {
            vertex: (header.base_verts + index) as u32,
            group: groups - 1,
            pos: [field(0), field(1), field(2)],
            nrm: [field(3), field(4), field(5)],
            ref_nrm: [field(6), field(7), field(8)],
            reference: [field(9), field(10), field(11)],
            budget: field(12),
            area: field(13),
            component: component as u32,
        });
    }
    Some(())
}

fn decode_material(
    floats: &[f32],
    header: &DecodeHeader,
    material_vertices: &[u32],
    journal: &mut TopoJournal,
) -> Option<()> {
    let material_floats = &floats[header.n_added_verts * 15..];
    for (index, &vertex) in material_vertices.iter().enumerate() {
        let start = index * MATERIAL_EDIT_FLOATS;
        let value = &material_floats[start..start + MATERIAL_EDIT_FLOATS];
        if value.iter().any(|component| !component.is_finite()) {
            return None;
        }
        journal.material.push(MaterialEdit {
            vertex,
            before: [value[0], value[1], value[2]],
            after: [value[3], value[4], value[5]],
            normal_before: [value[6], value[7], value[8]],
            normal_after: [value[9], value[10], value[11]],
        });
    }
    Some(())
}

fn validate_journal_ranges(
    journal: &TopoJournal,
    header: &DecodeHeader,
    material_vertices: &[u32],
) -> Option<()> {
    let corner_in_range =
        |corners: &[u32; 3]| corners.iter().all(|&vertex| vertex < header.end_vertices);
    let end_groups = journal.end_groups()?;
    let max_tris = header.base_tris.checked_add(header.n_added_tris)?;
    if !journal.added_tris.iter().all(&corner_in_range)
        || !journal.rewired.iter().all(|rewire| {
            corner_in_range(&rewire.before)
                && corner_in_range(&rewire.after)
                && (rewire.tri as usize) < max_tris
        })
        || !journal.collapsed.iter().all(|slot| {
            corner_in_range(&slot.at_removed_corners)
                && corner_in_range(&slot.at_last_corners)
                && (slot.removed as usize) < max_tris
                && (slot.last as usize) < max_tris
        })
        || journal.retired.iter().any(|&group| group >= end_groups)
        || material_vertices
            .iter()
            .any(|&vertex| vertex >= header.end_vertices)
    {
        return None;
    }
    Some(())
}

#[cfg(test)]
mod tests;
