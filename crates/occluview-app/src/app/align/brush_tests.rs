#![allow(clippy::expect_used, clippy::unwrap_used)]

use super::region_color;
use crate::align::align_brush::{AlignBrush, BrushTarget};
use crate::align::align_markings::{MaskCommand, MARKED_OUT_COLOR};
use glam::Vec3;
use occluview_core::Vertex;

/// An unmarked vertex keeps the scan's RGB at paint weight 0, never black.
#[test]
fn an_unmarked_vertex_keeps_its_colour_at_zero_paint_weight() {
    let vertices = [Vertex::at(Vec3::ZERO).with_color([10, 20, 30, 255])];
    assert_eq!(region_color(&vertices, None, 0), [10, 20, 30, 0]);
}

/// Marked-out surface is fully opaque at `MARKED_OUT_COLOR`.
#[test]
fn a_marked_out_vertex_is_fully_painted_blue() {
    let vertices = [Vertex::at(Vec3::ZERO).with_color([10, 20, 30, 255])];
    let mask = [occluview_align::EXCLUDED];
    assert_eq!(region_color(&vertices, Some(&mask), 0), MARKED_OUT_COLOR);
    assert_eq!(MARKED_OUT_COLOR[3], 255);
}

#[test]
fn a_vertex_with_no_scan_colour_still_stays_white_when_unmarked() {
    // An untextured scan's vertices default to white; weight 0 means the
    // renderer keeps its own path, so the value only has to be sane.
    let vertices = [Vertex::at(Vec3::ZERO)];
    let color = region_color(&vertices, Some(&[occluview_align::INCLUDED]), 0);
    assert_eq!(color[3], 0, "an included vertex carries no paint");
    assert!(color[0] > 0 && color[1] > 0 && color[2] > 0);
}

/// The default Mesh selection covers both scans.
#[test]
fn a_fresh_brush_commands_both_scans() {
    let brush = AlignBrush::default();
    assert_eq!(brush.target(), BrushTarget::Both);
    assert_eq!(brush.target().sides().len(), 2);
}

#[test]
fn closing_an_unmarked_brush_requests_the_authorized_map_again() {
    use crate::app::align::display::AlignOverlay;
    use crate::app::app_test_support::{named_scene, push_named_layer, test_app};

    let mut app = test_app("align-close-unmarked-brush");
    let mut scene = named_scene("fixed", 0.0);
    let fixed = scene.meshes()[0].id();
    let moving = push_named_layer(&mut scene, "moving", 5.0);
    app.workspace.scenes[0].document.scene = Some(scene.into());
    let mut scene = app.active_context().expect("live test scene");
    scene.tools.align.tool.arm();
    scene.tools.align.tool.imply_pair(&[moving, fixed]);
    scene.mark_fitted_for_tests();
    scene.tools.align.settings.show_deviation = true;
    assert!(scene.apply_deviation_colors(vec![[40, 90, 160, 255]; 3]));
    scene.tools.align.brush.set_armed(true);
    scene.refresh_marks_overlay();
    assert!(!scene.tools.align.markings.any());
    assert_eq!(scene.tools.align.overlay, AlignOverlay::Nothing);
    assert!(scene.tools.align.fitted.is_some());
    assert!(scene.tools.align.settings.show_deviation);
    assert!(scene.tools.align.worker.is_none());

    scene.tools.align.brush.set_armed(false);
    scene.refresh_marks_overlay();

    assert!(
        scene.tools.align.worker.is_some(),
        "closing an unchanged brush must submit a replacement measurement"
    );
    assert_eq!(
        scene.tools.align.status.as_deref(),
        Some(
            scene
                .ui
                .locale
                .tr(crate::i18n::message_id!("align-job-measure"))
                .as_str()
        )
    );
}

