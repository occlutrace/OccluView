//! Shared Fluent catalogs, locale resolution, and number formatting for the viewer and shell.
#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

pub mod tags;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use thiserror::Error;
use unic_langid::LanguageIdentifier;

/// Language tags with an embedded Fluent catalog.
pub const EMBEDDED_TAGS: &[&str] = &["en", "ru", "de", "es", "fr", "it", "pt-BR"];

/// Tag and Fluent source pairs for every embedded catalog.
pub const EMBEDDED_SOURCES: &[(&str, &str)] = &[
    ("en", include_str!("../i18n/en.ftl")),
    ("ru", include_str!("../i18n/ru.ftl")),
    ("de", include_str!("../i18n/de.ftl")),
    ("es", include_str!("../i18n/es.ftl")),
    ("fr", include_str!("../i18n/fr.ftl")),
    ("it", include_str!("../i18n/it.ftl")),
    ("pt-BR", include_str!("../i18n/pt-BR.ftl")),
];

/// Fluent source embedded for `tag`; `None` when no catalog ships it.
#[must_use]
pub fn embedded_source(tag: &str) -> Option<&'static str> {
    EMBEDDED_SOURCES
        .iter()
        .find_map(|(known, source)| (*known == tag).then_some(*source))
}

/// Decimal and grouping separators; unknown tags use the English pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumberFormat {
    decimal: char,
    grouping: char,
}

impl NumberFormat {
    /// Separators for `tag`; unrecognized tags use the English pair.
    #[must_use]
    pub fn for_tag(tag: &str) -> Self {
        match tags::resolve(&[tag]) {
            "ru" => Self {
                decimal: ',',
                grouping: '\u{00A0}',
            },
            "fr" => Self {
                decimal: ',',
                grouping: '\u{202F}',
            },
            "de" | "es" | "it" | "pt-BR" => Self {
                decimal: ',',
                grouping: '.',
            },
            _ => Self {
                decimal: '.',
                grouping: ',',
            },
        }
    }

    /// Render `value` with `fraction_digits` decimals; `0` omits the decimal separator.
    #[must_use]
    pub fn decimal(&self, value: f64, fraction_digits: usize) -> String {
        let value = if value.to_bits() == (-0.0_f64).to_bits() {
            0.0
        } else {
            value
        };
        let mut rendered = format!("{value:.fraction_digits$}");
        let drops_sign = rendered
            .strip_prefix('-')
            .is_some_and(|digits| digits.bytes().all(|byte| byte == b'0' || byte == b'.'));
        if drops_sign {
            rendered.remove(0);
        }
        let (integer, fraction) = rendered.split_once('.').unwrap_or((rendered.as_str(), ""));
        let mut out = self.group_digits(integer);
        if !fraction.is_empty() {
            out.push(self.decimal);
            out.push_str(fraction);
        }
        out
    }

    /// Render a nonnegative integer with this format's grouping separator.
    #[must_use]
    pub fn grouped(&self, value: usize) -> String {
        self.group_digits(&value.to_string())
    }

    fn group_digits(self, digits: &str) -> String {
        let (sign, digits) = if let Some(rest) = digits.strip_prefix('-') {
            ("-", rest)
        } else {
            ("", digits)
        };
        let bytes = digits.as_bytes();
        let len = bytes.len();
        let mut out = String::with_capacity(len + len / 3 + sign.len());
        out.push_str(sign);
        for (index, byte) in bytes.iter().enumerate() {
            if index > 0 && (len - index).is_multiple_of(3) {
                out.push(self.grouping);
            }
            out.push(char::from(*byte));
        }
        out
    }
}

/// Why a Fluent catalog could not be built.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum CatalogError {
    /// No embedded catalog ships for this tag.
    #[error("no embedded catalog for '{tag}'")]
    MissingEmbedded {
        /// Tag without an embedded catalog.
        tag: &'static str,
    },
    /// The language tag could not be parsed.
    #[error("bad tag '{tag}'")]
    InvalidTag {
        /// Invalid language tag.
        tag: &'static str,
    },
    /// The Fluent source failed to parse.
    #[error("{errors}")]
    Parse {
        /// Joined Fluent parser errors.
        errors: String,
    },
    /// The parsed resource could not be added to the bundle.
    #[error("{errors}")]
    Resource {
        /// Joined Fluent bundle errors.
        errors: String,
    },
}

