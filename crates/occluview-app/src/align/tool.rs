//! Align Scans point-pair selection: the first point selects the moving scan,
//! the next on another layer the fixed scan. Points are stored in their layer's
//! local frame, so markers stay welded when a fit moves the scan.

use glam::Vec3;
use occluview_core::SceneMeshId;

/// Pairs needed before a fit; two bare points cannot determine a rotation.
pub(crate) const MIN_PAIRS_TO_ALIGN: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AlignPoint {
    pub(crate) layer: SceneMeshId,
    pub(crate) local: Vec3,
    /// Surface normal at the click, in local coordinates.
    pub(crate) normal: Vec3,
}

/// One correspondence: a moving-scan point and its fixed-scan partner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AlignPair {
    pub(crate) moving: AlignPoint,
    pub(crate) fixed: AlignPoint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClickOutcome {
    Ignored,
    StartedPair,
    /// A pair completed; carries its index.
    CompletedPair(usize),
    /// Moved the pending point instead of building a malformed pair.
    MovedPending,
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
    /// Set when a click traded the roles, and cleared by [`Self::take_role_swap`].
    role_swap_pending: bool,
}

impl AlignTool {
    /// Arm the tool.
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

    /// The scan that will move.
    pub(crate) fn moving_layer(&self) -> Option<SceneMeshId> {
        self.moving
    }

    /// The scan that stays put.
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

    /// Whether a deviation map can be measured: one point on each layer is
    /// enough, with no alignment required.
    pub(crate) fn can_measure(&self) -> bool {
        self.moving.is_some() && self.fixed.is_some()
    }

    /// Adopt the pair implied by exactly two eligible layers, as a guess.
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

    /// Trade the roles, keeping every point in place, and mark them chosen.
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

    /// Whether clicks have traded the roles since the last ask.
    pub(crate) fn take_role_swap(&mut self) -> bool {
        std::mem::take(&mut self.role_swap_pending)
    }

    /// Place a clicked surface point.
    pub(crate) fn click(&mut self, point: AlignPoint) -> ClickOutcome {
        if !self.armed {
            return ClickOutcome::Ignored;
        }
        let layer = point.layer;

        // The first layer the operator touches overrides the arm-time guess.
        if self.implied {
            self.implied = false;
            if self.fixed == Some(layer) {
                // A swap changes which direction the map measures; report it and
                // let the application invalidate.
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

        // The second surface names the fixed scan.
        let Some(fixed) = self.fixed else {
            if layer == moving {
                self.pending = Some(point);
                return ClickOutcome::StartedPair;
            }
            self.fixed = Some(layer);
            return self.close_pair(point);
        };

        if layer != moving && layer != fixed {
            return ClickOutcome::RefusedThirdLayer;
        }
        match self.pending {
            None => {
                self.pending = Some(point);
                ClickOutcome::StartedPair
            }
            Some(_) => self.close_pair(point),
        }
    }

    /// Combine the pending point and `point`, moving half oriented to the moving layer.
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

    /// Forget a layer that left the scene, resetting if it was named.
    pub(crate) fn forget_layer(&mut self, layer: SceneMeshId) {
        if self.moving == Some(layer) || self.fixed == Some(layer) {
            self.clear();
        }
    }
}

#[cfg(test)]
#[path = "tool_tests.rs"]
mod tool_tests;
