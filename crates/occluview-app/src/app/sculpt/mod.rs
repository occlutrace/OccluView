//! Sculpt editing in the viewport: pointer input and sample retention, surface
//! picking, cursor painting, tool arming, session preparation, and the worker bridge.

mod arming;

#[cfg(test)]
mod commit_tests;

#[cfg(test)]
mod completion_order_tests;

mod cursor;

mod cursor_style;

#[cfg(test)]
mod cursor_style_tests;

mod dispatch;

#[cfg(test)]
mod dispatch_tests;

#[cfg(test)]
mod export_guard_tests;

mod geometry;

#[cfg(test)]
mod geometry_tests;

mod input;

#[cfg(test)]
mod input_tests;

#[cfg(test)]
mod lifecycle_tests;

mod samples;

mod session;

mod stroke;

#[cfg(test)]
mod stroke_outcome_tests;

#[cfg(test)]
mod stroke_tests;

#[cfg(test)]
mod test_support;

mod wheel;

#[cfg(test)]
mod wheel_finish_drain_tests;

#[cfg(test)]
mod wheel_settings_tests;

mod worker_bridge;
