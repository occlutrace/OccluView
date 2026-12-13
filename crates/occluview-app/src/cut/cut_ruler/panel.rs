use eframe::egui;
use glam::Vec3;
use occluview_core::SceneMeshId;
use occluview_mesh_edit::scene::SceneSection;

use super::model::{CutRuler, SliceBasis, SliceCam, SlicePlaneMap};
use crate::cut::cut_geometry::snap_to_contour;
use crate::{cut::probe_section, ui::ui_theme};

/// Square so both axes share one mm-per-pixel scale.
const MAX_IMAGE_SIDE_PX: f32 = 300.0;
const IMAGE_SIDE_VIEWPORT_FRACTION: f32 = 0.40;
const MIN_IMAGE_SIDE_PX: f32 = 170.0;
const CHROME_GAP_PX: f32 = 8.0;
const PANEL_PAD_PX: f32 = 6.0;
const PANEL_HEADER_PX: f32 = 22.0;
const PANEL_FOOTER_PX: f32 = 15.0;
const PANEL_MARGIN_PX: f32 = 14.0;
const PANEL_BOTTOM_GAP_PX: f32 = 16.0;

const SECTION_LINE_PX: f32 = 1.5;
/// Magnet snap radius in panel pixels, constant on screen.
const SNAP_RADIUS_PX: f32 = 8.0;

/// Whether the panel draws contours or the shaded slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum SectionDisplay {
    #[default]
    Lines,
    Mesh,
}

/// Two-point distance or one-click in-slice wall thickness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum SliceMeasureMode {
    #[default]
    Distance,
    Thickness,
}

/// What the panel draws this frame; `section` also drives magnet snapping.
pub(crate) struct SectionRender<'a, F> {
    pub(crate) mode: SectionDisplay,
    pub(crate) measure_mode: SliceMeasureMode,
    pub(crate) magnet: bool,
    pub(crate) texture: Option<&'a egui::TextureHandle>,
    pub(crate) section: Option<&'a SceneSection>,
    pub(crate) color_for: F,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SectionPanelOut {
    pub(crate) consumed: bool,
    pub(crate) mode: SectionDisplay,
    pub(crate) measure_mode: SliceMeasureMode,
    pub(crate) magnet: bool,
    pub(crate) pan_delta: Vec3,
    pub(crate) panned: bool,
    pub(crate) command: SectionPanelCommand,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SectionPanelCommand {
    #[default]
    None,
    Close,
}

struct PanelGesture {
    pan_delta: Vec3,
    panned: bool,
    consumed: bool,
}

/// Inputs one click needs to place a measurement.
struct RulerPlacement<'a> {
    cam: SliceCam,
    measure_mode: SliceMeasureMode,
    magnet: bool,
    section: Option<&'a SceneSection>,
}

/// The docked panel rect, or `None` when it cannot fit clear of the chrome.
pub(crate) fn section_panel_rect(viewport_rect: egui::Rect) -> Option<egui::Rect> {
    let chrome_h = PANEL_HEADER_PX + PANEL_FOOTER_PX + PANEL_PAD_PX * 2.0;
    // Painter and pointer adapter share this rect, so they cannot drift.
    let top_reserve = viewport_rect.top()
        + crate::viewer::axis_gizmo::AXIS_GIZMO_LIFT_RESERVE_PX.max(CHROME_GAP_PX);
    // Budget from the bottom edge: `top_reserve` already includes the top offset.
    let side_by_height = viewport_rect.bottom() - PANEL_BOTTOM_GAP_PX - chrome_h - top_reserve;
    // Keep clear of the bottom-left status pill.
    let pill_right = crate::ui::app_chrome::status_overlay_rect(viewport_rect).right();
    let side_by_width =
        viewport_rect.right() - PANEL_MARGIN_PX - PANEL_PAD_PX * 2.0 - (pill_right + CHROME_GAP_PX);
    let proportional =
        IMAGE_SIDE_VIEWPORT_FRACTION * viewport_rect.height().min(viewport_rect.width());
    let side = MAX_IMAGE_SIDE_PX
        .min(proportional)
        .min(side_by_height)
        .min(side_by_width);
    if side < MIN_IMAGE_SIDE_PX {
        return None;
    }
    let width = side + PANEL_PAD_PX * 2.0;
    let height = chrome_h + side;
    Some(egui::Rect::from_min_size(
        egui::pos2(
            viewport_rect.right() - PANEL_MARGIN_PX - width,
            viewport_rect.bottom() - PANEL_BOTTOM_GAP_PX - height,
        ),
        egui::vec2(width, height),
    ))
}

