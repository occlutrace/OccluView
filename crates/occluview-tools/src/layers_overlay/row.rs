//! Custom-painted layer rows with visibility, opacity, tint and remove controls.

use eframe::egui;
use occluview_core::SceneMeshId;

use crate::i18n::{LocaleManager, message_id};
use crate::layer_actions::{
    LAYER_OVERLAY_TINT_PRESETS, LAYER_TINT_PRESETS, LayerContextAction, LayerContextRequest,
    tint_matches,
};
use crate::ui::accessibility;
use crate::ui::icons::{self, AppIcon};
use crate::ui::palette::RGBA_CHANNELS;
use crate::ui::theme::{self, ThemeTokens, metrics, paint_focus_ring};

/// Lowest row opacity shown in the opacity slider.
const OPACITY_MIN: f32 = 0.1;

/// Step of the row opacity slider.
const OPACITY_STEP: f64 = 0.01;

use super::color::color32_from_tint;
use super::layer_menu::{
    LayerMenuColorData, LayerMenuColorDisplay, LayerMenuContacts, LayerMenuContext, LayerMenuMesh,
    LayerMenuTarget, attach_layer_context_menu,
};
use super::layout::{
    LAYER_ROW_CONTROL_HEIGHT_PX, LAYER_ROW_EYE_WIDTH_PX, LAYER_ROW_GAP_PX, LAYER_ROW_HEIGHT_PX,
    LAYER_ROW_REMOVE_GAP_PX, LAYER_ROW_REMOVE_WIDTH_PX, LAYER_ROW_SLIDER_WIDTH_PX,
    LAYER_ROW_TINT_WIDTH_PX, layer_name_width,
};
use super::{LayerOverlaySceneAction, LayerSceneTabs};

pub(super) struct LayerRowIds<'a> {
    pub(super) index: usize,
    pub(super) layer_id: SceneMeshId,
    pub(super) label: &'a str,
    pub(super) hover: Option<&'a str>,
    /// Layer currently open in the mesh editor.
    pub(super) active: bool,
    /// Generic Layers focus, separate from editor ownership.
    pub(super) focused: bool,
}

pub(super) struct LayerRowInteraction {
    pub(super) edit: Option<LayerRowChange>,
    pub(super) focused_layer_id: Option<SceneMeshId>,
    pub(super) drag_started: bool,
}

#[derive(Clone, Copy)]
pub(super) struct LayerRowMeshState {
    pub(super) wireframe: bool,
    pub(super) face_editable: bool,
    pub(super) can_export: bool,
}

#[derive(Clone, Copy)]
pub(super) struct LayerRowColorDisplay {
    pub(super) show_vertex_colors: bool,
    pub(super) show_texture: bool,
}

#[derive(Clone, Copy)]
pub(super) struct LayerRowColorData {
    pub(super) has_color_data: bool,
    pub(super) has_texture: bool,
}

#[derive(Clone, Copy)]
pub(super) struct LayerRowContacts {
    pub(super) marked: bool,
    pub(super) can_read: bool,
}

#[derive(Clone, Copy)]
pub(super) struct LayerRowView {
    pub(super) visible: bool,
    pub(super) opacity: f32,
    pub(super) tint: [f32; RGBA_CHANNELS],
    pub(super) mesh: LayerRowMeshState,
    pub(super) color_display: LayerRowColorDisplay,
    pub(super) color_data: LayerRowColorData,
    pub(super) contacts: LayerRowContacts,
    pub(super) unverified_units_extent: Option<f32>,
}

/// Static inputs for one row: geometry, view state, ids, scene tabs, locale.
pub(super) struct LayerRowParams<'a> {
    pub(super) row_width: f32,
    pub(super) state: LayerRowView,
    pub(super) ids: LayerRowIds<'a>,
    pub(super) scene_tabs: Option<&'a LayerSceneTabs<'a>>,
    pub(super) locale: &'a LocaleManager,
}

/// Mutable outputs collected while drawing one row.
pub(super) struct LayerRowSink<'a> {
    pub(super) context_request: &'a mut Option<LayerContextRequest>,
    pub(super) scene_action: &'a mut Option<LayerOverlaySceneAction>,
}

/// Edited visibility, opacity, and tint for the mesh at `index`.
#[derive(Clone, Copy)]
pub struct LayerRowChange {
    /// Scene index of the edited mesh.
    pub index: usize,
    /// Requested visibility of the layer.
    pub visible: bool,
    /// Requested opacity of the layer.
    pub opacity: f32,
    /// Requested tint as RGBA channels.
    pub tint: [f32; RGBA_CHANNELS],
    /// Tint came from a swatch click this frame, not an opacity drag or a visibility
    /// toggle. The apply side keys its color overrides on this.
    pub tint_clicked: bool,
}

