//! Align Scans point-pair selection; points stay in their layer's local frame.

use glam::Vec3;

use occluview_core::SceneMeshId;

const MIN_PAIRS_TO_ALIGN: usize = 2;

/// A clicked surface point in its layer's local frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlignPoint {
    /// Layer the point was clicked on.
    pub layer: SceneMeshId,
    /// Point position in layer-local millimeters.
    pub local: Vec3,
    /// Surface normal at the point, in layer-local space.
    pub normal: Vec3,
}

/// One moving point matched to one fixed point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlignPair {
    /// Point on the scan that moves.
    pub moving: AlignPoint,
    /// Point on the scan that stays fixed.
    pub fixed: AlignPoint,
}

/// What a click did to the point-pair selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickOutcome {
    /// The click had no effect.
    Ignored,
    /// The click placed or moved the pending point.
    StartedPair,
    /// The click completed a pair at this zero-based index.
    CompletedPair(usize),
    /// The click moved the pending point on the same layer.
    MovedPending,
    /// The click named a layer outside the chosen pair.
    RefusedThirdLayer,
}

/// Point-pair selection state for one Align session.
#[derive(Clone, Debug, Default)]
pub struct AlignTool {
    armed: bool,
    moving: Option<SceneMeshId>,
    fixed: Option<SceneMeshId>,
    pairs: Vec<AlignPair>,
    pending: Option<AlignPoint>,
    implied: bool,
    role_swap_pending: bool,
}

impl AlignTool {
    /// Enable clicks to build pairs.
    pub fn arm(&mut self) {
        self.armed = true;
    }

    /// Disable clicks and clear the current selection.
    pub fn disarm(&mut self) {
        self.armed = false;
        self.clear();
    }

    /// Whether clicks currently build pairs.
    pub fn is_armed(&self) -> bool {
        self.armed
    }

    /// Layer chosen as the moving scan.
    pub fn moving_layer(&self) -> Option<SceneMeshId> {
        self.moving
    }

    /// Layer chosen as the fixed scan.
    pub fn fixed_layer(&self) -> Option<SceneMeshId> {
        self.fixed
    }

    /// Completed point pairs, in placement order.
    pub fn pairs(&self) -> &[AlignPair] {
        &self.pairs
    }

    /// Point waiting for its partner, if any.
    pub fn pending(&self) -> Option<AlignPoint> {
        self.pending
    }

    /// Whether enough pairs exist to run a fit.
    pub fn can_align(&self) -> bool {
        self.pairs.len() >= MIN_PAIRS_TO_ALIGN
    }

    /// Whether both moving and fixed layers are named.
    pub fn can_measure(&self) -> bool {
        self.moving.is_some() && self.fixed.is_some()
    }

    /// Name roles from the eligible layers when exactly two exist and none are set.
    pub fn imply_pair(&mut self, eligible: &[SceneMeshId]) {
        if !self.armed || self.moving.is_some() || eligible.len() != 2 {
            return;
        }
        self.moving = Some(eligible[0]);
        self.fixed = Some(eligible[1]);
        self.implied = true;
    }

    /// Whether the roles were inferred rather than chosen.
    pub fn roles_are_implied(&self) -> bool {
        self.implied
    }

    /// Swap both roles and every pair; false until both roles are named.
    pub fn swap_roles(&mut self) -> bool {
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

    /// Take the pending role-swap flag, clearing it.
    pub fn take_role_swap(&mut self) -> bool {
        std::mem::take(&mut self.role_swap_pending)
    }

    /// Handle a click on a surface point, updating roles, pending point and pairs.
    pub fn click(&mut self, point: AlignPoint) -> ClickOutcome {
        if !self.armed {
            return ClickOutcome::Ignored;
        }
        let layer = point.layer;

        if let (Some(moving), Some(fixed)) = (self.moving, self.fixed)
            && layer != moving
            && layer != fixed
        {
            return ClickOutcome::RefusedThirdLayer;
        }

        if self.implied {
            self.implied = false;
            if self.fixed == Some(layer) {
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

    /// Remove the pending point or the last pair; false when both are empty.
    pub fn back(&mut self) -> bool {
        if self.pending.take().is_some() {
            return true;
        }
        self.pairs.pop().is_some()
    }

    /// Clear roles, pairs and the pending point.
    pub fn clear(&mut self) {
        self.moving = None;
        self.fixed = None;
        self.pairs.clear();
        self.pending = None;
        self.implied = false;
        self.role_swap_pending = false;
    }

    /// Clear the selection if it names `layer`.
    pub fn forget_layer(&mut self, layer: SceneMeshId) {
        if self.moving == Some(layer) || self.fixed == Some(layer) {
            self.clear();
        }
    }
}

#[cfg(test)]
mod tests;
