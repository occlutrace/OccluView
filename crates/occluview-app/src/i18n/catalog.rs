//! Shared Fluent catalog types re-exported from `occluview-i18n`; the child
//! tests validate catalog contract parity and pseudo-localization.

pub(crate) use occluview_i18n::{args, plural_args, Catalog, NumberFormat, EMBEDDED_TAGS};

#[cfg(test)]
pub(crate) use tests::pseudo_catalog;

#[cfg(test)]
mod tests;
