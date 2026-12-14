//! UI locale resolution and Fluent catalogs; a missing message falls back to
//! English, and a missing English key renders `⟦id⟧`.

pub(crate) mod catalog;
#[cfg(test)]
mod fonts;
pub(crate) mod os;
pub(crate) mod preference;
#[cfg(test)]
pub(crate) mod wireframes;
#[cfg(test)]
pub(crate) use wireframes as shots;
pub(crate) mod tags;

include!(concat!(env!("OUT_DIR"), "/message_ids.rs"));

use std::collections::HashMap;
use std::path::Path;

use catalog::{Catalog, EMBEDDED_TAGS};
use fluent_bundle::FluentArgs;
use preference::{SidecarDiagnostic, UiLanguagePreference};
use tags::FALLBACK_TAG;

fn missing_marker(id: &str) -> String {
    format!("⟦{id}⟧")
}

/// Fluent message id produced by the build-time `message_id!` macro.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) struct MessageId(&'static str);

impl MessageId {
    pub(crate) const fn new(id: &'static str) -> Self {
        Self(id)
    }

    pub(crate) const fn as_str(self) -> &'static str {
        self.0
    }
}

/// Render the command modifier with the platform's key name; macOS gets ⌘.
pub(crate) fn platform_shortcut_text(text: &str) -> String {
    platform_shortcut_text_for(text, cfg!(target_os = "macos"))
}

/// Apply the macOS key names when `macos` is true; otherwise collapse each
/// modifier pair to its PC name.
fn platform_shortcut_text_for(text: &str, macos: bool) -> String {
    let pairs: &[(&str, &str)] = if macos {
        &[
            ("Ctrl/Command", "⌘"),
            ("Ctrl/Cmd", "⌘"),
            ("Strg/Command", "⌘"),
            ("Strg/Cmd", "⌘"),
            ("Strg/⌘", "⌘"),
            ("Ctrl/⌘", "⌘"),
            ("Ctrl", "⌘"),
            ("Strg", "⌘"),
        ]
    } else {
        &[
            ("Ctrl/Command", "Ctrl"),
            ("Ctrl/Cmd", "Ctrl"),
            ("Strg/Command", "Strg"),
            ("Strg/Cmd", "Strg"),
            ("Strg/⌘", "Strg"),
            ("Ctrl/⌘", "Ctrl"),
        ]
    };
    let mut rendered = text.to_owned();
    for &(source, native) in pairs {
        rendered = rendered.replace(source, native);
    }
    rendered
}

pub(crate) const NATIVE_TITLE_KEY: MessageId = message_id!("app-window-title");

/// Display name of `tag` in its own language; unknown tags return `tag`.
pub(crate) fn endonym(tag: &'static str) -> &'static str {
    match tag {
        "en" => "English",
        "ru" => "Русский",
        "de" => "Deutsch",
        "es" => "Español",
        "fr" => "Français",
        "it" => "Italiano",
        "pt-BR" => "Português (Brasil)",
        "zh-Hans" => "简体中文",
        "ja" => "日本語",
        "ko" => "한국어",
        _ => tag,
    }
}

/// Resolved locale state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StartupSnapshot {
    pub preference: UiLanguagePreference,
    pub auto_resolved: &'static str,
    /// Effective tag, including unsupported tags.
    pub active_tag: &'static str,
    /// Embedded catalog used for rendering.
    pub render_tag: &'static str,
    pub diagnostic: Option<SidecarDiagnostic>,
}

/// Embedded catalogs and the resolved language state; missing messages fall back
/// to English and a missing English id renders the `⟦id⟧` marker.
pub(crate) struct LocaleManager {
    catalogs: HashMap<&'static str, Catalog>,
    fallback: Catalog,
    snapshot: StartupSnapshot,
}

impl LocaleManager {
    /// Builds embedded catalogs; an invalid catalog falls back at runtime.
    fn build_all() -> (HashMap<&'static str, Catalog>, Catalog) {
        let mut catalogs = HashMap::new();
        for tag in EMBEDDED_TAGS {
            match Catalog::build(tag) {
                Ok(catalog) => {
                    catalogs.insert(*tag, catalog);
                }
                Err(error) => {
                    tracing::warn!(tag, %error, "embedded catalog is broken; using English");
                }
            }
        }
        let fallback = Catalog::build(FALLBACK_TAG).unwrap_or_else(|error| {
            tracing::error!(%error, "embedded English catalog is broken");
            Catalog::empty_fallback()
        });
        (catalogs, fallback)
    }

