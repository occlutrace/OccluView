//! BCP-47 canonicalization and preferred-language resolution; no OS calls.
//!
//! [`KNOWN_TAGS`] lists `zh-Hans`, `ja`, and `ko`, which resolve and persist but render English.

/// Catalog tag returned when no preferred language maps.
pub const FALLBACK_TAG: &str = "en";

/// Canonical tags the resolver may return. Unavailable tags render English.
pub const KNOWN_TAGS: &[&str] = &[
    "en", "ru", "de", "es", "fr", "it", "pt-BR", "zh-Hans", "ja", "ko",
];

const DENYLIST: &[&str] = &["c", "posix"];

/// Canonicalize a raw locale identifier; `None` for an empty result, an
/// over-long normalized tag, a language outside 2-8 ASCII letters, a later
/// subtag outside 2-8 ASCII alphanumerics, `C`, and `POSIX`. Encoding
/// (`.UTF-8`) and modifier (`@euro`) suffixes and everything from the first
/// single-letter subtag are dropped; the rest is case-normalized.
pub fn canonicalize(raw: &str) -> Option<String> {
    let without_suffix = raw.split(['.', '@']).next().unwrap_or_default();
    let mut parts: Vec<&str> = without_suffix
        .split(['-', '_'])
        .filter(|part| !part.is_empty())
        .collect();
    if let Some(cut) = parts.iter().position(|part| part.len() == 1) {
        parts.truncate(cut);
    }
    let normalized: String = parts.join("-");
    if normalized.is_empty() || normalized.len() > 35 {
        return None;
    }
    let mut parts = normalized.split('-');
    let language = parts.next()?;
    if !(2..=8).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut out = String::with_capacity(normalized.len());
    out.push_str(&language.to_ascii_lowercase());
    for part in parts {
        if part.len() < 2 || part.len() > 8 || !part.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        out.push('-');
        if part.len() == 4 && part.bytes().all(|b| b.is_ascii_alphabetic()) {
            let mut chars = part.chars();
            let first = chars.next()?;
            out.push(first.to_ascii_uppercase());
            out.push_str(&chars.as_str().to_ascii_lowercase());
        } else if part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()) {
            out.push_str(&part.to_ascii_uppercase());
        } else {
            out.push_str(&part.to_ascii_lowercase());
        }
    }
    if out.starts_with("x-") || DENYLIST.contains(&out.as_str()) {
        return None;
    }
    Some(out)
}

/// Split a canonical tag into (language, script, region).
fn split_tag(tag: &str) -> (&str, Option<&str>, Option<&str>) {
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or_default();
    let mut script = None;
    let mut region = None;
    for part in parts {
        if part.len() == 4 && part.bytes().all(|b| b.is_ascii_alphabetic()) {
            script = Some(part);
        } else if (part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()))
            || (part.len() == 3 && part.bytes().all(|b| b.is_ascii_digit()))
        {
            region = Some(part);
        }
    }
    (language, script, region)
}

/// Map one canonical tag to a known tag, or `None` to try the next language.
fn map_canonical(tag: &str) -> Option<&'static str> {
    if let Some(known) = KNOWN_TAGS
        .iter()
        .find(|known| known.eq_ignore_ascii_case(tag))
    {
        return Some(known);
    }
    let (language, script, region) = split_tag(tag);
    match language.to_ascii_lowercase().as_str() {
        "en" => Some("en"),
        "ru" => Some("ru"),
        "de" => Some("de"),
        "es" => Some("es"),
        "fr" => Some("fr"),
        "it" => Some("it"),
        "pt" => {
            if region.is_some_and(|region| region.eq_ignore_ascii_case("BR")) {
                Some("pt-BR")
            } else {
                None
            }
        }
        "zh" => {
            if script.is_some_and(|script| script.eq_ignore_ascii_case("hans")) {
                return Some("zh-Hans");
            }
            if script.is_some_and(|script| script.eq_ignore_ascii_case("hant")) {
                // Traditional never falls back to Simplified.
                return None;
            }
            match region.map(str::to_ascii_uppercase).as_deref() {
                Some("CN" | "SG") => Some("zh-Hans"),
                Some(_) | None => None,
            }
        }
        "ja" => Some("ja"),
        "ko" => Some("ko"),
        _ => None,
    }
}

/// Return the first preferred member that maps to a known tag, or [`FALLBACK_TAG`].
///
/// Each entry splits on `:` and its members are tried in order; `pt-PT`
/// canonicalizes but maps to no known tag and is skipped.
pub fn resolve(preferred: &[impl AsRef<str>]) -> &'static str {
    for raw in preferred {
        for member in raw.as_ref().split(':') {
            if let Some(canonical) = canonicalize(member) {
                if let Some(mapped) = map_canonical(&canonical) {
                    return mapped;
                }
            }
        }
    }
    FALLBACK_TAG
}

