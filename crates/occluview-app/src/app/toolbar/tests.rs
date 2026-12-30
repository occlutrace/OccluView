use super::*;
use crate::app::OccluViewApp;

#[test]
fn only_tool_requests_require_undo_preservation() {
    let actions = ToolbarActions::default();
    assert!(!actions.tools.requests_preserve_undo());

    let mut actions = ToolbarActions::default();
    actions.tools.measure = Some(MeasureMode::Ruler);
    assert!(actions.tools.requests_preserve_undo());

    let mut actions = ToolbarActions::default();
    actions.files.add_files = true;
    assert!(!actions.tools.requests_preserve_undo());
}

#[test]
fn toolbar_shortcuts_keep_their_required_modifiers() {
    let shortcuts = ToolbarShortcuts::new();
    assert_eq!(shortcuts.open.modifiers, egui::Modifiers::COMMAND);
    assert_eq!(shortcuts.cut.modifiers, egui::Modifiers::NONE);
    assert_eq!(shortcuts.cut.logical_key, egui::Key::C);
}

fn toolbar_open_width(app: &mut OccluViewApp, ctx: &egui::Context, width: f32) -> f64 {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 900.0),
            )),
            focused: true,
            ..Default::default()
        },
        |ui| {
            let Some(mut scene) = app.active_context() else {
                panic!("active scene missing");
            };
            scene.show_toolbar(ui);
        },
    );
    output.textures_delta.clear();
    let open = app
        .ui
        .locale
        .tr(crate::i18n::message_id!("toolbar-open-label"));
    let measured = {
        let Some(update) = output.platform_output.accesskit_update.as_ref() else {
            panic!("toolbar accessibility update missing");
        };
        update
            .nodes
            .iter()
            .find_map(|(_, node)| {
                (node.role() == egui::accesskit::Role::Button
                    && node.label() == Some(open.as_str()))
                .then(|| node.bounds())
                .flatten()
            })
            .map_or(0.0, |rect| rect.x1 - rect.x0)
    };
    output.drop_without_applying_deltas();
    measured
}

fn toolbar_button_bounds(
    output: &egui::FullOutput,
    labels: &[String],
) -> Vec<egui::accesskit::Rect> {
    let Some(update) = output.platform_output.accesskit_update.as_ref() else {
        panic!("toolbar accessibility update missing");
    };
    update
        .nodes
        .iter()
        .filter_map(|(_, node)| {
            (node.role() == egui::accesskit::Role::Button
                && node
                    .label()
                    .is_some_and(|label| labels.iter().any(|name| name.as_str() == label)))
            .then(|| node.bounds())
            .flatten()
        })
        .collect()
}

#[test]
fn open_scenes_menu_keeps_the_toolbar_on_screen() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    let mut low = 100.0_f32;
    let mut high = 2000.0_f32;
    while high - low > 0.25 {
        let mid = f32::midpoint(low, high);
        if toolbar_open_width(&mut app, &ctx, mid) <= 31.0 {
            low = mid;
        } else {
            high = mid;
        }
    }
    let width = high + 1.0;
    egui::Popup::open_id(&ctx, egui::Id::new("workspace-scenes-popup"));
    let labels = [
        crate::i18n::message_id!("toolbar-open-label"),
        crate::i18n::message_id!("toolbar-recent-hint"),
        crate::i18n::message_id!("toolbar-add-label"),
        crate::i18n::message_id!("toolbar-cut-label"),
        crate::i18n::message_id!("toolbar-ruler-label"),
        crate::i18n::message_id!("toolbar-thickness-label"),
        crate::i18n::message_id!("toolbar-align-label"),
        crate::i18n::message_id!("toolbar-edit-label"),
        crate::i18n::message_id!("toolbar-settings-label"),
        crate::i18n::message_id!("workspace-scenes"),
    ]
    .map(|id| app.ui.locale.tr(id));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 900.0),
            )),
            focused: true,
            ..Default::default()
        },
        |ui| {
            let Some(mut scene) = app.active_context() else {
                panic!("active scene missing");
            };
            scene.show_toolbar(ui);
        },
    );
    output.textures_delta.clear();
    let mut bounds = toolbar_button_bounds(&output, &labels);
    output.drop_without_applying_deltas();
    assert!(
        bounds.len() >= labels.len(),
        "every toolbar control must publish bounds; found {} of {}",
        bounds.len(),
        labels.len()
    );
    bounds.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    for rect in &bounds {
        assert!(
            rect.x0 >= 0.0 && rect.x1 <= f64::from(width),
            "toolbar control outside the {width}-point window: {rect:?}"
        );
    }
    for pair in bounds.windows(2) {
        assert!(
            pair[0].x1 <= pair[1].x0 + 0.5,
            "toolbar controls overlap at {width} points: {pair:?}"
        );
    }
}
