//! Shared scene input test support: frames, key and pointer helpers, and app setup.

use std::time::{Duration, Instant};

use eframe::App;

use crate::app::OccluViewApp;
use crate::app::state_render::RenderedFrame;
use crate::app::test_support::test_app;

pub(super) fn input_app(ctx: &egui::Context) -> OccluViewApp {
    let mut app = test_app("scene-input");
    app.ui.repaint_ctx = ctx.clone();
    app
}

pub(super) fn frame(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    frame_with_focus(app, ctx, events, true)
}

pub(super) fn frame_with_focus(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    focused: bool,
) -> egui::FullOutput {
    sized_frame(app, ctx, events, focused, egui::vec2(1000.0, 800.0))
}

pub(super) fn sized_frame(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    focused: bool,
    size: egui::Vec2,
) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        events,
        focused,
        ..Default::default()
    };
    let mut native_frame = eframe::Frame::_new_kittest();
    // `run_logic` reads only focus and viewport state; the ui pass below still receives
    // every event.
    drop(ctx.run_logic(&input, |ctx| app.logic(ctx, &mut native_frame)));
    // Keep the UI pass off the offscreen path and give it a cached image
    // instead of creating a GPU device.
    for scene in &mut app.workspace.scenes {
        if scene.document.scene.is_some() {
            scene.render.offscreen_retry_after = Some(Instant::now() + Duration::from_mins(10));
            if scene.render.rendered.is_none() {
                scene.render.rendered = Some(RenderedFrame {
                    texture: ctx.load_texture(
                        "input-test-viewport",
                        egui::ColorImage::filled([1, 1], egui::Color32::GRAY),
                        egui::TextureOptions::LINEAR,
                    ),
                    pixels: vec![128, 128, 128, 255],
                    size_px: [1, 1],
                });
            }
        }
    }
    let mut output = ctx.run_ui(input, |ui| app.ui(ui, &mut native_frame));
    output.textures_delta.clear();
    output
}

pub(super) fn secondary_button(point: egui::Pos2, pressed: bool) -> egui::Event {
    pointer_button(point, egui::PointerButton::Secondary, pressed)
}

pub(super) fn secondary_menu(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    point: egui::Pos2,
) -> egui::FullOutput {
    frame(app, ctx, vec![egui::Event::PointerMoved(point)]);
    for pressed in [true, false] {
        frame(app, ctx, vec![secondary_button(point, pressed)]);
    }
    assert!(
        egui::Popup::is_any_open(ctx),
        "secondary click opens its menu"
    );
    frame(app, ctx, vec![])
}

pub(super) fn pointer_button(
    point: egui::Pos2,
    button: egui::PointerButton,
    pressed: bool,
) -> egui::Event {
    egui::Event::PointerButton {
        pos: point,
        button,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

pub(super) fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn is_accesskit_button(node: &egui::accesskit::Node, label: &str) -> bool {
    node.role() == egui::accesskit::Role::Button && node.label() == Some(label)
}

pub(super) fn has_control(output: &egui::FullOutput, label: &str) -> bool {
    output
        .platform_output
        .accesskit_update
        .as_ref()
        .is_some_and(|update| {
            update
                .nodes
                .iter()
                .any(|(_, node)| is_accesskit_button(node, label))
        })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "AccessKit exposes f64 bounds for the bounded f32 test viewport."
)]
pub(super) fn control_point(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    label: &str,
) -> anyhow::Result<egui::Pos2> {
    let output = frame(app, ctx, vec![]);
    let bounds = output
        .platform_output
        .accesskit_update
        .and_then(|update| {
            update.nodes.into_iter().find_map(|(_, node)| {
                is_accesskit_button(&node, label)
                    .then(|| node.bounds())
                    .flatten()
            })
        })
        .ok_or_else(|| anyhow::anyhow!("missing control {label}"))?;
    Ok(egui::pos2(
        bounds.x0.midpoint(bounds.x1) as f32,
        bounds.y0.midpoint(bounds.y1) as f32,
    ))
}

pub(super) fn click_control(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    label: &str,
) -> anyhow::Result<()> {
    let point = control_point(app, ctx, label)?;
    frame(app, ctx, vec![egui::Event::PointerMoved(point)]);
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![pointer_button(point, egui::PointerButton::Primary, pressed)],
        );
    }
    Ok(())
}

/// Pump frames until the `label` button stops moving and the first scene's
/// sculpt worker is idle.
pub(super) fn rest_editor_control(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    label: &str,
) -> anyhow::Result<()> {
    let waiting = Instant::now();
    let mut at = control_point(app, ctx, label)?;
    loop {
        let pending = app.workspace.scenes[0].tools.sculpt.is_busy();
        let next = control_point(app, ctx, label)?;
        if !pending && next == at {
            return Ok(());
        }
        at = next;
        let remaining = Duration::from_secs(10).saturating_sub(waiting.elapsed());
        anyhow::ensure!(
            remaining > Duration::ZERO,
            "the editor never came to rest for {label}"
        );
        if pending && let Some(worker) = app.workspace.scenes[0].tools.sculpt.worker.as_ref() {
            anyhow::ensure!(
                worker.wait_until_idle(remaining),
                "the editor never came to rest for {label}"
            );
        }
    }
}