    /// Load catalogs, saved preference and OS locale; `None` means `Auto` with no diagnostic.
    pub(crate) fn startup(
        state_dir: Option<&Path>,
        source: &dyn os::OsLocaleSource,
    ) -> (Self, StartupSnapshot) {
        let (catalogs, fallback) = Self::build_all();
        let (preference, diagnostic) = match state_dir {
            Some(dir) => preference::load(dir),
            None => (UiLanguagePreference::Auto, None),
        };
        let auto_resolved = os::resolve_with(source);
        let active_tag = preference.effective_tag(auto_resolved);
        let render_tag = if catalogs.contains_key(active_tag) {
            active_tag
        } else {
            FALLBACK_TAG
        };
        let snapshot = StartupSnapshot {
            preference,
            auto_resolved,
            active_tag,
            render_tag,
            diagnostic,
        };
        (
            Self {
                catalogs,
                fallback,
                snapshot: snapshot.clone(),
            },
            snapshot,
        )
    }

    /// English manager without a state directory.
    #[cfg(test)]
    pub(crate) fn for_tests() -> Self {
        struct Empty;
        impl os::OsLocaleSource for Empty {
            fn preferred_languages(&self) -> Vec<String> {
                Vec::new()
            }
        }
        Self::startup(None, &Empty).0
    }

    pub(crate) fn snapshot(&self) -> &StartupSnapshot {
        &self.snapshot
    }

    /// Catalog that System would render.
    pub(crate) fn system_render_tag(&self) -> &'static str {
        self.render_tag_for(self.snapshot.auto_resolved)
    }

    /// Decimal and grouping separators of the catalog on screen; an unavailable
    /// locale renders English numbers.
    pub(crate) fn number_format(&self) -> catalog::NumberFormat {
        self.active_catalog().number_format()
    }

    pub(crate) fn window_title(&self) -> String {
        self.text(NATIVE_TITLE_KEY)
    }

    pub(crate) fn set_preference(&mut self, preference: UiLanguagePreference) {
        let active_tag = preference.effective_tag(self.snapshot.auto_resolved);
        self.snapshot.preference = preference;
        self.snapshot.active_tag = active_tag;
        self.snapshot.render_tag = self.render_tag_for(active_tag);
    }

    /// Re-reads the OS locale and selects System.
    pub(crate) fn use_system_language(&mut self, source: &dyn os::OsLocaleSource) {
        let auto_resolved = os::resolve_with(source);
        self.snapshot.preference = UiLanguagePreference::Auto;
        self.snapshot.auto_resolved = auto_resolved;
        self.snapshot.active_tag = auto_resolved;
        self.snapshot.render_tag = self.render_tag_for(auto_resolved);
    }

    fn render_tag_for(&self, active_tag: &'static str) -> &'static str {
        if self.catalogs.contains_key(active_tag) {
            active_tag
        } else {
            FALLBACK_TAG
        }
    }

    fn active_catalog(&self) -> &Catalog {
        self.catalogs
            .get(self.snapshot.render_tag)
            .unwrap_or(&self.fallback)
    }

    /// Resolves a message with per-message English fallback.
    pub(crate) fn text(&self, id: MessageId) -> String {
        self.text_with(id, None)
    }

    pub(crate) fn tr(&self, id: MessageId) -> String {
        self.text(id)
    }

    pub(crate) fn tr_with(&self, id: MessageId, pairs: &[(&str, &str)]) -> String {
        self.text_with(id, Some(&catalog::args(pairs)))
    }

    pub(crate) fn tr_plural(
        &self,
        id: MessageId,
        strings: &[(&str, &str)],
        numbers: &[(&str, usize)],
    ) -> String {
        self.text_with(id, Some(&catalog::plural_args(strings, numbers)))
    }

    pub(crate) fn text_with(&self, id: MessageId, args: Option<&FluentArgs<'_>>) -> String {
        let id = id.as_str();
        if let Some(rendered) = self.active_catalog().format(id, args) {
            return platform_shortcut_text(&rendered);
        }
        if let Some(rendered) = self.fallback.format(id, args) {
            return platform_shortcut_text(&rendered);
        }
        missing_marker(id)
    }

    #[cfg(test)]
    fn text_unchecked(&self, id: &str) -> String {
        self.active_catalog()
            .format(id, None)
            .or_else(|| self.fallback.format(id, None))
            .unwrap_or_else(|| missing_marker(id))
    }
}

#[cfg(test)]
mod tests;
