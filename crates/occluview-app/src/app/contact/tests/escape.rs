//! Contact Escape handling tests: popover order and bridge-split ownership.

use std::sync::Arc;

use eframe::egui;

use crate::app::OccluViewApp;
use crate::app::app_test_support::test_app;

use super::{open_contacts_on, three_layer_scene};

fn press_escape(app: &mut OccluViewApp) {
    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    ctx.run_ui(raw, |_ui| {
        app.active_context()
            .expect("live test scene")
            .handle_contact_escape(&ctx);
    })
    .drop_without_applying_deltas();
}

#[test]
fn escape_closes_the_details_popover_before_the_reading() {
    let mut app = test_app("contact-escape-order");
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    open_contacts_on(&mut app, first);
    app.workspace.scenes[0].tools.contacts.toggle_details();
    assert!(
        app.workspace.scenes[0].tools.contacts.details_open(),
        "fixture: the popover is open"
    );

    press_escape(&mut app);
    assert!(
        !app.workspace.scenes[0].tools.contacts.details_open(),
        "the popover goes first"
    );
    assert!(
        app.workspace.scenes[0].tools.contacts.is_open(),
        "the first Escape closes only the popover"
    );

    press_escape(&mut app);
    assert!(
        !app.workspace.scenes[0].tools.contacts.is_open(),
        "the second Escape closes the reading"
    );
}

#[test]
fn escape_leaves_the_reading_open_while_a_bridge_split_is_active() {
    let mut app = test_app("contact-escape-bridge-split");
    let (scene, first, _second, _third) = three_layer_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    assert!(open_contacts_on(&mut app, first));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    app.active_context()
        .expect("live test scene")
        .begin_bridge_split_from_layer(&scene, first);
    assert!(
        app.workspace.scenes[0].tools.bridge_split_active(),
        "fixture: the split owns the keyboard"
    );

    press_escape(&mut app);
    assert!(
        app.workspace.scenes[0].tools.contacts.is_open(),
        "a split that owns Escape must not close the reading"
    );
}
