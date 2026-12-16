//! Accessibility tests: named controls, roles, toggle and disabled states, and locale-aware names.

use std::collections::{HashMap, HashSet};

use eframe::egui;
use occluview_core::SceneMesh;

use crate::app::information_dialog::InformationDialog;
use crate::app::settings::popup::settings_popup_id;
use crate::contact::state::{ContactMode, ContactPair};
use crate::i18n::catalog::EMBEDDED_TAGS;
use crate::i18n::preference::UiLanguagePreference;
use crate::i18n::{LocaleManager, message_id};
use crate::layers_overlay;
use crate::measure::tool::MeasureMode;
use crate::mesh_editor::overlay::EditorTab;

use super::OccluViewApp;
use super::app_test_support;
use super::state_ui::{AppErrorAction, AppErrorDialog};

#[path = "accessibility/controls.rs"]
mod controls;

fn viewport() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1200.0))
}

#[derive(Debug)]
struct AccessibleControl {
    name: String,
    role: egui::accesskit::Role,
    disabled: bool,
    toggled: Option<bool>,
}

const INTERACTIVE_ROLES: &[egui::accesskit::Role] = &[
    egui::accesskit::Role::Button,
    egui::accesskit::Role::DefaultButton,
    egui::accesskit::Role::CheckBox,
    egui::accesskit::Role::RadioButton,
    egui::accesskit::Role::RadioGroup,
    egui::accesskit::Role::ComboBox,
    egui::accesskit::Role::EditableComboBox,
    egui::accesskit::Role::DisclosureTriangle,
    egui::accesskit::Role::Slider,
    egui::accesskit::Role::SpinButton,
    egui::accesskit::Role::TextInput,
    egui::accesskit::Role::MultilineTextInput,
    egui::accesskit::Role::SearchInput,
    egui::accesskit::Role::DateInput,
    egui::accesskit::Role::DateTimeInput,
    egui::accesskit::Role::WeekInput,
    egui::accesskit::Role::MonthInput,
    egui::accesskit::Role::TimeInput,
    egui::accesskit::Role::EmailInput,
    egui::accesskit::Role::NumberInput,
    egui::accesskit::Role::PasswordInput,
    egui::accesskit::Role::PhoneNumberInput,
    egui::accesskit::Role::UrlInput,
    egui::accesskit::Role::Link,
    egui::accesskit::Role::ColorWell,
    egui::accesskit::Role::Switch,
    egui::accesskit::Role::MenuItem,
    egui::accesskit::Role::MenuItemCheckBox,
    egui::accesskit::Role::MenuItemRadio,
    egui::accesskit::Role::MenuListOption,
    egui::accesskit::Role::ListBoxOption,
    egui::accesskit::Role::TreeItem,
    egui::accesskit::Role::ScrollBar,
    egui::accesskit::Role::Tab,
    egui::accesskit::Role::Splitter,
];

const INTERACTIVE_ACTIONS: &[egui::accesskit::Action] = &[
    egui::accesskit::Action::Click,
    egui::accesskit::Action::Focus,
    egui::accesskit::Action::Blur,
    egui::accesskit::Action::Collapse,
    egui::accesskit::Action::Expand,
    egui::accesskit::Action::CustomAction,
    egui::accesskit::Action::Decrement,
    egui::accesskit::Action::Increment,
    egui::accesskit::Action::ReplaceSelectedText,
    egui::accesskit::Action::SetTextSelection,
    egui::accesskit::Action::SetValue,
    egui::accesskit::Action::ShowContextMenu,
];

