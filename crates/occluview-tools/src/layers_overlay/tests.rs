use eframe::egui;
use occluview_core::Scene;

use super::{
    LayerContactRows, LayerPanelRequest, LayerSceneTab, LayerSceneTabs, current_panel_rect,
    show_panel,
};
use crate::i18n::LocaleManager;
use crate::ui::theme::ThemeTokens;

/// The toggle triangle among `shapes`, by its fill.
fn triangle_fills(shape: &egui::Shape, fills: &mut Vec<egui::Color32>) {
    match shape {
        egui::Shape::Path(path) if path.points.len() == 3 => fills.push(path.fill),
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                triangle_fills(shape, fills);
            }
        }
        _ => {}
    }
}

#[test]
fn the_focused_panel_toggle_keeps_its_triangle_visible() {
    let ctx = egui::Context::default();
    let locale = LocaleManager::for_tests();
    let scene = Scene::new();
    let tab = egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0));
    // egui's own triangle takes this ink, white on the light theme, when its toggle has focus.
    ctx.set_visuals(crate::ui::theme::viewer_visuals(
        crate::settings::ThemePreference::Light,
    ));

    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            focused: true,
            events: vec![tab],
            ..Default::default()
        },
        |ui| {
            show_panel(
                ui,
                LayerPanelRequest {
                    viewport_rect: screen,
                    scene: &scene,
                    paths: &[],
                    active_layer_id: None,
                    focused_layer_id: None,
                    scene_tabs: None,
                    contacts: LayerContactRows {
                        marked: &[],
                        readable: &[],
                    },
                    locale: &locale,
                },
            );
        },
    );
    output.textures_delta.clear();

    let ink = ThemeTokens::from_context(&ctx).text();
    let mut fills = Vec::new();
    for clipped in &output.shapes {
        triangle_fills(&clipped.shape, &mut fills);
    }
    assert_eq!(
        fills,
        [ink],
        "the focused toggle's triangle left the panel ink"
    );
}

#[test]
fn panel_footer_stays_inside_the_panel() {
    let ctx = egui::Context::default();
    let locale = LocaleManager::for_tests();
    let scene = Scene::new();
    let tabs = [LayerSceneTab {
        id: 1,
        name: "Scene",
    }];
    let scene_tabs = LayerSceneTabs {
        scenes: &tabs,
        active_scene_id: 1,
        can_create: true,
    };
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
    let mut changes = None;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            focused: true,
            ..Default::default()
        },
        |ui| {
            changes = Some(show_panel(
                ui,
                LayerPanelRequest {
                    viewport_rect: screen,
                    scene: &scene,
                    paths: &[],
                    active_layer_id: None,
                    focused_layer_id: None,
                    scene_tabs: Some(&scene_tabs),
                    contacts: LayerContactRows {
                        marked: &[],
                        readable: &[],
                    },
                    locale: &locale,
                },
            ));
        },
    );
    output.textures_delta.clear();

    let panel = current_panel_rect(&ctx, screen, scene.meshes().len());
    let changes = changes.expect("show_panel collects its footer changes");
    let (_, tab_rect) = changes
        .scene_tab_rects
        .first()
        .expect("the footer draws its scene tab");
    assert!(
        panel.contains_rect(*tab_rect),
        "scene tab {tab_rect:?} must stay inside the panel rect {panel:?}"
    );
}

/// The first rectangle painted with `fill`, looking inside grouped shapes such as a frame
/// with its shadow.
fn filled_rect(shape: &egui::Shape, fill: egui::Color32) -> Option<egui::Rect> {
    match shape {
        egui::Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
        egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| filled_rect(shape, fill)),
        _ => None,
    }
}

#[test]
fn panel_frame_stays_inside_the_panel_rect() {
    let ctx = egui::Context::default();
    let locale = LocaleManager::for_tests();
    let scene = Scene::new();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            focused: true,
            ..Default::default()
        },
        |ui| {
            show_panel(
                ui,
                LayerPanelRequest {
                    viewport_rect: screen,
                    scene: &scene,
                    paths: &[],
                    active_layer_id: None,
                    focused_layer_id: None,
                    scene_tabs: None,
                    contacts: LayerContactRows {
                        marked: &[],
                        readable: &[],
                    },
                    locale: &locale,
                },
            );
        },
    );
    output.textures_delta.clear();

    let panel = current_panel_rect(&ctx, screen, scene.meshes().len());
    let fill = ThemeTokens::from_context(&ctx).panel_fill();
    let background = output
        .shapes
        .iter()
        .find_map(|clipped| filled_rect(&clipped.shape, fill))
        .expect("the panel paints its background");
    assert!(
        background.max.x <= panel.max.x + 0.5,
        "panel background {background:?} must stay inside {panel:?}"
    );
}
