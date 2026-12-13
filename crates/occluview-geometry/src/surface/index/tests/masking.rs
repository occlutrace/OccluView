use super::super::{Soup, SurfaceIndex};
use super::support::plane;
use glam::DVec3;

/// "Exclude selected parts": marked surface stays out of the index rather than
/// being filtered from query hits, so a deviation can never be measured to
/// geometry the operator excluded. A triangle with any masked corner straddles
/// the boundary, so the whole triangle goes.
#[test]
fn marked_triangles_are_left_out_of_the_index_entirely() {
    let (positions, indices) = plane(8, 1.0);
    let vertex_count = positions.len() / 3;

    let whole = SurfaceIndex::build(Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    })
    .expect("a plane is a surface");

    // Mark out everything with x below 4, which is half the sheet.
    let mut mask = vec![0; vertex_count];
    for vertex in 0..vertex_count {
        if positions[vertex * 3] < 4.0 {
            mask[vertex] = 1;
        }
    }
    let masked = SurfaceIndex::build(Soup {
        positions: &positions,
        indices: &indices,
        mask: Some(&mask),
    })
    .expect("the unmarked half is still a surface");

    // Over the marked half the whole index answers and the masked one does not.
    let over_marked = DVec3::new(1.0, 1.0, 2.0);
    assert!(
        whole.nearest(over_marked, 4.0).is_some(),
        "the unmasked index must still answer here"
    );
    assert!(
        masked.nearest(over_marked, 1.0).is_none(),
        "a query over marked surface must find nothing near it"
    );

    // Over the unmarked half both answer, and they agree.
    let over_kept = DVec3::new(6.0, 6.0, 2.0);
    let (Some(from_whole), Some(from_masked)) = (
        whole.nearest(over_kept, 4.0),
        masked.nearest(over_kept, 4.0),
    ) else {
        panic!("both indices must answer over surface neither excluded");
    };
    assert!(
        (from_whole.point - from_masked.point).length() < 1e-9,
        "masking one half must not move the other: {:?} vs {:?}",
        from_whole.point,
        from_masked.point
    );
}

/// A fully masked mesh builds no index: the build reports that there is no
/// surface rather than handing back an empty index.
#[test]
fn marking_the_whole_mesh_leaves_no_index() {
    let (positions, indices) = plane(4, 1.0);
    let mask = vec![1; positions.len() / 3];
    assert!(SurfaceIndex::build(Soup {
        positions: &positions,
        indices: &indices,
        mask: Some(&mask),
    })
    .is_none());
}
