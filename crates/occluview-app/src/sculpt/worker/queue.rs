use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use glam::DVec3;

use crate::sculpt::kernel::BrushRayStep;
#[cfg(test)]
use crate::sculpt::kernel::{BrushMode, BrushStroke, DabDose};
#[cfg(test)]
use crate::sculpt::tool::SculptTip;

use super::{
    record_failure, same_brush_and_clip, same_ray, SculptCommand, SculptFailure,
    MAX_QUEUED_COMMANDS, MAX_RAY_STEPS_PER_STROKE,
};

pub(super) struct QueueState {
    pub(super) commands: VecDeque<SculptCommand>,
    shutdown: bool,
    pub(super) next_stroke_id: u64,
    /// Stroke that accepts samples and breaks until `push_finish` clears it.
    pub(super) open_stroke: Option<u64>,
}

pub(super) struct SculptCommandQueue {
    pub(super) state: Mutex<QueueState>,
    pub(super) wake: Condvar,
    pub(super) active: AtomicBool,
    error: Arc<Mutex<Option<SculptFailure>>>,
    #[cfg(test)]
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
            #[cfg(test)]
            pause_pop: AtomicBool::new(false),
        }
    }

    fn report_failure(&self) {
        record_failure(&self.error, SculptFailure::WorkerStatePoisoned);
    }

    /// Lock the queue state; a poisoned lock reports a worker failure.
    fn lock_state(&self) -> Option<MutexGuard<'_, QueueState>> {
        match self.state.lock() {
            Ok(state) => Some(state),
            Err(_) => {
                self.report_failure();
                None
            }
        }
    }

    /// Submit one pointer sample. The first sample of a stroke is never replaced; a later
    /// sample replaces the newest queued one when the brush and clip settings match and
    /// both travel, or both are held on the same ray. Other samples append in order.
    /// `false` when the queue is full or shut down.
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
        if let Some(position) = last_for_stroke.filter(|_| last_command_is_ray) {
            if let Some(SculptCommand::RayStep {
                step: previous,
                first,
                ..
            }) = state.commands.get_mut(position)
            {
                let same_settings = same_brush_and_clip(previous, &step);
                let both_travel = !previous.hold && !step.hold;
                let same_held_ray = previous.hold && step.hold && same_ray(previous, &step);
                if !*first && same_settings && (both_travel || same_held_ray) {
                    *previous = step;
                    self.wake.notify_one();
                    return true;
                }
            }
        }
        let queued = state
            .commands
            .iter()
            .filter(|command| {
                matches!(command, SculptCommand::RayStep { stroke_id: queued_id, .. } if *queued_id == stroke_id)
            })
            .count();
        if queued >= MAX_RAY_STEPS_PER_STROKE
            || state.commands.len() >= MAX_QUEUED_COMMANDS - 1
        {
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

    /// Queue a path break for the open stroke; `true` when the break is queued, already last,
    /// or no stroke is open, `false` when the queue is full or shut down.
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

    /// Queue an idle opposite-wall warm-up, replacing a queued warm-up in place; `true` when it
    /// is queued or replaced, `false` while a stroke is open, the queue is full or shut down.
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

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_apply(
        &self,
        stroke: BrushStroke,
        mode: BrushMode,
        tip: SculptTip,
        axis: Option<[f32; 3]>,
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
    /// is queued, `false` when the queue is full or shut down.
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

    /// Block until one command is available; `None` after shutdown or a poisoned lock.
    pub(super) fn next_command(&self) -> Option<SculptCommand> {
        let Some(mut state) = self.lock_state() else {
            return None;
        };
        loop {
            if state.shutdown {
                return None;
            }
            #[cfg(test)]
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
                #[cfg(test)]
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

    /// Drop queued commands and wake the worker.
    pub(super) fn shutdown(&self) {
        let Some(mut state) = self.lock_state() else {
            return;
        };
        state.shutdown = true;
        state.commands.clear();
        self.wake.notify_one();
    }

    /// Clear the in-flight flag after a command completes.
    pub(super) fn mark_idle(&self) {
        self.active.store(false, Ordering::Release);
        #[cfg(test)]
        if let Ok(_state) = self.state.lock() {
            self.wake.notify_all();
        }
    }

    #[cfg(test)]
    pub(super) fn set_paused_for_tests(&self, paused: bool) {
        self.pause_pop.store(paused, Ordering::Release);
        self.wake.notify_all();
    }

    /// Whether no command is queued or running; lock contention reports busy.
    pub(super) fn is_idle(&self) -> bool {
        self.state
            .try_lock()
            .is_ok_and(|state| state.commands.is_empty() && !self.active.load(Ordering::Acquire))
    }
}