struct RowEditState {
    visible: bool,
    opacity: f32,
    tint: [f32; RGBA_CHANNELS],
    tint_clicked: bool,
    changed: bool,
}

struct RowPaintState {
    active: bool,
    focused: bool,
    hovered: bool,
}

/// Draw one layer row and collect its material edit, focus click, and drag start.
pub(super) fn show_layer_row(
    ui: &mut egui::Ui,
    params: LayerRowParams<'_>,
    sink: &mut LayerRowSink<'_>,
) -> LayerRowInteraction {
    let tokens = ThemeTokens::from_ui(ui);
    let row_width = params.row_width.max(0.0);
    let row_size = egui::vec2(
        row_width,
        LAYER_ROW_HEIGHT_PX - metrics::LAYER_ROW_VERTICAL_INSET_PX,
    );
    // Painted before the controls so they render on top.
    let row_rect = egui::Rect::from_min_size(ui.cursor().min, row_size);
    paint_row_background(
        ui,
        row_rect,
        RowPaintState {
            active: params.ids.active,
            focused: params.ids.focused,
            hovered: ui.rect_contains_pointer(row_rect),
        },
        tokens,
    );

    // Catch-all under the controls: a right-click in the gaps opens the layer menu.
    let row_hit = ui.interact(
        row_rect,
        ui.id().with(("layer-row-background", params.ids.layer_id)),
        egui::Sense::click(),
    );
    let row_actions_label = format!(
        "{}: {}",
        params.locale.tr(message_id!("layers-title")),
        params.ids.label
    );
    accessibility::button(&row_hit, &row_actions_label, true, None);
    paint_focus_ring(
        ui.painter(),
        &row_hit,
        row_rect,
        metrics::RADIUS_CELL_PX,
        tokens.accent(),
    );

    let mut edit = RowEditState {
        visible: params.state.visible,
        opacity: params.state.opacity,
        tint: params.state.tint,
        tint_clicked: false,
        changed: false,
    };
    let mut focused_layer_id = None;
    let mut drag_started = false;
    ui.allocate_ui_with_layout(
        row_size,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(row_width);
            ui.set_max_width(row_width);
            // Gaps are added explicitly; the gap before the remove control is the smallest.
            ui.spacing_mut().item_spacing.x = 0.0;
            show_eye_control(ui, &params, tokens, &mut edit, &mut *sink);
            let (focused, dragging) =
                show_label_control(ui, &params, edit.visible, row_rect, &mut *sink);
            focused_layer_id = focused;
            drag_started = dragging;
            show_opacity_control(ui, &params, &mut edit, &mut *sink);
            show_tint_control(ui, &params, &mut edit, &mut *sink);
            show_remove_control(ui, &params, tokens, edit.visible, &mut *sink);
        },
    );
    attach_row_menu(row_hit, edit.visible, &params, sink, Some(row_rect));

    LayerRowInteraction {
        edit: edit.changed.then_some(LayerRowChange {
            index: params.ids.index,
            visible: edit.visible,
            opacity: edit.opacity,
            tint: edit.tint,
            tint_clicked: edit.tint_clicked,
        }),
        focused_layer_id,
        drag_started,
    }
}

fn paint_row_background(
    ui: &mut egui::Ui,
    row_rect: egui::Rect,
    state: RowPaintState,
    tokens: ThemeTokens,
) {
    let radius = metrics::LAYER_ROW_RADIUS_PX;
    if state.active {
        ui.painter()
            .rect_filled(row_rect, radius, tokens.row_active_fill());
        ui.painter().rect_filled(
            egui::Rect::from_min_max(
                row_rect.min,
                egui::pos2(
                    row_rect.min.x + metrics::LAYER_ROW_ACCENT_WIDTH_PX,
                    row_rect.max.y,
                ),
            ),
            metrics::LAYER_ROW_ACCENT_RADIUS_PX,
            tokens.accent(),
        );
    } else if state.focused {
        ui.painter()
            .rect_filled(row_rect, radius, tokens.row_hover_fill());
        ui.painter().rect_stroke(
            row_rect.shrink(metrics::FOCUS_INSET_PX),
            radius,
            egui::Stroke::new(1.0, tokens.accent()),
            egui::StrokeKind::Middle,
        );
    } else if state.hovered {
        ui.painter()
            .rect_filled(row_rect, radius, tokens.row_hover_fill());
    }
}

