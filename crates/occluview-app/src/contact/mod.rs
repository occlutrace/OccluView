//! Contact readings between opposing surfaces: clinical state in `state`,
//! measurement off the frame thread in `worker`.

#[cfg(test)]
mod render_tests;
mod packing;
mod readout;
mod selection;
pub(crate) mod worker;
pub(crate) mod state;
