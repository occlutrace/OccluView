//! Test-only helpers on the production `CutKeys` type.

use super::CutKeys;

impl CutKeys {
    /// No modifier bits set.
    pub const NONE: Self = Self(0);
}
