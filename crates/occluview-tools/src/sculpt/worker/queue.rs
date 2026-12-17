//! Sculpt worker command queue with bounded stroke and ray-step backlogs.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, TryLockError};

use glam::DVec3;

use crate::sculpt::kernel::BrushRayStep;
#[cfg(any(test, feature = "test-support"))]
use crate::sculpt::kernel::{BrushMode, BrushStroke, DabDose};
#[cfg(any(test, feature = "test-support"))]
use crate::sculpt::tool::SculptTip;

#[cfg(any(test, feature = "test-support"))]
use super::AXIS_COMPONENTS;
use super::{
    MAX_QUEUED_COMMANDS, MAX_RAY_STEPS_PER_STROKE, SculptCommand, SculptFailure,
    ray_samples_coalesce, record_failure,
};

pub(super) struct QueueState {
    pub(super) commands: VecDeque<SculptCommand>,
    shutdown: bool,
    pub(super) next_stroke_id: u64,
    pub(super) open_stroke: Option<u64>,
}

pub(super) struct SculptCommandQueue {
    pub(super) state: Mutex<QueueState>,
    pub(super) wake: Condvar,
    pub(super) active: AtomicBool,
    error: Arc<Mutex<Option<SculptFailure>>>,
    #[cfg(any(test, feature = "test-support"))]
    pause_pop: AtomicBool,
}

impl SculptCommandQueue {
    #[cfg(test)]
    pub(super) fn new() -> Self {
        Self::with_error(Arc::new(Mutex::new(None)))
    }

    pub(super) fn with_error(error: Arc<Mutex<Option<SculptFailure>>>) -> Self {
        Self {
            state: Mutex::new(QueueState {
                commands: VecDeque::new(),
                shutdown: false,
                next_stroke_id: 0,
                open_stroke: None,
            }),
            wake: Condvar::new(),
            active: AtomicBool::new(false),
            error,
            #[cfg(any(test, feature = "test-support"))]
            pause_pop: AtomicBool::new(false),
        }
    }

    fn report_failure(&self) {
        record_failure(&self.error, SculptFailure::WorkerStatePoisoned);
    }

