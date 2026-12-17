//! Test-only locale constructors on the production `LocaleManager` type.

use super::{LocaleManager, os};

struct FixedLocaleSource(Vec<&'static str>);

impl os::OsLocaleSource for FixedLocaleSource {
    fn preferred_languages(&self) -> Vec<String> {
        self.0.iter().map(|item| (*item).to_owned()).collect()
    }
}

impl LocaleManager {
    /// English manager without a state directory.
    pub fn for_tests() -> Self {
        Self::startup(None, &FixedLocaleSource(Vec::new())).0
    }

    /// Manager for a fixed preferred language list without a state directory.
    pub fn for_tests_in(languages: &[&'static str]) -> Self {
        Self::startup(None, &FixedLocaleSource(languages.to_vec())).0
    }
}
