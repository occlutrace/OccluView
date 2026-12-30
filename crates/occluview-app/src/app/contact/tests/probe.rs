//! Keyboard contact-probe tests: arrows, pointer handover, P and the readout.

use eframe::egui;
use glam::Vec3;

use crate::app::OccluViewApp;
use crate::app::test_support::key_event;
use crate::i18n::message_id;
use crate::ui::theme::metrics;
use crate::viewer::pick_scene_hit;

use super::hover::keyboard_probe_app;

fn viewport() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 800.0))
}

fn run_frame(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    viewport: egui::Rect,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            focused: true,
            events,
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_response(ui.available_size(), egui::Sense::hover());
            let mut scene = app.active_context().expect("live test scene");
            scene.show_contact_hover(ui, &response, ctx);
            scene.show_contact_probe(ui, response.rect);
            scene.handle_contact_probe_key(ctx, response.rect);
        },
    )
}

fn cursor(app: &OccluViewApp) -> Option<egui::Pos2> {
    app.workspace.scenes[0].tools.contact_probe_cursor
}

fn hit_point(app: &OccluViewApp, viewport: egui::Rect, pos: egui::Pos2) -> Vec3 {
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_deref()
        .expect("scene");
    let camera = app.workspace.scenes[0]
        .render
        .camera
        .as_ref()
        .expect("camera");
    pick_scene_hit(camera, viewport, pos, scene)
        .expect("a surface under the point")
        .point
}

fn readout_position(output: &egui::FullOutput, needle: &str) -> Option<egui::Pos2> {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text().contains(needle) => Some(text.pos),
            _ => None,
        })
}

#[test]
fn the_first_arrow_starts_from_a_pointer_resting_inside_the_viewport() {
    let mut app = keyboard_probe_app();
    let viewport = viewport();
    let ctx = egui::Context::default();
    let rest = viewport.center();
    run_frame(
        &mut app,
        &ctx,
        viewport,
        vec![egui::Event::PointerMoved(rest)],
    )
    .drop_without_applying_deltas();
    assert_eq!(cursor(&app), None, "fixture: the pointer drives the probe");

    run_frame(
        &mut app,
        &ctx,
        viewport,
        vec![key_event(egui::Key::ArrowRight)],
    )
    .drop_without_applying_deltas();
    let expected = rest + egui::vec2(metrics::SPACE_L, 0.0);
    assert_eq!(
        cursor(&app),
        Some(expected),
        "the first arrow starts from the resting pointer, not the viewport centre"
    );
}

#[test]
fn the_first_arrow_starts_from_the_centre_when_the_pointer_is_outside() {
    let mut app = keyboard_probe_app();
    let viewport = viewport();
    let ctx = egui::Context::default();
    let outside = egui::pos2(viewport.right() + 50.0, viewport.center().y);
    run_frame(
        &mut app,
        &ctx,
        viewport,
        vec![egui::Event::PointerMoved(outside)],
    )
    .drop_without_applying_deltas();

    run_frame(
        &mut app,
        &ctx,
        viewport,
        vec![key_event(egui::Key::ArrowDown)],
    )
    .drop_without_applying_deltas();
    let expected = viewport.center() + egui::vec2(0.0, metrics::SPACE_L);
    assert_eq!(
        cursor(&app),
        Some(expected),
        "with no pointer in the viewport the keyboard point starts at the centre"
    );
}

#[test]
fn p_pins_the_keyboard_point_while_the_keyboard_point_is_in_use() {
    let mut app = keyboard_probe_app();
    let viewport = viewport();
    let ctx = egui::Context::default();
    let rest = viewport.center();
    run_frame(
        &mut app,
        &ctx,
        viewport,
        vec![egui::Event::PointerMoved(rest)],
    )
    .drop_without_applying_deltas();
    run_frame(
        &mut app,
        &ctx,
        viewport,
        vec![key_event(egui::Key::ArrowRight)],
    )
    .drop_without_applying_deltas();
    let keyboard_point = cursor(&app).expect("the arrow key places the keyboard point");

    run_frame(&mut app, &ctx, viewport, vec![key_event(egui::Key::P)])
        .drop_without_applying_deltas();
    let probe = app.workspace.scenes[0]
        .tools
        .contact_probe
        .expect("P pins the keyboard point");
    let expected = hit_point(&app, viewport, keyboard_point);
    assert!(
        probe.point.distance(expected) <= f32::EPSILON,
        "P pins the surface under the keyboard point, not under the resting pointer: {:?} vs {:?}",
        probe.point,
        expected
    );
}

