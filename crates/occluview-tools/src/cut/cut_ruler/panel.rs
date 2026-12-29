//! Section panel: slice view, measuring ruler, display controls and panel layout.

use eframe::egui;
use glam::Vec3;
use occluview_core::SceneMeshId;
use occluview_mesh_edit::scene::SceneSection;

use super::model::{CutRuler, SliceBasis, SliceCam, SlicePlaneMap};
use crate::cut::cut_geometry::snap_to_contour;
use crate::settings::UnitDisplay;
use crate::{cut::probe_section, ui::theme};

/// Maximum section image edge in points.
const MAX_IMAGE_SIDE_PX: f32 = 300.0;

/// Viewport fraction used to size the section image.
const IMAGE_SIDE_VIEWPORT_FRACTION: f32 = 0.40;

/// Minimum section image edge in points.
const MIN_IMAGE_SIDE_PX: f32 = 170.0;

/// Header height of the section panel in points.
const PANEL_HEADER_PX: f32 = 22.0;

/// Footer height of the section panel in points.
const PANEL_FOOTER_PX: f32 = 15.0;

/// Margin from the viewport edge to the section panel in points.
const PANEL_MARGIN_PX: f32 = 14.0;

/// Stroke width of section lines in points.
const SECTION_LINE_PX: f32 = 1.5;

/// Height of the section panel close button, in points.
const CLOSE_BUTTON_HEIGHT_PX: f32 = 20.0;

/// Font size of the panel footer hint, in points.
const FOOTER_FONT_PX: f32 = 9.5;

/// Whether the panel draws contours or the shaded slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SectionDisplay {
    /// Section contours drawn as vector lines.
    #[default]
    Lines,
    /// Shaded slice rendered to an offscreen texture.
    Mesh,
}

/// Two-point distance or one-click in-slice wall thickness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SliceMeasureMode {
    /// Two-point distance ruler.
    #[default]
    Distance,
    /// One-click wall thickness through the section.
    Thickness,
}

/// What the panel draws this frame; `section` also drives magnet snapping.
pub struct SectionRender<'a, F> {
    /// How the section image is drawn.
    pub mode: SectionDisplay,
    /// Active measuring mode of the panel.
    pub measure_mode: SliceMeasureMode,
    /// Whether clicks snap to section contours.
    pub magnet: bool,
    /// Offscreen slice texture for Mesh mode.
    pub texture: Option<&'a egui::TextureHandle>,
    /// Section contours and their mesh ids for this frame.
    pub section: Option<&'a SceneSection>,
    /// Per-layer contour color lookup.
    pub color_for: F,
}

/// State and callbacks needed to draw one section panel frame.
pub struct SectionPanelInput<'a, 'b, F> {
    /// Parent UI and painter.
    pub ui: &'a mut egui::Ui,
    /// Viewport rect the panel docks inside.
    pub viewport_rect: egui::Rect,
    /// Slice camera framing for this frame.
    pub cam: SliceCam,
    /// In-plane axes of the section image.
    pub basis: SliceBasis,
    /// Measuring ruler modified by panel clicks and drags.
    pub ruler: &'a mut CutRuler,
    /// Display and content inputs for the panel body.
    pub render: SectionRender<'b, F>,
    /// Locale used for panel labels and hints.
    pub locale: &'b crate::i18n::LocaleManager,
    /// Length unit for ruler readings.
    pub unit: UnitDisplay,
}

/// Result of one section panel frame: consumed input, selected modes and header action.
#[derive(Clone, Copy, Debug)]
pub struct SectionPanelOut {
    /// Whether the panel consumed pointer input this frame.
    pub consumed: bool,
    /// Section display mode selected in the panel.
    pub mode: SectionDisplay,
    /// Slice measurement mode selected in the panel.
    pub measure_mode: SliceMeasureMode,
    /// Whether the slice plane snaps to the magnet plane.
    pub magnet: bool,
    /// Pan delta requested by dragging the panel.
    pub pan_delta: Vec3,
    /// Whether the panel panned this frame.
    pub panned: bool,
    /// Header action requested this frame.
    pub command: SectionPanelCommand,
}

/// Header action requested by the user this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SectionPanelCommand {
    /// No header action.
    #[default]
    None,
    /// Close the section panel.
    Close,
}

struct PanelGesture {
    pan_delta: Vec3,
    panned: bool,
    consumed: bool,
}

struct RulerPlacement<'a> {
    cam: SliceCam,
    measure_mode: SliceMeasureMode,
    magnet: bool,
    section: Option<&'a SceneSection>,
}

