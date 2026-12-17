// The tests use a fake monospace measure (chars × px) and compare extensions.
#![allow(
    clippy::cast_precision_loss,
    clippy::case_sensitive_file_extension_comparisons,
    reason = "test lengths are small and extensions are intentionally compared as text"
)]

use super::{elide_middle, menu_title_name};

#[test]
fn menu_title_name_strips_a_path_to_its_file_name() {
    assert_eq!(
        menu_title_name(r"C:\cases\lower_scan.stl"),
        "lower_scan.stl"
    );
    assert_eq!(menu_title_name("/home/clinic/upper.ply"), "upper.ply");
    assert_eq!(menu_title_name("Upper arch"), "Upper arch");
    assert_eq!(menu_title_name("weird/"), "weird/");
}

#[test]
fn elide_middle_leaves_a_short_name_untouched() {
    let measure = |s: &str| s.chars().count() as f32 * 7.0;
    assert_eq!(elide_middle("lower.stl", 400.0, measure), "lower.stl");
}

#[test]
fn elide_middle_returns_a_two_character_name_unchanged_when_it_overflows() {
    let measure = |s: &str| s.chars().count() as f32 * 7.0;
    assert_eq!(elide_middle("ab", 3.0, measure), "ab");
}

#[test]
fn elide_middle_keeps_prefix_and_extension_for_a_long_name() {
    let name = "synthetic-arch-2026-06-30-final-waxupmodel.stl";
    let measure = |s: &str| s.chars().count() as f32 * 7.0;
    let max = 22.0 * 7.0;

    let out = elide_middle(name, max, measure);

    assert!(
        out.contains('…'),
        "a long name should be middle-elided: {out}"
    );
    assert!(
        out.ends_with(".stl"),
        "the file extension must stay visible: {out}"
    );
    let head: String = out.chars().take_while(|&c| c != '…').collect();
    assert!(
        name.starts_with(&head),
        "the elided head must be a real prefix of the name: {out}"
    );
    assert!(
        measure(&out) <= max,
        "the elided title must fit the width budget: {out}"
    );
    assert!(
        out.chars().count() < name.chars().count(),
        "the elided title must be shorter than the original: {out}"
    );
}

#[test]
fn elide_middle_falls_back_to_the_ellipsis_when_nothing_fits() {
    let measure = |s: &str| s.chars().count() as f32 * 7.0;
    assert_eq!(elide_middle("anything.stl", 3.0, measure), "…");
}
