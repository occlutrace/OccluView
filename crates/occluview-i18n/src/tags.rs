//! BCP-47 canonicalization and preferred-language resolution; no OS calls.

/// Catalog tag returned when no preferred language maps.
pub const FALLBACK_TAG: &str = "en";

const KNOWN_TAGS: &[&str] = &[
    "en", "ru", "de", "es", "fr", "it", "pt-BR", "zh-Hans", "ja", "ko",
];

const DENYLIST: &[&str] = &["c", "posix"];

/// Canonicalize a raw locale identifier; `None` for empty, over-long or
/// shape-invalid tags, `C`, and `POSIX`.
pub fn canonicalize(raw: &str) -> Option<String> {
    let without_suffix = raw.split(['.', '@']).next().unwrap_or_default();
    let mut parts: Vec<&str> = without_suffix.split(['-', '_']).collect();
    if parts.iter().any(|part| part.is_empty()) {
        return None;
    }
    if let Some(cut) = parts.iter().position(|part| part.len() == 1) {
        if cut + 1 >= parts.len() || !valid_extension_suffix(&parts[cut..]) {
            return None;
        }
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
    if DENYLIST.contains(&out.as_str()) {
        return None;
    }
    Some(out)
}

fn valid_extension_suffix(parts: &[&str]) -> bool {
    let mut index = 0;
    while index < parts.len() {
        let singleton = parts[index];
        if singleton.len() != 1 || !singleton.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return false;
        }
        index += 1;
        let start = index;
        if singleton.eq_ignore_ascii_case("x") {
            while index < parts.len() {
                let part = parts[index];
                if part.is_empty()
                    || part.len() > 8
                    || !part.bytes().all(|byte| byte.is_ascii_alphanumeric())
                {
                    return false;
                }
                index += 1;
            }
            return index > start;
        }
        while index < parts.len() && parts[index].len() != 1 {
            let part = parts[index];
            if !(2..=8).contains(&part.len())
                || !part.bytes().all(|byte| byte.is_ascii_alphanumeric())
            {
                return false;
            }
            index += 1;
        }
        if index == start {
            return false;
        }
    }
    true
}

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

/// First preferred member that maps to a known tag, else [`FALLBACK_TAG`]; `:`-separated
/// members are tried in order.
pub fn resolve(preferred: &[impl AsRef<str>]) -> &'static str {
    for raw in preferred {
        for member in raw.as_ref().split(':') {
            if let Some(canonical) = canonicalize(member)
                && let Some(mapped) = map_canonical(&canonical)
            {
                return mapped;
            }
        }
    }
    FALLBACK_TAG
}

/// Canonical tag from `KNOWN_TAGS`, or `None`.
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
    fn colon_separated_members_are_tried_in_order() {
        assert_eq!(resolve(&["pt-PT:de-DE"]), "de");
        assert_eq!(resolve(&["zh-Hant:ja-JP"]), "ja");
        assert_eq!(resolve(&["de-DE:ja-JP"]), "de");
        assert_eq!(resolve(&["pt-PT", "zh-Hant:fr-CA"]), "fr");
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

    fn assert_canonicalize_normalizes_suffixes() {
        assert_eq!(canonicalize("ru_RU.UTF-8"), Some("ru-RU".to_owned()));
        assert_eq!(canonicalize("de_DE@euro"), Some("de-DE".to_owned()));
        assert_eq!(canonicalize("zh-hans-cn"), Some("zh-Hans-CN".to_owned()));
        assert_eq!(canonicalize("en-US-u-va-posix"), Some("en-US".to_owned()));
        assert_eq!(
            canonicalize("en-US-u-va-posix-x-twain"),
            Some("en-US".to_owned())
        );
        assert_eq!(canonicalize("en-x-private"), Some("en".to_owned()));
    }

    fn assert_canonicalize_rejects_invalid_extension_suffixes() {
        assert_eq!(canonicalize("en-US-u-!!!"), None);
        assert_eq!(canonicalize("en-US-u-va-123456789"), None);
        assert_eq!(canonicalize("en-US-!-va"), None);
        assert_eq!(canonicalize("en-US-u-va-x"), None);
        assert_eq!(canonicalize("en-US-a-b"), None);
        assert_eq!(canonicalize("de-1"), None);
        assert_eq!(canonicalize("en-US-u"), None);
        assert_eq!(canonicalize(""), None);
        assert_eq!(canonicalize("-de"), None);
        assert_eq!(canonicalize("de-"), None);
    }

    fn assert_canonicalize_rejects_invalid_tags() {
        assert_eq!(canonicalize("de--DE"), None);
        assert_eq!(canonicalize("C"), None);
        assert_eq!(canonicalize("POSIX"), None);
        assert_eq!(canonicalize("x-private"), None);
        assert_eq!(canonicalize("de-abcdefghi"), None);
        let long = format!("de{}", "-DE-1901".repeat(5));
        assert_eq!(canonicalize(&long), None);
        assert_eq!(canonicalize("dé"), None);
    }

    #[test]
    fn canonicalize_normalizes_suffixes_and_rejects_malformed_tags() {
        assert_canonicalize_normalizes_suffixes();
        assert_canonicalize_rejects_invalid_extension_suffixes();
        assert_canonicalize_rejects_invalid_tags();
    }
}
