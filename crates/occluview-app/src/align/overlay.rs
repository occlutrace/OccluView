//! Painting for Align Scans: clicked pairs and the deviation legend.
//!
//! Markers re-project from each point's local coordinates, so they stay on
//! their surface after a fit moves a scan.

use eframe::egui;
use glam::Affine3A;
use occluview_align::RampMode;
use occluview_core::{Camera, Scene, SceneMeshId};

use crate::align::align_tool::AlignTool;
use crate::align::align_worker::AlignSettings;
use crate::i18n::catalog::NumberFormat;
use crate::measure::measure_draw;
use crate::ui::ui_theme;
use crate::viewer::project_world_to_viewport;

/// Radius of a numbered pair marker.
const MARKER_RADIUS_PX: f32 = 6.0;

/// Fill behind a marker's number, chosen to stay legible over any scan.
fn marker_fill(theme: ui_theme::ThemeTokens) -> egui::Color32 {
    if theme.is_dark() {
        egui::Color32::from_rgb(44, 49, 58)
    } else {
        egui::Color32::from_rgb(246, 247, 249)
    }
}

pub(crate) struct PairPaint<'a> {
    pub(crate) camera: &'a Camera,
    pub(crate) viewport_rect: egui::Rect,
    pub(crate) scene: &'a Scene,
    pub(crate) tool: &'a AlignTool,
    pub(crate) rejected: &'a [u32],
    pub(crate) hover: Option<egui::Pos2>,
}

/// Paint every pair, the half-placed point, and the rubber band to the cursor.
pub(crate) fn paint_pairs(painter: &egui::Painter, view: &PairPaint<'_>) {
    let theme = ui_theme::ThemeTokens::from_painter(painter);
    let PairPaint {
        camera,
        viewport_rect,
        scene,
        tool,
        rejected,
        hover,
    } = *view;
    let pose_of = |layer: SceneMeshId| -> Option<Affine3A> {
        scene
            .meshes()
            .iter()
            .find(|entry| entry.id() == layer)
            .map(|entry| entry.transform)
    };
    let project = |layer: SceneMeshId, local: glam::Vec3| -> Option<egui::Pos2> {
        let pose = pose_of(layer)?;
        project_world_to_viewport(camera, viewport_rect, pose.transform_point3(local))
            .map(|(pos, _)| pos)
    };

    for (index, pair) in tool.pairs().iter().enumerate() {
        let Some(moving) = project(pair.moving.layer, pair.moving.local) else {
            continue;
        };
        let Some(fixed) = project(pair.fixed.layer, pair.fixed.local) else {
            continue;
        };
        let outlier = u32::try_from(index).is_ok_and(|slot| rejected.contains(&slot));
        let ink = if outlier {
            theme.danger()
        } else {
            theme.accent()
        };
        // Arrow with its head at the fixed point, the end the fit moves toward.
        let stroke = egui::Stroke::new(1.1_f32, ink.gamma_multiply(0.7));
        painter.line_segment([moving, fixed], stroke);
        arrowhead(painter, moving, fixed, stroke);
        marker(painter, moving, ink, theme, index + 1);
        marker(painter, fixed, ink, theme, index + 1);
    }

    if let Some(pending) = tool.pending() {
        if let Some(anchor) = project(pending.layer, pending.local) {
            if let Some(hover) = hover {
                painter.extend(egui::Shape::dashed_line(
                    &[anchor, hover],
                    egui::Stroke::new(1.1_f32, theme.accent()),
                    5.0,
                    4.0,
                ));
            }
            measure_draw::anchor_dot(painter, anchor);
        }
    }
}

/// Paint the ball a Ctrl-drag turns: centre plus the outline where a drag rolls the scan.
pub(crate) fn paint_turn_ball(painter: &egui::Painter, centre: egui::Pos2, radius_px: f32) {
    painter.circle_stroke(
        centre,
        radius_px,
        egui::Stroke::new(1.1_f32, ui_theme::ThemeTokens::from_painter(painter).accent().gamma_multiply(0.5)),
    );
    measure_draw::anchor_dot(painter, centre);
}

/// A head on the `from`→`to` line, set back to clear the marker disc at the tip.
fn arrowhead(painter: &egui::Painter, from: egui::Pos2, to: egui::Pos2, stroke: egui::Stroke) {
    /// Length of each barb, in pixels.
    const BARB_PX: f32 = 7.0;
    /// Half-angle between a barb and the shaft.
    const SPREAD: f32 = 0.45;

    let along = to - from;
    let length = along.length();
    // Two markers this close already touch; a head would smear between them.
    if length < MARKER_RADIUS_PX * 3.0 {
        return;
    }
    let direction = along / length;
    let tip = to - direction * (MARKER_RADIUS_PX + 1.0);
    let (sin, cos) = SPREAD.sin_cos();
    for side in [1.0_f32, -1.0] {
        let barb = egui::vec2(
            direction.x.mul_add(cos, direction.y * sin * side),
            direction.y.mul_add(cos, -direction.x * sin * side),
        );
        painter.line_segment([tip, tip - barb * BARB_PX], stroke);
    }
}

fn marker(
    painter: &egui::Painter,
    at: egui::Pos2,
    ink: egui::Color32,
    theme: ui_theme::ThemeTokens,
    number: usize,
) {
    painter.circle_filled(at, MARKER_RADIUS_PX, marker_fill(theme));
    painter.circle_stroke(at, MARKER_RADIUS_PX, egui::Stroke::new(1.6_f32, ink));
    painter.text(
        at,
        egui::Align2::CENTER_CENTER,
        number.to_string(),
        egui::FontId::proportional(9.0),
        ink,
    );
}

