use super::*;
use crate::app::OccluViewApp;
use eframe::App;
use occluview_core::Scene;
use std::sync::Arc;

fn input_app(ctx: &egui::Context) -> OccluViewApp {
    let mut app = crate::app::app_test_support::test_app("scene-input");
    app.ui.repaint_ctx = ctx.clone();
    app
}

fn frame(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    focused_frame(app, ctx, events, true)
}

fn focused_frame(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    focused: bool,
) -> egui::FullOutput {
    sized_frame(app, ctx, events, focused, egui::vec2(1000.0, 800.0))
}

fn sized_frame(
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
    let _ = ctx.run_logic(&input, |ctx| app.logic(ctx, &mut native_frame));
    // Keep the UI pass off the offscreen path and give it a cached image
    // instead of creating a GPU device.
    for scene in &mut app.workspace.scenes {
        if scene.document.scene.is_some() {
            scene.render.offscreen_retry_after =
                Some(Instant::now() + std::time::Duration::from_secs(600));
            if scene.render.rendered.is_none() {
                scene.render.rendered = Some(crate::app::RenderedFrame {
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

fn secondary_button(point: egui::Pos2, pressed: bool) -> egui::Event {
    pointer_button(point, egui::PointerButton::Secondary, pressed)
}

fn secondary_menu(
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

fn pointer_button(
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

fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn has_control(output: &egui::FullOutput, label: &str) -> bool {
    output
        .platform_output
        .accesskit_update
        .as_ref()
        .is_some_and(|update| {
            update.nodes.iter().any(|(_, node)| {
                node.role() == egui::accesskit::Role::Button && node.label() == Some(label)
            })
        })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "AccessKit exposes f64 bounds for the bounded f32 test viewport."
)]
fn control_point(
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
                (node.role() == egui::accesskit::Role::Button && node.label() == Some(label))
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

fn click_control(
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

/// Pump frames until the mesh editor's `label` control stops moving and the
/// sculpt worker is idle.
fn rest_editor_control(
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
        anyhow::ensure!(
            waiting.elapsed() < std::time::Duration::from_secs(10),
            "the editor never came to rest for {label}"
        );
        if pending {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}

#[test]
fn empty_pane_right_click_opens_scene_menu_before_any_render() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = input_app(&ctx);
    let point = egui::pos2(650.0, 350.0);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(point)]);
    for pressed in [true, false] {
        frame(&mut app, &ctx, vec![secondary_button(point, pressed)]);
    }
    assert!(
        egui::Popup::is_any_open(&ctx),
        "an empty pane must route secondary clicks before it has a rendered texture"
    );
    let output = frame(&mut app, &ctx, vec![]);
    assert!(output
        .platform_output
        .accesskit_update
        .is_some_and(|update| {
            update.nodes.iter().any(|(_, node)| {
                node.role() == egui::accesskit::Role::Button
                    && node.label().is_some_and(|label| label.contains("Save"))
            })
        }));
    assert!(!app.workspace.scenes[0].presentation.open_dialog_requested);
    assert!(app.workspace.input.capture().is_none());
}

#[test]
fn decoded_open_routes_restore_active_input_and_panel_buttons() -> anyhow::Result<()> {
    use crate::scene_loading::{PendingSceneLoad, SceneLoadMode};

    for (source, mode) in [
        ("startup", SceneLoadMode::Replace),
        ("open", SceneLoadMode::Replace),
        ("recent", SceneLoadMode::Replace),
        ("single-instance", SceneLoadMode::Replace),
        ("add", SceneLoadMode::Append),
        ("drop", SceneLoadMode::Append),
    ] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = input_app(&ctx);
        let original_key = app.workspace.scenes[0].key;
        let (sender, receiver) = std::sync::mpsc::channel();
        sender.send(Ok(crate::app::app_test_support::named_scene(
            "surface", 0.0,
        )))?;
        app.loader.install_active(PendingSceneLoad {
            scene_key: original_key,
            paths: vec![std::path::PathBuf::from("input-test.stl")],
            source,
            mode,
            started_at: Instant::now(),
            receiver,
            superseded: false,
            content_revision_at_request: 0,
            dirty_at_request: false,
            requested_at: Instant::now(),
        });
        frame(&mut app, &ctx, vec![]);
        let target = app.workspace.scenes[0].target();
        assert_eq!(app.workspace.input.active(), target, "{source}: live epoch");
        assert!(app
            .active_context()
            .is_some_and(|scene| scene.is_active && scene.input_allowed));
        assert!(!app.ui.modal_dialog_open(), "{source}: no stale modal");
        frame(&mut app, &ctx, vec![key(egui::Key::E)]);
        assert!(app.workspace.scenes[0]
            .document
            .edit_mode
            .has_active_session());
        frame(&mut app, &ctx, vec![]);
        click_control(&mut app, &ctx, "All")?;
        assert!(
            app.active_context().is_some_and(|scene| {
                scene.document.scene.as_deref().is_some_and(|model| {
                    scene.document.edit_mode.visible_selected_face_count(model) == 1
                })
            }),
            "{source}: All changes selection through the actual panel"
        );
        click_control(&mut app, &ctx, "None")?;
        assert!(app.active_context().is_some_and(|scene| {
            scene.document.scene.as_deref().is_some_and(|model| {
                scene.document.edit_mode.visible_selected_face_count(model) == 0
            })
        }));
        click_control(&mut app, &ctx, "Invert")?;
        assert!(app.active_context().is_some_and(|scene| {
            scene.document.scene.as_deref().is_some_and(|model| {
                scene.document.edit_mode.visible_selected_face_count(model) == 1
            })
        }));
        let output = secondary_menu(&mut app, &ctx, egui::pos2(900.0, 700.0));
        assert!(
            has_control(&output, "Save scene as…"),
            "{source}: empty-space menu"
        );
        let scene = &app.workspace.scenes[0];
        let viewport = scene
            .presentation
            .viewport_context_menu
            .as_ref()
            .map(|(response, _)| response.rect)
            .ok_or_else(|| anyhow::anyhow!("{source}: viewport menu response"))?;
        let camera = scene
            .render
            .camera
            .ok_or_else(|| anyhow::anyhow!("{source}: loaded camera"))?;
        let (on_model, _) = crate::viewer::project_world_to_viewport(
            &camera,
            viewport,
            glam::vec3(0.25, 0.25, 0.0),
        )
        .ok_or_else(|| anyhow::anyhow!("{source}: projected mesh point"))?;
        frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
        frame(&mut app, &ctx, vec![]);
        let output = secondary_menu(&mut app, &ctx, on_model);
        assert!(
            has_control(&output, "Wireframe overlay"),
            "{source}: picked-layer menu"
        );
        frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
    }
    Ok(())
}

#[test]
fn window_focus_and_information_dialog_release_the_edit_panel() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = input_app(&ctx);
    let mut scene = app
        .active_context()
        .ok_or_else(|| anyhow::anyhow!("initial scene"))?;
    scene.set_scene(
        crate::app::app_test_support::named_scene("surface", 0.0),
        true,
    );
    frame(&mut app, &ctx, vec![key(egui::Key::E)]);
    frame(&mut app, &ctx, vec![]);
    assert!(has_control(&frame(&mut app, &ctx, vec![]), "All"));
    let unfocused = focused_frame(
        &mut app,
        &ctx,
        vec![egui::Event::WindowFocused(false)],
        false,
    );
    assert!(!has_control(&unfocused, "All"));
    let focused = focused_frame(&mut app, &ctx, vec![egui::Event::WindowFocused(true)], true);
    assert!(has_control(&focused, "All"));
    app.ui.information_dialog =
        crate::app::information_dialog::InformationDialog::KeyboardMouse;
    assert!(!has_control(&frame(&mut app, &ctx, vec![]), "All"));
    frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
    assert!(!app.ui.information_dialog.is_open());
    assert!(has_control(&frame(&mut app, &ctx, vec![]), "All"));
    click_control(&mut app, &ctx, "All")?;
    Ok(())
}

#[test]
fn scene_creation_switching_and_close_keep_the_active_input_target() -> anyhow::Result<()> {
    use crate::app::workspace::commands::{SplitSide, WorkspaceCommand};

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = input_app(&ctx);
    let first_key = app.workspace.scenes[0].key;
    let first_name = app.workspace.scenes[0].name.clone();
    app.active_context()
        .ok_or_else(|| anyhow::anyhow!("initial scene"))?
        .set_scene(
            crate::app::app_test_support::named_scene("first", 0.0),
            true,
        );
    frame(&mut app, &ctx, vec![key(egui::Key::E)]);
    click_control(&mut app, &ctx, "All")?;
    app.active_context()
        .ok_or_else(|| anyhow::anyhow!("first active scene"))?
        .queue_new_scene(SplitSide::Right);
    frame(&mut app, &ctx, vec![]);
    let second_key = app.workspace.input.active().scene;
    assert_ne!(second_key, first_key);
    assert_eq!(app.workspace.scenes.len(), 2);
    app.active_context()
        .ok_or_else(|| anyhow::anyhow!("new active scene"))?
        .set_scene(
            crate::app::app_test_support::named_scene("second", 0.0),
            true,
        );
    frame(&mut app, &ctx, vec![key(egui::Key::E)]);
    click_control(&mut app, &ctx, "All")?;
    frame(&mut app, &ctx, vec![key(egui::Key::F6)]);
    assert_eq!(app.workspace.input.active().scene, first_key);
    assert!(app
        .active_context()
        .is_some_and(|scene| scene.is_active && scene.input_allowed));
    click_control(&mut app, &ctx, "None")?;
    frame(&mut app, &ctx, vec![key(egui::Key::F6)]);
    assert_eq!(app.workspace.input.active().scene, second_key);
    click_control(&mut app, &ctx, &first_name)?;
    assert_eq!(app.workspace.input.active().scene, first_key);
    app.workspace
        .commands
        .push_back(WorkspaceCommand::CloseScene { scene: second_key });
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.workspace.scenes.len(), 1);
    assert_eq!(app.workspace.input.active().scene, first_key);
    click_control(&mut app, &ctx, "All")?;
    app.workspace
        .commands
        .push_back(WorkspaceCommand::CloseScene { scene: first_key });
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.workspace.scenes.len(), 1);
    assert_ne!(app.workspace.input.active().scene, first_key);
    assert!(app
        .active_context()
        .is_some_and(|scene| scene.is_active && scene.input_allowed));
    let output = secondary_menu(&mut app, &ctx, egui::pos2(850.0, 500.0));
    assert!(has_control(&output, "Save scene as…"));
    Ok(())
}

#[test]
fn loading_without_auto_framing_initializes_only_a_missing_camera() {
    use crate::scene_loading::SceneLoadMode;

    for (mode, existing_camera) in [
        (SceneLoadMode::Append, false),
        (SceneLoadMode::Replace, false),
        (SceneLoadMode::Append, true),
        (SceneLoadMode::Replace, true),
    ] {
        let ctx = egui::Context::default();
        let mut app = input_app(&ctx);
        app.persistence.settings.frame_scene_on_open = false;
        if existing_camera {
            app.workspace.scenes[0].render.camera = Some(crate::app::Camera {
                target: glam::vec3(8.0, 9.0, 10.0),
                orthographic_height: 77.0,
                ..Default::default()
            });
        }
        let previous = app.workspace.scenes[0].render.camera;
        let model = crate::app::app_test_support::named_scene("surface", 0.0);
        let pending =
            crate::app::app_test_support::delivered_load(&app, model, mode, "input-test.stl");
        app.loader.install_active(pending);
        frame(&mut app, &ctx, vec![]);
        let camera = app.workspace.scenes[0].render.camera;
        assert!(
            camera.is_some(),
            "{mode:?}: a first load always needs a camera"
        );
        if let Some(previous) = previous {
            assert_eq!(camera.map(|camera| camera.target), Some(previous.target));
            assert!(
                camera.is_some_and(|camera| {
                    (camera.orthographic_height - previous.orthographic_height).abs()
                        < f32::EPSILON
                }),
                "{mode:?}: preserve the existing view when auto framing is off"
            );
        }
    }
}

#[test]
fn edit_entry_releases_competing_tools_and_accepts_a_face_click() -> anyhow::Result<()> {
    for route in ["toolbar", "key", "layer"] {
        for previous in ["align", "cut", "measure", "bridge"] {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let mut app = input_app(&ctx);
            let model = crate::app::app_test_support::named_scene("surface", 0.0);
            app.active_context()
                .ok_or_else(|| anyhow::anyhow!("active scene"))?
                .set_scene(model.clone(), true);
            secondary_menu(&mut app, &ctx, egui::pos2(900.0, 700.0));
            let viewport = app.workspace.scenes[0]
                .presentation
                .viewport_context_menu
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("viewport response"))?
                .0
                .rect;
            frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
            frame(&mut app, &ctx, vec![]);
            arm_previous_tool(&mut app, &ctx, previous, &model)?;
            // A retained Sculpt tab must not determine the new session's owner.
            app.workspace.scenes[0].tools.editor_tab =
                crate::mesh_editor::mesh_editor_overlay::EditorTab::Sculpt;
            match route {
                "toolbar" => click_control(&mut app, &ctx, "Edit")?,
                "key" => {
                    frame(&mut app, &ctx, vec![key(egui::Key::E)]);
                }
                _ => {
                    let row = control_point(&mut app, &ctx, "surface")?;
                    secondary_menu(&mut app, &ctx, row);
                    click_control(&mut app, &ctx, "Mesh Editing")?;
                }
            }
            let scene = &app.workspace.scenes[0];
            assert!(
                scene.document.edit_mode.has_active_session(),
                "{previous} -> {route}"
            );
            assert!(
                !scene.tools.align.tool.is_armed(),
                "{previous} -> {route}: Align owns clicks"
            );
            assert!(
                !scene.tools.cut_view.is_active(),
                "{previous} -> {route}: Cut owns clicks"
            );
            assert!(
                !scene.tools.measure.is_active(),
                "{previous} -> {route}: Measure owns clicks"
            );
            assert_eq!(
                scene.tools.bridge_split.session().mode(),
                crate::bridge_split::BridgeSplitMode::Off
            );
            assert_eq!(
                scene.tools.editor_tab,
                crate::mesh_editor::mesh_editor_overlay::EditorTab::EditMesh
            );
            rest_editor_control(&mut app, &ctx, "Lasso")?;
            click_control(&mut app, &ctx, "Lasso")?;
            let camera = app.workspace.scenes[0]
                .render
                .camera
                .ok_or_else(|| anyhow::anyhow!("camera"))?;
            let (point, _) = crate::viewer::project_world_to_viewport(
                &camera,
                viewport,
                glam::vec3(0.25, 0.25, 0.0),
            )
            .ok_or_else(|| anyhow::anyhow!("mesh projection"))?;
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(point)]);
            for pressed in [true, false] {
                frame(
                    &mut app,
                    &ctx,
                    vec![pointer_button(point, egui::PointerButton::Primary, pressed)],
                );
            }
            assert_eq!(
                app.workspace.scenes[0]
                    .document
                    .edit_mode
                    .visible_selected_face_count(&model),
                1,
                "{previous} -> {route}: the primary gesture must select"
            );
        }
    }
    Ok(())
}

