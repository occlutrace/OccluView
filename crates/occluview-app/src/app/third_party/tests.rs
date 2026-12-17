use super::*;

#[test]
fn the_shipped_notices_are_embedded_and_carry_the_font_licenses() {
    assert!(
        THIRD_PARTY_NOTICES.len() > 10_000,
        "the embedded notices are implausibly small"
    );
    assert!(THIRD_PARTY_NOTICES.contains("SIL OPEN FONT LICENSE"));
    assert!(THIRD_PARTY_NOTICES.contains("UBUNTU FONT LICENCE"));
}

#[test]
fn no_first_party_crate_attributes_itself() {
    assert!(
        !notice_lines()
            .iter()
            .any(|line| line.starts_with("- occluview")),
        "a first-party crate leaked into the third-party notices"
    );
}

#[test]
fn license_view_includes_vendored_icon_attribution() {
    let visible_text = notice_lines().join("\n");
    assert!(visible_text.contains("Lucide Contributors 2025"));
    assert!(visible_text.contains("Copyright (c) 2013-2023 Cole Bemis"));
    assert!(visible_text.contains("ISC License"));
    assert!(visible_text.contains("The MIT License (MIT) (for portions derived from Feather)"));
}
