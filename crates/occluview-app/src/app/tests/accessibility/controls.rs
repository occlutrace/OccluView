use super::*;

#[test]
fn localized_toolbar_controls_fit_narrow_windows_without_overlapping() {
    for &tag in EMBEDDED_TAGS {
        for width in [400.0, 600.0, 900.0, 1600.0] {
            let ctx = context_with_accesskit();
            let mut app = app_with_scene(&ctx);
            app.ui
                .locale
                .set_preference(UiLanguagePreference::Explicit(tag));
            app.workspace.scenes[0]
                .tools
                .measure
                .arm(MeasureMode::Ruler);
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 900.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    app.active_context().expect("active scene").show_toolbar(ui);
                },
            );
            output.textures_delta.clear();
            let named = controls(&output, "responsive toolbar");
            for key in [
                message_id!("toolbar-open-label"),
                message_id!("toolbar-add-label"),
                message_id!("toolbar-cut-label"),
                message_id!("toolbar-ruler-label"),
                message_id!("toolbar-thickness-label"),
                message_id!("toolbar-align-label"),
                message_id!("toolbar-edit-label"),
                message_id!("toolbar-settings-label"),
            ] {
                assert_role(
                    &named,
                    &app.ui.locale.tr(key),
                    egui::accesskit::Role::Button,
                );
            }
            let update = output
                .platform_output
                .accesskit_update
                .as_ref()
                .expect("accessibility");
            let mut bounds: Vec<_> = update
                .nodes
                .iter()
                .filter_map(|(_, node)| {
                    matches!(
                        node.role(),
                        egui::accesskit::Role::Button | egui::accesskit::Role::MenuItem
                    )
                    .then(|| node.bounds())
                    .flatten()
                })
                .collect();
            assert!(!bounds.is_empty());
            bounds.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            for rect in &bounds {
                assert!(
                    rect.x0 >= 0.0 && rect.x1 <= f64::from(width),
                    "{tag}, {width}: outside viewport: {rect:?}"
                );
            }
            for pair in bounds.windows(2) {
                assert!(
                    pair[0].x1 <= pair[1].x0 + 0.5,
                    "{tag}, {width}: toolbar overlap: {pair:?}"
                );
            }
        }
    }
}

#[test]
fn unavailable_toolbar_commands_expose_disabled_state() {
    let ctx = context_with_accesskit();
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    let mut output = ctx.run_ui(input(), |ui| {
        app.active_context()
            .expect("live test scene")
            .show_toolbar(ui);
    });
    output.textures_delta.clear();
    let controls = controls(&output, "empty-scene toolbar");

    for name in [
        "Recent files",
        "Cut View",
        "Ruler",
        "Thickness",
        "Align",
        "Edit",
    ] {
        assert_disabled(&controls, name);
    }
    assert!(
        controls
            .iter()
            .any(|control| control.name == "Add" && !control.disabled),
        "an empty scene must accept added files"
    );
}

#[test]
fn contact_strip_controls_publish_names_roles_and_selected_state() {
    let ctx = context_with_accesskit();
    let mut app = app_with_scene(&ctx);
    let layer_id = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .and_then(|scene| scene.meshes().first())
        .map(SceneMesh::id)
        .expect("the contact strip has a scene layer");
    app.workspace.scenes[0].tools.contacts.open(ContactPair {
        subject: layer_id,
        antagonist: layer_id,
    });
    let names = [
        (
            ContactMode::Marks.label_key(),
            egui::accesskit::Role::Button,
        ),
        (
            ContactMode::Approach.label_key(),
            egui::accesskit::Role::Button,
        ),
        (
            message_id!("contact-load-label"),
            egui::accesskit::Role::Slider,
        ),
        (
            message_id!("contact-load-label"),
            egui::accesskit::Role::SpinButton,
        ),
        (
            message_id!("contact-details"),
            egui::accesskit::Role::Button,
        ),
        (
            message_id!("contact-close-hint"),
            egui::accesskit::Role::Button,
        ),
    ];
    let labels: Vec<_> = names
        .iter()
        .map(|(message, _)| app.ui.locale.tr(*message))
        .collect();
    let mut output = ctx.run_ui(input(), |ui| {
        let render_ctx = ui.ctx().clone();
        app.active_context()
            .expect("live test scene")
            .show_contact_bar(ui, viewport(), &render_ctx);
    });
    output.textures_delta.clear();
    let controls = controls(&output, "contact strip");

    for ((_, role), label) in names.iter().zip(&labels) {
        assert_role(&controls, label, *role);
    }
    assert_toggled(&controls, &labels[0]);
}

