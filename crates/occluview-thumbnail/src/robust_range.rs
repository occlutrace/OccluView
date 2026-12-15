//! Trimmed endpoint helper shared by thumbnail bounds and framing.

/// Sorted-slice endpoints after trimming `len / 100` per end at 128+ samples.
pub(crate) fn trimmed_range(sorted: &[f32]) -> Option<(f32, f32)> {
    let first = *sorted.first()?;
    let last = *sorted.last()?;
    if sorted.len() < 128 {
        return Some((first, last));
    }
    let trim = (sorted.len() / 100).clamp(1, sorted.len() / 10);
    Some((sorted[trim], sorted[sorted.len() - 1 - trim]))
}