fn controls(output: &egui::FullOutput, surface: &str) -> Vec<AccessibleControl> {
    let update = output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap_or_else(|| panic!("{surface}: egui did not build an AccessKit tree"));
    let nodes: HashMap<_, _> = update
        .nodes
        .iter()
        .map(|(node_id, node)| (*node_id, node))
        .collect();
    let root = update
        .tree
        .as_ref()
        .unwrap_or_else(|| panic!("{surface}: the AccessKit tree has no root"))
        .root;
    let mut pending = vec![root];
    let mut visited = HashSet::new();
    let mut controls = Vec::new();
    while let Some(node_id) = pending.pop() {
        assert!(
            visited.insert(node_id),
            "{surface}: the AccessKit tree repeats node {node_id:?}"
        );
        let node = nodes
            .get(&node_id)
            .copied()
            .unwrap_or_else(|| panic!("{surface}: the AccessKit tree omits node {node_id:?}"));
        pending.extend(node.children().iter().copied());
        let role = node.role();
        if is_interactive(node, role) {
            controls.push(AccessibleControl {
                name: accessible_name(node, &nodes),
                role,
                disabled: node.is_disabled(),
                toggled: node
                    .toggled()
                    .map(|toggled| toggled == egui::accesskit::Toggled::True),
            });
        }
    }
    assert_eq!(
        visited.len(),
        nodes.len(),
        "{surface}: every node in the AccessKit update must be reachable from its root"
    );
    let unnamed: Vec<_> = controls
        .iter()
        .filter(|control| control.name.trim().is_empty())
        .collect();
    assert!(
        unnamed.is_empty(),
        "{surface}: unnamed controls: {unnamed:#?}"
    );
    assert!(
        !controls.is_empty(),
        "{surface}: no interactive controls rendered"
    );
    controls
}

fn is_interactive(node: &egui::accesskit::Node, role: egui::accesskit::Role) -> bool {
    // A fitted scroll area publishes a disabled scrollbar; it is not a control.
    let role_is_interactive = INTERACTIVE_ROLES.contains(&role)
        && !(role == egui::accesskit::Role::ScrollBar && node.is_disabled());
    let action_is_interactive = !node.is_disabled()
        && INTERACTIVE_ACTIONS
            .iter()
            .any(|action| node.supports_action(*action));
    role_is_interactive || action_is_interactive
}

fn accessible_name(
    node: &egui::accesskit::Node,
    nodes: &HashMap<egui::accesskit::NodeId, &egui::accesskit::Node>,
) -> String {
    if let Some(label) = node.label().filter(|label| !label.trim().is_empty()) {
        return label.to_owned();
    }
    if node.role() == egui::accesskit::Role::Label {
        return node
            .value()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_default()
            .to_owned();
    }

    node.labelled_by()
        .iter()
        .filter_map(|label_id| {
            nodes
                .get(label_id)
                .filter(|label_node| label_node.role() == egui::accesskit::Role::Label)
                .and_then(|label_node| label_node.value())
                .filter(|label| !label.trim().is_empty())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn a_control_value_does_not_substitute_for_its_accessible_name() {
    let mut slider = egui::accesskit::Node::new(egui::accesskit::Role::Slider);
    slider.set_value("50");

    assert!(accessible_name(&slider, &HashMap::new()).trim().is_empty());
}

fn assert_role(controls: &[AccessibleControl], name: &str, role: egui::accesskit::Role) {
    assert!(
        controls
            .iter()
            .any(|control| control.name == name && control.role == role),
        "missing {role:?} {name:?}; controls={controls:#?}"
    );
}

fn assert_toggled(controls: &[AccessibleControl], name: &str) {
    let control = controls
        .iter()
        .find(|control| control.name == name && control.toggled.is_some())
        .unwrap_or_else(|| panic!("missing toggle {name:?}; controls={controls:#?}"));
    assert_eq!(
        control.toggled,
        Some(true),
        "{name:?} must expose its active state"
    );
}

fn assert_disabled(controls: &[AccessibleControl], name: &str) {
    let control = controls
        .iter()
        .find(|control| control.name == name)
        .unwrap_or_else(|| panic!("missing disabled control {name:?}; controls={controls:#?}"));
    assert!(control.disabled, "{name:?} must be disabled");
}

fn app_with_scene(ctx: &egui::Context) -> OccluViewApp {
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    app.workspace.scenes[0].document.scene =
        Some(app_test_support::named_scene("Upper arch", 0.0).into());
    app
}

fn input() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(viewport()),
        ..Default::default()
    }
}

fn context_with_accesskit() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    ctx
}