/// The image sub-rect for a viewport, or `None` when the panel does not fit.
pub(crate) fn section_image_rect_for(viewport_rect: egui::Rect) -> Option<egui::Rect> {
    section_panel_rect(viewport_rect).map(section_image_rect)
}

/// Whether the pointer is inside the docked panel.
pub(crate) fn section_panel_contains(viewport_rect: egui::Rect, pos: egui::Pos2) -> bool {
    section_panel_rect(viewport_rect).is_some_and(|rect| rect.contains(pos))
}

fn section_image_rect(panel_rect: egui::Rect) -> egui::Rect {
    let side = panel_rect.width() - PANEL_PAD_PX * 2.0;
    egui::Rect::from_min_size(
        egui::pos2(
            panel_rect.left() + PANEL_PAD_PX,
            panel_rect.top() + PANEL_PAD_PX + PANEL_HEADER_PX,
        ),
        egui::vec2(side, side),
    )
}

/// Draw the Section panel and handle its frame of pointer input.
#[cfg(test)]
#[expect(clippy::too_many_arguments)]
pub(crate) fn show_section_panel<F>(
    ui: &mut egui::Ui,
    viewport_rect: egui::Rect,
    cam: SliceCam,
    ruler: &mut CutRuler,
    render: SectionRender<'_, F>,
    locale: &crate::i18n::LocaleManager,
) -> SectionPanelOut
where
    F: Fn(SceneMeshId) -> egui::Color32,
{
    show_section_panel_with_basis(
        ui,
        viewport_rect,
        cam,
        SliceBasis::from_normal(cam.normal),
        ruler,
        render,
        locale,
    )
}

/// Draw the panel using the viewport's in-plane orientation.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show_section_panel_with_basis<F>(
    ui: &mut egui::Ui,
    viewport_rect: egui::Rect,
    cam: SliceCam,
    basis: SliceBasis,
    ruler: &mut CutRuler,
    render: SectionRender<'_, F>,
    locale: &crate::i18n::LocaleManager,
) -> SectionPanelOut
where
    F: Fn(SceneMeshId) -> egui::Color32,
{
    let mut out = SectionPanelOut {
        consumed: false,
        mode: render.mode,
        measure_mode: render.measure_mode,
        magnet: render.magnet,
        pan_delta: Vec3::ZERO,
        panned: false,
        command: SectionPanelCommand::None,
    };
    let Some(panel_rect) = section_panel_rect(viewport_rect) else {
        return out;
    };
    let image_rect = section_image_rect(panel_rect);
    draw_panel_frame(ui.painter(), panel_rect);
    let header = draw_section_header(ui, panel_rect, &out, locale);
    out.mode = header.mode;
    out.measure_mode = header.measure_mode;
    out.magnet = header.magnet;
    out.command = header.command;

    // Interaction first, so a pan can shift the drawn view the same frame.
    let placement = RulerPlacement {
        cam,
        measure_mode: render.measure_mode,
        magnet: render.magnet,
        section: render.section,
    };
    let gesture = handle_panel_gesture(ui, image_rect, ruler, placement, basis);
    out.pan_delta = gesture.pan_delta;
    out.panned = gesture.panned;

    // Lines pans the vector view now; Mesh re-renders next frame, so its map stays unshifted.
    let draw_cam = if matches!(render.mode, SectionDisplay::Lines) {
        SliceCam {
            focus: cam.focus + gesture.pan_delta,
            ..cam
        }
    } else {
        cam
    };
    let draw_map = SlicePlaneMap::new_with_basis(draw_cam, image_rect, basis);
    let has_content = match render.mode {
        SectionDisplay::Mesh => {
            draw_slice_texture(&ui.painter_at(image_rect), image_rect, render.texture)
        }
        SectionDisplay::Lines => draw_section_lines(
            &ui.painter_at(image_rect),
            &draw_map,
            render.section,
            &render.color_for,
        ),
    };
    if !has_content {
        draw_empty_state(ui.painter(), image_rect, locale);
    }
    let number_format = locale.number_format();
    ruler.draw(&ui.painter_at(image_rect), &draw_map, number_format);
    draw_section_footer(ui.painter(), panel_rect, render.measure_mode, locale);

    out.consumed =
        header.consumed || gesture.consumed || out.panned || ui.rect_contains_pointer(panel_rect);
    out
}

