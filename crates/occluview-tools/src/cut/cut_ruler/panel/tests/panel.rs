//! Tests for Section panel layout, controls and rendering.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::many_single_char_names,
    clippy::too_many_arguments,
    reason = "panel tests unwrap fixtures and mirror layout geometry parameters"
)]

use occluview_render::slice_view_basis;

use super::super::*;

fn proof_viewport() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 820.0))
}

fn image_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(120.0, 340.0), egui::vec2(300.0, 300.0))
}

fn flat_cam() -> SliceCam {
    SliceCam {
        focus: Vec3::ZERO,
        normal: Vec3::Z,
        half_extent: 12.0,
    }
}

fn press(pos: egui::Pos2) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    }
}

fn release(pos: egui::Pos2) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::default(),
    }
}

/// Runs one Section-panel frame with raw input and returns the outcome.
fn run_panel_frame(
    ctx: &egui::Context,
    vp: egui::Rect,
    events: Vec<egui::Event>,
    ruler: &mut CutRuler,
) -> SectionPanelOut {
    let raw = egui::RawInput {
        screen_rect: Some(vp),
        events,
        ..Default::default()
    };
    let mut captured = None;
    ctx.run_ui(raw, |ui| {
        let locale = crate::i18n::LocaleManager::for_tests();
        let render = SectionRender {
            mode: SectionDisplay::Lines,
            measure_mode: SliceMeasureMode::Distance,
            magnet: false,
            texture: None,
            section: None,
            color_for: |_id: SceneMeshId| theme::ThemeTokens::from_context(ctx).text(),
        };
        let cam = flat_cam();
        captured = Some(show_section_panel_with_basis(SectionPanelInput {
            ui,
            viewport_rect: vp,
            cam,
            basis: SliceBasis::from_normal(cam.normal),
            ruler,
            render,
            locale: &locale,
            unit: UnitDisplay::Millimeters,
        }));
    })
    .drop_without_applying_deltas();
    captured.expect("panel ran")
}

#[test]
fn section_header_close_is_a_full_size_shared_control() {
    let ctx = egui::Context::default();
    let vp = proof_viewport();
    let panel = section_panel_rect(vp).expect("panel fits");
    let close = egui::pos2(
        panel.right() - theme::metrics::SPACE_S - 12.0,
        panel.top() + theme::metrics::SPACE_S + 10.0,
    );
    let mut ruler = CutRuler::default();
    run_panel_frame(&ctx, vp, vec![egui::Event::PointerMoved(close)], &mut ruler);
    run_panel_frame(
        &ctx,
        vp,
        vec![egui::Event::PointerMoved(close), press(close)],
        &mut ruler,
    );
    let outcome = run_panel_frame(
        &ctx,
        vp,
        vec![egui::Event::PointerMoved(close), release(close)],
        &mut ruler,
    );

    assert_eq!(outcome.command, SectionPanelCommand::Close);
    assert!(outcome.consumed);
}

#[test]
fn panel_click_with_small_jitter_places_a_point() {
    let ctx = egui::Context::default();
    let vp = proof_viewport();
    let p = section_image_rect_for(vp).unwrap().center();
    let mut ruler = CutRuler::default();
    // egui hit-tests against the previous frame's widget rects, so warm up first.
    run_panel_frame(&ctx, vp, vec![egui::Event::PointerMoved(p)], &mut ruler);
    run_panel_frame(
        &ctx,
        vp,
        vec![egui::Event::PointerMoved(p), press(p)],
        &mut ruler,
    );
    let jitter = p + egui::vec2(2.0, 0.0);
    run_panel_frame(
        &ctx,
        vp,
        vec![egui::Event::PointerMoved(jitter), release(jitter)],
        &mut ruler,
    );
    assert_eq!(
        ruler.anchors().len(),
        1,
        "a 2 px-jitter click must still place a measurement point"
    );
}

#[test]
fn panel_drag_pans_and_places_nothing() {
    let ctx = egui::Context::default();
    let vp = proof_viewport();
    let p = section_image_rect_for(vp).unwrap().center();
    let mut ruler = CutRuler::default();
    run_panel_frame(&ctx, vp, vec![egui::Event::PointerMoved(p)], &mut ruler);
    run_panel_frame(
        &ctx,
        vp,
        vec![egui::Event::PointerMoved(p), press(p)],
        &mut ruler,
    );
    let dragged = p + egui::vec2(40.0, 0.0);
    let out = run_panel_frame(
        &ctx,
        vp,
        vec![egui::Event::PointerMoved(dragged)],
        &mut ruler,
    );
    assert!(out.panned, "a past-threshold drag must pan the section");
    let outside = egui::pos2(20.0, 20.0);
    run_panel_frame(
        &ctx,
        vp,
        vec![egui::Event::PointerMoved(outside), release(outside)],
        &mut ruler,
    );
    assert_eq!(
        ruler.anchors().len(),
        0,
        "a drag (released even outside the panel) must place nothing"
    );
}

