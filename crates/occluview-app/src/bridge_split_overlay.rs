//! Compact Bridge Split controls and separator-disc overlay.

use eframe::egui;
use glam::Vec3;
use occluview_core::Camera;

use crate::app::workspace::id::SceneKey;
use crate::bridge_split::{
    BridgeSplitMode, BridgeSplitToolError, MAX_BRIDGE_SPLIT_KERF_MM, MIN_BRIDGE_SPLIT_KERF_MM,
};
use crate::cut::cut_manipulator::{DiscPose, MAX_DISC_RADIUS_MM, MIN_DISC_RADIUS_MM};
use crate::ui::palette;
use crate::ui::theme;
use crate::viewer::project_world_to_viewport;

/// Width of the Bridge Split control panel in points.
const PANEL_WIDTH: f32 = 224.0;

const RIM_SEGMENTS: u16 = 72;

/// Hover and press transition time for the panel, in seconds.
const PANEL_ANIMATION_S: f32 = 0.05;

/// Digits shown in the millimetre value readouts.
const VALUE_DECIMALS: usize = 2;

/// Step of the kerf slider, in millimeters.
const KERF_SLIDER_STEP_MM: f64 = 0.01;

/// Step of the separator diameter slider, in millimeters.
const DISC_SLIDER_STEP_MM: f64 = 0.25;

/// Opacity of the separator disc fill.
const DISC_FILL_OPACITY: f32 = 0.12;

/// Stroke width of the halo behind each disc rim, in points.
const DISC_RIM_HALO_WIDTH_PX: f32 = 3.8;

/// Stroke width of the dashed disc rim, in points.
const DISC_RIM_STROKE_WIDTH_PX: f32 = 1.5;

/// Opacity of the disc centre marker fill.
const DISC_CENTER_FILL_OPACITY: f32 = 0.35;

/// Stroke width of the disc centre marker, in points.
const DISC_CENTER_STROKE_PX: f32 = 1.2;

/// Threshold below which the plane seed falls back to the Y axis.
const PLANE_SEED_AXIS_THRESHOLD: f32 = 0.9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum BridgeSplitPanelAction {
    SetKerfMm(f32),
    SetDiscRadiusMm(f32),
    Apply,
    Cancel,
}

pub(crate) struct BridgeSplitPanelState<'a> {
    pub(crate) mode: BridgeSplitMode,
    pub(crate) kerf_mm: f32,
    pub(crate) disc_radius_mm: f32,
    pub(crate) can_apply: bool,
    pub(crate) failure: Option<&'a BridgeSplitToolError>,
}

#[derive(Clone, Copy)]
pub(crate) struct SeparatorDisc {
    pub(crate) pose: DiscPose,
    pub(crate) kerf_mm: f32,
    pub(crate) mode: BridgeSplitMode,
}

