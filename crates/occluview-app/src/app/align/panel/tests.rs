//! Align panel tests: tab actions, heatmap authorization, and worker polling rules.

use std::sync::mpsc;
use std::time::Duration;

use eframe::egui;
use glam::{Affine3A, DQuat, DVec3, Vec3};

use occluview_align::Rigid;

use crate::align::panel::{AlignPanelAction, AlignTab};
use crate::align::tool::AlignPoint;
use crate::align::worker::{AlignFailure, AlignOutcome, AlignWorker};
use crate::app::app_test_support::{named_scene, push_named_layer, test_app};

use super::{action_for_tab, heatmap_is_authorized, worker_needs_poll};

#[test]
fn manual_tab_never_authorizes_a_heatmap_from_stale_readiness() {
    assert!(!heatmap_is_authorized(AlignTab::Manually, true));
    assert!(heatmap_is_authorized(AlignTab::Automatically, true));
    assert!(!heatmap_is_authorized(AlignTab::Automatically, false));
}

#[test]
fn a_tab_switch_discards_the_action_collected_for_the_previous_tab() {
    assert_eq!(action_for_tab(Some(AlignPanelAction::Refine), true), None);
    assert_eq!(action_for_tab(Some(AlignPanelAction::Measure), true), None);
    assert_eq!(
        action_for_tab(Some(AlignPanelAction::Refine), false),
        Some(AlignPanelAction::Refine)
    );
}

#[test]
fn removing_an_arrow_discards_the_fit_that_used_it() -> anyhow::Result<()> {
    let mut app = test_app("align-back-obsolete-fit");
    let mut scene = named_scene("moving", 0.0);
    let moving = scene.meshes()[0].id();
    let fixed = push_named_layer(&mut scene, "fixed", 5.0);
    app.workspace.scenes[0].document.scene = Some(scene.into());
    let ctx = app.ui.repaint_ctx.clone();
    let mut scene = app
        .active_context()
        .ok_or_else(|| anyhow::anyhow!("live scene"))?;
    scene.tools.align.tool.arm();
    for local in [Vec3::ZERO, Vec3::Y] {
        for layer in [moving, fixed] {
            scene.tools.align.tool.click(AlignPoint {
                layer,
                local,
                normal: Vec3::Z,
            });
        }
    }
    assert!(scene.tools.align.tool.can_align());
    let generation = scene.align_worker_mut().generation();
    scene.tools.align.pending_fit = scene.current_fit_key();
    assert!(scene.undo_align_arrow());
    assert_eq!(scene.tools.align.tool.pairs().len(), 1);
    scene.align_worker_mut().publish_for_tests(
        generation,
        AlignOutcome::Aligned {
            correction: Rigid::new(DQuat::IDENTITY, DVec3::X),
            rejected: Vec::new(),
        },
    );
    scene.drain_align_worker(&ctx);

    assert_eq!(
        scene
            .document
            .scene
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("scene"))?
            .meshes()[0]
            .transform,
        Affine3A::IDENTITY,
        "a result based on the removed arrow cannot move the scan"
    );
    assert_eq!(scene.document.edit_mode.undo_len(), 0);
    Ok(())
}

#[test]
fn a_pending_completion_requests_the_idle_ui_poll() {
    let worker = AlignWorker::spawn();
    assert!(!worker_needs_poll(Some(&worker)));
    let generation = worker.generation();
    worker.publish_for_tests(
        generation,
        AlignOutcome::Failed {
            rejection: AlignFailure::FixedSurfaceMissing,
        },
    );
    assert!(!worker.is_busy(), "the computation itself has completed");

    let ctx = egui::Context::default();
    let (sender, receiver) = mpsc::channel();
    ctx.set_request_repaint_callback(move |_| {
        let _ignored = sender.send(());
    });
    if worker_needs_poll(Some(&worker)) {
        ctx.request_repaint();
    }
    assert!(
        receiver.recv_timeout(Duration::from_secs(1)).is_ok(),
        "an undrained result must keep the idle egui loop alive once"
    );
}