#[test]
fn mesh_editor_and_sculpt_controls_publish_names_roles_and_selected_tabs() {
    for tab in [EditorTab::EditMesh, EditorTab::Sculpt] {
        let ctx = context_with_accesskit();
        let mut app = app_with_scene(&ctx);
        let scene = app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .unwrap()
            .clone();
        assert!(
            app.workspace.scenes[0]
                .document
                .edit_mode
                .begin_face_selection(&scene.meshes()[0], &scene)
        );
        app.workspace.scenes[0].tools.editor_tab = tab;

        let mut output = ctx.run_ui(input(), |ui| {
            app.active_context()
                .expect("live test scene")
                .show_mesh_editor_overlay(viewport(), ui.ctx());
        });
        output.textures_delta.clear();
        let controls = controls(&output, "mesh editor and sculpt panel");
        let selected = if tab == EditorTab::EditMesh {
            "Mesh Editing"
        } else {
            "Sculpt"
        };
        assert_role(&controls, "Mesh Editing", egui::accesskit::Role::Button);
        assert_role(&controls, "Sculpt", egui::accesskit::Role::Button);
        assert_toggled(&controls, selected);
        for name in [
            "Cancel the session (edits are reverted)",
            "Undo",
            "Redo",
            "Cancel",
            "Done",
        ] {
            assert!(
                controls.iter().any(|control| control.name == name),
                "missing editor control {name:?}; controls={controls:#?}"
            );
        }
        assert_editor_tab_controls(&controls, tab);
    }
}

fn assert_editor_tab_controls(controls: &[AccessibleControl], tab: EditorTab) {
    match tab {
        EditorTab::EditMesh => {
            for name in [
                "Lasso",
                "Object",
                "Surface",
                "Through",
                "All",
                "None",
                "Invert",
                "Delete",
                "Crop",
                "Cut",
                "Separate",
                "Close holes",
            ] {
                assert!(
                    controls.iter().any(|control| control.name == name),
                    "missing mesh-edit control {name:?}; controls={controls:#?}"
                );
            }
            assert_role(controls, "limit", egui::accesskit::Role::CheckBox);
            assert_role(
                controls,
                "Maximum perimeter",
                egui::accesskit::Role::SpinButton,
            );
        }
        EditorTab::Sculpt => {
            assert_role(controls, "Add / Remove", egui::accesskit::Role::Button);
            assert_role(controls, "Smooth", egui::accesskit::Role::Button);
            assert_role(controls, "Size", egui::accesskit::Role::Slider);
            assert_role(controls, "Force", egui::accesskit::Role::Slider);
        }
    }
}

