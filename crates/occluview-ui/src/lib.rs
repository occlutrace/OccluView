//! Shared UI primitives, theme tokens, icons, localization runtime, and presentation settings.
#![doc = include_str!("../README.md")]
#![deny(unsafe_code)]
#![cfg_attr(
    test,
    allow(
        clippy::float_cmp,
        reason = "Tests compare exact floating-point fixtures and rendered values."
    )
)]

pub mod i18n;
pub mod settings;
pub mod ui;
