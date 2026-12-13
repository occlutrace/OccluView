//! One pointer call raycasts the live surface and processes a bounded swept
//! segment. Nearby hits include the intervening path; a long jump sweeps only
//! its reachable tail, and a segment across a surface gap starts at the current
//! hit. This bounds the work and footprint of each call.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

/// Cancellation checkpoints along the ray and path work. Production passes the
/// worker's stopping flag.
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

/// Stand-in token for the non-cancellable public API, so both forms share one
/// implementation. `Infallible` gives it an empty error type.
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
