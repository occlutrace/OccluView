//! Shared Fluent catalog types re-exported from `occluview-i18n`; the child
//! tests validate catalog contract parity and pseudo-localization.

pub(crate) use occluview_i18n::{Catalog, EMBEDDED_TAGS, NumberFormat, args, plural_args};

#[cfg(test)]
pub(super) use tests::pseudo_catalog;

#[cfg(test)]
mod tests;
