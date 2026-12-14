//! Exclusion masks for both scans of an alignment, keyed by mesh identity.

use std::sync::Arc;

use glam::DVec3;
use occluview_align::{apply_brush, invert, set_all, MaskEdit, Rigid, INCLUDED};

pub(crate) const MARKED_OUT_COLOR: [u8; 4] = [58, 108, 196, 255];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AlignSide {
    #[default]
    Moving,
    Fixed,
}

impl AlignSide {
    pub(crate) const BOTH: [Self; 2] = [Self::Moving, Self::Fixed];
}

/// Result of a whole-mesh command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MaskCommandOutcome {
    pub(crate) marked: usize,
    pub(crate) vertex_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MaskCommand {
    FitEverywhere,
    FitNowhere,
    InvertMarkings,
    /// Keep only a disc of surface at each arrow end as the matching region.
    MarkAutomatic,
}

impl MaskCommand {
    pub(crate) const ALL: [Self; 4] = [
        Self::FitEverywhere,
        Self::FitNowhere,
        Self::InvertMarkings,
        Self::MarkAutomatic,
    ];

    pub(crate) fn label_key(self) -> crate::i18n::MessageId {
        match self {
            Self::FitEverywhere => crate::i18n::message_id!("align-mask-fit-everywhere"),
            Self::FitNowhere => crate::i18n::message_id!("align-mask-fit-nowhere"),
            Self::InvertMarkings => crate::i18n::message_id!("align-mask-invert"),
            Self::MarkAutomatic => crate::i18n::message_id!("align-mask-automatic"),
        }
    }

    pub(crate) fn hint_key(self) -> crate::i18n::MessageId {
        match self {
            Self::FitEverywhere => crate::i18n::message_id!("align-mask-fit-everywhere-hint"),
            Self::FitNowhere => crate::i18n::message_id!("align-mask-fit-nowhere-hint"),
            Self::InvertMarkings => crate::i18n::message_id!("align-mask-invert-hint"),
            Self::MarkAutomatic => crate::i18n::message_id!("align-mask-automatic-hint"),
        }
    }

    pub(crate) fn report_key(self) -> crate::i18n::MessageId {
        match self {
            Self::FitEverywhere => crate::i18n::message_id!("align-mask-fit-everywhere-report"),
            Self::FitNowhere => crate::i18n::message_id!("align-mask-fit-nowhere-report"),
            Self::InvertMarkings => crate::i18n::message_id!("align-mask-invert-report"),
            Self::MarkAutomatic => crate::i18n::message_id!("align-mask-automatic-report"),
        }
    }

