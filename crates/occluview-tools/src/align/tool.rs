//! Align Scans point-pair selection; points stay in their layer's local frame.

use glam::Vec3;

use occluview_core::SceneMeshId;

const MIN_PAIRS_TO_ALIGN: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlignPoint {
    pub layer: SceneMeshId,
    pub local: Vec3,
    pub normal: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlignPair {
    pub moving: AlignPoint,
    pub fixed: AlignPoint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickOutcome {
    Ignored,
    StartedPair,
    CompletedPair(usize),
    MovedPending,
    RefusedThirdLayer,
}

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
    pub fn arm(&mut self) {
        self.armed = true;
    }

    pub fn disarm(&mut self) {
        self.armed = false;
        self.clear();
    }

    pub fn is_armed(&self) -> bool {
        self.armed
    }

    pub fn moving_layer(&self) -> Option<SceneMeshId> {
        self.moving
    }

    pub fn fixed_layer(&self) -> Option<SceneMeshId> {
        self.fixed
    }

    pub fn pairs(&self) -> &[AlignPair] {
        &self.pairs
    }

    pub fn pending(&self) -> Option<AlignPoint> {
        self.pending
    }

    pub fn can_align(&self) -> bool {
        self.pairs.len() >= MIN_PAIRS_TO_ALIGN
    }

    pub fn can_measure(&self) -> bool {
        self.moving.is_some() && self.fixed.is_some()
    }

    pub fn imply_pair(&mut self, eligible: &[SceneMeshId]) {
        if !self.armed || self.moving.is_some() || eligible.len() != 2 {
            return;
        }
        self.moving = Some(eligible[0]);
        self.fixed = Some(eligible[1]);
        self.implied = true;
    }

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

    pub fn take_role_swap(&mut self) -> bool {
        std::mem::take(&mut self.role_swap_pending)
    }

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

    pub fn back(&mut self) -> bool {
        if self.pending.take().is_some() {
            return true;
        }
        self.pairs.pop().is_some()
    }

    pub fn clear(&mut self) {
        self.moving = None;
        self.fixed = None;
        self.pairs.clear();
        self.pending = None;
        self.implied = false;
        self.role_swap_pending = false;
    }

    pub fn forget_layer(&mut self, layer: SceneMeshId) {
        if self.moving == Some(layer) || self.fixed == Some(layer) {
            self.clear();
        }
    }
}

#[cfg(test)]
mod tests;