/// A cube cut by a tilted plane through the production kernel.
fn proof_section() -> (SceneSection, SliceCam) {
    use occluview_core::{Mesh, Scene, SceneMesh, Vertex};
    use occluview_mesh_edit::scene::SectionPlane;
    let s = 8.0_f32;
    let corner = |x: f32, y: f32, z: f32| Vertex::at(Vec3::new(x * s, y * s, z * s));
    let vertices = vec![
        corner(-1.0, -1.0, -1.0),
        corner(1.0, -1.0, -1.0),
        corner(1.0, 1.0, -1.0),
        corner(-1.0, 1.0, -1.0),
        corner(-1.0, -1.0, 1.0),
        corner(1.0, -1.0, 1.0),
        corner(1.0, 1.0, 1.0),
        corner(-1.0, 1.0, 1.0),
    ];
    let indices = vec![
        0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6, 0, 5, 1, 0, 4, 5, 3, 2, 6, 3, 6, 7, 0, 3, 7, 0, 7, 4,
        1, 5, 6, 1, 6, 2,
    ];
    let mesh = Mesh::new(Some("proof-cube".into()), vertices, indices).expect("cube");
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let normal = Vec3::new(0.5, 0.72, 0.48).normalize();
    let plane = SectionPlane::new(normal, 0.0).expect("plane");
    let section = SceneSection::compute(&scene, plane);
    let cam = SliceCam {
        focus: Vec3::ZERO,
        normal,
        half_extent: 13.0,
    };
    (section, cam)
}

#[test]
fn one_click_thickness_places_a_wall_reading_and_a_second_mode_switch_is_clean() {
    let (section, cam) = proof_section();
    let (_right, up) = slice_view_basis(cam.normal);
    let map = SlicePlaneMap::new(cam, image_rect());
    let mut ruler = CutRuler::default();

    // A click below the hexagon snaps to its lower edge and reads across.
    let click = map.world_to_panel(cam.focus - up * 12.0);
    place_measurement(
        click,
        &map,
        &mut ruler,
        &RulerPlacement {
            cam,
            measure_mode: SliceMeasureMode::Thickness,
            magnet: true,
            section: Some(&section),
        },
    );
    assert!(
        ruler.thickness_reading_mm().is_some(),
        "a contour thickness click must place a wall reading"
    );
    assert!(
        ruler.anchors().is_empty(),
        "thickness is not a distance point"
    );

    for pos in [egui::pos2(200.0, 420.0), egui::pos2(360.0, 520.0)] {
        place_measurement(
            pos,
            &map,
            &mut ruler,
            &RulerPlacement {
                cam,
                measure_mode: SliceMeasureMode::Distance,
                magnet: false,
                section: Some(&section),
            },
        );
    }
    assert!(
        ruler.thickness_reading_mm().is_none(),
        "distance replaced it"
    );
    assert_eq!(ruler.anchors().len(), 2);
}

#[test]
fn thickness_click_with_no_contour_places_nothing() {
    let (section, cam) = proof_section();
    let map = SlicePlaneMap::new(cam, image_rect());
    let mut ruler = CutRuler::default();
    place_measurement(
        map.world_to_panel(cam.focus),
        &map,
        &mut ruler,
        &RulerPlacement {
            cam,
            measure_mode: SliceMeasureMode::Thickness,
            magnet: true,
            section: Some(&SceneSection::default()),
        },
    );
    assert!(ruler.thickness_reading_mm().is_none());
    assert!(ruler.anchors().is_empty());
    // A real contour click proves the empty case is not vacuous.
    let (_r, up) = slice_view_basis(cam.normal);
    place_measurement(
        map.world_to_panel(cam.focus - up * 12.0),
        &map,
        &mut ruler,
        &RulerPlacement {
            cam,
            measure_mode: SliceMeasureMode::Thickness,
            magnet: true,
            section: Some(&section),
        },
    );
    assert!(ruler.thickness_reading_mm().is_some());
}

#[test]
fn focused_close_button_paints_an_accent_focus_ring() {
    let ctx = egui::Context::default();
    let locale = crate::i18n::LocaleManager::for_tests();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(120.0, 60.0),
            )),
            focused: true,
            events: vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ui| {
            let _ = draw_close_button(ui, &locale);
        },
    );
    output.textures_delta.clear();

    let accent = theme::ThemeTokens::from_context(&ctx).accent();
    assert!(
        output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke.color == accent
                    && (rect.stroke.width - theme::metrics::FOCUS_STROKE_PX).abs() <= 0.01
                    && rect.stroke_kind == egui::StrokeKind::Inside
            }
            _ => false,
        }),
        "a focused cut panel close button must paint an accent focus ring inside its rect"
    );
}