    pub(crate) fn report_side_key(self) -> crate::i18n::MessageId {
        match self {
            Self::FitEverywhere => crate::i18n::message_id!("align-mask-fit-everywhere-report-one"),
            Self::FitNowhere => crate::i18n::message_id!("align-mask-fit-nowhere-report-one"),
            Self::InvertMarkings => crate::i18n::message_id!("align-mask-invert-report-one"),
            Self::MarkAutomatic => crate::i18n::message_id!("align-mask-automatic-report-one"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MaskIdentity {
    pub(crate) geometry: u64,
    pub(crate) vertex_count: usize,
}

#[derive(Clone, Debug, Default)]
struct SideMarkings {
    mask: Option<Arc<Vec<u8>>>,
    painted_on: Option<MaskIdentity>,
    /// Count of `EXCLUDED` bytes, kept in step with `mask`.
    marked: usize,
    touched: Vec<u32>,
}

impl SideMarkings {
    fn mask_for_mesh(&self, mesh: MaskIdentity) -> Option<&Arc<Vec<u8>>> {
        if self.painted_on != Some(mesh) {
            return None;
        }
        self.mask
            .as_ref()
            .filter(|mask| mask.len() == mesh.vertex_count)
    }

    fn stale_for(&self, mesh: MaskIdentity) -> bool {
        self.mask.is_some() && self.mask_for_mesh(mesh).is_none()
    }

    fn take_for_edit(&mut self, mesh: MaskIdentity) -> Arc<Vec<u8>> {
        let existing = self.mask.take().filter(|_| self.painted_on == Some(mesh));
        self.painted_on = Some(mesh);
        match existing {
            Some(existing) if existing.len() == mesh.vertex_count => existing,
            _ => {
                self.marked = 0;
                Arc::new(vec![INCLUDED; mesh.vertex_count])
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Markings {
    moving: SideMarkings,
    fixed: SideMarkings,
    /// Bumped on every change; caches key on this, not on mask contents.
    revision: u64,
    stroke_open: bool,
}

impl Markings {
    fn side(&self, side: AlignSide) -> &SideMarkings {
        match side {
            AlignSide::Moving => &self.moving,
            AlignSide::Fixed => &self.fixed,
        }
    }

    fn side_mut(&mut self, side: AlignSide) -> &mut SideMarkings {
        match side {
            AlignSide::Moving => &mut self.moving,
            AlignSide::Fixed => &mut self.fixed,
        }
    }

    pub(crate) fn mask_for(&self, side: AlignSide, mesh: MaskIdentity) -> Option<Arc<Vec<u8>>> {
        self.side(side).mask_for_mesh(mesh).map(Arc::clone)
    }

    pub(crate) fn stale_for(&self, side: AlignSide, mesh: MaskIdentity) -> bool {
        self.side(side).stale_for(mesh)
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// Vertices the last dab changed, in ascending order; a whole-mesh command empties it.
    pub(crate) fn touched(&self, side: AlignSide) -> &[u32] {
        &self.side(side).touched
    }

    pub(crate) fn close_stroke(&mut self) -> bool {
        std::mem::take(&mut self.stroke_open)
    }

    /// Whether either side still holds a mask, including one whose last mark was erased.
    pub(crate) fn has_any_mask(&self) -> bool {
        self.moving.mask.is_some() || self.fixed.mask.is_some()
    }

    pub(crate) fn has_marks(&self, side: AlignSide, mesh: MaskIdentity) -> bool {
        let state = self.side(side);
        state.marked > 0 && state.mask_for_mesh(mesh).is_some()
    }

    /// Paint one dab; returns how many vertices changed.
    pub(crate) fn dab(&mut self, side: AlignSide, mesh: &MarkedMesh<'_>, edit: &MaskEdit) -> usize {
        let mut touched = std::mem::take(&mut self.side_mut(side).touched);
        let mut owned = self.side_mut(side).take_for_edit(mesh.identity());
        touched.clear();
        // The dab holds the only reference, so Arc::make_mut edits in place.
        let changed = apply_brush(
            Arc::make_mut(&mut owned).as_mut_slice(),
            mesh.positions,
            mesh.pose,
            edit,
            &mut touched,
        );
        let state = self.side_mut(side);
        state.marked = if edit.erase {
            state.marked.saturating_sub(changed)
        } else {
            state.marked.saturating_add(changed)
        };
        state.mask = Some(owned);
        state.touched = touched;
        if changed > 0 {
            self.stroke_open = true;
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    /// Run one whole-mesh command on one side; `None` if nothing to act on.
    pub(crate) fn apply_command(
        &mut self,
        side: AlignSide,
        command: MaskCommand,
        mesh: &MarkedMesh<'_>,
        keep: &AutomaticKeep<'_>,
    ) -> Option<MaskCommandOutcome> {
        if mesh.vertex_count == 0 {
            return None;
        }
        if command == MaskCommand::MarkAutomatic && keep.centres.is_empty() {
            return None;
        }
        let mut owned = self.side_mut(side).take_for_edit(mesh.identity());
        let previously_marked = self.side(side).marked;
        let mask = Arc::make_mut(&mut owned).as_mut_slice();
        let marked = match command {
            MaskCommand::FitEverywhere => {
                set_all(mask, false);
                0
            }
            MaskCommand::FitNowhere => {
                set_all(mask, true);
                mesh.vertex_count
            }
            MaskCommand::InvertMarkings => {
                invert(mask);
                mesh.vertex_count - previously_marked
            }
            MaskCommand::MarkAutomatic => {
                // The mask stores what is ignored, so mark everything then clear the discs.
                set_all(mask, true);
                let mut cleared = 0usize;
                let mut re_included = Vec::new();
                for center in keep.centres {
                    cleared += apply_brush(
                        mask,
                        mesh.positions,
                        mesh.pose,
                        &MaskEdit {
                            center: *center,
                            radius_mm: keep.radius_mm,
                            erase: true,
                        },
                        &mut re_included,
                    );
                }
                mesh.vertex_count - cleared
            }
        };
        let state = self.side_mut(side);
        state.marked = marked;
        state.mask = Some(owned);
        state.touched.clear();
        self.revision = self.revision.wrapping_add(1);
        Some(MaskCommandOutcome {
            marked,
            vertex_count: mesh.vertex_count,
        })
    }

    pub(crate) fn swap_sides(&mut self) -> bool {
        if !self.has_any_mask() {
            return false;
        }
        std::mem::swap(&mut self.moving, &mut self.fixed);
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Drop every marking; bumps the revision when either side held a mask.
    pub(crate) fn clear(&mut self) -> bool {
        if !self.has_any_mask() {
            self.stroke_open = false;
            return false;
        }
        self.moving = SideMarkings::default();
        self.fixed = SideMarkings::default();
        self.stroke_open = false;
        self.revision = self.revision.wrapping_add(1);
        true
    }
}

pub(crate) struct AutomaticKeep<'a> {
    pub(crate) centres: &'a [DVec3],
    pub(crate) radius_mm: f64,
}

pub(crate) struct MarkedMesh<'a> {
    pub(crate) positions: &'a [f32],
    pub(crate) pose: Rigid,
    pub(crate) vertex_count: usize,
    pub(crate) geometry: u64,
}

impl MarkedMesh<'_> {
    pub(crate) fn identity(&self) -> MaskIdentity {
        MaskIdentity {
            geometry: self.geometry,
            vertex_count: self.vertex_count,
        }
    }
}

#[cfg(test)]
#[path = "markings_tests.rs"]
mod tests;