fn draw_panel_frame(painter: &egui::Painter, panel_rect: egui::Rect) {
    painter.rect_filled(panel_rect, 8.0, ui_theme::ThemeTokens::from_painter(painter).panel_fill());
    painter.rect_stroke(
        panel_rect,
        8.0,
        egui::Stroke::new(1.0_f32, ui_theme::ThemeTokens::from_painter(painter).panel_stroke()),
        egui::StrokeKind::Middle,
    );
    let header_baseline = panel_rect.top() + PANEL_PAD_PX + PANEL_HEADER_PX;
    painter.line_segment(
        [
            egui::pos2(panel_rect.left() + 6.0, header_baseline),
            egui::pos2(panel_rect.right() - 6.0, header_baseline),
        ],
        egui::Stroke::new(1.0_f32, ui_theme::ThemeTokens::from_painter(painter).hairline()),
    );
}

/// The header toggles' resolved state for one frame.
struct HeaderOut {
    mode: SectionDisplay,
    measure_mode: SliceMeasureMode,
    magnet: bool,
    consumed: bool,
    command: SectionPanelCommand,
}

/// Draw the header toggles and return their resolved state.
fn draw_section_header(
    ui: &mut egui::Ui,
    panel_rect: egui::Rect,
    current: &SectionPanelOut,
    locale: &crate::i18n::LocaleManager,
) -> HeaderOut {
    let header_rect = egui::Rect::from_min_size(
        egui::pos2(
            panel_rect.left() + PANEL_PAD_PX,
            panel_rect.top() + PANEL_PAD_PX,
        ),
        egui::vec2(panel_rect.width() - PANEL_PAD_PX * 2.0, PANEL_HEADER_PX),
    );
    let mut out = HeaderOut {
        mode: current.mode,
        measure_mode: current.measure_mode,
        magnet: current.magnet,
        consumed: false,
        command: SectionPanelCommand::None,
    };
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(header_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let lines = ui.selectable_label(
                matches!(current.mode, SectionDisplay::Lines),
                locale.tr(crate::i18n::message_id!("cut-lines")).as_str(),
            );
            if lines.clicked() {
                out.mode = SectionDisplay::Lines;
            }
            let mesh = ui.selectable_label(
                matches!(current.mode, SectionDisplay::Mesh),
                locale.tr(crate::i18n::message_id!("cut-mesh")).as_str(),
            );
            if mesh.clicked() {
                out.mode = SectionDisplay::Mesh;
            }
            ui.separator();
            let dist = ui
                .selectable_label(
                    matches!(current.measure_mode, SliceMeasureMode::Distance),
                    locale.tr(crate::i18n::message_id!("cut-dist")).as_str(),
                )
                .on_hover_text(locale.tr(crate::i18n::message_id!("cut-dist-hint")));
            if dist.clicked() {
                out.measure_mode = SliceMeasureMode::Distance;
            }
            let thick = ui
                .selectable_label(
                    matches!(current.measure_mode, SliceMeasureMode::Thickness),
                    locale.tr(crate::i18n::message_id!("cut-thick")).as_str(),
                )
                .on_hover_text(locale.tr(crate::i18n::message_id!("cut-thick-hint")));
            if thick.clicked() {
                out.measure_mode = SliceMeasureMode::Thickness;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (close_hovered, close_clicked) = draw_close_button(ui, locale);
                if close_clicked {
                    out.command = SectionPanelCommand::Close;
                }
                let snap = ui
                    .selectable_label(
                        current.magnet,
                        locale.tr(crate::i18n::message_id!("cut-snap")).as_str(),
                    )
                    .on_hover_text(locale.tr(crate::i18n::message_id!("cut-snap-hint")));
                if snap.clicked() {
                    out.magnet = !current.magnet;
                }
                out.consumed |= close_hovered || close_clicked || snap.hovered() || snap.clicked();
            });
            out.consumed |= lines.hovered()
                || mesh.hovered()
                || dist.hovered()
                || thick.hovered()
                || lines.clicked()
                || mesh.clicked()
                || dist.clicked()
                || thick.clicked();
        },
    );
    out
}

