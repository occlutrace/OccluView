//! One pointer call raycasts the live surface and processes a bounded swept
//! segment: nearby hits include the path, a long jump sweeps only its reachable tail.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

/// Cancellation checkpoints along ray and path work.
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

trait Cancellation {
    type Error;

    fn is_cancelled(&self, point: CancelCheckpoint) -> Option<Self::Error>;
}

/// Non-cancellable stand-in for the public API; its error type is empty.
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
