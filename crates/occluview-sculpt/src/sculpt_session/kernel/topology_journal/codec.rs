use super::slice::{TopoSliceBase, TopoSliceMark};
use super::*;

impl TopoJournal {
    /// Encoded size of the full journal in 32-bit words, equal to
    /// `encode_u32().len() + encode_f32().len()`.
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

    /// Flat wire layout: 11-word header, rewired triples, appended corners and
    /// origins, collapsed slots, retired ids, events, then optional material.
    /// Header word 4 is reserved and always zero; `decode` rejects a nonzero value.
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
            out.push(rewire.tri);
            out.extend_from_slice(&rewire.before);
            out.extend_from_slice(&rewire.after);
        }
        for corners in &self.added_tris {
            out.extend_from_slice(corners);
        }
        for origin in &self.added_origins {
            out.push(*origin);
        }
        out.push(self.collapsed.len() as u32);
        for slot in &self.collapsed {
            out.push(slot.removed);
            out.push(slot.last);
            out.extend_from_slice(&slot.at_removed_corners);
            out.push(slot.at_removed_origin);
            out.extend_from_slice(&slot.at_last_corners);
            out.push(slot.at_last_origin);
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
            out.extend_from_slice(&added.pos);
            out.extend_from_slice(&added.nrm);
            out.extend_from_slice(&added.ref_nrm);
            out.extend_from_slice(&added.reference);
            out.push(added.budget);
            out.push(added.area);
            out.push(added.component as f32);
        }
        for edit in &self.material {
            out.extend_from_slice(&edit.before);
            out.extend_from_slice(&edit.after);
        }
        out
    }

    /// Encode the records past `mark` as a standalone journal based at `base`, with event
    /// indexes rebased onto the slice streams. `live_tris` is the end live-face count; the
    /// result is empty when no record lies past `mark` and the revision is unchanged.
    pub fn encode_slice_u32(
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
            out.push(rewire.tri);
            out.extend_from_slice(&rewire.before);
            out.extend_from_slice(&rewire.after);
        }
        for corners in &self.added_tris[mark.added_tris.min(self.added_tris.len())..] {
            out.extend_from_slice(corners);
        }
        for origin in &self.added_origins[mark.added_tris.min(self.added_origins.len())..] {
            out.push(*origin);
        }
        out.push(collapsed as u32);
        for slot in &self.collapsed[mark.collapsed.min(self.collapsed.len())..] {
            out.push(slot.removed);
            out.push(slot.last);
            out.extend_from_slice(&slot.at_removed_corners);
            out.push(slot.at_removed_origin);
            out.extend_from_slice(&slot.at_last_corners);
            out.push(slot.at_last_origin);
        }
        out.push(retired as u32);
        out.extend_from_slice(&self.retired[mark.retired.min(self.retired.len())..]);
        // Events stay chronological; indexes are rebased by each kind's mark count.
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
    pub fn encode_slice_f32(&self, mark: &TopoSliceMark) -> Vec<f32> {
        let start = mark.added_verts.min(self.added_verts.len());
        let mut out = Vec::with_capacity((self.added_verts.len() - start) * 15);
        for added in &self.added_verts[start..] {
            out.extend_from_slice(&added.pos);
            out.extend_from_slice(&added.nrm);
            out.extend_from_slice(&added.ref_nrm);
            out.extend_from_slice(&added.reference);
            out.push(added.budget);
            out.push(added.area);
            out.push(added.component as f32);
        }
        out
    }

    /// Decode one journal from its two streams; `None` on any structural mismatch.
    /// Rejects non-finite floats, a nonzero reserved header word, truncated or trailing
    /// words, a wrong float count, and per-kind event indexes that do not run 0, 1, 2, ...
    /// over every record. Corner, face and group ranges are not checked here; replay
    /// refuses them before any session state changes.
    #[allow(clippy::too_many_lines)]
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
        if words[0].checked_add(words[5]).is_none() || base_groups.checked_add(words[5]).is_none() {
            return None;
        }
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
        if cursor != words.len() || floats.len() != n_added_verts * 15 + material_vertices.len() * 6 {
            return None;
        }
        // Every record must be reachable exactly once, in record order.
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
        Some(journal)
    }
}

#[cfg(test)]
mod tests {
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
        });
        let words = journal.encode_u32();
        let floats = journal.encode_f32();
        assert_eq!(journal.encoded_size_words(), words.len() + floats.len());
        let decoded = TopoJournal::decode(&words, &floats).expect("encoded journal must decode");
        assert_eq!((decoded.base_verts, decoded.base_tris, decoded.base_groups), (3, 2, 3));
        assert_eq!((decoded.base_live_tris, decoded.live_tris), (2, 2));
        assert_eq!((decoded.base_revision, decoded.next_revision), (7, 9));
        assert_eq!(
            (decoded.rewired[0].tri, decoded.rewired[0].before, decoded.rewired[0].after),
            (0, [0, 1, 2], [0, 3, 2])
        );
        assert_eq!(decoded.added_tris, vec![[0, 3, 2]]);
        assert_eq!(decoded.added_origins, vec![1]);
        let added = &decoded.added_verts[0];
        assert_eq!((added.vertex, added.group, added.component), (3, 3, 1));
        assert_eq!(
            (added.pos, added.nrm, added.ref_nrm, added.reference),
            ([0.5, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [0.5, 0.0, 0.0])
        );
        assert_eq!((added.budget, added.area), (0.25, 0.5));
        assert_eq!((decoded.collapsed[0].removed, decoded.collapsed[0].last), (0, 2));
        assert_eq!((decoded.retired, decoded.events), (vec![1], journal.events));
        assert_eq!(
            (decoded.material[0].vertex, decoded.material[0].before, decoded.material[0].after),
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
}
