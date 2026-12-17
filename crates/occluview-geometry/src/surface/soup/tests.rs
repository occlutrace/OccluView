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
