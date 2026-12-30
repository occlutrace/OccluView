//! Align panel tests: tab actions, heatmap authorization, and worker polling rules.

use std::sync::mpsc;
use std::time::Duration;

use eframe::egui;
use glam::{Affine3A, DQuat, DVec3, Vec3};

use occluview_align::Rigid;

use crate::align::panel::{AlignPanelAction, AlignTab};
use crate::align::tool::AlignPoint;
use crate::align::worker::{AlignFailure, AlignOutcome, AlignWorker};
use crate::app::OccluViewApp;
use crate::app::test_support::{named_scene, push_named_layer, test_app};
use crate::i18n::message_id;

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

fn align_panel_frame(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    screen: egui::Rect,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events,
            focused: true,
            ..Default::default()
        },
        |ui| {
            let render_ctx = ui.ctx().clone();
            let mut scene = app.active_context().expect("live test scene");
            scene.show_align_panel(&render_ctx, screen);
        },
    );
    output.textures_delta.clear();
    output
}

fn shape_text_center(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
    match shape {
        egui::Shape::Text(text) if text.galley.text() == label => {
            Some(text.pos + text.galley.rect.center().to_vec2())
        }
        egui::Shape::Vec(shapes) => shapes
            .iter()
            .find_map(|shape| shape_text_center(shape, label)),
        _ => None,
    }
}

fn text_center_in(output: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
    output
        .shapes
        .iter()
        .find_map(|clipped| shape_text_center(&clipped.shape, label))
}

fn armed_fit_with_pending_point(name: &str) -> (OccluViewApp, egui::Context) {
    let mut app = test_app(name);
    let mut scene = named_scene("fixed", 0.0);
    let fixed = scene.meshes()[0].id();
    let moving = push_named_layer(&mut scene, "moving", 5.0);
    app.workspace.scenes[0].document.scene = Some(scene.into());
    let ctx = app.ui.repaint_ctx.clone();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    {
        let mut context = app.active_context().expect("live test scene");
        context.tools.align.tool.arm();
        context.tools.align.tool.imply_pair(&[moving, fixed]);
        let _ = context.tools.align.tool.click(AlignPoint {
            layer: moving,
            local: Vec3::ZERO,
            normal: Vec3::Z,
        });
        assert!(
            context.tools.align.tool.pending().is_some(),
            "fixture: one half-placed point"
        );
        context.mark_fitted_for_tests();
        context.tools.align.settings.show_deviation = true;
        context.tools.align.brush.set_armed(true);
        assert!(
            context.alignment_measurement_ready(),
            "fixture: a landed fit authorizes measurement"
        );
        assert!(
            context.tools.align.worker.is_none(),
            "fixture: no measurement has started yet"
        );
    }
    (app, ctx)
}

/// Switching to the Manual tab while the exclusion brush is armed and a fit has landed
/// drops the fit and the pending point; it must not submit a measurement or leave the
/// "Measuring…" status on the Manual tab.
#[test]
fn manual_tab_with_the_brush_armed_does_not_measure() {
    let (mut app, ctx) = armed_fit_with_pending_point("align-panel-tab-armed-brush");

    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let _first = align_panel_frame(&mut app, &ctx, screen, Vec::new());
    let output = align_panel_frame(&mut app, &ctx, screen, Vec::new());
    let label = app.ui.locale.tr(message_id!("align-tab-manual"));
    let pos = text_center_in(&output, &label).expect("the Adjust pose tab must be drawn");
    let primary = |pressed| {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    };
    let _pressed = align_panel_frame(&mut app, &ctx, screen, primary(true));
    let _released = align_panel_frame(&mut app, &ctx, screen, primary(false));
    let _settled = align_panel_frame(&mut app, &ctx, screen, Vec::new());

    let half_dropped = app.ui.locale.tr(message_id!("align-status-half-dropped"));
    let state = &app.workspace.scenes[0];
    assert_eq!(
        state.tools.align.tab,
        AlignTab::Manually,
        "fixture: the tab click must switch tabs"
    );
    assert!(
        state.tools.align.tool.pending().is_none(),
        "the tab switch drops the pending point"
    );
    assert!(
        state.tools.align.fitted.is_none(),
        "a tab switch drops the landed fit"
    );
    assert!(
        !state.tools.align.settings.show_deviation,
        "a tab switch drops the heatmap"
    );
    assert!(
        state.tools.align.worker.is_none(),
        "a tab switch must not submit a measurement: a worker here would mean one was submitted"
    );
    assert_eq!(
        state.tools.align.status.as_deref(),
        Some(half_dropped.as_str()),
        "the dropped pending point must keep its half-dropped status"
    );
}
