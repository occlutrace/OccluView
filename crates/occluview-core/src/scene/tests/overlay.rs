use std::sync::Arc;

use crate::test_support::simple_triangle_mesh;

use super::*;

#[test]
fn a_layer_carries_an_optional_deviation_overlay() {
    let entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    assert!(
        entry.overlay_colors().is_none(),
        "a plain layer has no overlay"
    );

    let colors = Arc::new(vec![[1u8, 2, 3, 255]; 3]);
    let entry = entry.with_overlay(OverlayKind::Measured, Some(colors));
    assert_eq!(entry.overlay_colors().map(|colors| colors.len()), Some(3));
    assert_eq!(entry.overlay_kind(), Some(OverlayKind::Measured));
}

#[test]
fn an_overlay_remembers_whether_it_is_a_reading_or_paint() {
    let colors = Arc::new(vec![[1u8, 2, 3, 255]; 3]);
    let painted = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_overlay(OverlayKind::Paint, Some(colors));

    assert_eq!(painted.overlay_kind(), Some(OverlayKind::Paint));
    assert_eq!(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh")).overlay_kind(),
        None,
        "a layer with no overlay has no meaning to report"
    );
}

#[test]
fn clearing_the_overlay_removes_the_colors_and_the_kind() {
    let mut entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    assert!(entry.overlay_colors().is_none());

    entry.set_overlay(OverlayKind::Paint, Some(Arc::new(vec![[1, 2, 3, 255]; 3])));
    assert_eq!(entry.overlay_kind(), Some(OverlayKind::Paint));

    entry.set_overlay(OverlayKind::Measured, None);
    assert!(entry.overlay_colors().is_none());
    assert_eq!(entry.overlay_kind(), None);

    entry.set_overlay(OverlayKind::Paint, Some(Arc::new(vec![[4, 5, 6, 255]; 3])));
    entry.clear_overlay();
    assert!(entry.overlay_colors().is_none());
    assert_eq!(entry.overlay_kind(), None);
}

#[test]
fn replacing_the_geometry_drops_a_stale_deviation_overlay() {
    let colors = Arc::new(vec![[9u8, 9, 9, 255]; 3]);
    let entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_overlay(OverlayKind::Measured, Some(colors));

    let rebuilt = entry.with_mesh(simple_triangle_mesh(None).expect("valid mesh"));
    assert_eq!(
        rebuilt.id(),
        entry.id(),
        "the replacement keeps the layer id"
    );

    assert!(
        rebuilt.overlay_colors().is_none(),
        "an overlay indexed by the old vertices must not survive new geometry"
    );
    assert_eq!(rebuilt.overlay_kind(), None);
}
