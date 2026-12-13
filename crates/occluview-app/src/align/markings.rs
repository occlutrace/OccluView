//! Exclusion masks for both scans of an alignment, keyed by mesh identity.
//!
//! The two masks, the revision every cache keys on, and the per-side touched
//! lists move together: changing one without the others would leave markings
//! on one surface only, or hand a cache a stale revision.

use std::sync::Arc;

use glam::DVec3;
use occluview_align::{apply_brush, invert, set_all, MaskEdit, Rigid, INCLUDED};

/// Opaque blue used for marked-out surface.
pub(crate) const MARKED_OUT_COLOR: [u8; 4] = [58, 108, 196, 255];

/// Which scan of the pair a marking belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AlignSide {
    /// The scan being placed.
    #[default]
    Moving,
    /// The scan that stays put.
    Fixed,
}

impl AlignSide {
    /// Both sides, for the commands that mean "the mesh" rather than "this one".
    pub(crate) const BOTH: [Self; 2] = [Self::Moving, Self::Fixed];
}

/// Result of a whole-mesh command: excluded vertex count and mesh vertex count.
///
/// `marked == 0` on a non-empty mesh means the command excluded nothing. That
/// is the normal result of `MaskCommand::FitEverywhere`, and the state
/// `MaskCommand::MarkAutomatic` reaches when the brush covers the whole layer.
/// The call site must not read this count on its own: a layer smaller than the
/// brush clears every vertex, so the status line has to follow the command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MaskCommandOutcome {
    /// Vertices the command excludes from the match.
    pub(crate) marked: usize,
    /// Vertices the mesh has, i.e. the most the command could mark.
    pub(crate) vertex_count: usize,
}

/// One whole-mesh command from the Brush tool window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MaskCommand {
    /// Clear every marking, so the whole scan takes part in the match.
    FitEverywhere,
    /// Mark the whole scan, so best-fit matching has no effect.
    FitNowhere,
    /// Swap marked for unmarked.
    InvertMarkings,
    /// Keep only a disc of surface at each arrow end as the matching region.
    MarkAutomatic,
}

impl MaskCommand {
    /// Every command, in the order the Brush tool window lists them.
    pub(crate) const ALL: [Self; 4] = [
        Self::FitEverywhere,
        Self::FitNowhere,
        Self::InvertMarkings,
        Self::MarkAutomatic,
    ];

    /// Catalog key for the button label.
    pub(crate) fn label_key(self) -> crate::i18n::MessageId {
        match self {
            Self::FitEverywhere => crate::i18n::message_id!("align-mask-fit-everywhere"),
            Self::FitNowhere => crate::i18n::message_id!("align-mask-fit-nowhere"),
            Self::InvertMarkings => crate::i18n::message_id!("align-mask-invert"),
            Self::MarkAutomatic => crate::i18n::message_id!("align-mask-automatic"),
        }
    }

    /// Catalog key for the one-line hint.
    pub(crate) fn hint_key(self) -> crate::i18n::MessageId {
        match self {
            Self::FitEverywhere => crate::i18n::message_id!("align-mask-fit-everywhere-hint"),
            Self::FitNowhere => crate::i18n::message_id!("align-mask-fit-nowhere-hint"),
            Self::InvertMarkings => crate::i18n::message_id!("align-mask-invert-hint"),
            Self::MarkAutomatic => crate::i18n::message_id!("align-mask-automatic-hint"),
        }
    }

    /// Catalog key for the after-report status line.
    pub(crate) fn report_key(self) -> crate::i18n::MessageId {
        match self {
            Self::FitEverywhere => crate::i18n::message_id!("align-mask-fit-everywhere-report"),
            Self::FitNowhere => crate::i18n::message_id!("align-mask-fit-nowhere-report"),
            Self::InvertMarkings => crate::i18n::message_id!("align-mask-invert-report"),
            Self::MarkAutomatic => crate::i18n::message_id!("align-mask-automatic-report"),
        }
    }

