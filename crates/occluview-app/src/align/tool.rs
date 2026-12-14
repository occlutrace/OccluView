//! Align Scans point-pair selection. Points are stored in their layer's local
//! frame, so markers stay welded when a fit moves the scan.

use glam::Vec3;
use occluview_core::SceneMeshId;

const MIN_PAIRS_TO_ALIGN: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AlignPoint {
    pub(crate) layer: SceneMeshId,
    pub(crate) local: Vec3,
    /// Surface normal at the click, in local coordinates.
    pub(crate) normal: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AlignPair {
    pub(crate) moving: AlignPoint,
    pub(crate) fixed: AlignPoint,
}

/// Result of one click; the app maps each outcome to status text and invalidation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClickOutcome {
    Ignored,
    StartedPair,
    /// A pair was added; holds its zero-based index in `AlignTool::pairs`.
    CompletedPair(usize),
    MovedPending,
    /// A scan other than the two named roles was clicked; nothing changed.
    RefusedThirdLayer,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct AlignTool {
    armed: bool,
    moving: Option<SceneMeshId>,
    fixed: Option<SceneMeshId>,
    pairs: Vec<AlignPair>,
    pending: Option<AlignPoint>,
    /// Whether the roles are still the arm-time guess.
    implied: bool,
    /// Set when a click traded the roles; cleared by [`Self::take_role_swap`].
    role_swap_pending: bool,
}

impl AlignTool {
    pub(crate) fn arm(&mut self) {
        self.armed = true;
    }

    pub(crate) fn disarm(&mut self) {
        self.armed = false;
        self.clear();
    }

    pub(crate) fn is_armed(&self) -> bool {
        self.armed
    }

    pub(crate) fn moving_layer(&self) -> Option<SceneMeshId> {
        self.moving
    }

    pub(crate) fn fixed_layer(&self) -> Option<SceneMeshId> {
        self.fixed
    }

    pub(crate) fn pairs(&self) -> &[AlignPair] {
        &self.pairs
    }

    pub(crate) fn pending(&self) -> Option<AlignPoint> {
        self.pending
    }

    pub(crate) fn can_align(&self) -> bool {
        self.pairs.len() >= MIN_PAIRS_TO_ALIGN
    }

    /// Whether both layers are known, enough for a deviation map.
    pub(crate) fn can_measure(&self) -> bool {
        self.moving.is_some() && self.fixed.is_some()
    }

    /// Name the first eligible layer moving and the second fixed when exactly two
    /// are eligible and no role is set.
    pub(crate) fn imply_pair(&mut self, eligible: &[SceneMeshId]) {
        if !self.armed || self.moving.is_some() || eligible.len() != 2 {
            return;
        }
        self.moving = Some(eligible[0]);
        self.fixed = Some(eligible[1]);
        self.implied = true;
    }

    /// Whether the roles are still the arm-time guess.
    pub(crate) fn roles_are_implied(&self) -> bool {
        self.implied
    }

    /// Swap both roles and both halves of every pair; false until both roles are named.
    pub(crate) fn swap_roles(&mut self) -> bool {
        if self.moving.is_none() || self.fixed.is_none() {
            return false;
        }
        std::mem::swap(&mut self.moving, &mut self.fixed);
        for pair in &mut self.pairs {
            std::mem::swap(&mut pair.moving, &mut pair.fixed);
        }
        self.implied = false;
        true
    }

    pub(crate) fn take_role_swap(&mut self) -> bool {
        std::mem::take(&mut self.role_swap_pending)
    }

    pub(crate) fn click(&mut self, point: AlignPoint) -> ClickOutcome {
        if !self.armed {
            return ClickOutcome::Ignored;
        }
        let layer = point.layer;

        // A click on a third layer is refused before it can settle or swap the arm-time guess.
        if let (Some(moving), Some(fixed)) = (self.moving, self.fixed) {
            if layer != moving && layer != fixed {
                return ClickOutcome::RefusedThirdLayer;
            }
        }

        // The first layer touched overrides the arm-time guess.
        if self.implied {
            self.implied = false;
            if self.fixed == Some(layer) {
                // Report the swap so the application can invalidate the map.
                self.role_swap_pending = self.swap_roles();
            }
        }

        let Some(moving) = self.moving else {
            self.moving = Some(layer);
            self.pending = Some(point);
            return ClickOutcome::StartedPair;
        };

        if self.pending.is_some_and(|pending| pending.layer == layer) {
            self.pending = Some(point);
            return ClickOutcome::MovedPending;
        }

        if self.fixed.is_none() {
            if layer == moving {
                self.pending = Some(point);
                return ClickOutcome::StartedPair;
            }
            self.fixed = Some(layer);
            return self.close_pair(point);
        }

        match self.pending {
            None => {
                self.pending = Some(point);
                ClickOutcome::StartedPair
            }
            Some(_) => self.close_pair(point),
        }
    }

    fn close_pair(&mut self, point: AlignPoint) -> ClickOutcome {
        let Some(pending) = self.pending.take() else {
            self.pending = Some(point);
            return ClickOutcome::StartedPair;
        };
        let (moving, fixed) = if Some(pending.layer) == self.moving {
            (pending, point)
        } else {
            (point, pending)
        };
        self.pairs.push(AlignPair { moving, fixed });
        ClickOutcome::CompletedPair(self.pairs.len() - 1)
    }

    /// Undo one click: the pending point first, then the last pair.
    pub(crate) fn back(&mut self) -> bool {
        if self.pending.take().is_some() {
            return true;
        }
        self.pairs.pop().is_some()
    }

    /// Drop every point and both layer names; the tool stays armed.
    pub(crate) fn clear(&mut self) {
        self.moving = None;
        self.fixed = None;
        self.pairs.clear();
        self.pending = None;
        self.implied = false;
    }

    pub(crate) fn forget_layer(&mut self, layer: SceneMeshId) {
        if self.moving == Some(layer) || self.fixed == Some(layer) {
            self.clear();
        }
    }
}

#[cfg(test)]
#[path = "tool_tests.rs"]
mod tests;
