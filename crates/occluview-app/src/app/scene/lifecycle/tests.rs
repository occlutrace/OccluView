use std::sync::Arc;

use glam::Vec3;
use occluview_mesh_edit::scene::SectionPlane;

use crate::app::test_support::{named_scene, test_app};

#[test]
fn installing_a_scene_drops_the_cached_section() {
    let mut app = test_app("scene-install-section-cache");
    let old_scene = named_scene("old", 0.0);
    let plane = SectionPlane::new(Vec3::Y, 0.5).expect("unit normal");
    let mut context = app.active_context().expect("live test scene");
    let cached = context
        .render
        .section_cache
        .get_or_compute(&old_scene, plane);
    context.set_scene(named_scene("new", 0.0), true);
    let recomputed = context
        .render
        .section_cache
        .get_or_compute(&old_scene, plane);
    assert!(
        !Arc::ptr_eq(&cached, &recomputed),
        "a scene install must drop the cached section"
    );
}