/// Validate a persisted explicit tag.
///
/// Returns the tag when its canonical form is in [`KNOWN_TAGS`], catalog or not; `pt-PT` is `None`.
pub fn validate_explicit(raw: &str) -> Option<&'static str> {
    let canonical = canonicalize(raw.trim())?;
    KNOWN_TAGS
        .iter()
        .find(|known| known.eq_ignore_ascii_case(&canonical))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn required_mapping_table() {
        let cases: &[(&[&str], &str)] = &[
            (&["ru-RU"], "ru"),
            (&["ru_Cyrl_RU"], "ru"),
            (&["ru_RU.UTF-8"], "ru"),
            (&["de_DE@euro"], "de"),
            (&["ru"], "ru"),
            (&["de-DE"], "de"),
            (&["de-AT"], "de"),
            (&["de-CH"], "de"),
            (&["es-ES"], "es"),
            (&["es-MX"], "es"),
            (&["es-419"], "es"),
            (&["fr-FR"], "fr"),
            (&["fr-CA"], "fr"),
            (&["it-IT"], "it"),
            (&["it-CH"], "it"),
            (&["pt-BR"], "pt-BR"),
            (&["pt"], "en"),
            (&["pt-PT"], "en"),
            (&["pt-AO"], "en"),
            (&["zh-Hans"], "zh-Hans"),
            (&["zh-CN"], "zh-Hans"),
            (&["zh-SG"], "zh-Hans"),
            (&["zh-Hans-CN"], "zh-Hans"),
            (&["zh-Hant"], "en"),
            (&["zh-TW"], "en"),
            (&["zh-HK"], "en"),
            (&["zh-MO"], "en"),
            (&["zh"], "en"),
            (&["ja-JP"], "ja"),
            (&["ko-KR"], "ko"),
            (&["en-US"], "en"),
            (&["en-GB"], "en"),
            (&["de-DE-u-co-phonebk"], "de"),
            (&["en-US-u-va-posix"], "en"),
            (&["xx-YY"], "en"),
            (&[""], "en"),
            (&["C"], "en"),
            (&["POSIX"], "en"),
            (&["posix"], "en"),
            (&["x-private"], "en"),
            (&["not a locale!!"], "en"),
        ];
        for (preferred, expected) in cases {
            assert_eq!(resolve(preferred), *expected, "input: {preferred:?}");
        }
    }

    #[test]
    fn preferred_list_falls_through_to_next_item() {
        assert_eq!(resolve(&["pt-PT", "de-DE"]), "de");
        assert_eq!(resolve(&["en-US", "de-DE"]), "en");
        assert_eq!(resolve(&["zh-TW", "ja-JP"]), "ja");
        assert_eq!(resolve(&["xx", "fr-CA"]), "fr");
        assert_eq!(resolve(&["pt-PT", "zh-Hant"]), "en");
    }

    #[test]
    fn manual_override_validation() {
        assert_eq!(validate_explicit("auto"), None);
        assert_eq!(validate_explicit("ru"), Some("ru"));
        assert_eq!(validate_explicit("pt-BR"), Some("pt-BR"));
        assert_eq!(validate_explicit("ZH-hans"), Some("zh-Hans"));
        assert_eq!(validate_explicit("pt-PT"), None);
        assert_eq!(validate_explicit("klingon"), None);
        assert_eq!(validate_explicit(""), None);
    }

    #[test]
    fn canonicalize_normalizes_suffixes_and_rejects_malformed_tags() {
        assert_eq!(canonicalize("ru_RU.UTF-8"), Some("ru-RU".to_owned()));
        assert_eq!(canonicalize("de_DE@euro"), Some("de-DE".to_owned()));
        assert_eq!(canonicalize("zh-hans-cn"), Some("zh-Hans-CN".to_owned()));
        assert_eq!(canonicalize("en-US-u-va-posix"), Some("en-US".to_owned()));
        assert_eq!(canonicalize(""), None);
        assert_eq!(canonicalize("C"), None);
        assert_eq!(canonicalize("POSIX"), None);
        assert_eq!(canonicalize("x-private"), None);
        assert_eq!(canonicalize("de-abcdefghi"), None);
        let long = format!("de{}", "-DE-1901".repeat(5));
        assert_eq!(canonicalize(&long), None);
        assert_eq!(canonicalize("dé"), None);
    }
}