    /// Catalog key for the report when the command reached one named scan.
    pub(crate) fn report_side_key(self) -> crate::i18n::MessageId {
        match self {
            Self::FitEverywhere => crate::i18n::message_id!("align-mask-fit-everywhere-report-one"),
            Self::FitNowhere => crate::i18n::message_id!("align-mask-fit-nowhere-report-one"),
            Self::InvertMarkings => crate::i18n::message_id!("align-mask-invert-report-one"),
            Self::MarkAutomatic => crate::i18n::message_id!("align-mask-automatic-report-one"),
        }
    }
}

/// Identity of the mesh a mask was painted on.
///
/// A vertex count alone is not an identity: two arches can carry the same
/// count, and a repair or a sculpt can replace a mesh under the tool while
/// keeping its count. A mask checked only by length could then pass and
/// exclude an arbitrary, unmarked region with nothing on screen saying so. The
/// geometry id changes whenever the vertices do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MaskIdentity {
    /// The mesh the marks were painted on.
    pub(crate) geometry: u64,
    /// How many vertices it had.
    pub(crate) vertex_count: usize,
}

/// One scan's markings, and how much of it they cover.
#[derive(Clone, Debug, Default)]
struct SideMarkings {
    /// One byte per vertex, or nothing if this side was never marked.
    mask: Option<Arc<Vec<u8>>>,
    /// The mesh those bytes describe.
    painted_on: Option<MaskIdentity>,
    /// How many of those bytes are `EXCLUDED`. Kept in step with `mask` by
    /// every method below, so the panel never has to count.
    marked: usize,
    /// Vertices changed by the last dab on this side, or by Mark automatic.
    /// The other whole-mesh commands leave it unchanged and repaint in full.
    /// Per side: one stroke can dab both scans.
    touched: Vec<u32>,
}

impl SideMarkings {
    /// The mask, but only if it still describes this exact mesh. A mask left over
    /// from other geometry is not a reading about this one.
    fn mask_for_mesh(&self, mesh: MaskIdentity) -> Option<&Arc<Vec<u8>>> {
        if self.painted_on != Some(mesh) {
            return None;
        }
        self.mask
            .as_ref()
            .filter(|mask| mask.len() == mesh.vertex_count)
    }

    /// Whether marks exist that were painted on other geometry.
    fn stale_for(&self, mesh: MaskIdentity) -> bool {
        self.mask.is_some() && self.mask_for_mesh(mesh).is_none()
    }

    /// Take the mask out for editing, or make a fresh unmarked one.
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

/// The markings on both scans of one alignment.
#[derive(Clone, Debug, Default)]
pub(crate) struct Markings {
    /// Markings on the scan being placed.
    moving: SideMarkings,
    /// Markings on the scan that stays put.
    fixed: SideMarkings,
    /// Bumped on every change. Caches downstream key on this rather than on the
    /// mask contents, which would mean hashing an arch every frame.
    revision: u64,
    /// Whether the pointer is mid-stroke. A stroke defers the measurement until
    /// the operator lifts the button.
    stroke_open: bool,
}

impl Markings {
    /// One side's state.
    fn side(&self, side: AlignSide) -> &SideMarkings {
        match side {
            AlignSide::Moving => &self.moving,
            AlignSide::Fixed => &self.fixed,
        }
    }

    /// One side's state, for editing.
    fn side_mut(&mut self, side: AlignSide) -> &mut SideMarkings {
        match side {
            AlignSide::Moving => &mut self.moving,
            AlignSide::Fixed => &mut self.fixed,
        }
    }

    /// The mask to hand a job for this side, if it matches the mesh.
    pub(crate) fn mask_for(&self, side: AlignSide, mesh: MaskIdentity) -> Option<Arc<Vec<u8>>> {
        self.side(side).mask_for_mesh(mesh).map(Arc::clone)
    }

