/// A borrowed triangle mesh: consecutive xyz triples, u32 triangle indices and an
/// optional per-vertex exclusion mask.
///
/// `Soup` does not validate the slices. Index construction skips a triangle with an
/// unusable index or local coordinate and stops the build with a numerical stop
/// when the build transform maps a corner to a non-finite point.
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
    /// Complete xyz triples in `positions`; a trailing partial triple is ignored.
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.positions.len() / 3
    }

    /// Complete index triples in `indices`; trailing indices are ignored.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Whether the mask excludes `vertex`; a missing or short mask leaves it included.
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
        assert!(!Soup {
            positions: &positions,
            indices: &indices,
            mask: None
        }
        .is_excluded(0));
        let masked = Soup {
            positions: &positions,
            indices: &indices,
            mask: Some(&short),
        };
        assert!(masked.is_excluded(0));
        assert!(!masked.is_excluded(2));
    }
}
