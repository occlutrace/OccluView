//! Transfer and the align tool's paint: no mark stays on a scan whose partner left.

use eframe::egui;
use glam::Vec3;

use crate::align::state::AlignOverlay;
use crate::align::tool::AlignPoint;
use crate::app::OccluViewApp;
use crate::app::test_support::{named_scene, push_named_layer};

use super::move_to_new_scene;

#[test]
fn moving_an_align_scan_drops_the_mark_paint_left_on_its_partner() {
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let source = app.workspace.scenes[0].key;
    let mut scene = named_scene("lower", 0.0);
    let fixed = scene.meshes()[0].id();
    let moving = push_named_layer(&mut scene, "upper", 5.0);
    app.workspace.scenes[0].document.scene = Some(scene.into());

    let tool = &mut app.workspace.scenes[0].tools.align.tool;
    tool.arm();
    for layer in [moving, fixed] {
        tool.click(AlignPoint {
            layer,
            local: Vec3::ZERO,
            normal: Vec3::Z,
        });
    }
    assert_eq!(tool.moving_layer(), Some(moving));
    assert_eq!(tool.fixed_layer(), Some(fixed));
    for layer in [moving, fixed] {
        assert!(
            app.active_context()
                .expect("live test scene")
                .attach_overlay_colors(layer, vec![[200, 40, 40, 255]; 3], AlignOverlay::Marks)
        );
    }

    let _destination = move_to_new_scene(&mut app, source, moving);

    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing
    );
    assert!(
        app.workspace.scenes[0]
            .tools
            .align
            .overlay_colors
            .is_empty()
    );
    let left = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("source scene");
    assert!(
        left.meshes()
            .iter()
            .all(|entry| entry.overlay_kind().is_none())
    );
}