    /// Whether this side carries marks painted on geometry other than the mesh
    /// in front of the operator. The panel reports them, because such marks
    /// have no effect on the match.
    pub(crate) fn stale_for(&self, side: AlignSide, mesh: MaskIdentity) -> bool {
        self.side(side).stale_for(mesh)
    }

    /// The generation every downstream cache keys on.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// The vertices the last dab changed on this side.
    ///
    /// Whole-mesh commands other than Mark automatic leave it unchanged.
    pub(crate) fn touched(&self, side: AlignSide) -> &[u32] {
        &self.side(side).touched
    }

    /// The pointer came up. Returns whether a stroke was actually open, which
    /// is the caller's cue to re-measure.
    pub(crate) fn close_stroke(&mut self) -> bool {
        std::mem::take(&mut self.stroke_open)
    }

    /// Whether either side holds a mask.
    pub(crate) fn any(&self) -> bool {
        self.moving.mask.is_some() || self.fixed.mask.is_some()
    }

    /// Whether this side has marks that still match mesh and mark at least one vertex.
    pub(crate) fn has_marks(&self, side: AlignSide, mesh: MaskIdentity) -> bool {
        let state = self.side(side);
        state.marked > 0 && state.mask_for_mesh(mesh).is_some()
    }

    /// Paint one dab. Returns how many vertices changed; the list of which ones
    /// is in [`Self::touched`] for this side.
    pub(crate) fn dab(&mut self, side: AlignSide, mesh: &MarkedMesh<'_>, edit: &MaskEdit) -> usize {
        // The list is taken out of this side so the edit below can borrow the
        // mask and the list mutably at once, and so each side keeps its own.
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
        self.stroke_open = true;
        if changed > 0 {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    /// Run one whole-mesh command on one side; `None` if the mesh has no
    /// vertices or Mark automatic has no arrow ends.
    ///
    /// The outcome carries the excluded count and vertex count for the status line.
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
                // Written as mark-everything then clear-the-discs, because the
                // discs are what the operator wants matched and the mask stores
                // what is ignored.
                set_all(mask, true);
                let mut cleared = 0usize;
                let mut touched = std::mem::take(&mut self.side_mut(side).touched);
                touched.clear();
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
                        &mut touched,
                    );
                }
                self.side_mut(side).touched = touched;
                mesh.vertex_count - cleared
            }
        };
        let state = self.side_mut(side);
        state.marked = marked;
        state.mask = Some(owned);
        self.revision = self.revision.wrapping_add(1);
        Some(MaskCommandOutcome {
            marked,
            vertex_count: mesh.vertex_count,
        })
    }

    /// Trade the two sides after the scans trade roles.
    pub(crate) fn swap_sides(&mut self) -> bool {
        if !self.any() {
            return false;
        }
        std::mem::swap(&mut self.moving, &mut self.fixed);
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Drop every marking on both scans. Bumps the revision only if there was
    /// something to drop, so a Cancel on an unmarked pair costs no re-measure.
    pub(crate) fn clear(&mut self) -> bool {
        if !self.any() {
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

/// What [`MaskCommand::MarkAutomatic`] leaves in the match: a disc of surface
/// at each arrow end. Every other command ignores it.
pub(crate) struct AutomaticKeep<'a> {
    /// Arrow ends on this side's mesh, in world coordinates.
    pub(crate) centres: &'a [DVec3],
    /// How much surface to keep around each one.
    pub(crate) radius_mm: f64,
}

/// Mesh data one marking operation acts on, as flat arrays and a pose.
pub(crate) struct MarkedMesh<'a> {
    /// Vertex positions in the mesh's own local frame, three floats per vertex.
    pub(crate) positions: &'a [f32],
    /// Where that mesh sits in the world.
    pub(crate) pose: Rigid,
    /// How many vertices the mesh has.
    pub(crate) vertex_count: usize,
    /// Which mesh this is. Changes whenever its vertices do.
    pub(crate) geometry: u64,
}

impl MarkedMesh<'_> {
    /// What a mask painted on this mesh has to match later.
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
