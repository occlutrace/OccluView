#![expect(
    clippy::expect_used,
    reason = "test lookups panic when an embedded catalog or message is missing"
)]

//! Copy checks for the embedded Fluent catalogs.
//!
//! These tests pin the wording that a key-parity check does not cover: terminology,
//! grammatical agreement, second-person register, keyboard and mouse names,
//! decimal separators, and typographic apostrophes. Change a message and its
//! test together. `en.ftl` is canonical, and the app build script rejects a
//! catalog whose keys differ from English.

#[path = "catalogs/english.rs"]
mod english;
#[path = "catalogs/french.rs"]
mod french;
#[path = "catalogs/german.rs"]
mod german;
#[path = "catalogs/italian_brazilian.rs"]
mod italian_brazilian;
#[path = "catalogs/russian.rs"]
mod russian;
#[path = "catalogs/spanish.rs"]
mod spanish;
#[path = "catalogs/spanish_french.rs"]
mod spanish_french;