struct RimProjection {
    center: Vec3,
    u: Vec3,
    v: Vec3,
    radius_mm: f32,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Slider values are stored as f32 millimetres after an f64 range step."
)]
#[expect(
    clippy::too_many_lines,
    reason = "one window is laid out and painted in reading order"
)]
pub(crate) fn show_panel(
    ctx: &egui::Context,
    scene_key: SceneKey,
    viewport_rect: egui::Rect,
    state: BridgeSplitPanelState<'_>,
    locale: &crate::i18n::LocaleManager,
) -> Option<BridgeSplitPanelAction> {
    let default_pos = viewport_rect.right_top()
        + egui::vec2(
            -PANEL_WIDTH - theme::metrics::SPACE_XL,
            theme::metrics::SPACE_XL,
        );
    let mm_suffix = millimetre_suffix(locale);
    let mut action = None;
    let mut open = true;
    let shown = theme::window(
        theme::ThemeTokens::from_context(ctx),
        locale.tr(crate::i18n::message_id!("bridge-panel-title")),
        PANEL_WIDTH,
    )
    .id(egui::Id::new(("occluview_bridge_split", scene_key)))
    .default_pos(default_pos)
    .constrain_to(viewport_rect)
    .resizable(false)
    .collapsible(false)
    .open(&mut open)
    .close_label(locale.tr(crate::i18n::message_id!("bridge-cancel")))
    .show(ctx, |ui| {
        theme::window_contents(ui, viewport_rect.height(), |ui| {
            ui.style_mut().animation_time = PANEL_ANIMATION_S;
            panel_status_labels(ui, ctx, &state, locale);
            let enabled = !matches!(state.mode, BridgeSplitMode::PlantedPending);
            let number_format = locale.number_format();
            let mut kerf = f64::from(state.kerf_mm);
            let kerf_text = format!(
                "{}{}",
                number_format.decimal(kerf, VALUE_DECIMALS),
                mm_suffix
            );
            let kerf_change = theme::slider_row(
                ui,
                theme::SliderRow {
                    label: &locale.tr(crate::i18n::message_id!("bridge-kerf")),
                    value: &mut kerf,
                    range: f64::from(MIN_BRIDGE_SPLIT_KERF_MM)
                        ..=f64::from(MAX_BRIDGE_SPLIT_KERF_MM),
                    step: KERF_SLIDER_STEP_MM,
                    value_text: kerf_text,
                    enabled,
                    tooltip: None,
                },
            );
            if kerf_change.changed {
                action = Some(BridgeSplitPanelAction::SetKerfMm(kerf as f32));
            }
            // The panel edits diameter; the session stores radius in millimeters.
            let mut diameter_mm = f64::from(state.disc_radius_mm * 2.0);
            let size_text = format!(
                "{}{}",
                number_format.decimal(diameter_mm, VALUE_DECIMALS),
                mm_suffix
            );
            let size_change = theme::slider_row(
                ui,
                theme::SliderRow {
                    label: &locale.tr(crate::i18n::message_id!("bridge-disc-size")),
                    value: &mut diameter_mm,
                    range: f64::from(MIN_DISC_RADIUS_MM * 2.0)
                        ..=f64::from(MAX_DISC_RADIUS_MM * 2.0),
                    step: DISC_SLIDER_STEP_MM,
                    value_text: size_text,
                    enabled,
                    tooltip: None,
                },
            );
            if size_change.changed {
                action = Some(BridgeSplitPanelAction::SetDiscRadiusMm(
                    (diameter_mm * 0.5) as f32,
                ));
            }
            if let Some(clicked) = panel_action_buttons(ui, locale, state.can_apply) {
                action = Some(clicked);
            }
        });
    });
    if let Some(shown) = shown {
        theme::ring_window_title(ctx, &shown.response);
    }
    if !open {
        action = Some(BridgeSplitPanelAction::Cancel);
    }
    action
}

fn panel_status_labels(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    state: &BridgeSplitPanelState<'_>,
    locale: &crate::i18n::LocaleManager,
) {
    ui.label(
        egui::RichText::new(status_label(state.mode, locale))
            .color(theme::ThemeTokens::from_ui(ui).text_weak())
            .size(theme::metrics::WINDOW_SECONDARY_PX),
    );
    if let Some(error) = state.failure {
        ui.label(
            egui::RichText::new(error_label(error, locale))
                .color(theme::ThemeTokens::from_context(ctx).danger())
                .size(theme::metrics::WINDOW_SECONDARY_PX),
        );
    }
}

fn panel_action_buttons(
    ui: &mut egui::Ui,
    locale: &crate::i18n::LocaleManager,
    can_apply: bool,
) -> Option<BridgeSplitPanelAction> {
    let mut action = None;
    let available = ui.available_width().max(1.0);
    ui.allocate_ui_with_layout(
        egui::vec2(available, theme::metrics::WINDOW_CONTROL_HEIGHT_PX),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if theme::primary_action_button(
                ui,
                &locale.tr(crate::i18n::message_id!("bridge-apply")),
                can_apply,
            )
            .clicked()
            {
                action = Some(BridgeSplitPanelAction::Apply);
            }
            if theme::quiet_button(
                ui,
                &locale.tr(crate::i18n::message_id!("bridge-cancel")),
                true,
            )
            .clicked()
            {
                action = Some(BridgeSplitPanelAction::Cancel);
            }
        },
    );
    action
}

