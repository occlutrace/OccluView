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
    let mut script_seen = false;
    let mut region_seen = false;
    let mut variant_seen = false;
    let mut extlang_count = 0_u8;
    let mut variants: Vec<&str> = Vec::new();
    for part in parts {
        if part.len() < 2 || part.len() > 8 || !part.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        out.push('-');
        if part.len() == 4 && part.bytes().all(|b| b.is_ascii_alphabetic()) {
            if script_seen || region_seen || variant_seen {
                return None;
            }
            script_seen = true;
            let mut chars = part.chars();
            let first = chars.next()?;
            out.push(first.to_ascii_uppercase());
            out.push_str(&chars.as_str().to_ascii_lowercase());
        } else if (part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()))
            || (part.len() == 3 && part.bytes().all(|b| b.is_ascii_digit()))
        {
            if region_seen || variant_seen {
                return None;
            }
            region_seen = true;
            out.push_str(&part.to_ascii_uppercase());
        } else if part.len() == 3 && part.bytes().all(|b| b.is_ascii_alphabetic()) {
            let extlang_allowed = (2..=3).contains(&language.len())
                && !script_seen
                && !region_seen
                && !variant_seen
                && extlang_count < 3;
            if !extlang_allowed {
                return None;
            }
            extlang_count += 1;
            out.push_str(&part.to_ascii_lowercase());
        } else if (part.len() == 4 && part.bytes().next().is_some_and(|b| b.is_ascii_digit()))
            || (5..=8).contains(&part.len())
        {
            if variants.iter().any(|seen| seen.eq_ignore_ascii_case(part)) {
                return None;
            }
            variants.push(part);
            variant_seen = true;
            out.push_str(&part.to_ascii_lowercase());
        } else {
            return None;
        }
    }
    if DENYLIST.contains(&out.as_str()) {
        return None;
    }
    Some(out)
}

fn valid_extension_suffix(parts: &[&str]) -> bool {
    let mut index = 0;
    let mut seen = Vec::new();
    while index < parts.len() {
        let singleton = parts[index];
        if singleton.len() != 1 || !singleton.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return false;
        }
        // RFC 5646: each singleton appears at most once.
        let lowered = singleton.to_ascii_lowercase();
        if seen.contains(&lowered) {
            return false;
        }
        seen.push(lowered);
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
mod tests;