fn draw_close_button(ui: &mut egui::Ui, locale: &crate::i18n::LocaleManager) -> (bool, bool) {
    let (close_rect, close) = ui.allocate_exact_size(egui::vec2(24.0, 20.0), egui::Sense::click());
    let label = locale.tr(crate::i18n::message_id!("cut-close-section"));
    crate::ui::accessibility::button(&close, &label, true, None);
    let close_hovered = close.hovered();
    crate::ui::icons::paint(
        ui.painter(),
        close_rect,
        crate::ui::icons::AppIcon::Close,
        if close_hovered {
            ui_theme::ThemeTokens::from_ui(ui).text()
        } else {
            ui_theme::ThemeTokens::from_ui(ui).text_weak()
        },
    );
    let close_clicked = close.on_hover_text(label).clicked();
    (close_hovered, close_clicked)
}

/// Drag pans, left-click places a point, a near-static right-click clears.
fn handle_panel_gesture(
    ui: &mut egui::Ui,
    image_rect: egui::Rect,
    ruler: &mut CutRuler,
    placement: RulerPlacement<'_>,
    basis: SliceBasis,
) -> PanelGesture {
    let map = SlicePlaneMap::new_with_basis(placement.cam, image_rect, basis);
    let response = ui.interact(
        image_rect,
        ui.id().with("cut-section-ruler"),
        egui::Sense::click_and_drag(),
    );
    let mut pan_delta = Vec3::ZERO;
    let mut panned = false;
    // egui clears `press_origin` on release, so park the press position here.
    let rmb_press_id = ui.id().with("cut-section-ruler-rmb-press");
    if ui.input(|input| input.pointer.button_pressed(egui::PointerButton::Secondary)) {
        if let Some(press) = ui.input(|input| input.pointer.latest_pos()) {
            ui.ctx()
                .data_mut(|data| data.insert_temp(rmb_press_id, press));
        }
    }
    if response.dragged() {
        if let Some(pointer) = response.interact_pointer_pos() {
            pan_delta = map.pan_delta_for_drag(pointer, response.drag_delta());
            panned = true;
        }
    } else if response.secondary_clicked() {
        // A pan reported as a click must not wipe a measurement.
        const RMB_CLEAR_MAX_MOVE_PX: f32 = 3.0;
        let press = ui
            .ctx()
            .data(|data| data.get_temp::<egui::Pos2>(rmb_press_id));
        ui.ctx()
            .data_mut(|data| data.remove::<egui::Pos2>(rmb_press_id));
        let static_click = press
            .zip(response.interact_pointer_pos())
            .is_some_and(|(origin, release)| (origin - release).length() <= RMB_CLEAR_MAX_MOVE_PX);
        if static_click {
            ruler.clear();
        }
    } else if response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            place_measurement(pos, &map, ruler, &placement);
        }
    }
    PanelGesture {
        pan_delta,
        panned,
        consumed: response.hovered()
            || response.clicked()
            || response.secondary_clicked()
            || panned,
    }
}

/// Apply one click for the active measuring mode.
fn place_measurement(
    click: egui::Pos2,
    map: &SlicePlaneMap,
    ruler: &mut CutRuler,
    placement: &RulerPlacement<'_>,
) {
    match placement.measure_mode {
        SliceMeasureMode::Distance => {
            let world = place_point_world(click, placement.magnet, map, placement.section);
            ruler.place(world, placement.cam);
        }
        SliceMeasureMode::Thickness => {
            let Some(section) = placement.section else {
                return;
            };
            let click_world = map.panel_to_world(click);
            let segments = section_segments(section);
            if let Some(probe) =
                probe_section::slice_wall_thickness(click_world, placement.cam.normal, &segments)
            {
                ruler.set_thickness(probe.entry, probe.exit, probe.thickness_mm, placement.cam);
            }
        }
    }
}