/// The docked panel rect, or `None` when it cannot fit clear of the chrome.
pub fn section_panel_rect(viewport_rect: egui::Rect) -> Option<egui::Rect> {
    if !viewport_rect.is_finite() {
        return None;
    }
    let chrome_h = PANEL_HEADER_PX + PANEL_FOOTER_PX + theme::metrics::SPACE_S * 2.0;
    let top_reserve = viewport_rect.top()
        + crate::viewer::axis_gizmo::AXIS_GIZMO_LIFT_RESERVE_PX.max(theme::metrics::SPACE_M);
    let side_by_height = viewport_rect.bottom() - theme::metrics::SPACE_XL - chrome_h - top_reserve;
    let pill_right = crate::ui::status_row::status_overlay_rect(viewport_rect).right();
    let side_by_width = viewport_rect.right()
        - PANEL_MARGIN_PX
        - theme::metrics::SPACE_S * 2.0
        - (pill_right + theme::metrics::SPACE_M);
    let proportional =
        IMAGE_SIDE_VIEWPORT_FRACTION * viewport_rect.height().min(viewport_rect.width());
    let side = MAX_IMAGE_SIDE_PX
        .min(proportional)
        .min(side_by_height)
        .min(side_by_width);
    if side < MIN_IMAGE_SIDE_PX {
        return None;
    }
    let width = side + theme::metrics::SPACE_S * 2.0;
    let height = chrome_h + side;
    Some(egui::Rect::from_min_size(
        egui::pos2(
            viewport_rect.right() - PANEL_MARGIN_PX - width,
            viewport_rect.bottom() - theme::metrics::SPACE_XL - height,
        ),
        egui::vec2(width, height),
    ))
}

/// The image sub-rect for a viewport, or `None` when the panel does not fit.
pub fn section_image_rect_for(viewport_rect: egui::Rect) -> Option<egui::Rect> {
    section_panel_rect(viewport_rect).map(section_image_rect)
}

/// Whether the pointer is inside the docked panel.
pub fn section_panel_contains(viewport_rect: egui::Rect, pos: egui::Pos2) -> bool {
    section_panel_rect(viewport_rect).is_some_and(|rect| rect.contains(pos))
}

fn section_image_rect(panel_rect: egui::Rect) -> egui::Rect {
    let side = panel_rect.width() - theme::metrics::SPACE_S * 2.0;
    egui::Rect::from_min_size(
        egui::pos2(
            panel_rect.left() + theme::metrics::SPACE_S,
            panel_rect.top() + theme::metrics::SPACE_S + PANEL_HEADER_PX,
        ),
        egui::vec2(side, side),
    )
}

/// Draw the panel using the viewport's in-plane orientation.
pub fn show_section_panel_with_basis<F>(input: SectionPanelInput<'_, '_, F>) -> SectionPanelOut
where
    F: Fn(SceneMeshId) -> egui::Color32,
{
    let SectionPanelInput {
        ui,
        viewport_rect,
        cam,
        basis,
        ruler,
        render,
        locale,
        unit,
    } = input;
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

    let placement = RulerPlacement {
        cam,
        measure_mode: render.measure_mode,
        magnet: render.magnet,
        section: render.section,
    };
    let gesture = handle_panel_gesture(ui, image_rect, ruler, placement, basis);
    out.pan_delta = gesture.pan_delta;
    out.panned = gesture.panned;

    // Lines pans the vector view immediately; Mesh re-renders next frame, so its map
    // stays unshifted.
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
    ruler.draw(&ui.painter_at(image_rect), &draw_map, locale, unit);
    draw_section_footer(ui.painter(), panel_rect, render.measure_mode, locale);

    out.consumed =
        header.consumed || gesture.consumed || out.panned || ui.rect_contains_pointer(panel_rect);
    out
}

fn draw_panel_frame(painter: &egui::Painter, panel_rect: egui::Rect) {
    painter.rect_filled(
        panel_rect,
        theme::metrics::RADIUS_FLOATING_PX,
        theme::ThemeTokens::from_painter(painter).panel_fill(),
    );
    painter.rect_stroke(
        panel_rect,
        theme::metrics::RADIUS_FLOATING_PX,
        egui::Stroke::new(
            1.0_f32,
            theme::ThemeTokens::from_painter(painter).panel_stroke(),
        ),
        egui::StrokeKind::Middle,
    );
    let header_baseline = panel_rect.top() + theme::metrics::SPACE_S + PANEL_HEADER_PX;
    painter.line_segment(
        [
            egui::pos2(panel_rect.left() + theme::metrics::SPACE_S, header_baseline),
            egui::pos2(
                panel_rect.right() - theme::metrics::SPACE_S,
                header_baseline,
            ),
        ],
        egui::Stroke::new(
            1.0_f32,
            theme::ThemeTokens::from_painter(painter).hairline(),
        ),
    );
}