#[test]
fn painting_markings_rejects_an_old_fit_before_pointer_release() {
    use crate::align::align_worker::AlignOutcome;
    use crate::app::app_test_support::{named_scene, push_named_layer, test_app};
    use glam::{Affine3A, DQuat, DVec3};
    use occluview_align::Rigid;

    let mut app = test_app("align-paint-obsolete-fit");
    let mut scene = named_scene("moving", 0.0);
    let moving = scene.meshes()[0].id();
    let fixed = push_named_layer(&mut scene, "fixed", 5.0);
    let camera = crate::viewer::home_camera_for_scene(&scene);
    app.workspace.scenes[0].document.scene = Some(scene.into());
    app.workspace.scenes[0].render.camera = Some(camera);
    let ctx = app.ui.repaint_ctx.clone();
    let mut scene = app.active_context().expect("live scene");
    scene.tools.align.tool.arm();
    scene.tools.align.tool.imply_pair(&[moving, fixed]);
    scene.tools.align.brush.set_armed(true);
    let generation = scene.align_worker_mut().generation();
    scene.tools.align.pending_fit = scene.current_fit_key();
    drop(scene);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let (pointer, _) =
        crate::viewer::project_world_to_viewport(&camera, screen, Vec3::new(0.25, 0.25, 0.0))
            .expect("surface projects into viewport");
    for events in [
        vec![],
        vec![
            egui::Event::PointerMoved(pointer),
            egui::Event::PointerButton {
                pos: pointer,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    ] {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                let response = ui.interact(
                    screen,
                    egui::Id::new("paint-viewport"),
                    egui::Sense::click_and_drag(),
                );
                let mut scene = app.active_context().expect("live scene");
                assert!(scene.input_allowed, "the brush has focused viewport input");
                scene.handle_align_brush(&response, ui.ctx());
            },
        )
        .drop_without_applying_deltas();
    }
    let mut scene = app.active_context().expect("live scene");
    assert!(ctx.input(|input| input.pointer.primary_down()));
    assert!(
        scene.tools.align.markings.any(),
        "the held brush must paint a region"
    );
    scene.align_worker_mut().publish_for_tests(
        generation,
        AlignOutcome::Candidates(crate::app::align::results::fit_tests::candidate_result(
            Rigid::new(DQuat::IDENTITY, DVec3::X),
        )),
    );
    scene.drain_align_worker(&ctx);
    assert_eq!(
        scene.document.scene.as_ref().expect("scene").meshes()[0].transform,
        Affine3A::IDENTITY,
        "the fit with the old mask cannot move the scan while painting"
    );
    assert_eq!(scene.document.edit_mode.undo_len(), 0);
    assert!(scene.tools.align.markings.any());
}

#[test]
fn a_coalesced_brush_tap_paints_without_placing_a_landmark() {
    use crate::app::app_test_support::{named_scene, push_named_layer, test_app};

    let mut app = test_app("align-coalesced-brush-tap");
    let mut scene = named_scene("moving", 0.0);
    let moving = scene.meshes()[0].id();
    let fixed = push_named_layer(&mut scene, "fixed", 5.0);
    let camera = crate::viewer::home_camera_for_scene(&scene);
    app.workspace.scenes[0].document.scene = Some(scene.into());
    app.workspace.scenes[0].render.camera = Some(camera);
    let ctx = app.ui.repaint_ctx.clone();
    let mut scene = app.active_context().expect("live scene");
    scene.tools.align.tool.arm();
    scene.tools.align.tool.imply_pair(&[moving, fixed]);
    scene.tools.align.brush.set_armed(true);
    let generation = scene.align_worker_mut().generation();
    drop(scene);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let (pointer, _) =
        crate::viewer::project_world_to_viewport(&camera, screen, Vec3::new(0.25, 0.25, 0.0))
            .expect("surface projects into viewport");
    for events in [
        vec![],
        vec![
            egui::Event::PointerMoved(pointer),
            egui::Event::PointerButton {
                pos: pointer,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: pointer,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    ] {
        let tap_frame = !events.is_empty();
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                let response = ui.interact(
                    screen,
                    egui::Id::new("paint-viewport"),
                    egui::Sense::click_and_drag(),
                );
                if tap_frame {
                    assert!(
                        response.clicked_by(egui::PointerButton::Primary),
                        "the complete tap reaches the viewport as a click"
                    );
                }
                let mut scene = app.active_context().expect("live scene");
                assert!(scene.input_allowed, "the brush has focused viewport input");
                if !scene.handle_align_brush(&response, ui.ctx()) {
                    scene.handle_align_click(&response, ui.ctx());
                }
            },
        )
        .drop_without_applying_deltas();
    }
    let scene = app.active_context().expect("live scene");
    assert!(!ctx.input(|input| input.pointer.primary_down()));
    assert!(
        scene.tools.align.markings.any(),
        "a complete brush tap must paint a region"
    );
    assert!(
        scene.tools.align.tool.pending().is_none(),
        "a brush tap must not place an alignment landmark"
    );
    assert!(
        !scene.tools.align.markings.close_stroke(),
        "a released tap must close its stroke in the same frame"
    );
    assert!(
        scene
            .tools
            .align
            .worker
            .as_ref()
            .expect("worker")
            .generation()
            > generation
    );
    assert_eq!(scene.document.edit_mode.undo_len(), 0);
}

/// Every whole-mesh command has its own one-scan report.
#[test]
fn every_command_can_report_one_named_scan() {
    for command in MaskCommand::ALL {
        assert!(!command.report_side_key().as_str().is_empty());
        assert_ne!(command.report_side_key(), command.report_key());
    }
}