fn millimetre_suffix(locale: &crate::i18n::LocaleManager) -> String {
    format!(" {}", locale.tr(crate::i18n::message_id!("unit-mm-suffix")))
}

pub(crate) fn paint_separator_disc(
    painter: &egui::Painter,
    camera: &Camera,
    viewport_rect: egui::Rect,
    disc: SeparatorDisc,
) {
    let pose = disc.pose;
    let kerf_mm = disc.kerf_mm;
    let mode = disc.mode;
    let normal = pose.plane_normal.normalize_or_zero();
    if normal.length_squared() <= f32::EPSILON || !kerf_mm.is_finite() || kerf_mm <= 0.0 {
        return;
    }
    let (u, v) = plane_basis(normal);
    let half_kerf = kerf_mm * 0.5;
    let front_rim = RimProjection {
        center: pose.center + normal * half_kerf,
        u,
        v,
        radius_mm: pose.radius_mm,
    };
    let Some(front) = project_rim(camera, viewport_rect, front_rim) else {
        return;
    };
    let back_rim = RimProjection {
        center: pose.center - normal * half_kerf,
        u,
        v,
        radius_mm: pose.radius_mm,
    };
    let Some(back) = project_rim(camera, viewport_rect, back_rim) else {
        return;
    };
    let color = match mode {
        BridgeSplitMode::PlantedReady => palette::BRIDGE_SPLIT_READY,
        BridgeSplitMode::PlantedPending | BridgeSplitMode::Failed => palette::BRIDGE_SPLIT_PENDING,
        BridgeSplitMode::Following | BridgeSplitMode::Off => palette::BRIDGE_SPLIT_FOLLOW,
    };
    painter.add(egui::Shape::convex_polygon(
        front.clone(),
        color.gamma_multiply(DISC_FILL_OPACITY),
        egui::Stroke::NONE,
    ));
    for rim in [&front, &back] {
        painter.add(egui::Shape::line(
            rim.clone(),
            egui::Stroke::new(DISC_RIM_HALO_WIDTH_PX, palette::BRIDGE_SPLIT_DISC_HALO),
        ));
        painter.extend(egui::Shape::dashed_line(
            rim,
            egui::Stroke::new(DISC_RIM_STROKE_WIDTH_PX, color),
            theme::metrics::SPACE_S,
            theme::metrics::SPACE_XS,
        ));
    }
    if let Some((center, depth)) = project_world_to_viewport(camera, viewport_rect, pose.center)
        && depth > 0.0
    {
        painter.circle_filled(
            center,
            theme::metrics::RADIUS_CELL_PX,
            color.gamma_multiply(DISC_CENTER_FILL_OPACITY),
        );
        painter.circle_stroke(
            center,
            theme::metrics::RADIUS_CELL_PX,
            egui::Stroke::new(DISC_CENTER_STROKE_PX, color),
        );
    }
}

fn project_rim(
    camera: &Camera,
    viewport_rect: egui::Rect,
    rim_projection: RimProjection,
) -> Option<Vec<egui::Pos2>> {
    let RimProjection {
        center,
        u,
        v,
        radius_mm,
    } = rim_projection;
    if !radius_mm.is_finite() || radius_mm <= 0.0 {
        return None;
    }
    let mut rim = Vec::with_capacity(usize::from(RIM_SEGMENTS) + 1);
    for index in 0..RIM_SEGMENTS {
        let theta = std::f32::consts::TAU * f32::from(index) / f32::from(RIM_SEGMENTS);
        let point = center + (u * theta.cos() + v * theta.sin()) * radius_mm;
        let (screen, depth) = project_world_to_viewport(camera, viewport_rect, point)?;
        if depth <= 0.0 {
            return None;
        }
        rim.push(screen);
    }
    rim.push(rim[0]);
    Some(rim)
}

fn plane_basis(normal: Vec3) -> (Vec3, Vec3) {
    let seed = if normal.x.abs() < PLANE_SEED_AXIS_THRESHOLD {
        Vec3::X
    } else {
        Vec3::Y
    };
    let u = (seed - normal * seed.dot(normal)).normalize_or(Vec3::X);
    (u, normal.cross(u).normalize_or(Vec3::Z))
}