fn layer_menu_target(
    state: &LayerRowView,
    ids: &LayerRowIds<'_>,
    visible: bool,
) -> LayerMenuTarget {
    LayerMenuTarget {
        label: ids.label.to_string(),
        index: ids.index,
        layer_id: ids.layer_id,
        visible,
        mesh: LayerMenuMesh {
            wireframe: state.mesh.wireframe,
            face_editable: state.mesh.face_editable,
            can_export: state.mesh.can_export,
        },
        color_display: LayerMenuColorDisplay {
            vertex_colors: state.color_display.show_vertex_colors,
            texture: state.color_display.show_texture,
        },
        color_data: LayerMenuColorData {
            colors: state.color_data.has_color_data,
            texture: state.color_data.has_texture,
        },
        contacts: LayerMenuContacts {
            marked: state.contacts.marked,
            readable: state.contacts.can_read,
        },
        unverified_units_extent: state.unverified_units_extent,
    }
}

fn attach_row_menu(
    response: egui::Response,
    visible: bool,
    params: &LayerRowParams<'_>,
    sink: &mut LayerRowSink<'_>,
    keyboard_anchor: Option<egui::Rect>,
) {
    let target = layer_menu_target(&params.state, &params.ids, visible);
    attach_layer_context_menu(
        response,
        &target,
        LayerMenuContext {
            context_request: &mut *sink.context_request,
            scene_tabs: params.scene_tabs,
            scene_action: &mut *sink.scene_action,
            locale: params.locale,
            keyboard_anchor,
        },
    );
}

fn show_eye_control(
    ui: &mut egui::Ui,
    params: &LayerRowParams<'_>,
    tokens: ThemeTokens,
    edit: &mut RowEditState,
    sink: &mut LayerRowSink<'_>,
) {
    let visible = edit.visible;
    let (eye_rect, eye_response) = ui.allocate_exact_size(
        egui::vec2(LAYER_ROW_EYE_WIDTH_PX, LAYER_ROW_CONTROL_HEIGHT_PX),
        egui::Sense::click(),
    );
    icons::paint(
        ui.painter(),
        eye_rect,
        if visible {
            AppIcon::Eye
        } else {
            AppIcon::EyeOff
        },
        if visible {
            tokens.text()
        } else {
            tokens.text_muted()
        },
    );
    paint_focus_ring(
        ui.painter(),
        &eye_response,
        eye_rect,
        metrics::RADIUS_CELL_PX,
        tokens.accent(),
    );
    let eye_hint = if visible {
        params.locale.tr(message_id!("layers-row-hide"))
    } else {
        params.locale.tr(message_id!("layers-row-show"))
    };
    let eye_label = format!("{eye_hint}: {}", params.ids.label);
    accessibility::button(&eye_response, &eye_label, true, Some(visible));
    let eye_response = eye_response.on_hover_text(eye_hint);
    if eye_response.clicked() {
        edit.visible = !visible;
        edit.changed = true;
    }
    attach_row_menu(
        eye_response,
        edit.visible,
        params,
        sink,
        Some(ui.max_rect()),
    );
    ui.add_space(LAYER_ROW_GAP_PX);
}