    fn lock_state(&self) -> Option<MutexGuard<'_, QueueState>> {
        if let Ok(state) = self.state.lock() {
            Some(state)
        } else {
            self.report_failure();
            None
        }
    }

    /// Submit a sample; a matching sample replaces the newest queued ray unless that ray is
    /// first or is not the last queued command. `false` when shut down, full, or the lock is
    /// poisoned.
    pub(super) fn push_ray_step(&self, step: BrushRayStep) -> bool {
        let Some(mut state) = self.lock_state() else {
            return false;
        };
        if state.shutdown {
            return false;
        }
        let Some(stroke_id) = state.open_stroke else {
            if state.commands.len() >= MAX_QUEUED_COMMANDS - 1 {
                return false;
            }
            state.next_stroke_id = state.next_stroke_id.wrapping_add(1);
            let stroke_id = state.next_stroke_id;
            state.open_stroke = Some(stroke_id);
            state.commands.push_back(SculptCommand::RayStep {
                stroke_id,
                step,
                first: true,
            });
            self.wake.notify_one();
            return true;
        };

        let last_for_stroke = state.commands.iter().rposition(|command| match command {
            SculptCommand::RayStep {
                stroke_id: queued_id,
                ..
            }
            | SculptCommand::BreakPath {
                stroke_id: queued_id,
            } => *queued_id == stroke_id,
            _ => false,
        });
        let last_command_is_ray =
            last_for_stroke.is_some_and(|position| position + 1 == state.commands.len());
        if let Some(position) = last_for_stroke.filter(|_| last_command_is_ray)
            && let Some(SculptCommand::RayStep {
                step: previous,
                first,
                ..
            }) = state.commands.get_mut(position)
            && !*first
            && ray_samples_coalesce(previous, &step)
        {
            *previous = step;
            self.wake.notify_one();
            return true;
        }
        let queued = state
            .commands
            .iter()
            .filter(|command| {
                matches!(command, SculptCommand::RayStep { stroke_id: queued_id, .. } if *queued_id == stroke_id)
            })
            .count();
        if queued >= MAX_RAY_STEPS_PER_STROKE || state.commands.len() >= MAX_QUEUED_COMMANDS - 1 {
            return false;
        }
        state.commands.push_back(SculptCommand::RayStep {
            stroke_id,
            step,
            first: false,
        });
        self.wake.notify_one();
        true
    }

    /// Queue a path break for the open stroke; `true` when queued, already last, or no stroke
    /// is open. `false` when shut down, when a needed break does not fit, or when the lock is
    /// poisoned.
    pub(super) fn push_break_path(&self) -> bool {
        let Some(mut state) = self.lock_state() else {
            return false;
        };
        if state.shutdown {
            return false;
        }
        let Some(stroke_id) = state.open_stroke else {
            return true;
        };
        if matches!(
            state.commands.back(),
            Some(SculptCommand::BreakPath { stroke_id: queued_id }) if *queued_id == stroke_id
        ) {
            return true;
        }
        if state.commands.len() >= MAX_QUEUED_COMMANDS - 1 {
            return false;
        }
        state
            .commands
            .push_back(SculptCommand::BreakPath { stroke_id });
        self.wake.notify_one();
        true
    }

    /// Queue an idle opposite-wall warm-up, replacing a queued warm-up in place; `false`
    /// while a stroke is open, when shut down, or when no warm-up is queued and no slot
    /// is free.
    pub(super) fn push_prime_wall_region(
        &self,
        center: DVec3,
        radius_mm: f64,
        budget: usize,
    ) -> bool {
        let Some(mut state) = self.lock_state() else {
            return false;
        };
        if state.shutdown || state.open_stroke.is_some() {
            return false;
        }
        if let Some(command) = state
            .commands
            .iter_mut()
            .rev()
            .find(|command| matches!(command, SculptCommand::PrimeWallRegion { .. }))
        {
            *command = SculptCommand::PrimeWallRegion {
                center,
                radius_mm,
                budget,
            };
            self.wake.notify_one();
            return true;
        }
        if state.commands.len() >= MAX_QUEUED_COMMANDS - 1 {
            return false;
        }
        state.commands.push_back(SculptCommand::PrimeWallRegion {
            center,
            radius_mm,
            budget,
        });
        self.wake.notify_one();
        true
    }

    #[cfg(any(test, feature = "test-support"))]
    #[expect(
        clippy::too_many_arguments,
        reason = "Test-only push takes every dab parameter."
    )]
    pub(super) fn push_apply(
        &self,
        stroke: BrushStroke,
        mode: BrushMode,
        tip: SculptTip,
        axis: Option<[f32; AXIS_COMPONENTS]>,
        dose: DabDose,
    ) -> bool {
        let Some(mut state) = self.lock_state() else {
            return false;
        };
        if state.shutdown {
            return false;
        }
        let open_stroke = state.open_stroke;
        let queued_applies = open_stroke.map_or(0, |stroke_id| {
            state
                .commands
                .iter()
                .filter(|command| {
                    matches!(
                        command,
                        SculptCommand::Apply {
                            stroke_id: queued_id,
                            ..
                        } if *queued_id == stroke_id
                    )
                })
                .count()
        });
        if queued_applies >= MAX_RAY_STEPS_PER_STROKE
            || state.commands.len() >= MAX_QUEUED_COMMANDS - 1
        {
            return false;
        }
        let stroke_id = if let Some(stroke_id) = open_stroke {
            stroke_id
        } else {
            state.next_stroke_id = state.next_stroke_id.wrapping_add(1);
            let stroke_id = state.next_stroke_id;
            state.open_stroke = Some(stroke_id);
            stroke_id
        };
        state.commands.push_back(SculptCommand::Apply {
            stroke_id,
            tip,
            axis,
            stroke,
            mode,
            dose,
        });
        self.wake.notify_one();
        true
    }

    /// Queue a Finish marker for the open stroke; `true` when no stroke is open or the marker
    /// is queued. `false` when shut down, when a needed marker does not fit, or when the lock is
    /// poisoned.
    pub(super) fn push_finish(&self) -> bool {
        let Some(mut state) = self.lock_state() else {
            return false;
        };
        if state.shutdown {
            return false;
        }
        if state.open_stroke.is_none() {
            return true;
        }
        if state.commands.len() >= MAX_QUEUED_COMMANDS {
            return false;
        }
        state.open_stroke = None;
        state.commands.push_back(SculptCommand::Finish);
        self.wake.notify_one();
        true
    }

    pub(super) fn next_command(&self) -> Option<SculptCommand> {
        let mut state = self.lock_state()?;
        loop {
            if state.shutdown {
                return None;
            }
            #[cfg(any(test, feature = "test-support"))]
            if self.pause_pop.load(Ordering::Acquire) {
                state = if let Ok(state) = self.wake.wait(state) {
                    state
                } else {
                    self.report_failure();
                    return None;
                };
                continue;
            }
            if let Some(command) = state.commands.pop_front() {
                self.active.store(true, Ordering::Release);
                #[cfg(any(test, feature = "test-support"))]
                self.wake.notify_all();
                return Some(command);
            }
            state = if let Ok(state) = self.wake.wait(state) {
                state
            } else {
                self.report_failure();
                return None;
            };
        }
    }

    pub(super) fn shutdown(&self) {
        match self.state.lock() {
            Ok(mut state) => {
                state.shutdown = true;
                state.commands.clear();
            }
            Err(_) => self.report_failure(),
        }
        self.wake.notify_all();
    }

    pub(super) fn mark_idle(&self) {
        self.active.store(false, Ordering::Release);
        #[cfg(any(test, feature = "test-support"))]
        if let Ok(_state) = self.state.lock() {
            self.wake.notify_all();
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub(super) fn set_paused_for_tests(&self, paused: bool) {
        self.pause_pop.store(paused, Ordering::Release);
        self.wake.notify_all();
    }

    pub(super) fn is_idle(&self) -> bool {
        match self.state.try_lock() {
            Ok(state) => state.commands.is_empty() && !self.active.load(Ordering::Acquire),
            Err(TryLockError::WouldBlock) => false,
            Err(TryLockError::Poisoned(_)) => {
                self.report_failure();
                false
            }
        }
    }

    pub(super) fn has_open_stroke(&self) -> bool {
        match self.state.try_lock() {
            Ok(state) => state.open_stroke.is_some(),
            Err(TryLockError::WouldBlock) => true,
            Err(TryLockError::Poisoned(_)) => {
                self.report_failure();
                true
            }
        }
    }
}
