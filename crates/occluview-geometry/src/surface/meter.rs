//! Per-query charging that keeps parallel queries off the shared counters.

use super::{GeometryControl, GeometryStop};

/// Work one meter may hold back before it reports to the control.
const HELD_BACK: u64 = 1 << 14;

/// Charges query work to a control. Under a control without work ceilings the totals are held
/// back and reported in portions and on drop: every core writing the same counters at every step
/// cost more than the queries. Under any ceiling every charge goes to the control at once.
#[derive(Debug)]
pub(super) struct WorkMeter {
    control: GeometryControl,
    held: Option<HeldWork>,
}

/// Work not yet reported to the control.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct HeldWork {
    pub(super) queries: u64,
    pub(super) triangle_tests: u64,
    pub(super) operations: u64,
}

impl WorkMeter {
    pub(super) fn new(control: &GeometryControl) -> Self {
        Self {
            control: control.clone(),
            held: control.has_no_work_ceiling().then(HeldWork::default),
        }
    }

    pub(super) fn control(&self) -> &GeometryControl {
        &self.control
    }

    pub(super) fn begin_query(&mut self) -> Result<(), GeometryStop> {
        let Some(held) = &mut self.held else {
            return self.control.begin_query();
        };
        held.queries += 1;
        self.settle()
    }

    /// Charge one distance test; `local` counts the tests of the running query.
    pub(super) fn triangle_test(&mut self, local: &mut u64) -> Result<(), GeometryStop> {
        let Some(held) = &mut self.held else {
            return self.control.triangle_test(local);
        };
        held.triangle_tests += 1;
        *local += 1;
        self.settle()
    }

    pub(super) fn charge_operations(&mut self, count: u64) -> Result<(), GeometryStop> {
        let Some(held) = &mut self.held else {
            return self.control.charge_operations(count);
        };
        held.operations += count;
        self.settle()
    }

    fn settle(&mut self) -> Result<(), GeometryStop> {
        if let Some(stop) = self.control.stopped() {
            return Err(stop);
        }
        match &mut self.held {
            Some(held) if held.operations + held.triangle_tests + held.queries >= HELD_BACK => {
                self.control.report(std::mem::take(held));
                self.control.checkpoint().map_or(Ok(()), Err)
            }
            _ => Ok(()),
        }
    }
}

impl Drop for WorkMeter {
    fn drop(&mut self) {
        if let Some(held) = self.held.take() {
            self.control.report(held);
        }
    }
}

#[cfg(test)]
mod tests;