fn arm_previous_tool(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    tool: &str,
    model: &Scene,
) -> anyhow::Result<()> {
    let mut scene = app
        .active_context()
        .ok_or_else(|| anyhow::anyhow!("active scene"))?;
    match tool {
        "align" => scene.arm_align_tool(ctx),
        "cut" => scene.tools.cut_view.enable(),
        "measure" => scene
            .tools
            .measure
            .arm(crate::measure::measure_tool::MeasureMode::Ruler),
        _ => scene.begin_bridge_split_from_layer(model, model.meshes()[0].id()),
    }
    Ok(())
}

#[test]
fn entering_a_viewport_tool_finishes_edit_selection_except_cut_view() -> anyhow::Result<()> {
    for ((tool, shortcut), route) in [
        ("align", egui::Key::A),
        ("cut", egui::Key::C),
        ("measure", egui::Key::M),
    ]
    .into_iter()
    .flat_map(|tool| [(tool, "key"), (tool, "toolbar")])
    {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = input_app(&ctx);
        let model = crate::app::app_test_support::named_scene("surface", 0.0);
        app.active_context()
            .ok_or_else(|| anyhow::anyhow!("active scene"))?
            .set_scene(model.clone(), true);
        frame(&mut app, &ctx, vec![key(egui::Key::E)]);
        click_control(&mut app, &ctx, "All")?;
        match route {
            "key" => {
                frame(&mut app, &ctx, vec![key(shortcut)]);
            }
            _ => click_control(
                &mut app,
                &ctx,
                match tool {
                    "align" => "Align",
                    "cut" => "Cut View",
                    _ => "Ruler",
                },
            )?,
        }
        let scene = &app.workspace.scenes[0];
        if tool == "cut" {
            // Cut View is refused while an edit is open; the face selection stays.
            assert!(
                scene.document.edit_mode.has_active_session(),
                "Edit -> cut: the refused Cut View must leave the session open"
            );
            assert!(
                !scene.tools.cut_view.is_active(),
                "Edit -> cut: Cut View must not enter over an open session"
            );
            assert_eq!(
                scene.document.edit_mode.visible_selected_face_count(&model),
                1,
                "Edit -> cut: the refused Cut View must keep the face selection"
            );
            continue;
        }
        assert!(
            !scene.document.edit_mode.has_active_session(),
            "Edit -> {tool}: checkpoint remains open"
        );
        assert_eq!(
            scene.document.edit_mode.visible_selected_face_count(&model),
            0
        );
        assert!(scene.document.mesh_selection_drag.is_none());
        assert!(scene.tools.sculpt.armed.is_none());
        assert!(
            match tool {
                "align" => scene.tools.align.tool.is_armed(),
                _ => scene.tools.measure.is_active(),
            },
            "Edit -> {tool}: requested tool never entered"
        );
    }
    Ok(())
}

