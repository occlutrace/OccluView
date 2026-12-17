//! Text fit helpers shared by panels.

/// Maximum characters in a shortened scan name.
const NAME_BUDGET: usize = 13;

/// Trims whitespace; names over `NAME_BUDGET` characters become an ellipsis plus the tail.
pub fn shorten_tail(name: &str) -> String {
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
mod tests;
