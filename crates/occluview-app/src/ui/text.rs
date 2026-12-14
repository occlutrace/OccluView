//! Text fit helpers shared by panels.

pub(crate) const NAME_BUDGET: usize = 13;

/// Cut to the budget, keeping the tail where scan names differ.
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