fn show_label_control(
    ui: &mut egui::Ui,
    params: &LayerRowParams<'_>,
    visible: bool,
    keyboard_anchor: egui::Rect,
    sink: &mut LayerRowSink<'_>,
) -> (Option<SceneMeshId>, bool) {
    let tokens = ThemeTokens::from_ui(ui);
    let warning_width = if params.state.unverified_units_extent.is_some() {
        metrics::LAYER_ROW_WARNING_WIDTH_PX
    } else {
        0.0
    };
    if warning_width > 0.0 {
        ui.add_sized(
            [warning_width, LAYER_ROW_CONTROL_HEIGHT_PX],
            egui::Label::new(egui::RichText::new("?").color(tokens.warning())),
        )
        .on_hover_text(params.locale.tr(message_id!("layer-units-unverified")));
    }
    let label_width = (layer_name_width(params.row_width) - warning_width).max(0.0);
    let label = egui::Label::new(
        egui::RichText::new(params.ids.label)
            .color(tokens.text())
            .size(metrics::FONT_BODY_PX),
    )
    .truncate()
    // The name is a drag handle; text selection would swallow the drag.
    .selectable(false)
    .sense(if params.scene_tabs.is_some() {
        egui::Sense::click_and_drag()
    } else {
        egui::Sense::click()
    });
    let label_response = ui
        .push_id(("layer-name", params.ids.layer_id), |ui| {
            // Names line up on the left, next to their eyes; the whole column stays
            // clickable.
            ui.allocate_ui_with_layout(
                egui::vec2(label_width, LAYER_ROW_CONTROL_HEIGHT_PX),
                egui::Layout::left_to_right(egui::Align::Center)
                    .with_main_align(egui::Align::Min)
                    .with_main_justify(true)
                    .with_cross_justify(true),
                |ui| ui.add(label),
            )
            .inner
        })
        .inner;
    let label_response = if params.scene_tabs.is_some() {
        // Drag cursor, so it does not fall back to the arrow mid-drag.
        label_response.on_hover_and_drag_cursor(egui::CursorIcon::Grab)
    } else {
        label_response
    };
    accessibility::button(
        &label_response,
        params.ids.label,
        true,
        Some(params.ids.focused),
    );
    paint_focus_ring(
        ui.painter(),
        &label_response,
        label_response.rect,
        metrics::RADIUS_CELL_PX,
        ThemeTokens::from_ui(ui).accent(),
    );
    let focused_layer_id = label_response.clicked().then_some(params.ids.layer_id);
    // Primary only: a secondary drag would arm a drag with no release.
    let drag_started = label_response.drag_started_by(egui::PointerButton::Primary);
    let label_response = match (params.ids.hover, params.scene_tabs.is_some()) {
        (Some(hover), true) => label_response.on_hover_text(format!(
            "{hover}\n{}",
            params.locale.tr(message_id!("layers-row-drag-hint"))
        )),
        (Some(hover), false) => label_response.on_hover_text(hover),
        (None, _) => label_response,
    };
    attach_row_menu(label_response, visible, params, sink, Some(keyboard_anchor));
    ui.add_space(LAYER_ROW_GAP_PX);
    (focused_layer_id, drag_started)
}

fn show_opacity_control(
    ui: &mut egui::Ui,
    params: &LayerRowParams<'_>,
    edit: &mut RowEditState,
    sink: &mut LayerRowSink<'_>,
) {
    let slider_response = ui
        .add_enabled_ui(edit.visible, |ui| {
            // egui's Slider reads spacing.slider_width and ignores add_sized.
            ui.spacing_mut().slider_width = LAYER_ROW_SLIDER_WIDTH_PX;
            ui.add_sized(
                [LAYER_ROW_SLIDER_WIDTH_PX, LAYER_ROW_CONTROL_HEIGHT_PX],
                egui::Slider::new(&mut edit.opacity, OPACITY_MIN..=1.0)
                    .show_value(false)
                    .step_by(OPACITY_STEP),
            )
        })
        .inner
        .on_hover_text(params.locale.tr(message_id!("layers-row-opacity")));
    let opacity_label = format!(
        "{}: {}",
        params.locale.tr(message_id!("layers-row-opacity")),
        params.ids.label
    );
    accessibility::slider(
        &slider_response,
        &opacity_label,
        edit.visible,
        f64::from(edit.opacity),
    );
    edit.changed |= slider_response.changed();
    attach_row_menu(
        slider_response,
        edit.visible,
        params,
        sink,
        Some(ui.max_rect()),
    );
    ui.add_space(LAYER_ROW_GAP_PX);
}

fn show_tint_control(
    ui: &mut egui::Ui,
    params: &LayerRowParams<'_>,
    edit: &mut RowEditState,
    sink: &mut LayerRowSink<'_>,
) {
    let (swatch_changed, swatch_response) =
        tint_swatch(ui, &params.ids, edit.visible, &mut edit.tint, params.locale);
    if swatch_changed {
        edit.changed = true;
        edit.tint_clicked = true;
    }
    attach_row_menu(
        swatch_response,
        edit.visible,
        params,
        sink,
        Some(ui.max_rect()),
    );
    ui.add_space(LAYER_ROW_REMOVE_GAP_PX);
}

fn show_remove_control(
    ui: &mut egui::Ui,
    params: &LayerRowParams<'_>,
    tokens: ThemeTokens,
    visible: bool,
    sink: &mut LayerRowSink<'_>,
) {
    let (remove_rect, remove_response) = ui.allocate_exact_size(
        egui::vec2(LAYER_ROW_REMOVE_WIDTH_PX, LAYER_ROW_CONTROL_HEIGHT_PX),
        egui::Sense::click(),
    );
    icons::paint(
        ui.painter(),
        remove_rect,
        AppIcon::Close,
        if remove_response.hovered() {
            tokens.accent()
        } else {
            tokens.text_muted()
        },
    );
    paint_focus_ring(
        ui.painter(),
        &remove_response,
        remove_rect,
        metrics::RADIUS_CELL_PX,
        tokens.accent(),
    );
    let remove_label = format!(
        "{}: {}",
        params.locale.tr(message_id!("layers-row-remove")),
        params.ids.label
    );
    accessibility::button(&remove_response, &remove_label, true, None);
    let remove_response =
        remove_response.on_hover_text(params.locale.tr(message_id!("layers-row-remove")));
    if remove_response.clicked() {
        *sink.context_request = Some(LayerContextRequest {
            index: params.ids.index,
            layer_id: params.ids.layer_id,
            action: LayerContextAction::Remove,
        });
    }
    attach_row_menu(remove_response, visible, params, sink, Some(ui.max_rect()));
}

