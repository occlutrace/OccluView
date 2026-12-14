//! Contact readings between opposing surfaces: measurement wiring for the app.
//! The panel and pointer readout UI live in `crate::app::contact`.

mod packing;
mod readout;
mod selection;
pub(crate) mod state;
pub(crate) mod worker;

#[cfg(test)]
mod contract_tests;
#[cfg(test)]
mod render_tests;
#[cfg(test)]
mod test_fixtures;
