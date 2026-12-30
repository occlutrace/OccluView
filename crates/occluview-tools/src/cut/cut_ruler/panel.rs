//! Section panel: slice view, measuring ruler, display controls and panel layout.

use eframe::egui;
use glam::Vec3;
use occluview_core::SceneMeshId;
use occluview_mesh_edit::scene::SceneSection;

use super::model::{CutRuler, SliceBasis, SliceCam, SlicePlaneMap};
use crate::cut::cut_geometry::snap_to_contour;
use crate::settings::UnitDisplay;
use crate::{
    cut::probe_section,
    ui::icons::AppIcon,
    ui::theme::{self, Segment, ThemeTokens, TitleBar},
};

/// A ruler button never narrows below this, in points.
const MIN_BUTTON_WIDTH_PX: f32 = 48.0;
/// Maximum section image edge in points.
const MAX_IMAGE_SIDE_PX: f32 = 300.0;

/// Viewport fraction used to size the section image.
const IMAGE_SIDE_VIEWPORT_FRACTION: f32 = 0.40;

/// Minimum section image edge in points.
const MIN_IMAGE_SIDE_PX: f32 = 170.0;

/// Padding inside the panel body, in points.
const PANEL_PADDING_PX: f32 = theme::metrics::WINDOW_PADDING_PX;

/// Height of the panel title bar, in points.
const PANEL_TITLE_HEIGHT_PX: f32 = theme::metrics::WINDOW_TITLE_BAND_PX;

/// Height of one control row, in points.
const PANEL_ROW_HEIGHT_PX: f32 = theme::metrics::WINDOW_CONTROL_HEIGHT_PX;

/// Gap between panel rows, in points.
const PANEL_ROW_GAP_PX: f32 = theme::metrics::WINDOW_ROW_GAP_PX;

/// Gap between panel control groups, in points.
const PANEL_GROUP_GAP_PX: f32 = theme::metrics::WINDOW_GROUP_GAP_PX;

/// Vertical offset of the image below the panel top, in points.
const PANEL_IMAGE_TOP_PX: f32 = PANEL_TITLE_HEIGHT_PX
    + PANEL_PADDING_PX
    + PANEL_ROW_HEIGHT_PX
    + PANEL_ROW_GAP_PX
    + PANEL_ROW_HEIGHT_PX
    + PANEL_GROUP_GAP_PX;

/// Chrome around the square image, in points.
const PANEL_CHROME_HEIGHT_PX: f32 =
    PANEL_IMAGE_TOP_PX + PANEL_ROW_GAP_PX + PANEL_ROW_HEIGHT_PX + PANEL_PADDING_PX;

/// Margin from the viewport edge to the section panel in points.
const PANEL_MARGIN_PX: f32 = 14.0;

