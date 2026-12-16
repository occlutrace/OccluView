use eframe::egui;

use super::super::input::{SculptPointerEvent, collect_sculpt_pointer_events, modifier_flags};

#[test]
fn raw_pointer_moves_keep_modifier_changes_in_event_order() {
    let ctrl = egui::Modifiers {
        ctrl: true,
        command: false,
        ..Default::default()
    };
    let events = [
        egui::Event::PointerMoved(egui::pos2(20.0, 30.0)),
        egui::Event::ModifiersChanged(ctrl),
        egui::Event::PointerMoved(egui::pos2(40.0, 50.0)),
        egui::Event::PointerButton {
            pos: egui::pos2(40.0, 50.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: ctrl,
        },
    ];
    let captured = collect_sculpt_pointer_events(&events, egui::Modifiers::NONE, ctrl);

    assert!(matches!(
        captured.as_slice(),
        [
            SculptPointerEvent::Moved(first, first_modifiers),
            SculptPointerEvent::Moved(second, second_modifiers),
            SculptPointerEvent::PrimaryButton {
                pos: press,
                pressed: true,
                modifiers: press_modifiers,
            }
        ] if *first == egui::pos2(20.0, 30.0)
            && *first_modifiers == egui::Modifiers::NONE
            && *second == egui::pos2(40.0, 50.0)
            && *second_modifiers == ctrl
            && *press == egui::pos2(40.0, 50.0)
            && *press_modifiers == ctrl
    ));
}

#[test]
fn raw_pointer_move_without_a_modifier_event_uses_the_frame_modifiers() {
    let ctrl = egui::Modifiers {
        ctrl: true,
        command: false,
        ..Default::default()
    };
    let events = [egui::Event::PointerMoved(egui::pos2(20.0, 30.0))];
    let captured = collect_sculpt_pointer_events(&events, egui::Modifiers::NONE, ctrl);

    assert!(matches!(
        captured.as_slice(),
        [SculptPointerEvent::Moved(pos, modifiers)]
            if *pos == egui::pos2(20.0, 30.0) && *modifiers == ctrl
    ));
}

#[test]
fn non_primary_button_events_are_ignored() {
    let events = [egui::Event::PointerButton {
        pos: egui::pos2(10.0, 20.0),
        button: egui::PointerButton::Secondary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }];
    assert!(
        collect_sculpt_pointer_events(&events, egui::Modifiers::NONE, egui::Modifiers::NONE)
            .is_empty()
    );
}

#[test]
fn modifier_flags_fold_command_into_the_second_flag() {
    let shift_command = egui::Modifiers {
        shift: true,
        command: true,
        ..Default::default()
    };
    let command_only = egui::Modifiers {
        command: true,
        ..Default::default()
    };
    assert_eq!(modifier_flags(shift_command), (true, true));
    assert_eq!(modifier_flags(command_only), (false, true));
}
