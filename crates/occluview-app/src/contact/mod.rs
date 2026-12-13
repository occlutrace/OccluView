//! Contact readings between opposing surfaces.
//!
//! `state` holds the clinical contact state, the per-layer readings and the
//! request types; `worker` runs the measurement off the frame thread.

#[cfg(test)]
mod render_tests;
mod packing;
mod readout;
mod selection;
pub(crate) mod worker;
pub(crate) mod state;