/// Steps the legend bar is drawn in, enough to read smooth at its width.
const LEGEND_STEPS: usize = 64;

/// The deviation in millimetres at `step` of `steps`; only the signed ramp crosses zero.
pub(crate) fn legend_value_mm(step: usize, steps: usize, mode: RampMode, scale_mm: f64) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let fraction = step as f64 / (steps.max(2) - 1) as f64;
    match mode {
        RampMode::Magnitude => fraction * scale_mm,
        RampMode::Signed => fraction.mul_add(2.0, -1.0) * scale_mm,
    }
}

/// The number written under each end of the legend bar, in millimetres.
fn legend_bounds(mode: RampMode, scale_mm: f64, number_format: NumberFormat) -> (String, String) {
    match mode {
        // Zero maximum: the hot end means "any non-zero deviation".
        RampMode::Magnitude if scale_mm <= 0.0 => (
            format!("{} mm", number_format.decimal(0.0, 3)),
            format!("> {} mm", number_format.decimal(0.0, 3)),
        ),
        // Values clamp at the upper stop, so the end label is an inequality.
        RampMode::Magnitude => (
            format!("{} mm", number_format.decimal(0.0, 3)),
            format!("≥ {} mm", number_format.decimal(scale_mm, 3)),
        ),
        RampMode::Signed => (
            format!("−{} mm", number_format.decimal(scale_mm, 3)),
            format!("+{} mm", number_format.decimal(scale_mm, 3)),
        ),
    }
}

/// The colour the bar carries at `step` of `steps`. A zero scale paints the
/// ramp ends directly instead of sweeping.
pub(crate) fn legend_color_at(
    step: usize,
    steps: usize,
    ramp: &occluview_align::RampSettings,
) -> [u8; 4] {
    if ramp.scale_mm <= 0.0 {
        let value = match ramp.mode {
            RampMode::Magnitude => {
                if step == 0 {
                    0.0
                } else {
                    f64::INFINITY
                }
            }
            // No range: the centre keeps exact zero and the ends saturate.
            RampMode::Signed => {
                let centre = steps / 2;
                match step.cmp(&centre) {
                    std::cmp::Ordering::Less => f64::NEG_INFINITY,
                    std::cmp::Ordering::Equal => 0.0,
                    std::cmp::Ordering::Greater => f64::INFINITY,
                }
            }
        };
        return occluview_align::ramp_color(value, ramp);
    }
    let baseline = legend_value_mm(step, steps, ramp.mode, ramp.scale_mm);
    let value = match ramp.mode {
        RampMode::Magnitude => {
            ramp.min_mm + baseline / ramp.scale_mm * (ramp.scale_mm - ramp.min_mm)
        }
        RampMode::Signed => baseline,
    };
    occluview_align::ramp_color(value, ramp)
}

/// Paint the deviation legend: the colour ramp with the numeric bounds of its scale.
pub(crate) fn paint_legend(
    ui: &mut egui::Ui,
    settings: AlignSettings,
    locale: &crate::i18n::LocaleManager,
) {
    const WIDTH: f32 = 200.0;
    const HEIGHT: f32 = 12.0;
    const STEPS: usize = LEGEND_STEPS;

    let (rect, _) = ui.allocate_exact_size(egui::vec2(WIDTH, HEIGHT), egui::Sense::hover());
    let painter = ui.painter();
    let ramp = occluview_align::RampSettings {
        min_mm: settings.min_display_mm,
        scale_mm: settings.scale_mm,
        tolerance_mm: settings.tolerance_mm,
        // Continuous like the map; a persisted band count must not disagree.
        bands: None,
        mode: settings.ramp_mode,
    };
    for step in 0..STEPS {
        let color = legend_color_at(step, STEPS, &ramp);
        #[allow(clippy::cast_precision_loss)]
        let x0 = rect.left() + rect.width() * (step as f32 / STEPS as f32);
        #[allow(clippy::cast_precision_loss)]
        let x1 = rect.left() + rect.width() * ((step + 1) as f32 / STEPS as f32);
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(x0, rect.top()),
                egui::pos2(x1 + 1.0, rect.bottom()),
            ),
            0.0,
            egui::Color32::from_rgba_unmultiplied(color[0], color[1], color[2], 255),
        );
    }

    ui.horizontal(|ui| {
        let label = |ui: &mut egui::Ui, text: String| {
            ui.label(
                egui::RichText::new(text)
                    .size(10.0)
                    .color(ui_theme::ThemeTokens::from_ui(ui).text_muted()),
            );
        };
        let number_format = locale.number_format();
        let (mut low, high) = legend_bounds(settings.ramp_mode, settings.scale_mm, number_format);
        if settings.ramp_mode == RampMode::Magnitude {
            low = format!("≤ {} mm", number_format.decimal(settings.min_display_mm, 3));
        }
        label(ui, low);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            label(ui, high);
        });
    });
    no_data_key(ui, locale);
}

/// The grey swatch with its name; grey means a bridge present on one arch only.
fn no_data_key(ui: &mut egui::Ui, locale: &crate::i18n::LocaleManager) {
    const SWATCH: f32 = 9.0;

    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(SWATCH, SWATCH), egui::Sense::hover());
        let grey = occluview_align::NO_DATA_COLOR;
        ui.painter().rect_filled(
            rect,
            1.5,
            egui::Color32::from_rgb(grey[0], grey[1], grey[2]),
        );
        ui.label(
            egui::RichText::new(locale.tr(crate::i18n::message_id!("align-map-not-measured")))
                .size(10.0)
                .color(ui_theme::ThemeTokens::from_ui(ui).text_muted()),
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("align-map-not-measured-hint")));
    });
}

#[cfg(test)]
#[path = "overlay_tests.rs"]
mod tests;
