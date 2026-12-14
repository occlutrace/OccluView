//! Sculpt editing in the viewport: pointer input and sample retention, surface
//! picking, cursor painting, tool arming, session preparation, and the worker bridge.

#[cfg(test)]
mod stroke_outcome_tests;
mod arming;
#[cfg(test)]
mod commit_tests;
mod cursor;
mod cursor_style;
#[cfg(test)]
mod cursor_style_tests;
#[cfg(test)]
mod dispatch_tests;
mod dispatch;
#[cfg(test)]
mod export_guard_tests;
mod geometry;
mod input;
#[cfg(test)]
mod input_tests;
#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod geometry_tests;
mod samples;
mod session;
mod stroke;
mod wheel;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod wheel_tests;
#[cfg(test)]
mod wheel_settings_tests;
mod worker;