#[test]
fn editing_keeps_alignment_poses_without_restoring_its_display_on_cancel() -> anyhow::Result<()>
{
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = input_app(&ctx);
    app.active_context()
        .ok_or_else(|| anyhow::anyhow!("active scene"))?
        .set_scene(
            crate::app::app_test_support::named_scene("surface", 0.0),
            true,
        );
    {
        let mut scene = app
            .active_context()
            .ok_or_else(|| anyhow::anyhow!("active scene"))?;
        scene.arm_align_tool(&ctx);
        let layer = scene
            .document
            .scene
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("mesh"))?
            .meshes()[0]
            .id();
        assert!(scene.attach_overlay_colors(
            layer,
            vec![[255, 0, 0, 255]; 3],
            crate::app::align::display::AlignOverlay::Map
        ));
        scene
            .document
            .live_scene_mut()
            .ok_or_else(|| anyhow::anyhow!("live mesh"))?
            .meshes_mut()[0]
            .transform = glam::Affine3A::from_translation(glam::vec3(4.0, 5.0, 6.0));
    }
    frame(&mut app, &ctx, vec![key(egui::Key::E)]);
    click_control(&mut app, &ctx, "Cancel")?;
    let scene = &app.workspace.scenes[0];
    let model = scene
        .document
        .scene
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("mesh"))?;
    assert_eq!(
        model.meshes()[0].transform.translation,
        glam::vec3a(4.0, 5.0, 6.0)
    );
    assert!(model.meshes()[0].overlay_kind().is_none());
    assert!(!scene.tools.align.tool.is_armed());
    assert!(scene.tools.align.session_poses.is_empty());
    Ok(())
}

