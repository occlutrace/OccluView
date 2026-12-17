//! UI locale resolution and Fluent catalogs; a missing message falls back to
//! English, and a missing English key renders `⟦id⟧`.

pub mod catalog;

#[cfg(test)]
mod font_coverage;

pub mod os;

pub mod preference;

include!(concat!(env!("OUT_DIR"), "/message_ids.rs"));

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;

use egui;
use fluent_bundle::{FluentArgs, FluentValue};

use occluview_i18n::tags::FALLBACK_TAG;

use catalog::{Catalog, EMBEDDED_TAGS};
use preference::{SidecarDiagnostic, UiLanguagePreference};

/// Add the bundled monospace face at the end of the proportional fallback
/// chain so symbols missing from Ubuntu-Light (`→`, `⟦`, `⟧`) still render.
fn ensure_proportional_symbol_fallback(definitions: &mut egui::FontDefinitions) {
    if !definitions.font_data.contains_key("Hack") {
        return;
    }
    let proportional = definitions
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    if !proportional.iter().any(|name| name == "Hack") {
        proportional.push("Hack".to_owned());
    }
}

/// Install the default fonts with the symbol fallback used by catalog and
/// missing-key text.
pub fn install_font_fallbacks(ctx: &egui::Context) {
    let mut definitions = egui::FontDefinitions::default();
    ensure_proportional_symbol_fallback(&mut definitions);
    ctx.set_fonts(definitions);
}

fn missing_marker(id: &str) -> String {
    format!("⟦{id}⟧")
}

fn render_tag_in(
    catalogs: &HashMap<&'static str, Catalog>,
    active_tag: &'static str,
) -> &'static str {
    if catalogs.contains_key(active_tag) {
        active_tag
    } else {
        FALLBACK_TAG
    }
}

/// Fluent message id produced by the build-time `message_id!` macro.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct MessageId(&'static str);

impl MessageId {
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

/// Render the command modifier with the platform's key name; macOS gets ⌘.
pub fn platform_shortcut_text(text: &str) -> String {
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

const SHORTCUT_MASK_CTRL: char = '\u{E000}';
const SHORTCUT_MASK_STRG: char = '\u{E001}';
const SHORTCUT_MASK_ESCAPE: char = '\u{E002}';
/// Extra characters reserved for shortcut masking during formatting.
const SHORTCUT_ESCAPE_RESERVE: usize = 8;

/// Hide shortcut words inside a dynamic argument so localization cannot rewrite them.
fn protect_shortcut_words(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len() + SHORTCUT_ESCAPE_RESERVE);
    for ch in text.chars() {
        match ch {
            SHORTCUT_MASK_ESCAPE => escaped.push_str("\u{E002}e"),
            SHORTCUT_MASK_CTRL => escaped.push_str("\u{E002}a"),
            SHORTCUT_MASK_STRG => escaped.push_str("\u{E002}b"),
            _ => escaped.push(ch),
        }
    }
    escaped
        .replace("Ctrl", "\u{E000}")
        .replace("Strg", "\u{E001}")
}

fn restore_shortcut_words(text: &str) -> String {
    let mut restored = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        match ch {
            SHORTCUT_MASK_CTRL => restored.push_str("Ctrl"),
            SHORTCUT_MASK_STRG => restored.push_str("Strg"),
            SHORTCUT_MASK_ESCAPE => match chars.next() {
                Some('e') | None => restored.push(SHORTCUT_MASK_ESCAPE),
                Some('a') => restored.push(SHORTCUT_MASK_CTRL),
                Some('b') => restored.push(SHORTCUT_MASK_STRG),
                Some(other) => {
                    restored.push(SHORTCUT_MASK_ESCAPE);
                    restored.push(other);
                }
            },
            _ => restored.push(ch),
        }
    }
    restored
}