#[test]
fn a_pointer_move_takes_control_and_p_pins_under_the_pointer() {
    let mut app = keyboard_probe_app();
    let viewport = viewport();
    let ctx = egui::Context::default();
    run_frame(
        &mut app,
        &ctx,
        viewport,
        vec![egui::Event::PointerMoved(viewport.center())],
    )
    .drop_without_applying_deltas();
    run_frame(
        &mut app,
        &ctx,
        viewport,
        vec![key_event(egui::Key::ArrowRight)],
    )
    .drop_without_applying_deltas();
    assert!(
        cursor(&app).is_some(),
        "fixture: the keyboard point is in use"
    );

    let moved = viewport.center() + egui::vec2(40.0, 30.0);
    run_frame(
        &mut app,
        &ctx,
        viewport,
        vec![egui::Event::PointerMoved(moved), key_event(egui::Key::P)],
    )
    .drop_without_applying_deltas();
    assert_eq!(
        cursor(&app),
        None,
        "moving the pointer hands the probe back to it"
    );
    let probe = app.workspace.scenes[0]
        .tools
        .contact_probe
        .expect("P pins under the moved pointer");
    let expected = hit_point(&app, viewport, moved);
    assert!(
        probe.point.distance(expected) <= f32::EPSILON,
        "P after the move pins the surface under the pointer: {:?} vs {:?}",
        probe.point,
        expected
    );
}

#[test]
fn the_readout_follows_the_keyboard_point_while_the_pointer_rests() {
    let mut app = keyboard_probe_app();
    let viewport = viewport();
    let ctx = egui::Context::default();
    let rest = viewport.center();
    let label = app.ui.locale.tr(message_id!("contact-readout-load"));

    let resting = run_frame(
        &mut app,
        &ctx,
        viewport,
        vec![egui::Event::PointerMoved(rest)],
    );
    let before = readout_position(&resting, &label).expect("the resting pointer shows its readout");
    resting.drop_without_applying_deltas();

    run_frame(
        &mut app,
        &ctx,
        viewport,
        vec![key_event(egui::Key::ArrowLeft)],
    )
    .drop_without_applying_deltas();
    let after_frame = run_frame(&mut app, &ctx, viewport, Vec::new());
    let after =
        readout_position(&after_frame, &label).expect("the keyboard point shows the readout");
    after_frame.drop_without_applying_deltas();

    assert_eq!(
        ctx.input(|input| input.pointer.latest_pos()),
        Some(rest),
        "fixture: the pointer did not move away from its resting place"
    );
    assert!(
        (after.x - before.x + metrics::SPACE_L).abs() <= 0.01 && (after.y - before.y).abs() <= 0.01,
        "the readout paints at the keyboard point, one step left of the resting pointer: {before:?} -> {after:?}",
    );
}

#[test]
fn probe_key_is_ignored_while_a_text_field_has_focus() {
    let mut app = keyboard_probe_app();
    let viewport = viewport();
    let ctx = egui::Context::default();
    let mut text = String::from("scan");

    // Two frames let the text field keep keyboard focus before P is delivered.
    for _ in 0..2 {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                focused: true,
                ..Default::default()
            },
            |ui| {
                let area_ctx = ui.ctx().clone();
                egui::Area::new(egui::Id::new("contact-probe-text")).show(&area_ctx, |ui| {
                    let response = ui.add(egui::TextEdit::singleline(&mut text));
                    response.request_focus();
                });
            },
        )
        .drop_without_applying_deltas();
    }
    assert!(
        ctx.egui_wants_keyboard_input(),
        "fixture: the text field owns keyboard input"
    );

    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            focused: true,
            events: vec![
                egui::Event::PointerMoved(viewport.center()),
                key_event(egui::Key::P),
            ],
            ..Default::default()
        },
        |ui| {
            let area_ctx = ui.ctx().clone();
            egui::Area::new(egui::Id::new("contact-probe-text")).show(&area_ctx, |ui| {
                let _text_edit = ui.add(egui::TextEdit::singleline(&mut text));
            });
            let response = ui.allocate_response(ui.available_size(), egui::Sense::hover());
            let mut scene = app.active_context().expect("live test scene");
            scene.handle_contact_probe_key(&ctx, response.rect);
        },
    )
    .drop_without_applying_deltas();

    assert!(
        app.workspace.scenes[0].tools.contact_probe.is_none(),
        "P typed into a focused text field must not pin a contact probe"
    );
}