#[test]
fn blocked_viewport_presses_log_once_until_the_gate_changes() -> anyhow::Result<()> {
    use tracing_subscriber::prelude::*;

    let diagnostics = DiagnosticCapture::default();
    let subscriber = tracing_subscriber::registry().with(diagnostics.clone());
    tracing::subscriber::with_default(subscriber, || -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let mut app = input_app(&ctx);
        let model = crate::app::app_test_support::named_scene("surface", 0.0);
        app.active_context()
            .ok_or_else(|| anyhow::anyhow!("active scene"))?
            .set_scene(model, true);
        let _ = secondary_menu(&mut app, &ctx, egui::pos2(900.0, 700.0));
        let scene = &app.workspace.scenes[0];
        let viewport = scene
            .presentation
            .viewport_context_menu
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("viewport response"))?
            .0
            .rect;
        let camera = scene
            .render
            .camera
            .ok_or_else(|| anyhow::anyhow!("camera"))?;
        let (point, _) = crate::viewer::project_world_to_viewport(
            &camera,
            viewport,
            glam::vec3(0.25, 0.25, 0.0),
        )
        .ok_or_else(|| anyhow::anyhow!("mesh projection"))?;
        frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
        frame(&mut app, &ctx, vec![]);
        app.active_context()
            .ok_or_else(|| anyhow::anyhow!("active scene"))?
            .tools
            .measure
            .arm(crate::measure::measure_tool::MeasureMode::Ruler);
        focused_frame(&mut app, &ctx, vec![], false);
        for _ in 0..2 {
            for pressed in [true, false] {
                focused_frame(
                    &mut app,
                    &ctx,
                    vec![pointer_button(point, egui::PointerButton::Primary, pressed)],
                    false,
                );
            }
        }
        let scene = &app.workspace.scenes[0];
        assert!(scene.tools.measure.is_active());
        assert!(scene.tools.measure.pending_anchor().is_none());
        assert!(scene.tools.measure.ruler_segments().is_empty());
        app.active_context()
            .ok_or_else(|| anyhow::anyhow!("active scene"))?
            .tools
            .measure
            .disarm();

        let events = diagnostics.snapshot()?;
        let skipped = skipped_input_events(&events);
        assert_eq!(skipped.len(), 1);
        assert_eq!(skipped[0].level, tracing::Level::DEBUG);
        assert_eq!(skipped[0].field("window_focused"), Some("false"));
        assert_eq!(skipped[0].field("active_scene_id"), Some("1"));
        assert_eq!(skipped[0].field("scene_id"), Some("1"));
        assert_eq!(skipped[0].field("modal_dialog_open"), Some("false"));
        assert_eq!(skipped[0].field("input_route"), Some("Suppressed"));
        assert_eq!(skipped[0].field("capture_present"), Some("false"));
        app.ui.information_dialog = crate::app::information_dialog::InformationDialog::About;
        for pressed in [true, false] {
            focused_frame(
                &mut app,
                &ctx,
                vec![secondary_button(point, pressed)],
                false,
            );
        }
        let events = diagnostics.snapshot()?;
        let skipped = skipped_input_events(&events);
        assert_eq!(skipped.len(), 2);
        assert_eq!(skipped[1].field("modal_dialog_open"), Some("true"));
        app.ui.information_dialog = crate::app::information_dialog::InformationDialog::None;
        focused_frame(&mut app, &ctx, vec![egui::Event::WindowFocused(true)], true);
        for pressed in [true, false] {
            focused_frame(
                &mut app,
                &ctx,
                vec![secondary_button(point, pressed)],
                false,
            );
        }
        assert_eq!(skipped_input_events(&diagnostics.snapshot()?).len(), 3);
        for pressed in [true, false] {
            focused_frame(
                &mut app,
                &ctx,
                vec![secondary_button(egui::pos2(900.0, 5.0), pressed)],
                false,
            );
        }
        assert_eq!(skipped_input_events(&diagnostics.snapshot()?).len(), 3);
        focused_frame(&mut app, &ctx, vec![egui::Event::WindowFocused(true)], true);
        app.active_context()
            .ok_or_else(|| anyhow::anyhow!("active scene"))?
            .queue_new_scene(crate::app::workspace::commands::SplitSide::Right);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![secondary_button(point, true)]);
        frame(
            &mut app,
            &ctx,
            vec![pointer_button(
                egui::pos2(400.0, 700.0),
                egui::PointerButton::Primary,
                true,
            )],
        );
        let events = diagnostics.snapshot()?;
        assert!(
            skipped_input_events(&events).iter().any(|event| {
                event.field("scene_id") == Some("1")
                    && event.field("active_scene_id") == Some("2")
                    && event.field("is_active") == Some("false")
                    && event.field("input_route") == Some("Captured")
                    && event.field("capture_present") == Some("true")
                    && event.field("capture_scene_id") == Some("2")
            }),
            "a blocked peer press must identify the captured scene in structured fields"
        );
        Ok(())
    })
}

