use glam::Affine3A;
use occluview_core::SceneMeshId;

use crate::sculpt::kernel::{BrushMode, BrushRayStep};
use crate::sculpt::tool::{PendingSculptPress, SculptTip, SculptToolKind};

use super::*;

fn queued_sculpt_press(layer_id: SceneMeshId, topology_id: u64) -> PendingSculptPress {
    let step = BrushRayStep {
        origin: [0.0, 0.0, 20.0],
        direction: [0.0, 0.0, -1.0],
        near_mm: 0.0,
        far_mm: 100.0,
        clip_plane: None,
        radius_mm: 3.0,
        strength: 1.0,
        mode: BrushMode::Add,
        tip: SculptTip::Ball,
        axis: None,
        hold: false,
        preserve_skirt: false,
        at_ms: 0.0,
    };
    PendingSculptPress {
        layer_id,
        topology_id,
        world_to_local: Affine3A::IDENTITY,
        local_per_world: 1.0,
        press_pointer: [10.0, 10.0],
        latest_pointer: [10.0, 10.0],
        start_step: step.clone(),
        latest_step: step,
        moved: false,
        break_before_latest: false,
        break_after_latest: false,
        released: true,
        travel: Vec::new(),
    }
}

#[test]
fn done_waits_for_a_queued_sculpt_press() {
    let ctx = egui::Context::default();
    let (mut app, _) = scene_with_marked_faces(&ctx);
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    let press = {
        let Some(scene) = context.document.scene.as_ref() else {
            panic!("scene");
        };
        let entry = &scene.meshes()[0];
        queued_sculpt_press(entry.id(), entry.mesh.topology_id())
    };
    context.tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    assert!(context.tools.sculpt.queue_pending_press(press));

    context.finish_mesh_edit_session(&ctx);

    assert!(
        context.document.edit_mode.has_active_session(),
        "Done must wait for the queued sculpt press before closing the session"
    );
}