/// Swatches in one palette row.
const TINT_COLUMNS: usize = 5;

/// One palette swatch; its name is the tooltip and the accessible label.
fn tint_cell(
    ui: &mut egui::Ui,
    color: [f32; RGBA_CHANNELS],
    name: &str,
    current: bool,
) -> egui::Response {
    let tokens = ThemeTokens::from_ui(ui);
    let stroke = if current {
        egui::Stroke::new(2.5_f32, tokens.text())
    } else {
        egui::Stroke::new(1.0_f32, tokens.hairline())
    };
    let cell = egui::Button::new("")
        .fill(color32_from_tint(color))
        .stroke(stroke)
        .corner_radius(metrics::TINT_SWATCH_RADIUS_PX);
    let response = ui.add_sized(
        egui::Vec2::splat(metrics::TINT_SWATCH_SIZE_PX),
        theme::RingedButton::around(cell),
    );
    accessibility::button(&response, name, true, Some(current));
    response.on_hover_text(name)
}

/// A color swatch opening a named palette popup. Returns whether a preset was
/// picked plus the swatch response, so the caller can attach the context menu.
fn tint_swatch(
    ui: &mut egui::Ui,
    view: &LayerRowIds<'_>,
    enabled: bool,
    tint: &mut [f32; RGBA_CHANNELS],
    locale: &LocaleManager,
) -> (bool, egui::Response) {
    let tokens = ThemeTokens::from_ui(ui);
    let mut changed = false;
    let swatch = egui::Button::new("")
        .fill(color32_from_tint(*tint))
        .stroke(egui::Stroke::new(1.0_f32, tokens.panel_stroke()));
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            ui.add_sized(
                [LAYER_ROW_TINT_WIDTH_PX, LAYER_ROW_CONTROL_HEIGHT_PX],
                theme::RingedButton::around(swatch),
            )
        })
        .inner;
    let tint_label = format!("{}: {}", locale.tr(message_id!("tint-choose")), view.label);
    accessibility::button(&response, &tint_label, enabled, None);
    let response = response.on_hover_text(locale.tr(message_id!("tint-choose")));

    let popup_id = ui.make_persistent_id(("layer_tint_palette", view.layer_id));
    egui::Popup::from_toggle_button_response(&response)
        .id(popup_id)
        .sense(theme::SURFACE_SENSE)
        .align(egui::RectAlign::BOTTOM_START)
        .align_alternatives(&[])
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(metrics::TINT_PALETTE_WIDTH_PX);
            // Bounded and scrolling, so a row near the window edge stays usable.
            egui::ScrollArea::vertical()
                .max_height(metrics::TINT_PALETTE_MAX_HEIGHT_PX)
                // The popup remembers its first height; without this the last row is cut.
                .min_scrolled_height(metrics::TINT_PALETTE_MAX_HEIGHT_PX)
                .show(ui, |ui| {
                    // Two groups: the model shades are close neighbors.
                    for (heading_key, presets) in [
                        (
                            message_id!("tint-group-model"),
                            LAYER_TINT_PRESETS.as_slice(),
                        ),
                        (
                            message_id!("tint-group-overlays"),
                            LAYER_OVERLAY_TINT_PRESETS.as_slice(),
                        ),
                    ] {
                        ui.label(
                            egui::RichText::new(locale.tr(heading_key))
                                .color(tokens.text_weak())
                                .size(metrics::FONT_CAPTION_PX),
                        );
                        for row in presets.chunks(TINT_COLUMNS) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = metrics::SPACE_XS;
                                for &(color, label_key) in row {
                                    // The apply side's own comparison, so they cannot disagree.
                                    let is_current = tint_matches(color, *tint);
                                    if tint_cell(ui, color, &locale.tr(label_key), is_current)
                                        .clicked()
                                    {
                                        *tint = color;
                                        changed = true;
                                    }
                                }
                            });
                        }
                    }
                });
        });
    (changed, response)
}

#[cfg(test)]
mod tests;