#[derive(Clone, Debug)]
struct CapturedDiagnostic {
    level: tracing::Level,
    fields: std::collections::BTreeMap<&'static str, String>,
}

impl CapturedDiagnostic {
    fn field(&self, name: &str) -> Option<&str> {
        self.fields.get(name).map(String::as_str)
    }
}

#[derive(Clone, Default)]
struct DiagnosticCapture(Arc<std::sync::Mutex<Vec<CapturedDiagnostic>>>);

impl DiagnosticCapture {
    fn snapshot(&self) -> anyhow::Result<Vec<CapturedDiagnostic>> {
        self.0
            .lock()
            .map(|events| events.clone())
            .map_err(|_| anyhow::anyhow!("diagnostic capture lock"))
    }
}

fn skipped_input_events(events: &[CapturedDiagnostic]) -> Vec<&CapturedDiagnostic> {
    events
        .iter()
        .filter(|event| event.field("event") == Some("viewport_tool_input_skipped"))
        .collect()
}

#[derive(Default)]
struct DiagnosticFieldVisitor(
    std::collections::BTreeMap<&'static str, String>,
);

impl tracing::field::Visit for DiagnosticFieldVisitor {
    fn record_debug(
        &mut self,
        field: &tracing::field::Field,
        value: &dyn std::fmt::Debug,
    ) {
        let rendered = format!("{value:?}");
        let value = rendered
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .unwrap_or(&rendered);
        self.0.insert(field.name(), value.to_owned());
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.0.insert(field.name(), value.to_owned());
    }
}