struct HeaderOut {
    mode: SectionDisplay,
    measure_mode: SliceMeasureMode,
    magnet: bool,
    consumed: bool,
    command: SectionPanelCommand,
}

fn draw_section_header(
    ui: &mut egui::Ui,
    panel_rect: egui::Rect,
    current: &SectionPanelOut,
    locale: &crate::i18n::LocaleManager,
) -> HeaderOut {
    let pad = theme::metrics::SPACE_S;
    let header_rect = egui::Rect::from_min_size(
        panel_rect.min + egui::vec2(pad, pad),
        egui::vec2(panel_rect.width() - pad * 2.0, PANEL_HEADER_PX),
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
            ui.spacing_mut().item_spacing.x = theme::metrics::SPACE_XS;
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
    let (close_rect, close) = ui.allocate_exact_size(
        egui::vec2(theme::metrics::SPACE_2XL, CLOSE_BUTTON_HEIGHT_PX),
        egui::Sense::click(),
    );
    let label = locale.tr(crate::i18n::message_id!("cut-close-section"));
    crate::ui::accessibility::button(&close, &label, true, None);
    let close_hovered = close.hovered();
    crate::ui::icons::paint(
        ui.painter(),
        close_rect,
        crate::ui::icons::AppIcon::Close,
        if close_hovered {
            theme::ThemeTokens::from_ui(ui).text()
        } else {
            theme::ThemeTokens::from_ui(ui).text_weak()
        },
    );
    theme::paint_focus_ring(
        ui.painter(),
        &close,
        close_rect,
        theme::metrics::RADIUS_CELL_PX,
        theme::ThemeTokens::from_ui(ui).accent(),
    );
    let close_clicked = close.on_hover_text(label).clicked();
    (close_hovered, close_clicked)
}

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
    let rmb_press_id = ui.id().with("cut-section-ruler-rmb-press");
    if ui.input(|input| input.pointer.button_pressed(egui::PointerButton::Secondary))
        && let Some(press) = ui.input(|input| input.pointer.latest_pos())
    {
        ui.ctx()
            .data_mut(|data| data.insert_temp(rmb_press_id, press));
    }
    if response.dragged() {
        if let Some(pointer) = response.interact_pointer_pos() {
            pan_delta = map.pan_delta_for_drag(pointer, response.drag_delta());
            panned = true;
        }
    } else if response.secondary_clicked() {
        // A pan reported as a click must not wipe a measurement.
        /// Maximum pointer movement that still counts as an RMB click, in points.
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
    } else if response.clicked()
        && let Some(pos) = response.interact_pointer_pos()
    {
        place_measurement(pos, &map, ruler, &placement);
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

fn place_point_world(
    click: egui::Pos2,
    magnet: bool,
    map: &SlicePlaneMap,
    section: Option<&SceneSection>,
) -> Vec3 {
    if magnet
        && let Some(section) = section
        && let Some(snapped) = snap_to_contour(
            click,
            section_segments(section),
            |world| map.world_to_panel(world),
            theme::metrics::SPACE_M,
        )
    {
        return snapped;
    }
    map.panel_to_world(click)
}

fn section_segments(section: &SceneSection) -> Vec<(Vec3, Vec3)> {
    let mut segments = Vec::new();
    for layer in &section.per_layer {
        for polyline in &layer.polylines {
            let points = &polyline.points;
            for pair in points.windows(2) {
                segments.push((pair[0].as_vec3(), pair[1].as_vec3()));
            }
            if polyline.closed
                && points.len() >= 2
                && let (Some(last), Some(first)) = (points.last(), points.first())
            {
                segments.push((last.as_vec3(), first.as_vec3()));
            }
        }
    }
    segments
}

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
        egui::FontId::proportional(theme::metrics::FONT_LABEL_PX),
        theme::ThemeTokens::from_painter(painter).text_muted(),
    );
}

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
        egui::pos2(
            panel_rect.center().x,
            panel_rect.bottom() - theme::metrics::SPACE_S,
        ),
        egui::Align2::CENTER_BOTTOM,
        hint,
        egui::FontId::proportional(FOOTER_FONT_PX),
        theme::ThemeTokens::from_painter(painter).text_muted(),
    );
}

#[cfg(test)]
mod tests;
