//! Contact readings between opposing surfaces: measurement wiring for the app.
//! The panel and pointer readout UI live in `crate::app::contact`.

mod packing;

mod readout;

mod selection;

pub(crate) mod state;

pub(crate) mod worker;

pub(crate) use packing::{contact_field_width, CONTACT_FIELD_TEXTURE_WIDTH};
pub(crate) use readout::{field_value_at, reading_of};
pub(crate) use selection::{
    antagonist_candidates, antagonist_for, can_read_contacts, contact_job_keys,
    is_measurable_surface,
};

#[cfg(test)]
mod contract_tests;

#[cfg(test)]
mod test_fixtures;
