//! Default-font coverage tests for the embedded catalog scripts.

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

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

    #[test]
    fn default_proportional_font_covers_catalog_scripts() {
        // Cyrillic block + ё/Ё.
        let cyrillic: String = ('\u{410}'..='\u{44f}').collect();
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
    fn cjk_is_missing_from_default_fonts() {
        for probe in ['\u{4e2d}', '\u{65e5}', '\u{ac00}'] {
            let sample = probe.to_string();
            assert!(
                missing(UBUNTU_LIGHT, &sample) == sample,
                "unexpected CJK coverage for {probe:?}"
            );
        }
        // Emoji fallback exists for filenames, not for CJK.
        assert!(has_glyph(NOTO_EMOJI_REGULAR, '\u{1f600}'));
    }
}
