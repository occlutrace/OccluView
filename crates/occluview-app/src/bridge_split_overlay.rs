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

const PANEL_WIDTH: f32 = 224.0;

const RIM_SEGMENTS: u16 = 72;

/// Horizontal inset of the panel body, in points.
const PANEL_BODY_INSET_PX: f32 = 22.0;

/// Hover and press transition time for the panel, in seconds.
const PANEL_ANIMATION_S: f32 = 0.05;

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

/// Dash length of the disc rim, in points.
const DISC_DASH_PX: f32 = 6.0;

/// Gap length of the disc rim, in points.
const DISC_DASH_GAP_PX: f32 = 4.0;

/// Radius of the disc centre marker, in points.
const DISC_CENTER_RADIUS_PX: f32 = 4.0;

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

pub(crate) fn show_panel(
    ctx: &egui::Context,
    scene_key: SceneKey,
    viewport_rect: egui::Rect,
    state: BridgeSplitPanelState<'_>,
    locale: &crate::i18n::LocaleManager,
) -> Option<BridgeSplitPanelAction> {
    let default_pos = viewport_rect.right_top()
        + egui::vec2(
            -PANEL_WIDTH - theme::metrics::SPACE_L,
            theme::metrics::SPACE_L,
        );
    let mm_suffix = millimetre_suffix(locale);
    let mut action = None;
    let mut open = true;
    theme::window(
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
    .show(ctx, |ui| {
        ui.set_width(PANEL_WIDTH - PANEL_BODY_INSET_PX);
        theme::window_contents(ui, viewport_rect.height(), |ui| {
            ui.style_mut().animation_time = PANEL_ANIMATION_S;
            panel_status_labels(ui, ctx, &state, locale);
            ui.add_space(theme::metrics::SPACE_S);
            let mut kerf = state.kerf_mm;
            let response = ui.add_enabled(
                !matches!(state.mode, BridgeSplitMode::PlantedPending),
                egui::Slider::new(
                    &mut kerf,
                    MIN_BRIDGE_SPLIT_KERF_MM..=MAX_BRIDGE_SPLIT_KERF_MM,
                )
                .text(locale.tr(crate::i18n::message_id!("bridge-kerf")).as_str())
                .suffix(mm_suffix.as_str())
                .step_by(KERF_SLIDER_STEP_MM),
            );
            if response.changed() {
                action = Some(BridgeSplitPanelAction::SetKerfMm(kerf));
            }
            // The panel edits diameter; the session stores radius in millimeters.
            let mut diameter_mm = state.disc_radius_mm * 2.0;
            let size_response = ui.add_enabled(
                !matches!(state.mode, BridgeSplitMode::PlantedPending),
                egui::Slider::new(
                    &mut diameter_mm,
                    (MIN_DISC_RADIUS_MM * 2.0)..=(MAX_DISC_RADIUS_MM * 2.0),
                )
                .text(
                    locale
                        .tr(crate::i18n::message_id!("bridge-disc-size"))
                        .as_str(),
                )
                .suffix(mm_suffix.as_str())
                .step_by(DISC_SLIDER_STEP_MM),
            );
            if size_response.changed() {
                action = Some(BridgeSplitPanelAction::SetDiscRadiusMm(diameter_mm * 0.5));
            }
            if let Some(clicked) = panel_action_buttons(ui, locale, state.can_apply) {
                action = Some(clicked);
            }
        });
    });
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
            .weak()
            .size(theme::metrics::FONT_SMALL_PX),
    );
    if let Some(error) = state.failure {
        ui.label(
            egui::RichText::new(error_label(error, locale))
                .color(theme::ThemeTokens::from_context(ctx).danger())
                .size(theme::metrics::FONT_SMALL_PX),
        );
    }
}

fn panel_action_buttons(
    ui: &mut egui::Ui,
    locale: &crate::i18n::LocaleManager,
    can_apply: bool,
) -> Option<BridgeSplitPanelAction> {
    let mut action = None;
    ui.add_space(theme::metrics::SPACE_M);
    ui.horizontal(|ui| {
        if ui
            .button(locale.tr(crate::i18n::message_id!("bridge-cancel")))
            .clicked()
        {
            action = Some(BridgeSplitPanelAction::Cancel);
        }
        let apply = ui.add_enabled(
            can_apply,
            egui::Button::new(locale.tr(crate::i18n::message_id!("bridge-apply"))),
        );
        if apply.clicked() {
            action = Some(BridgeSplitPanelAction::Apply);
        }
    });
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
            DISC_DASH_PX,
            DISC_DASH_GAP_PX,
        ));
    }
    if let Some((center, depth)) = project_world_to_viewport(camera, viewport_rect, pose.center)
        && depth > 0.0
    {
        painter.circle_filled(
            center,
            DISC_CENTER_RADIUS_PX,
            color.gamma_multiply(DISC_CENTER_FILL_OPACITY),
        );
        painter.circle_stroke(
            center,
            DISC_CENTER_RADIUS_PX,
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
mod tests {
    use super::*;

    #[test]
    fn plane_basis_is_finite_and_orthogonal_to_disc_normal() {
        for normal in [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::new(1.0, 2.0, 3.0).normalize(),
        ] {
            let (u, v) = plane_basis(normal);
            assert!(u.is_finite() && v.is_finite());
            assert!(u.dot(normal).abs() < 1.0e-5);
            assert!(v.dot(normal).abs() < 1.0e-5);
            assert!(u.dot(v).abs() < 1.0e-5);
        }
    }

    fn english() -> crate::i18n::LocaleManager {
        crate::i18n::LocaleManager::for_tests()
    }

    #[test]
    fn disc_miss_explains_how_to_correct_the_placement() {
        assert_eq!(
            error_label(
                &BridgeSplitToolError::Kernel(
                    occluview_mesh_edit::BridgeSplitError::NoIntersection
                ),
                &english(),
            ),
            "Disc misses the bridge. Move it into a connector."
        );
    }

    #[test]
    fn topology_failures_do_not_expose_repair_instructions() {
        let label = error_label(
            &BridgeSplitToolError::Kernel(occluview_mesh_edit::BridgeSplitError::DegenerateInput {
                faces: 4,
            }),
            &english(),
        );
        assert!(!label.to_ascii_lowercase().contains("repair"));
        assert!(!label.to_ascii_lowercase().contains("degenerate"));
        assert!(label.contains("original mesh was kept"));
    }

    #[test]
    fn panel_suffix_follows_the_active_catalog() {
        assert_eq!(millimetre_suffix(&english()), " mm");
        let mut russian = crate::i18n::LocaleManager::for_tests();
        russian.set_preference(crate::i18n::preference::UiLanguagePreference::Explicit(
            "ru",
        ));
        assert_eq!(millimetre_suffix(&russian), " мм");
    }
}