/// Nearest contour point within [`SNAP_RADIUS_PX`] when the magnet is on, else the plane point.
fn place_point_world(
    click: egui::Pos2,
    magnet: bool,
    map: &SlicePlaneMap,
    section: Option<&SceneSection>,
) -> Vec3 {
    if magnet {
        if let Some(section) = section {
            if let Some(snapped) = snap_to_contour(
                click,
                section_segments(section),
                |world| map.world_to_panel(world),
                SNAP_RADIUS_PX,
            ) {
                return snapped;
            }
        }
    }
    map.panel_to_world(click)
}

/// World-space contour segments, including each closed polyline's wrap edge.
fn section_segments(section: &SceneSection) -> Vec<(Vec3, Vec3)> {
    let mut segments = Vec::new();
    for layer in &section.per_layer {
        for polyline in &layer.polylines {
            let points = &polyline.points;
            for pair in points.windows(2) {
                segments.push((pair[0].as_vec3(), pair[1].as_vec3()));
            }
            if polyline.closed && points.len() >= 2 {
                if let (Some(last), Some(first)) = (points.last(), points.first()) {
                    segments.push((last.as_vec3(), first.as_vec3()));
                }
            }
        }
    }
    segments
}

/// Paint the shaded slice texture; returns whether one was painted.
fn draw_slice_texture(
    painter: &egui::Painter,
    image_rect: egui::Rect,
    texture: Option<&egui::TextureHandle>,
) -> bool {
    let Some(texture) = texture else {
        return false;
    };
    painter.image(
        texture.id(),
        image_rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
    true
}

/// Draw contour polylines through `map`, tinted per layer.
fn draw_section_lines<F>(
    painter: &egui::Painter,
    map: &SlicePlaneMap,
    section: Option<&SceneSection>,
    color_for: &F,
) -> bool
where
    F: Fn(SceneMeshId) -> egui::Color32,
{
    let Some(section) = section else {
        return false;
    };
    let mut drawn = false;
    for layer in &section.per_layer {
        let color = color_for(layer.layer_id);
        for polyline in &layer.polylines {
            let mut points: Vec<egui::Pos2> = polyline
                .points
                .iter()
                .map(|p| map.world_to_panel(p.as_vec3()))
                .collect();
            if points.len() < 2 {
                continue;
            }
            if polyline.closed {
                points.push(points[0]);
            }
            painter.add(egui::Shape::line(
                points,
                egui::Stroke::new(SECTION_LINE_PX, color),
            ));
            drawn = true;
        }
    }
    drawn
}

fn draw_empty_state(
    painter: &egui::Painter,
    image_rect: egui::Rect,
    locale: &crate::i18n::LocaleManager,
) {
    painter.text(
        image_rect.center(),
        egui::Align2::CENTER_CENTER,
        locale.tr(crate::i18n::message_id!("cut-empty")),
        egui::FontId::proportional(12.0),
        ui_theme::ThemeTokens::from_painter(painter).text_muted(),
    );
}

/// Measuring hint pinned to the panel's bottom edge.
fn draw_section_footer(
    painter: &egui::Painter,
    panel_rect: egui::Rect,
    measure_mode: SliceMeasureMode,
    locale: &crate::i18n::LocaleManager,
) {
    let hint = match measure_mode {
        SliceMeasureMode::Distance => locale.tr(crate::i18n::message_id!("cut-footer-distance")),
        SliceMeasureMode::Thickness => locale.tr(crate::i18n::message_id!("cut-footer-thickness")),
    };
    painter.text(
        egui::pos2(panel_rect.center().x, panel_rect.bottom() - PANEL_PAD_PX),
        egui::Align2::CENTER_BOTTOM,
        hint,
        egui::FontId::proportional(9.5),
        ui_theme::ThemeTokens::from_painter(painter).text_muted(),
    );
}

#[cfg(test)]
#[path = "mapping_tests.rs"]
mod mapping_tests;
#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
