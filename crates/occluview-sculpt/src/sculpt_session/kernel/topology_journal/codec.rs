use super::slice::{TopoSliceBase, TopoSliceMark};
use super::*;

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

fn push_added_vert_floats(out: &mut Vec<f32>, added: &TopoAddedVert) {
    out.extend_from_slice(&added.pos);
    out.extend_from_slice(&added.nrm);
    out.extend_from_slice(&added.ref_nrm);
    out.extend_from_slice(&added.reference);
    out.push(added.budget);
    out.push(added.area);
    out.push(added.component as f32);
}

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
        let f32_words = self.added_verts.len() * 15 + self.material.len() * 6;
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

    /// 15 floats per appended vertex, then 6 per material edit.
    pub fn encode_f32(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.added_verts.len() * 15 + self.material.len() * 6);
        for added in &self.added_verts {
            push_added_vert_floats(&mut out, added);
        }
        for edit in &self.material {
            out.extend_from_slice(&edit.before);
            out.extend_from_slice(&edit.after);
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
        for added in &self.added_verts[start..] {
            push_added_vert_floats(&mut out, added);
        }
        out
    }

    /// Decode one journal from its two streams; `None` on any structural mismatch.
    #[expect(
        clippy::too_many_lines,
        reason = "one decoder validates the header, sections, events and floats in order"
    )]
    pub fn decode(words: &[u32], floats: &[f32]) -> Option<TopoJournal> {
        if floats.iter().any(|value| !value.is_finite()) {
            return None;
        }
        if words.is_empty() && floats.is_empty() {
            return Some(TopoJournal::default());
        }
        if words.len() < 11 {
            return None;
        }
        let (base_verts, base_tris, base_groups) = (words[0] as usize, words[1] as usize, words[2]);
        let end_vertices = words[0].checked_add(words[5])?;
        let end_groups = base_groups.checked_add(words[5])?;
        let (n_rewired, reserved_word, n_added_verts, n_added_tris) = (
            words[3] as usize,
            words[4] as usize,
            words[5] as usize,
            words[6] as usize,
        );
        let (base_live_tris, live_tris) = (words[7] as usize, words[8]);
        let (base_revision, next_revision) = (words[9], words[10]);
        let mut journal = TopoJournal {
            base_verts,
            base_tris,
            base_groups,
            base_live_tris,
            live_tris,
            base_revision,
            next_revision,
            ..TopoJournal::default()
        };
        let mut cursor = 11;
        let take = |cursor: &mut usize, count: usize| -> Option<Vec<u32>> {
            let end = cursor.checked_add(count)?;
            if end > words.len() {
                return None;
            }
            let slice = words[*cursor..end].to_vec();
            *cursor = end;
            Some(slice)
        };
        for _ in 0..n_rewired {
            let head = take(&mut cursor, 7)?;
            journal.rewired.push(TopoRewire {
                tri: head[0],
                before: [head[1], head[2], head[3]],
                after: [head[4], head[5], head[6]],
            });
        }
        if reserved_word != 0 {
            return None;
        }
        for _ in 0..n_added_tris {
            let corners = take(&mut cursor, 3)?;
            journal
                .added_tris
                .push([corners[0], corners[1], corners[2]]);
        }
        for _ in 0..n_added_tris {
            journal.added_origins.push(*take(&mut cursor, 1)?.first()?);
        }
        let n_collapsed = take(&mut cursor, 1)?[0] as usize;
        for _ in 0..n_collapsed {
            let head = take(&mut cursor, 10)?;
            if head[0] > head[1] {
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
        let n_retired = take(&mut cursor, 1)?[0] as usize;
        journal.retired = take(&mut cursor, n_retired)?;
        if cursor < words.len() {
            let n_events = take(&mut cursor, 1)?[0] as usize;
            for _ in 0..n_events {
                let head = take(&mut cursor, 2)?;
                journal.events.push(TopoEvent::decode(head[0], head[1])?);
            }
        } else if n_rewired > 0
            || n_added_verts > 0
            || n_added_tris > 0
            || n_collapsed > 0
            || n_retired > 0
        {
            return None;
        }
        let material_vertices = if cursor < words.len() {
            let n_material = take(&mut cursor, 1)?[0] as usize;
            if n_material == 0 {
                return None;
            }
            take(&mut cursor, n_material)?
        } else {
            Vec::new()
        };
        if cursor != words.len() || floats.len() != n_added_verts * 15 + material_vertices.len() * 6
        {
            return None;
        }
        let mut next = [0u32; 5];
        for event in &journal.events {
            let (kind, index) = event.encode();
            if next[kind as usize] != index {
                return None;
            }
            next[kind as usize] += 1;
        }
        if next[TopoEvent::KIND_ADDED_VERT as usize] as usize != n_added_verts
            || next[TopoEvent::KIND_ADDED_TRI as usize] as usize != n_added_tris
            || next[TopoEvent::KIND_REWIRE as usize] as usize != n_rewired
            || next[TopoEvent::KIND_COLLAPSE as usize] as usize != n_collapsed
            || next[TopoEvent::KIND_RETIRE as usize] as usize != n_retired
        {
            return None;
        }
        for index in 0..n_added_verts {
            let base = index * 15;
            let field = |offset: usize| floats[base + offset];
            journal.added_verts.push(TopoAddedVert {
                vertex: (base_verts + index) as u32,
                group: base_groups + index as u32,
                pos: [field(0), field(1), field(2)],
                nrm: [field(3), field(4), field(5)],
                ref_nrm: [field(6), field(7), field(8)],
                reference: [field(9), field(10), field(11)],
                budget: field(12),
                area: field(13),
                component: {
                    let c = field(14);
                    if !c.is_finite() || c < 0.0 || c >= 16_777_216.0 || c.fract() != 0.0 {
                        return None;
                    }
                    c as u32
                },
            });
        }
        let material_floats = &floats[n_added_verts * 15..];
        for (index, &vertex) in material_vertices.iter().enumerate() {
            let value = &material_floats[index * 6..index * 6 + 6];
            if value.iter().any(|component| !component.is_finite()) {
                return None;
            }
            journal.material.push(MaterialEdit {
                vertex,
                before: [value[0], value[1], value[2]],
                after: [value[3], value[4], value[5]],
            });
        }
        let corner_in_range =
            |corners: &[u32; 3]| corners.iter().all(|&vertex| vertex < end_vertices);
        let max_tris = base_tris.checked_add(n_added_tris)?;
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
                .any(|&vertex| vertex >= end_vertices)
        {
            return None;
        }
        Some(journal)
    }
}

#[cfg(test)]
mod tests;