/// Parsed Fluent catalog for one language tag.
pub struct Catalog {
    tag: &'static str,
    bundle: FluentBundle<FluentResource>,
}

impl Catalog {
    /// Build a catalog for an embedded tag.
    ///
    /// # Errors
    /// Returns the missing-tag or Fluent parse error.
    pub fn build(tag: &'static str) -> Result<Self, CatalogError> {
        let source = embedded_source(tag).ok_or(CatalogError::MissingEmbedded { tag })?;
        Self::from_source(tag, source)
    }

    /// Build a catalog from a Fluent source string.
    ///
    /// # Errors
    /// Returns a bad-tag or Fluent parse error.
    pub fn from_source(tag: &'static str, source: &str) -> Result<Self, CatalogError> {
        let langid: LanguageIdentifier =
            tag.parse().map_err(|_| CatalogError::InvalidTag { tag })?;
        let resource = FluentResource::try_new(source.to_owned()).map_err(|(_, errors)| {
            CatalogError::Parse {
                errors: join_errors(&errors),
            }
        })?;
        let mut bundle = FluentBundle::new(vec![langid]);
        bundle
            .add_resource(resource)
            .map_err(|errors| CatalogError::Resource {
                errors: join_errors(&errors),
            })?;
        Ok(Self { tag, bundle })
    }

    /// Build a catalog with no messages for the fallback tag.
    #[must_use]
    pub fn empty_fallback() -> Self {
        let langid: LanguageIdentifier = tags::FALLBACK_TAG.parse().unwrap_or_default();
        Self {
            tag: tags::FALLBACK_TAG,
            bundle: FluentBundle::new(vec![langid]),
        }
    }

    /// Language tag this catalog was built for.
    #[must_use]
    pub const fn tag(&self) -> &'static str {
        self.tag
    }

    /// Separators for this catalog's language tag.
    #[must_use]
    pub fn number_format(&self) -> NumberFormat {
        NumberFormat::for_tag(self.tag)
    }

    /// Format the message `id` (`key` or `key.attribute`); `None` when absent or on a Fluent error.
    #[must_use]
    pub fn format(&self, id: &str, args: Option<&FluentArgs<'_>>) -> Option<String> {
        let (head, attribute) = match id.split_once('.') {
            Some((head, attribute)) => (head, Some(attribute)),
            None => (id, None),
        };
        let message = self.bundle.get_message(head)?;
        let pattern = match attribute {
            Some(name) => message.get_attribute(name)?.value(),
            None => message.value()?,
        };
        let mut errors = Vec::new();
        let value = self.bundle.format_pattern(pattern, args, &mut errors);
        errors.is_empty().then(|| value.into_owned())
    }

    /// Format the message `id` with no arguments; `None` as in [`Self::format`].
    #[must_use]
    pub fn text(&self, id: &str) -> Option<String> {
        self.format(id, None)
    }
}

/// A resolved catalog with per-message English fallback.
pub struct LocalizedCatalog {
    active: Catalog,
    english: Option<Catalog>,
}

impl LocalizedCatalog {
    /// Build a catalog for the host's preferred locales.
    #[must_use]
    pub fn for_system() -> Self {
        let preferred = sys_locale::get_locales().collect::<Vec<_>>();
        Self::for_tag(tags::resolve(&preferred))
    }

    /// Build a catalog for a requested language tag; unlisted tags and missing
    /// messages use English.
    #[must_use]
    pub fn for_tag(tag: &str) -> Self {
        let resolved = tags::resolve(&[tag]);
        let active_tag = if EMBEDDED_TAGS.contains(&resolved) {
            resolved
        } else {
            tags::FALLBACK_TAG
        };
        let active = build_or_fallback(active_tag);
        let english =
            (active_tag != tags::FALLBACK_TAG).then(|| build_or_fallback(tags::FALLBACK_TAG));
        Self { active, english }
    }

    /// Format a localized message, using English when the active catalog lacks it.
    #[must_use]
    pub fn text(&self, id: &str) -> Option<String> {
        self.active
            .text(id)
            .or_else(|| self.english.as_ref().and_then(|english| english.text(id)))
    }
}

