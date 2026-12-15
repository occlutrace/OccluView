//! Text fit helpers shared by panels.

/// Maximum characters in a shortened scan name.
pub(crate) const NAME_BUDGET: usize = 13;

/// Trims surrounding whitespace and shortens a longer name to NAME_BUDGET characters,
/// keeping the tail behind a leading ellipsis where scan names differ. Returns the trimmed
/// name unchanged when it already fits.
pub(crate) fn shorten_tail(name: &str) -> String {
    let name = name.trim();
    let characters: Vec<char> = name.chars().collect();
    if characters.len() <= NAME_BUDGET {
        return name.to_owned();
    }
    let tail: String = characters[characters.len() - (NAME_BUDGET - 1)..]
        .iter()
        .collect();
    format!("…{tail}")
}

#[cfg(test)]
mod tests {
    use super::{shorten_tail, NAME_BUDGET};

    #[test]
    fn a_long_name_keeps_the_part_that_tells_two_scans_apart() {
        let lower = shorten_tail("patient_2026_07_29_lower.stl");
        let upper = shorten_tail("patient_2026_07_29_upper.stl");
        assert_ne!(lower, upper, "both scans printed as the same name");
        assert!(lower.ends_with("lower.stl"), "got {lower}");
        assert!(upper.ends_with("upper.stl"), "got {upper}");
    }

    #[test]
    fn every_name_fits_the_budget() {
        for name in [
            "",
            "a",
            "lower.stl",
            "exactly13char",
            "a_rather_long_scan_file_name.stl",
            "мандибула_нижняя_челюсть_скан.stl",
        ] {
            let shown = shorten_tail(name);
            assert!(
                shown.chars().count() <= NAME_BUDGET,
                "{name} came out as {shown}, {} characters",
                shown.chars().count()
            );
        }
    }

    #[test]
    fn a_short_name_is_left_alone() {
        assert_eq!(shorten_tail("upper.stl"), "upper.stl");
        assert_eq!(shorten_tail("  upper.stl  "), "upper.stl");
    }
}
