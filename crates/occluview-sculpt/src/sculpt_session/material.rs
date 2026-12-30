//! Material coordinates: the opening-surface point each live vertex stands for.

use glam::DVec3;
use occluview_geometry::triangle_barycentric_weights;

use super::SculptSession;
use super::TopoJournal;
use super::kernel::MaterialEdit;

impl SculptSession {
    pub(super) fn star_material(&self, group: u32, target: DVec3) -> Option<DVec3> {
        let mut best: Option<(f64, [u32; 3], [f64; 3])> = None;
        for &triangle in self.topology.incident_triangles(group) {
            let Some(corners) = self.topology.triangle(triangle) else {
                continue;
            };
            let Some(weights) =
                triangle_barycentric_weights(target, corners.map(|g| self.group_v(g)))
            else {
                continue;
            };
            let inside = weights[0].min(weights[1]).min(weights[2]);
            if best.is_none_or(|(score, _, _)| inside > score) {
                best = Some((inside, corners, weights));
            }
        }
        let (_, corners, weights) = best?;
        let clamped = weights.map(|weight| weight.max(0.0));
        let total = clamped[0] + clamped[1] + clamped[2];
        if !(total > 1e-12) {
            return None;
        }
        let mut material = DVec3::ZERO;
        for (corner, weight) in corners.into_iter().zip(clamped) {
            material += self.reference_group_v(corner) * (weight / total);
        }
        material.is_finite().then_some(material)
    }

    /// Move a welded group's opening point and, with `normal`, its opening normal,
    /// journalling each vertex's first change of the stroke.
    pub(super) fn set_group_material(
        &mut self,
        journal: &mut TopoJournal,
        group: u32,
        material: DVec3,
        normal: Option<DVec3>,
    ) {
        let stored = [material.x as f32, material.y as f32, material.z as f32];
        let stored_normal = normal.map(|n| [n.x as f32, n.y as f32, n.z as f32]);
        for index in 0..self.topology.members(group).len() {
            let vertex = self.topology.members(group)[index];
            let slot = vertex as usize;
            let current = row(&self.reference_verts, slot);
            let current_normal = row(&self.reference_normals, slot);
            let next_normal = stored_normal.unwrap_or(current_normal);
            if current == stored && current_normal == next_normal {
                continue;
            }
            if self.material_mark[slot] != self.stroke_epoch {
                self.material_mark[slot] = self.stroke_epoch;
                journal.push_material(MaterialEdit {
                    vertex,
                    before: current,
                    after: current,
                    normal_before: current_normal,
                    normal_after: current_normal,
                });
            }
            self.reference_verts[slot * 3..slot * 3 + 3].copy_from_slice(&stored);
            self.reference_normals[slot * 3..slot * 3 + 3].copy_from_slice(&next_normal);
        }
    }

    pub(super) fn seal_material_edits(&self, journal: &mut TopoJournal) {
        let live = self.verts.len() / 3;
        for edit in &mut journal.material {
            let vertex = edit.vertex as usize;
            if vertex < live {
                edit.after = row(&self.reference_verts, vertex);
                edit.normal_after = row(&self.reference_normals, vertex);
            }
        }
    }

    pub(super) fn restore_material(&mut self, journal: &TopoJournal, redo: bool) {
        let live = self.verts.len() / 3;
        for edit in &journal.material {
            let vertex = edit.vertex as usize;
            if vertex >= live {
                continue;
            }
            let (value, normal) = if redo {
                (edit.after, edit.normal_after)
            } else {
                (edit.before, edit.normal_before)
            };
            self.reference_verts[vertex * 3..vertex * 3 + 3].copy_from_slice(&value);
            self.reference_normals[vertex * 3..vertex * 3 + 3].copy_from_slice(&normal);
        }
        // Restored points can change wall readings; clear the memo.
        self.reference_wall_mm.fill(f32::NAN);
    }
}

/// Three stored components of per-vertex row `vertex`.
fn row(values: &[f32], vertex: usize) -> [f32; 3] {
    [
        values[vertex * 3],
        values[vertex * 3 + 1],
        values[vertex * 3 + 2],
    ]
}