/// Stroke width of section lines in points.
const SECTION_LINE_PX: f32 = 1.5;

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
    let chrome_h = PANEL_CHROME_HEIGHT_PX;
    let top_reserve = viewport_rect.top()
        + crate::viewer::axis_gizmo::AXIS_GIZMO_LIFT_RESERVE_PX.max(theme::metrics::SPACE_M);
    let side_by_height = viewport_rect.bottom() - theme::metrics::SPACE_XL - chrome_h - top_reserve;
    let pill_right = crate::ui::status_row::status_overlay_rect(viewport_rect).right();
    let side_by_width = viewport_rect.right()
        - PANEL_MARGIN_PX
        - PANEL_PADDING_PX * 2.0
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
    let width = side + PANEL_PADDING_PX * 2.0;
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
    let side = panel_rect.width() - PANEL_PADDING_PX * 2.0;
    egui::Rect::from_min_size(
        egui::pos2(
            panel_rect.left() + PANEL_PADDING_PX,
            panel_rect.top() + PANEL_IMAGE_TOP_PX,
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
    let header_consumed = show_panel_chrome(ui, panel_rect, image_rect, &mut out, locale);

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

    out.consumed =
        header_consumed || gesture.consumed || out.panned || ui.rect_contains_pointer(panel_rect);
    out
}

#[expect(
    clippy::too_many_lines,
    reason = "one window is laid out and painted in reading order"
)]
fn show_panel_chrome(
    ui: &mut egui::Ui,
    panel_rect: egui::Rect,
    image_rect: egui::Rect,
    out: &mut SectionPanelOut,
    locale: &crate::i18n::LocaleManager,
) -> bool {
    let tokens = ThemeTokens::from_ui(ui);
    let title = locale.tr(crate::i18n::message_id!("section-panel-title"));
    let close_label = locale.tr(crate::i18n::message_id!("cut-close-section"));
    let hint = match out.measure_mode {
        SliceMeasureMode::Distance => locale.tr(crate::i18n::message_id!("cut-footer-distance")),
        SliceMeasureMode::Thickness => locale.tr(crate::i18n::message_id!("cut-footer-thickness")),
    };
    let lines = locale.tr(crate::i18n::message_id!("cut-lines"));
    let mesh = locale.tr(crate::i18n::message_id!("cut-mesh"));
    let dist = locale.tr(crate::i18n::message_id!("cut-dist"));
    let thick = locale.tr(crate::i18n::message_id!("cut-thick"));
    let dist_hint = locale.tr(crate::i18n::message_id!("cut-dist-hint"));
    let thick_hint = locale.tr(crate::i18n::message_id!("cut-thick-hint"));
    let snap = locale.tr(crate::i18n::message_id!("cut-snap"));
    let snap_hint = locale.tr(crate::i18n::message_id!("cut-snap-hint"));
    let mut consumed = false;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(panel_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| {
            theme::window_frame(tokens).show(ui, |ui| {
                ui.set_min_size(panel_rect.size());
                ui.set_max_size(panel_rect.size());
                let title_rect = egui::Rect::from_min_size(
                    panel_rect.min,
                    egui::vec2(panel_rect.width(), PANEL_TITLE_HEIGHT_PX),
                );
                let closed = ui
                    .scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(title_rect)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                        |ui| {
                            ui.set_width(title_rect.width());
                            ui.set_height(title_rect.height());
                            theme::title_bar(
                                ui,
                                TitleBar {
                                    title: &title,
                                    icon: None,
                                    close_label: &close_label,
                                    close_enabled: true,
                                    drag: None,
                                    tooltip: Some(&hint),
                                },
                            )
                        },
                    )
                    .inner;
                if closed {
                    out.command = SectionPanelCommand::Close;
                    consumed = true;
                }
                let content_width = (panel_rect.width() - PANEL_PADDING_PX * 2.0).max(1.0);
                let row_top = panel_rect.top() + PANEL_TITLE_HEIGHT_PX + PANEL_PADDING_PX;
                let row1 = egui::Rect::from_min_size(
                    egui::pos2(panel_rect.left() + PANEL_PADDING_PX, row_top),
                    egui::vec2(content_width, PANEL_ROW_HEIGHT_PX),
                );
                let mode_choice = [
                    Segment {
                        icon: Some(AppIcon::SurfaceMode),
                        label: &lines,
                        tooltip: None,
                        enabled: true,
                        active: matches!(out.mode, SectionDisplay::Lines),
                    },
                    Segment {
                        icon: Some(AppIcon::Wireframe),
                        label: &mesh,
                        tooltip: None,
                        enabled: true,
                        active: matches!(out.mode, SectionDisplay::Mesh),
                    },
                ];
                if let Some(index) = segmented_at(ui, row1, &mode_choice) {
                    out.mode = if index == 0 {
                        SectionDisplay::Lines
                    } else {
                        SectionDisplay::Mesh
                    };
                    consumed = true;
                }
                let row2 = egui::Rect::from_min_size(
                    egui::pos2(
                        panel_rect.left() + PANEL_PADDING_PX,
                        row1.bottom() + PANEL_ROW_GAP_PX,
                    ),
                    egui::vec2(content_width, PANEL_ROW_HEIGHT_PX),
                );
                let measure_choice = [
                    Segment {
                        icon: Some(AppIcon::Ruler),
                        label: &dist,
                        tooltip: Some(&dist_hint),
                        enabled: true,
                        active: matches!(out.measure_mode, SliceMeasureMode::Distance),
                    },
                    Segment {
                        icon: Some(AppIcon::Thickness),
                        label: &thick,
                        tooltip: Some(&thick_hint),
                        enabled: true,
                        active: matches!(out.measure_mode, SliceMeasureMode::Thickness),
                    },
                ];
                if let Some(index) = segmented_at(ui, row2, &measure_choice) {
                    out.measure_mode = if index == 0 {
                        SliceMeasureMode::Distance
                    } else {
                        SliceMeasureMode::Thickness
                    };
                    consumed = true;
                }
                let snap_rect = egui::Rect::from_min_size(
                    egui::pos2(
                        panel_rect.left() + PANEL_PADDING_PX,
                        image_rect.bottom() + PANEL_ROW_GAP_PX,
                    ),
                    egui::vec2(content_width, PANEL_ROW_HEIGHT_PX),
                );
                if snap_toggle(ui, snap_rect, &snap, &snap_hint, out.magnet) {
                    out.magnet = !out.magnet;
                    consumed = true;
                }
            });
        },
    );
    consumed
}

fn segmented_at(ui: &mut egui::Ui, rect: egui::Rect, segments: &[Segment<'_>]) -> Option<usize> {
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| {
            ui.set_width(rect.width());
            ui.set_height(rect.height());
            theme::segmented(ui, segments)
        },
    )
    .inner
}

fn snap_toggle(ui: &mut egui::Ui, rect: egui::Rect, label: &str, hint: &str, active: bool) -> bool {
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| {
            ui.set_width(rect.width());
            ui.set_height(rect.height());
            let width =
                theme::button_width(ui, None, label).clamp(MIN_BUTTON_WIDTH_PX, rect.width());
            theme::segment_cell(
                ui,
                egui::vec2(width, PANEL_ROW_HEIGHT_PX),
                &Segment {
                    icon: None,
                    label,
                    tooltip: Some(hint),
                    enabled: true,
                    active,
                },
            )
            .clicked()
        },
    )
    .inner
}

#[cfg(test)]
fn draw_close_button(ui: &mut egui::Ui, locale: &crate::i18n::LocaleManager) -> (bool, bool) {
    let (close_rect, _) = ui.allocate_exact_size(egui::Vec2::splat(22.0), egui::Sense::hover());
    let label = locale.tr(crate::i18n::message_id!("cut-close-section"));
    let close = theme::close_cross(ui, close_rect, &label, true);
    (close.hovered(), close.clicked())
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
        // The first drag frame also carries the movement spent reaching the threshold.
        let delta = if response.drag_started() {
            response.total_drag_delta().unwrap_or_default()
        } else {
            response.drag_delta()
        };
        // A still hold counts as a drag but moves nothing.
        if delta != egui::Vec2::ZERO
            && let Some(pointer) = response.interact_pointer_pos()
        {
            pan_delta = map.pan_delta_for_drag(pointer, delta);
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
        ThemeTokens::from_painter(painter).text_muted(),
    );
}

#[cfg(test)]
mod tests;