#[test]
fn viewer_surfaces_publish_named_controls_with_roles_and_toggle_states() {
    let ctx = context_with_accesskit();
    let mut app = app_with_scene(&ctx);
    app.persistence.recent_files.push("prior-case.stl");
    app.workspace.scenes[0]
        .tools
        .measure
        .arm(MeasureMode::Ruler);
    app.workspace.scenes[0].tools.align.brush.set_armed(true);
    egui::Popup::open_id(&ctx, settings_popup_id());

    let mut output = ctx.run_ui(input(), |ui| {
        let render_ctx = ui.ctx().clone();
        app.active_context()
            .expect("live test scene")
            .show_toolbar(ui);
        app.active_context()
            .expect("live test scene")
            .show_layers_overlay(ui, viewport(), &render_ctx);
        app.active_context()
            .expect("live test scene")
            .show_align_panel(&render_ctx, viewport());
        app.active_context()
            .expect("live test scene")
            .show_ruler_options(&render_ctx, viewport());
    });
    output.textures_delta.clear();
    let controls = controls(&output, "toolbar, layers, align, ruler strip, and settings");
    let close_brush = LocaleManager::for_tests().tr(message_id!("align-brush-close"));
    assert_viewer_controls_present(&controls, close_brush.as_str());
    assert_viewer_control_roles_and_toggles(&controls);
}

fn assert_viewer_controls_present(controls: &[AccessibleControl], close_brush: &str) {
    for name in [
        "Open",
        "Recent files",
        "Add",
        "Cut View",
        "Ruler",
        "Thickness",
        "Align",
        "Edit",
        "Settings",
        "Upper arch",
        "Layers: Upper arch",
        "Hide layer: Upper arch",
        "Layer opacity: Upper arch",
        "Choose tint: Upper arch",
        "Remove layer: Upper arch",
        "Align scans",
        "Adjust pose",
        "1. Perform alignment",
        "2. Best fit matching",
        "max influence",
        close_brush,
        "brush size",
        "automatic radius",
        "Any angle",
        "90°",
        "UI scale",
        "Orbit speed",
        "Zoom speed",
        "Check now",
        "Keyboard shortcuts",
        "About OccluView",
    ] {
        assert!(
            controls.iter().any(|control| control.name == name),
            "missing accessible control {name:?}; controls={controls:#?}"
        );
    }
}

fn assert_viewer_control_roles_and_toggles(controls: &[AccessibleControl]) {
    for name in [
        "Open",
        "Recent files",
        "Add",
        "Cut View",
        "Ruler",
        "Thickness",
        "Align",
        "Edit",
        "Settings",
    ] {
        assert_role(controls, name, egui::accesskit::Role::Button);
    }
    assert_role(controls, "max influence", egui::accesskit::Role::Slider);
    assert_role(controls, "max influence", egui::accesskit::Role::SpinButton);
    assert_role(controls, "UI scale", egui::accesskit::Role::Slider);
    assert_role(controls, "Orbit speed", egui::accesskit::Role::Slider);
    assert_role(controls, "Zoom speed", egui::accesskit::Role::Slider);
    assert_role(controls, "Any angle", egui::accesskit::Role::Button);
    assert_role(controls, "90°", egui::accesskit::Role::Button);
    assert_toggled(controls, "Ruler");
    assert_toggled(controls, "Settings");
    assert_toggled(controls, "Align scans");
    assert!(
        controls.iter().any(
            |control| ["Any angle", "90°"].contains(&control.name.as_str())
                && control.toggled == Some(true)
        ),
        "the ruler strip must expose the active angle rule: {controls:#?}"
    );
}
