//! OS locale source abstraction. Sources are injected so tests are hermetic.
//! Linux reads `LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG`, then falls back to
//! `sys-locale`; other platforms use `sys-locale`.

/// A provider of the ordered OS preferred UI language list.
pub trait OsLocaleSource {
    /// Preferred languages, most-preferred first; any common tag shape is accepted.
    fn preferred_languages(&self) -> Vec<String>;
}

/// Production source.
pub struct SystemLocaleSource;

impl OsLocaleSource for SystemLocaleSource {
    fn preferred_languages(&self) -> Vec<String> {
        #[cfg(target_os = "linux")]
        {
            preferred_from_env_or_system(
                linux_preferred_from_env(
                    std::env::var("LANGUAGE").ok(),
                    std::env::var("LC_ALL").ok(),
                    std::env::var("LC_MESSAGES").ok(),
                    std::env::var("LANG").ok(),
                ),
                sys_locale::get_locales().collect(),
            )
        }
        #[cfg(not(target_os = "linux"))]
        {
            sys_locale::get_locales().collect()
        }
    }
}

#[cfg(target_os = "linux")]
fn linux_preferred_from_env(
    language: Option<String>,
    lc_all: Option<String>,
    lc_messages: Option<String>,
    lang: Option<String>,
) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(list) = language {
        out.extend(split_env_list(&list));
    }
    for single in [lc_all, lc_messages, lang].into_iter().flatten() {
        let trimmed = single.trim();
        if !trimmed.is_empty() {
            out.push(trimmed.to_owned());
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn split_env_list(value: &str) -> Vec<String> {
    value
        .split(':')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Gettext environment wins; `sys-locale` fills in when it is empty.
#[cfg(target_os = "linux")]
fn preferred_from_env_or_system(env: Vec<String>, system: Vec<String>) -> Vec<String> {
    if env.is_empty() { system } else { env }
}

/// Resolve with any source: first known tag in the preferred languages, else `en`.
pub(super) fn resolve_with(source: &dyn OsLocaleSource) -> &'static str {
    let preferred = source.preferred_languages();
    occluview_i18n::tags::resolve(&preferred)
}

#[cfg(test)]
mod tests;
