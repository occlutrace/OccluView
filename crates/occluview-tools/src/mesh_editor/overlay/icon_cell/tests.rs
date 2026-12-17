use super::*;

const CELL_ICONS: [AppIcon; 16] = [
    AppIcon::Lasso,
    AppIcon::Object,
    AppIcon::SelectAll,
    AppIcon::SelectNone,
    AppIcon::SelectInvert,
    AppIcon::Delete,
    AppIcon::Keep,
    AppIcon::CloseHoles,
    AppIcon::Smooth,
    AppIcon::SculptAdd,
    AppIcon::Cut,
    AppIcon::Separate,
    AppIcon::Undo,
    AppIcon::Redo,
    AppIcon::AlignFit,
    AppIcon::AlignRefine,
];

#[test]
fn icon_button_renders_in_every_state_without_panicking() {
    egui::__run_test_ui(|ui| {
        for icon in CELL_ICONS {
            for enabled in [false, true] {
                for active in [false, true] {
                    icon_button(
                        ui,
                        Vec2::new(48.0, 50.0),
                        IconCell {
                            icon,
                            label: "Label",
                            tooltip: "tooltip",
                            enabled,
                            active,
                        },
                    );
                }
            }
        }
    });
}