impl<S> tracing_subscriber::Layer<S> for DiagnosticCapture
where
    S: tracing::Subscriber,
{
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut visitor = DiagnosticFieldVisitor::default();
        event.record(&mut visitor);
        if let Ok(mut events) = self.0.lock() {
            events.push(CapturedDiagnostic {
                level: *event.metadata().level(),
                fields: visitor.0,
            });
        }
    }
}

#[test]
fn loads_scene_switches_resize_and_layout_changes_keep_the_camera_in_its_pane(
) -> anyhow::Result<()> {
    use crate::app::workspace::commands::{SplitSide, WorkspaceCommand};
    use crate::app::workspace::layout::WorkspaceLayout;
    use crate::scene_loading::SceneLoadMode;

    let ctx = egui::Context::default();
    let mut app = input_app(&ctx);
    app.persistence.settings.frame_scene_on_open = false;
    let size = egui::vec2(1000.0, 800.0);
    for offset in [0.0, 10.0] {
        let model = crate::app::app_test_support::named_scene("surface", offset);
        app.loader
            .install_active(crate::app::app_test_support::delivered_load(
                &app,
                model,
                SceneLoadMode::Append,
                "surface.stl",
            ));
        frame(&mut app, &ctx, vec![]);
        let camera = app.workspace.scenes[0]
            .render
            .camera
            .ok_or_else(|| anyhow::anyhow!("first camera"))?;
        assert_eq!(camera.target, glam::vec3(0.5, 0.5, 0.0));
        assert_camera_in_pane(&mut app, &ctx, egui::pos2(900.0, 700.0), size)?;
    }
    let first = app.workspace.scenes[0].target();
    let first_camera = app.workspace.scenes[0].render.camera;
    app.active_context()
        .ok_or_else(|| anyhow::anyhow!("active scene"))?
        .queue_new_scene(SplitSide::Right);
    frame(&mut app, &ctx, vec![]);
    app.active_context()
        .ok_or_else(|| anyhow::anyhow!("second scene"))?
        .set_scene(
            crate::app::app_test_support::named_scene("peer", 20.0),
            false,
        );
    frame(&mut app, &ctx, vec![]);
    assert_eq!(
        app.workspace.scenes[1]
            .render
            .camera
            .map(|camera| camera.target),
        Some(glam::vec3(20.5, 0.5, 0.0))
    );
    assert_camera_in_pane(&mut app, &ctx, egui::pos2(900.0, 700.0), size)?;
    frame(&mut app, &ctx, vec![key(egui::Key::F6)]);
    assert_eq!(app.workspace.input.active(), first);
    assert_camera_in_pane(&mut app, &ctx, egui::pos2(400.0, 700.0), size)?;
    let split = app.workspace.layout;
    app.workspace
        .commands
        .push_back(WorkspaceCommand::SetLayout(WorkspaceLayout::single(
            first.pane,
        )));
    frame(&mut app, &ctx, vec![]);
    assert_camera_in_pane(&mut app, &ctx, egui::pos2(900.0, 700.0), size)?;
    let resized = egui::vec2(1010.0, 810.0);
    sized_frame(&mut app, &ctx, vec![], true, resized);
    assert_camera_in_pane(&mut app, &ctx, egui::pos2(900.0, 700.0), resized)?;
    app.workspace
        .commands
        .push_back(WorkspaceCommand::SetLayout(split));
    sized_frame(&mut app, &ctx, vec![], true, resized);
    assert_camera_in_pane(&mut app, &ctx, egui::pos2(400.0, 700.0), resized)?;
    assert_eq!(
        app.workspace.scenes[0]
            .render
            .camera
            .map(|camera| camera.target),
        first_camera.map(|camera| camera.target)
    );
    Ok(())
}

