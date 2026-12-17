//! Font coverage checks ensuring embedded fonts cover the UI catalog's scripts and symbols.

use egui;
use epaint_default_fonts::{HACK_REGULAR, NOTO_EMOJI_REGULAR, UBUNTU_LIGHT};
use skrifa::charmap::Charmap;

fn has_glyph(font: &[u8], ch: char) -> bool {
    let Ok(face) = skrifa::FontRef::new(font) else {
        return false;
    };
    Charmap::new(&face).map(ch).is_some()
}

fn missing(font: &[u8], text: &str) -> String {
    text.chars().filter(|ch| !has_glyph(font, *ch)).collect()
}

fn chain_has_glyph(
    definitions: &egui::FontDefinitions,
    family: &egui::FontFamily,
    ch: char,
) -> bool {
    definitions.families.get(family).is_some_and(|names| {
        names.iter().any(|name| {
            definitions.font_data.get(name).is_some_and(|data| {
                skrifa::FontRef::from_index(data.font.as_ref(), data.index)
                    .ok()
                    .and_then(|face| Charmap::new(&face).map(ch))
                    .is_some()
            })
        })
    })
}

#[test]
fn default_proportional_font_covers_catalog_scripts() {
    let cyrillic: String = ('\u{410}'..='\u{44f}')
        .chain(['\u{401}', '\u{451}'])
        .collect();
    assert_eq!(missing(UBUNTU_LIGHT, &cyrillic), String::new());
    assert_eq!(
        missing(UBUNTU_LIGHT, "äöüÄÖÜßàâçéèêëîïôûùÿñæœ",),
        String::new()
    );
    assert_eq!(missing(UBUNTU_LIGHT, "—–…·«»„“"), String::new());
}

#[test]
fn monospace_font_covers_latin_and_digits() {
    assert_eq!(missing(HACK_REGULAR, "AZaz09.,:%×→—…"), String::new());
}

#[test]
fn proportional_fallback_chain_covers_catalog_symbols() {
    let mut definitions = egui::FontDefinitions::default();
    super::super::ensure_proportional_symbol_fallback(&mut definitions);
    for ch in ['→', '⟦', '⟧', '⌘'] {
        assert!(
            chain_has_glyph(&definitions, &egui::FontFamily::Proportional, ch),
            "the proportional font chain has no glyph for {ch:?}"
        );
    }
}

#[test]
fn cjk_is_missing_from_default_fonts() {
    for probe in ['\u{4e2d}', '\u{65e5}', '\u{ac00}'] {
        let sample = probe.to_string();
        assert!(
            missing(UBUNTU_LIGHT, &sample) == sample,
            "unexpected CJK coverage for {probe:?}"
        );
    }
    assert!(has_glyph(NOTO_EMOJI_REGULAR, '\u{1f600}'));
}