fn status_label(mode: BridgeSplitMode, locale: &crate::i18n::LocaleManager) -> String {
    let key = match mode {
        BridgeSplitMode::Following => crate::i18n::message_id!("bridge-mode-place"),
        BridgeSplitMode::PlantedPending => crate::i18n::message_id!("bridge-mode-calculating"),
        BridgeSplitMode::PlantedReady => crate::i18n::message_id!("bridge-mode-ready"),
        BridgeSplitMode::Failed => crate::i18n::message_id!("bridge-mode-failed"),
        BridgeSplitMode::Off => return String::new(),
    };
    locale.tr(key)
}

fn error_label(error: &BridgeSplitToolError, locale: &crate::i18n::LocaleManager) -> String {
    let number_format = locale.number_format();
    match error {
        BridgeSplitToolError::Kernel(error) => match error {
            occluview_mesh_edit::BridgeSplitError::NoIntersection => {
                locale.tr(crate::i18n::message_id!("bridge-err-miss"))
            }
            occluview_mesh_edit::BridgeSplitError::TangentContact => {
                locale.tr(crate::i18n::message_id!("bridge-err-tangent"))
            }
            occluview_mesh_edit::BridgeSplitError::DiscTooSmall {
                disc_radius_mm,
                required_radius_mm,
            } => locale.tr_with(
                crate::i18n::message_id!("bridge-err-small"),
                &[
                    (
                        "have",
                        &number_format.decimal(f64::from(*disc_radius_mm) * 2.0, 1),
                    ),
                    (
                        "need",
                        &number_format.decimal(f64::from(*required_radius_mm) * 2.0, 1),
                    ),
                ],
            ),
            occluview_mesh_edit::BridgeSplitError::DiscLimitExceeded {
                required_radius_mm,
                max_radius_mm,
            } => locale.tr_with(
                crate::i18n::message_id!("bridge-err-limit"),
                &[
                    (
                        "need",
                        &number_format.decimal(f64::from(*required_radius_mm) * 2.0, 1),
                    ),
                    (
                        "max",
                        &number_format.decimal(f64::from(*max_radius_mm) * 2.0, 1),
                    ),
                ],
            ),
            occluview_mesh_edit::BridgeSplitError::OpenOrNonManifold { .. }
            | occluview_mesh_edit::BridgeSplitError::DisconnectedInput { .. }
            | occluview_mesh_edit::BridgeSplitError::DegenerateInput { .. } => {
                locale.tr(crate::i18n::message_id!("bridge-err-no-result"))
            }
            occluview_mesh_edit::BridgeSplitError::DamagedCutRim { .. }
            | occluview_mesh_edit::BridgeSplitError::CapFailed { .. } => {
                locale.tr(crate::i18n::message_id!("bridge-err-invalid-cut"))
            }
            occluview_mesh_edit::BridgeSplitError::InvalidOutput { side, .. } => locale.tr_with(
                crate::i18n::message_id!("bridge-err-invalid-side"),
                &[("side", side)],
            ),
            occluview_mesh_edit::BridgeSplitError::SeparationViolation { .. } => {
                locale.tr(crate::i18n::message_id!("bridge-err-gap"))
            }
            occluview_mesh_edit::BridgeSplitError::EmptyInput => {
                locale.tr(crate::i18n::message_id!("bridge-err-empty"))
            }
            occluview_mesh_edit::BridgeSplitError::InvalidRequest { .. }
            | occluview_mesh_edit::BridgeSplitError::Mesh(_) => {
                locale.tr(crate::i18n::message_id!("bridge-err-invalid"))
            }
        },
        BridgeSplitToolError::InvalidTransform { .. }
        | BridgeSplitToolError::Conversion { .. }
        | BridgeSplitToolError::Core { .. }
        | BridgeSplitToolError::RobustCsg { .. }
        | BridgeSplitToolError::WorkerStopped => {
            locale.tr(crate::i18n::message_id!("bridge-err-unusable"))
        }
    }
}

#[cfg(test)]
mod tests;
