//! Fixtures and topology checks shared by the crate's test modules.

use std::collections::HashSet;

pub(crate) fn open_edge_count(indices: &[u32]) -> usize {
    let mut directed = HashSet::with_capacity(indices.len());
    for triangle in indices.as_chunks::<3>().0 {
        for edge in [
            (triangle[0], triangle[1]),
            (triangle[1], triangle[2]),
            (triangle[2], triangle[0]),
        ] {
            directed.insert(edge);
        }
    }
    directed
        .iter()
        .filter(|(a, b)| !directed.contains(&(*b, *a)))
        .count()
}
