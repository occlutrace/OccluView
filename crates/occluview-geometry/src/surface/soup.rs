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
mod tests {
    use super::Soup;

    #[test]
    fn counts_complete_position_and_index_groups() {
        let positions = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 9.0];
        let indices = [0, 1, 2, 0, 1];
        let soup = Soup {
            positions: &positions,
            indices: &indices,
            mask: None,
        };
        assert_eq!(soup.vertex_count(), 3);
        assert_eq!(soup.triangle_count(), 1);
    }

    #[test]
    fn missing_and_short_masks_exclude_no_unmarked_vertices() {
        let positions = [0.0; 9];
        let indices = [0, 1, 2];
        let short = [1u8];
        assert!(
            !Soup {
                positions: &positions,
                indices: &indices,
                mask: None
            }
            .is_excluded(0)
        );
        let masked = Soup {
            positions: &positions,
            indices: &indices,
            mask: Some(&short),
        };
        assert!(masked.is_excluded(0));
        assert!(!masked.is_excluded(2));
    }

    #[test]
    fn any_nonzero_mask_value_excludes_the_vertex() {
        let positions = [0.0; 9];
        let indices = [0, 1, 2];
        let nonzero = [2u8, 0];
        let soup = Soup {
            positions: &positions,
            indices: &indices,
            mask: Some(&nonzero),
        };
        assert!(soup.is_excluded(0));
        assert!(!soup.is_excluded(1));
        assert!(!soup.is_excluded(2));
    }
}