fn assert_camera_in_pane(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    point: egui::Pos2,
    size: egui::Vec2,
) -> anyhow::Result<()> {
    sized_frame(app, ctx, vec![egui::Event::PointerMoved(point)], true, size);
    for pressed in [true, false] {
        sized_frame(app, ctx, vec![secondary_button(point, pressed)], true, size);
    }
    let scene = app
        .workspace
        .scene(app.workspace.active_id())
        .ok_or_else(|| anyhow::anyhow!("active scene"))?;
    let viewport = scene
        .presentation
        .viewport_context_menu
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("viewport response"))?
        .0
        .rect;
    let camera = scene
        .render
        .camera
        .ok_or_else(|| anyhow::anyhow!("camera"))?;
    let (center, _) =
        crate::viewer::project_world_to_viewport(&camera, viewport, camera.target)
            .ok_or_else(|| anyhow::anyhow!("target projection"))?;
    assert!(center.distance(viewport.center()) < 0.01);
    assert!((scene.render.viewport_aspect - viewport.aspect_ratio()).abs() < 1e-6);
    sized_frame(app, ctx, vec![key(egui::Key::Escape)], true, size);
    sized_frame(app, ctx, vec![], true, size);
    Ok(())
}

#[test]
fn decision_dialogs_block_layer_controls_until_dismissed() -> anyhow::Result<()> {
    for dialog in ["close", "replace", "error"] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = input_app(&ctx);
        app.active_context()
            .ok_or_else(|| anyhow::anyhow!("initial scene"))?
            .set_scene(
                crate::app::app_test_support::named_scene("surface", 0.0),
                true,
            );
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        let scene_key = app.workspace.scenes[0].key;
        match dialog {
            "close" => {
                app.workspace.close_request =
                    Some(crate::app::workspace::state::CloseRequest::Scene(scene_key));
                app.ui.close_guard_open = true;
            }
            "replace" => {
                app.ui.pending_replace_open = Some(crate::app::state_ui::PendingReplaceOpen {
                    scene_key,
                    paths: vec![std::path::PathBuf::from("replacement.stl")],
                    source: "open",
                    requested_at: Instant::now(),
                });
            }
            _ => {
                app.ui.app_error = Some(crate::app::state_ui::AppErrorDialog {
                    title: "Load error".to_owned(),
                    summary: "The file could not be loaded.".to_owned(),
                    details: "Invalid mesh".to_owned(),
                    action: crate::app::state_ui::AppErrorAction::None,
                });
            }
        }
        frame(&mut app, &ctx, vec![]);
        click_control(&mut app, &ctx, "Hide layer: surface")?;
        assert!(
            app.workspace.scenes[0]
                .document
                .scene
                .as_deref()
                .is_some_and(|scene| scene.meshes()[0].visible),
            "{dialog}: the decision must block layer changes behind it"
        );
        click_control(
            &mut app,
            &ctx,
            if dialog == "error" { "Close" } else { "Cancel" },
        )?;
        assert!(
            !app.ui.command_dialog_open(),
            "{dialog}: dismissal clears its gate"
        );
        assert!(app.workspace.close_request.is_none());
        click_control(&mut app, &ctx, "Hide layer: surface")?;
        assert!(
            app.workspace.scenes[0]
                .document
                .scene
                .as_deref()
                .is_some_and(|scene| !scene.meshes()[0].visible),
            "{dialog}: dismissing the dialog must restore layer input"
        );
    }
    Ok(())
}