/// A shifted wheel resizes the brush once, on whichever axis moved. A
/// smoothed delta must not replay the notch.
#[test]
fn a_shifted_horizontal_wheel_notch_resizes_the_brush_once() {
    fn shift_input(events: Vec<egui::Event>) -> egui::RawInput {
        let shift = egui::Modifiers {
            shift: true,
            ..Default::default()
        };
        let mut events = events;
        events.insert(0, egui::Event::ModifiersChanged(shift));
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        }
    }

    let ctx = egui::Context::default();
    let shift = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    let mut brush = AlignBrush::default();
    brush.set_radius_mm(2.0);

    let mut resized = false;
    ctx.run_ui(
        shift_input(vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(50.0, 0.0),
            phase: egui::TouchPhase::Move,
            modifiers: shift,
        }]),
        |ui| resized = super::resize_align_brush_from_wheel(&mut brush, ui.ctx()),
    )
    .drop_without_applying_deltas();

    assert!(
        resized,
        "a horizontal raw wheel with Shift held is the size gesture"
    );
    assert!((brush.radius_mm() - 2.25).abs() < f32::EPSILON);

    let mut replayed = true;
    ctx.run_ui(shift_input(Vec::new()), |ui| {
        replayed = super::resize_align_brush_from_wheel(&mut brush, ui.ctx());
    })
    .drop_without_applying_deltas();

    assert!(
        !replayed,
        "one physical notch must not replay from smoothing"
    );
    assert!((brush.radius_mm() - 2.25).abs() < f32::EPSILON);
}

/// A stroke drops a stale map instead of recomputing it; the markings survive.
#[test]
#[allow(clippy::too_many_lines)]
fn a_stroke_drops_the_map_instead_of_recomputing_it() {
    use crate::align::align_markings::{AlignSide, MarkedMesh};
    use crate::app::align::display::AlignOverlay;
    use crate::app::app_test_support::{named_scene, push_named_layer, test_app};
    use glam::DVec3;
    use occluview_align::{MaskEdit, Rigid};

    let mut app = test_app("align-stroke-drops-the-map");
    let mut scene = named_scene("lower", 0.0);
    let fixed = scene.meshes()[0].id();
    let layer = push_named_layer(&mut scene, "upper", 5.0);
    app.workspace.scenes[0].document.scene = Some(scene.into());
    app.workspace.scenes[0].tools.align.brush.set_armed(true);
    app.workspace.scenes[0].tools.align.tool.arm();
    app.workspace.scenes[0]
        .tools
        .align
        .tool
        .imply_pair(&[layer, fixed]);
    assert!(
        app.workspace.scenes[0].tools.align.tool.can_measure(),
        "the pair has to be measurable, or a measurement could not be started anyway"
    );
    app.workspace.scenes[0].tools.align.settings.show_deviation = true;
    app.active_context()
        .expect("live test scene")
        .mark_fitted_for_tests();
    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(layer, vec![[3, 4, 5, 255]; 3], AlignOverlay::Map),
        "a map is up before the stroke, or this proves nothing"
    );

    // One dab opens a stroke, and the map then describes a stale comparison.
    let entry = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer)
        .expect("the moving layer")
        .clone();
    let positions: Vec<f32> = entry
        .mesh
        .vertices()
        .iter()
        .flat_map(|vertex| vertex.position)
        .collect();
    let marked = MarkedMesh {
        positions: &positions,
        pose: Rigid::from_affine(&entry.transform).expect("an identity pose is rigid"),
        vertex_count: entry.mesh.vertices().len(),
        geometry: entry.mesh.geometry_id(),
    };
    let changed = app.workspace.scenes[0].tools.align.markings.dab(
        AlignSide::Moving,
        &marked,
        &MaskEdit {
            center: DVec3::ZERO,
            radius_mm: 10.0,
            erase: false,
        },
    );
    assert!(changed > 0, "the dab has to mark something");

    // The release frame uses the same focus/input context as the workspace.
    let ctx = app.ui.repaint_ctx.clone();
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(400.0, 400.0),
        )),
        ..Default::default()
    };
    let mut owned = false;
    ctx.run_ui(raw, |ui| {
        let ctx = ui.ctx().clone();
        let response = ui.allocate_response(ui.available_size(), egui::Sense::click());
        owned = app
            .active_context()
            .expect("live test scene")
            .handle_align_brush(&response, &ctx);
    })
    .drop_without_applying_deltas();

    assert!(owned, "the armed brush owns the release frame");
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing,
        "the map drawn before the stroke is gone"
    );
    assert!(!app
        .active_context()
        .expect("live test scene")
        .align_overlay_is_up());
    assert!(
        !app.workspace.scenes[0].tools.align.settings.show_deviation,
        "the toggle must not keep claiming a map is visible"
    );
    assert!(
        app.workspace.scenes[0].tools.align.fitted.is_none(),
        "the fit the map described is revoked with it"
    );
    assert!(
        app.workspace.scenes[0].tools.align.markings.any(),
        "the operator's markings survive the map's removal"
    );
    assert!(
        app.workspace.scenes[0].tools.align.worker.is_none(),
        "a stroke must never start a measurement: a worker here would mean \
         one was submitted"
    );
}