#[test]
fn layer_context_menu_rows_publish_names_roles_and_disabled_state() {
    let ctx = context_with_accesskit();
    let scene = test_support::named_scene("Upper arch", 0.0);
    let entry = &scene.meshes()[0];
    let target = layers_overlay::LayerMenuTarget {
        label: "Upper arch".to_owned(),
        index: 0,
        layer_id: entry.id(),
        visible: true,
        mesh: layers_overlay::LayerMenuMesh {
            wireframe: true,
            face_editable: true,
            can_export: true,
        },
        color_display: layers_overlay::LayerMenuColorDisplay {
            vertex_colors: false,
            texture: false,
        },
        color_data: layers_overlay::LayerMenuColorData {
            colors: false,
            texture: false,
        },
        contacts: layers_overlay::LayerMenuContacts {
            marked: false,
            readable: false,
        },
        unverified_units_extent: None,
    };
    let locale = LocaleManager::for_tests();
    let mut request = None;
    let mut output = ctx.run_ui(input(), |ui| {
        let render_ctx = ui.ctx().clone();
        egui::Area::new(egui::Id::new("accessibility-layer-menu"))
            .fixed_pos(egui::Pos2::new(20.0, 20.0))
            .show(&render_ctx, |ui| {
                layers_overlay::show_layer_context_menu(ui, &target, &mut request, &locale);
            });
    });
    output.textures_delta.clear();
    let controls = controls(&output, "layer context menu");

    for name in [
        "Next tint",
        "Show scan colors",
        "Mesh Editing",
        "Split bridge…",
        "Mesh Repair",
        "Flip normals",
        "Export layer…",
        "Show contacts",
        "Hide wireframe",
        "Remove layer",
    ] {
        assert_role(&controls, name, egui::accesskit::Role::Button);
    }
    assert_disabled(&controls, "Show scan colors");
    assert_disabled(&controls, "Show contacts");
    assert_toggled(&controls, "Hide wireframe");
}

#[test]
fn information_and_error_dialog_controls_have_accessible_roles_and_names() {
    let ctx = context_with_accesskit();
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    app.ui.information_dialog = InformationDialog::About;
    let mut about = ctx.run_ui(input(), |ui| {
        let render_ctx = ui.ctx().clone();
        app.active_context()
            .expect("live test scene")
            .show_information_dialog(&render_ctx);
    });
    about.textures_delta.clear();
    let about_controls = controls(&about, "About dialog");
    for name in ["Website", "Source", "Third-party licenses"] {
        assert_role(&about_controls, name, egui::accesskit::Role::Link);
    }
    assert_role(&about_controls, "Close", egui::accesskit::Role::Button);

    let ctx = context_with_accesskit();
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    app.ui.app_error = Some(AppErrorDialog {
        title: app.ui.locale.tr(message_id!("error-open-title")),
        summary: app.ui.locale.tr(message_id!("load-loader-failed-summary")),
        details: "GPU adapter unavailable".to_owned(),
        action: AppErrorAction::RetryGraphics,
    });
    let mut frame = |surface: &str| {
        let mut error = ctx.run_ui(input(), |ui| {
            let render_ctx = ui.ctx().clone();
            app.active_context()
                .expect("live test scene")
                .show_error_dialog(&render_ctx);
        });
        error.textures_delta.clear();
        controls(&error, surface)
    };
    assert_role(
        &frame("folded error dialog"),
        "Error details",
        egui::accesskit::Role::Button,
    );
    ctx.data_mut(|data| {
        data.insert_temp(egui::Id::new("occluview-error-details-open"), true);
    });
    let error_controls: Vec<_> = frame("graphics error dialog")
        .into_iter()
        .filter(|control| {
            control.name != "Error details" || control.role != egui::accesskit::Role::Button
        })
        .collect();
    assert_role(
        &error_controls,
        "Error details",
        egui::accesskit::Role::TextInput,
    );
    assert_disabled(&error_controls, "Error details");
    for name in ["Close", "Copy Details", "Try again"] {
        assert_role(&error_controls, name, egui::accesskit::Role::Button);
    }
}

#[test]
fn accessibility_names_follow_the_active_locale() {
    let ctx = context_with_accesskit();
    let mut app = app_with_scene(&ctx);
    app.ui
        .locale
        .set_preference(UiLanguagePreference::Explicit("ru"));
    let mut output = ctx.run_ui(input(), |ui| {
        app.active_context()
            .expect("live test scene")
            .show_toolbar(ui);
    });
    output.textures_delta.clear();
    let controls = controls(&output, "Russian toolbar");

    assert_role(&controls, "Открыть", egui::accesskit::Role::Button);
    assert_role(&controls, "Настройки", egui::accesskit::Role::Button);
}