fn protect_shortcut_arguments(args: &FluentArgs<'_>) -> Option<FluentArgs<'static>> {
    let needs_protection = args.iter().any(|(_, value)| {
        matches!(
            value,
            FluentValue::String(text) if text.contains("Ctrl") || text.contains("Strg")
        )
    });
    if !needs_protection {
        return None;
    }
    let mut protected: FluentArgs<'static> = FluentArgs::new();
    for (key, value) in args.iter() {
        let value = match value {
            FluentValue::String(text) => {
                FluentValue::String(Cow::Owned(protect_shortcut_words(text)))
            }
            FluentValue::Number(number) => FluentValue::Number(number.clone()),
            FluentValue::Custom(custom) => FluentValue::Custom(custom.as_ref().duplicate()),
            FluentValue::Error => FluentValue::Error,
            FluentValue::None => FluentValue::None,
        };
        protected.set(key.to_owned(), value);
    }
    Some(protected)
}

const NATIVE_TITLE_KEY: MessageId = message_id!("app-window-title");

/// Display name of `tag` in its own language; unknown tags return `tag`.
pub fn endonym(tag: &'static str) -> &'static str {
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
pub struct StartupSnapshot {
    /// Saved preference when the sidecar loaded, otherwise Auto.
    pub preference: UiLanguagePreference,
    /// Known tag resolved from the OS preferred-language list, before the saved preference.
    pub auto_resolved: &'static str,
    /// Effective tag, including unsupported tags.
    pub active_tag: &'static str,
    /// Embedded catalog used for rendering.
    pub render_tag: &'static str,
    /// Why a saved preference was not used; None when no sidecar exists or it loaded.
    pub diagnostic: Option<SidecarDiagnostic>,
}

/// Embedded catalogs and the resolved language state.
pub struct LocaleManager {
    catalogs: HashMap<&'static str, Catalog>,
    fallback: Catalog,
    snapshot: StartupSnapshot,
}

#[cfg(any(test, feature = "test-support"))]
struct FixedLocaleSource(Vec<&'static str>);

#[cfg(any(test, feature = "test-support"))]
impl os::OsLocaleSource for FixedLocaleSource {
    fn preferred_languages(&self) -> Vec<String> {
        self.0.iter().map(|item| (*item).to_owned()).collect()
    }
}

impl LocaleManager {
    /// Builds embedded catalogs; an invalid catalog falls back at runtime.
    fn build_all() -> (HashMap<&'static str, Catalog>, Catalog) {
        let mut catalogs = HashMap::new();
        for &tag in EMBEDDED_TAGS {
            if tag == FALLBACK_TAG {
                continue;
            }
            match Catalog::build(tag) {
                Ok(catalog) => {
                    catalogs.insert(tag, catalog);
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
    pub fn startup(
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
        let render_tag = render_tag_in(&catalogs, active_tag);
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
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_tests() -> Self {
        Self::startup(None, &FixedLocaleSource(Vec::new())).0
    }

    /// Manager for a fixed preferred language list without a state directory.
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_tests_in(languages: &[&'static str]) -> Self {
        Self::startup(None, &FixedLocaleSource(languages.to_vec())).0
    }

    pub fn snapshot(&self) -> &StartupSnapshot {
        &self.snapshot
    }

    /// Catalog that System would render.
    pub fn system_render_tag(&self) -> &'static str {
        self.render_tag_for(self.snapshot.auto_resolved)
    }

    /// Decimal and grouping separators of the catalog on screen; an unavailable
    /// locale renders English numbers.
    pub fn number_format(&self) -> catalog::NumberFormat {
        self.active_catalog().number_format()
    }

    pub fn window_title(&self) -> String {
        self.tr(NATIVE_TITLE_KEY)
    }

    pub fn set_preference(&mut self, preference: UiLanguagePreference) {
        let active_tag = preference.effective_tag(self.snapshot.auto_resolved);
        self.snapshot.preference = preference;
        self.snapshot.active_tag = active_tag;
        self.snapshot.render_tag = self.render_tag_for(active_tag);
    }

    /// Re-reads the OS locale and selects System.
    pub fn use_system_language(&mut self, source: &dyn os::OsLocaleSource) {
        let auto_resolved = os::resolve_with(source);
        self.snapshot.auto_resolved = auto_resolved;
        self.set_preference(UiLanguagePreference::Auto);
    }

    fn render_tag_for(&self, active_tag: &'static str) -> &'static str {
        render_tag_in(&self.catalogs, active_tag)
    }

    fn active_catalog(&self) -> &Catalog {
        self.catalogs
            .get(self.snapshot.render_tag)
            .unwrap_or(&self.fallback)
    }

    pub fn tr(&self, id: MessageId) -> String {
        self.text_with(id, None)
    }

    pub fn tr_with(&self, id: MessageId, pairs: &[(&str, &str)]) -> String {
        self.text_with(id, Some(&catalog::args(pairs)))
    }

    pub fn tr_plural(
        &self,
        id: MessageId,
        strings: &[(&str, &str)],
        numbers: &[(&str, usize)],
    ) -> String {
        self.text_with(id, Some(&catalog::plural_args(strings, numbers)))
    }

    pub fn text_with(&self, id: MessageId, args: Option<&FluentArgs<'_>>) -> String {
        let id = id.as_str();
        let protected = args.and_then(protect_shortcut_arguments);
        let format_args: Option<&FluentArgs<'_>> = match &protected {
            Some(protected) => Some(protected),
            None => args,
        };
        let rendered = self
            .active_catalog()
            .format(id, format_args)
            .or_else(|| self.fallback.format(id, format_args));
        if let Some(rendered) = rendered {
            let rendered = platform_shortcut_text(&rendered);
            return if protected.is_some() {
                restore_shortcut_words(&rendered)
            } else {
                rendered
            };
        }
        missing_marker(id)
    }
}

#[cfg(test)]
mod tests;