#[cfg(test)]
std::thread_local! {
    static CATALOG_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn build_or_fallback(tag: &'static str) -> Catalog {
    #[cfg(test)]
    CATALOG_BUILDS.with(|count| count.set(count.get() + 1));
    match Catalog::build(tag) {
        Ok(catalog) => catalog,
        Err(_) => Catalog::empty_fallback(),
    }
}

/// Build Fluent arguments from string key-value pairs.
#[must_use]
pub fn args<'a>(pairs: &[(&'a str, &'a str)]) -> FluentArgs<'a> {
    let mut result = FluentArgs::new();
    for (key, value) in pairs {
        result.set(*key, FluentValue::from(*value));
    }
    result
}

#[must_use]
fn count(value: usize) -> FluentValue<'static> {
    FluentValue::from(i64::try_from(value).unwrap_or(i64::MAX))
}

/// Build Fluent arguments from string pairs plus numeric plural counts.
#[must_use]
pub fn plural_args<'a>(
    strings: &[(&'a str, &'a str)],
    numbers: &[(&'a str, usize)],
) -> FluentArgs<'a> {
    let mut result = args(strings);
    for (key, value) in numbers {
        result.set(*key, count(*value));
    }
    result
}

fn join_errors<T: std::fmt::Display>(errors: &[T]) -> String {
    errors
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn decimal_separator_follows_the_catalog() {
        for (tag, expected) in [("en", "0.05"), ("de", "0,05"), ("ru", "0,05")] {
            assert_eq!(
                NumberFormat::for_tag(tag).decimal(0.05, 2),
                expected,
                "tag {tag}"
            );
        }
    }

    #[test]
    fn grouping_separator_follows_the_catalog() {
        assert_eq!(NumberFormat::for_tag("en").grouped(1_240), "1,240");
        assert_eq!(NumberFormat::for_tag("de").grouped(1_240), "1.240");
        assert_eq!(NumberFormat::for_tag("ru").grouped(1_240), "1\u{00A0}240");
        assert_eq!(NumberFormat::for_tag("fr").grouped(1_240), "1\u{202F}240");
        assert_eq!(NumberFormat::for_tag("pt-BR").grouped(1_240), "1.240");
        assert_eq!(NumberFormat::for_tag("en").grouped(86), "86");
    }

    #[test]
    fn regional_tags_keep_their_language_separators() {
        assert_eq!(NumberFormat::for_tag("de-DE"), NumberFormat::for_tag("de"));
        assert_eq!(NumberFormat::for_tag("fr-CA"), NumberFormat::for_tag("fr"));
        assert_eq!(NumberFormat::for_tag("ru-RU"), NumberFormat::for_tag("ru"));
    }

    #[test]
    fn a_negative_value_keeps_its_sign_and_groups_its_digits() {
        assert_eq!(NumberFormat::for_tag("de").decimal(-1234.5, 1), "-1.234,5");
    }

    #[test]
    fn negative_value_rounding_to_zero_omits_the_sign() {
        assert_eq!(NumberFormat::for_tag("en").decimal(-0.001, 2), "0.00");
        assert_eq!(NumberFormat::for_tag("de").decimal(-0.001, 2), "0,00");
    }

    #[test]
    fn the_catalog_reports_its_own_separators() {
        let catalog = Catalog::build("de").expect("de builds");
        assert_eq!(catalog.number_format(), NumberFormat::for_tag("de"));
    }

    #[test]
    fn embedded_tag_lists_agree_and_every_catalog_parses() {
        let mut source_tags: Vec<&str> = EMBEDDED_SOURCES.iter().map(|(tag, _)| *tag).collect();
        source_tags.sort_unstable();
        let mut declared = EMBEDDED_TAGS.to_vec();
        declared.sort_unstable();
        assert_eq!(
            source_tags, declared,
            "EMBEDDED_TAGS and EMBEDDED_SOURCES disagree"
        );
        for tag in EMBEDDED_TAGS {
            assert!(Catalog::build(tag).is_ok(), "{tag} does not parse");
        }
    }

    #[test]
    fn attribute_ids_select_the_attribute_value() {
        let source = "greeting = Hello\n    .short = Hi\n";
        let catalog = Catalog::from_source("en", source).expect("fixture parses");
        assert_eq!(catalog.text("greeting").as_deref(), Some("Hello"));
        assert_eq!(catalog.text("greeting.short").as_deref(), Some("Hi"));
        assert_eq!(catalog.text("greeting.missing"), None);
    }

    #[test]
    fn unshipped_known_tags_render_english() {
        let german = LocalizedCatalog::for_tag("de-DE");
        assert_eq!(
            german.text("settings-language-label").as_deref(),
            Some("Sprache")
        );
        let japanese = LocalizedCatalog::for_tag("ja");
        assert_eq!(
            japanese.text("settings-language-label").as_deref(),
            Some("Language")
        );
    }

    #[test]
    fn fallback_catalog_is_built_once() {
        CATALOG_BUILDS.with(|count| count.set(0));
        drop(LocalizedCatalog::for_tag("en"));
        assert_eq!(CATALOG_BUILDS.with(std::cell::Cell::get), 1);

        let before_german = CATALOG_BUILDS.with(std::cell::Cell::get);
        drop(LocalizedCatalog::for_tag("de"));
        assert_eq!(CATALOG_BUILDS.with(std::cell::Cell::get) - before_german, 2);
    }

    #[test]
    fn zero_fraction_digits_omit_the_decimal_separator() {
        assert_eq!(NumberFormat::for_tag("en").decimal(1234.0, 0), "1,234");
        assert_eq!(NumberFormat::for_tag("de").decimal(1234.0, 0), "1.234");
    }

    #[test]
    fn negative_zero_renders_without_a_sign() {
        assert_eq!(NumberFormat::for_tag("en").decimal(-0.0, 2), "0.00");
        assert_eq!(NumberFormat::for_tag("de").decimal(-0.0, 2), "0,00");
    }

    #[test]
    fn non_finite_values_render_without_separators() {
        let format = NumberFormat::for_tag("en");
        assert_eq!(format.decimal(f64::NAN, 2), "NaN");
        assert_eq!(format.decimal(f64::INFINITY, 2), "inf");
        assert_eq!(format.decimal(f64::NEG_INFINITY, 2), "-inf");
    }

    #[test]
    fn format_returns_none_when_a_variable_is_missing() {
        let source = "counted = { $count } items\n";
        let catalog = Catalog::from_source("en", source).expect("fixture parses");
        assert_eq!(catalog.text("counted"), None);
        let params = args(&[("count", "3")]);
        let rendered = catalog
            .format("counted", Some(&params))
            .expect("message renders");
        assert!(rendered.contains("items"), "{rendered}");
    }

    #[test]
    fn invalid_tags_and_sources_are_rejected() {
        assert!(Catalog::build("xx").is_err());
        assert!(Catalog::from_source("not a tag", "key = value\n").is_err());
        assert!(Catalog::from_source("en", "key = { $unclosed\n").is_err());
    }

    #[test]
    fn catalog_errors_keep_the_existing_message_text() {
        let missing = Catalog::build("xx").err().expect("missing tag fails");
        assert_eq!(missing.to_string(), "no embedded catalog for 'xx'");
        assert!(matches!(
            missing,
            CatalogError::MissingEmbedded { tag: "xx" }
        ));

        let bad_tag = Catalog::from_source("not a tag", "key = value\n")
            .err()
            .expect("invalid tag fails");
        assert_eq!(bad_tag.to_string(), "bad tag 'not a tag'");
        assert!(matches!(
            bad_tag,
            CatalogError::InvalidTag { tag: "not a tag" }
        ));

        let parse = Catalog::from_source("en", "key = { $unclosed\n")
            .err()
            .expect("invalid source fails");
        assert!(matches!(parse, CatalogError::Parse { .. }));
        assert!(!parse.to_string().is_empty());
    }

    #[test]
    fn empty_fallback_has_the_fallback_tag_and_no_messages() {
        let fallback = Catalog::empty_fallback();
        assert_eq!(fallback.tag(), tags::FALLBACK_TAG);
        assert_eq!(fallback.number_format(), NumberFormat::for_tag("en"));
        assert_eq!(fallback.text("app-window-title"), None);
    }
}
