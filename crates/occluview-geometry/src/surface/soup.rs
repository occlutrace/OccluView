//! Borrowed, unvalidated triangle soup view with an optional nonzero-exclusion mask.
//! Partial trailing groups are ignored and missing mask entries are included.

/// A borrowed triangle mesh of xyz triples and u32 indices; not validated.
#[derive(Clone, Copy, Debug)]
pub struct Soup<'a> {
    /// Interleaved xyz coordinates, three floats per vertex.
    pub positions: &'a [f32],
    /// Triangle vertex indices, three per triangle.
    pub indices: &'a [u32],
    /// Non-zero excludes the vertex; a short mask leaves the rest included.
    pub mask: Option<&'a [u8]>,
}

impl Soup<'_> {
    /// Whole xyz triples; a trailing partial triple is ignored.
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.positions.len() / 3
    }

    /// Whole index triples; trailing indices are ignored.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Whether the mask excludes `vertex`; a missing mask or a short mask includes it.
    #[must_use]
    pub fn is_excluded(&self, vertex: usize) -> bool {
        self.mask
            .is_some_and(|mask| mask.get(vertex).copied().unwrap_or(0) != 0)
    }
}

#[cfg(test)]
mod tests;
