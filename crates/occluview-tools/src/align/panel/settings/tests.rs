use eframe::egui;
use occluview_align::Orientation;

use super::orientation_controls;

#[test]
fn the_orientation_rule_is_disabled_while_a_fit_runs() {
    let locale = crate::i18n::LocaleManager::for_tests();
    let target = locale.tr(crate::i18n::message_id!("align-orient-same"));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();

    let disabled_for = |enabled: bool| -> bool {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 400.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            let mut orientation = Orientation::Match;
            orientation_controls(ui, &mut orientation, enabled, &locale);
        });
        out.textures_delta.clear();
        out.platform_output
            .accesskit_update
            .and_then(|update| {
                update.nodes.iter().find_map(|(_, node)| {
                    (node.label() == Some(target.as_str())).then(|| node.is_disabled())
                })
            })
            .unwrap_or_else(|| panic!("the orientation radio {target:?} must be rendered"))
    };

    assert!(
        !disabled_for(true),
        "with no fit running the orientation rule is editable"
    );
    assert!(
        disabled_for(false),
        "a running fit must disable the orientation rule"
    );
}

#[test]
fn an_opened_influence_header_shows_its_slider_and_field() {
    let locale = crate::i18n::LocaleManager::for_tests();
    let label = locale.tr(crate::i18n::message_id!("align-max-influence"));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut settings = crate::align::settings::AlignSettings::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let open_id = ui.id().with("align-influence-open");
        ui.data_mut(|data| data.insert_temp(open_id, true));
        super::influence(ui, &mut settings, true, &locale);
    });
    out.textures_delta.clear();
    let update = out
        .platform_output
        .accesskit_update
        .unwrap_or_else(|| panic!("accessibility is on"));
    for role in [
        egui::accesskit::Role::Slider,
        egui::accesskit::Role::SpinButton,
    ] {
        assert!(
            update
                .nodes
                .iter()
                .any(|(_, node)| node.role() == role && node.label() == Some(label.as_str())),
            "the opened header must offer a {role:?} named {label:?}"
        );
    }
}
