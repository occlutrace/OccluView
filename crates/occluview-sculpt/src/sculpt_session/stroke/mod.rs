//! One pointer call raycasts the live surface and processes a bounded swept segment.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

/// Point of a stroke call where a stop is observed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CancelCheckpoint {
    Entry,
    Raycast,
    PathRaycast,
    BeforeDab,
    AfterDab,
    ExactFallback,
    Finish,
}

/// Stop signal polled at the named checkpoints of a stroke call.
/// `Error` is the caller's stop type; `Infallible` marks a run that cannot stop.
trait Cancellation {
    type Error;

    /// `None` continues the call; `Some(error)` aborts at `point`.
    fn is_cancelled(&self, point: CancelCheckpoint) -> Option<Self::Error>;
}

struct NoCancellation;

impl Cancellation for NoCancellation {
    type Error = std::convert::Infallible;

    fn is_cancelled(&self, _point: CancelCheckpoint) -> Option<Self::Error> {
        None
    }
}

impl Cancellation for AtomicBool {
    type Error = Cancelled;

    fn is_cancelled(&self, _point: CancelCheckpoint) -> Option<Self::Error> {
        self.load(AtomicOrdering::Relaxed).then_some(Cancelled)
    }
}

#[derive(Debug)]
struct Cancelled;

fn ensure_not_cancelled<C: Cancellation>(
    cancel: &C,
    point: CancelCheckpoint,
) -> Result<(), C::Error> {
    match cancel.is_cancelled(point) {
        Some(cancelled) => Err(cancelled),
        None => Ok(()),
    }
}

mod ray;
mod trace;

pub use trace::tip_dab_spacing_mm;

#[cfg(test)]
mod tests;
