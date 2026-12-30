//! Painting for Align Scans: clicked pairs (re-projected from local coordinates), the
//! Ctrl-drag turn ball, and the deviation legend.

use std::cmp::Ordering;

use eframe::egui;
use glam::{Affine3A, Vec3};

use occluview_align::{NO_DATA_COLOR, RampMode, RampSettings, ramp_color};
use occluview_core::{Camera, Scene, SceneMeshId};

use crate::align::settings::AlignSettings;
use crate::align::tool::AlignTool;
use crate::i18n::LocaleManager;
use crate::i18n::catalog::NumberFormat;
use crate::measure::draw;
use crate::ui::palette::{self, RGBA_CHANNELS};
use crate::ui::theme;
use crate::viewer::project_world_to_viewport;

/// Sign of the opposite barb side on the second arrow stroke.
const OPPOSITE_SIDE_SIGN: f32 = -1.0;

/// Lower bound of the signed legend value ramp.
const SIGNED_RAMP_MIN: f64 = -1.0;

/// Stroke width of pair lines, pending lines, and the turn ball outline.
const OVERLAY_STROKE_PX: f32 = 1.1;

/// Opacity of pair lines on the live scene.
const PAIR_LINE_OPACITY: f32 = 0.7;

/// Dash length of the pending pair line, in points.
const PENDING_DASH_PX: f32 = 5.0;

/// Minimum arrow length as a multiple of the marker radius.
const MIN_ARROW_MARKER_MULTIPLE: f32 = 3.0;

/// Stroke width of the pair marker ring.
const MARKER_STROKE_PX: f32 = 1.6;

/// Font size of the marker index label, in points.
const MARKER_LABEL_PX: f32 = 9.0;

/// Fraction digits shown on legend bounds and marks.
const LEGEND_DECIMALS: usize = 3;

fn marker_fill(theme: theme::ThemeTokens) -> egui::Color32 {
    if theme.is_dark() {
        palette::ALIGN_MARKER_FILL_DARK
    } else {
        palette::ALIGN_MARKER_FILL_LIGHT
    }
}

/// Inputs for painting clicked pairs and the pending point.
pub struct PairPaint<'a> {
    /// Camera used to project local pair points.
    pub camera: &'a Camera,
    /// Viewport rectangle in screen points.
    pub viewport_rect: egui::Rect,
    /// Scene whose meshes carry the pair poses.
    pub scene: &'a Scene,
    /// Current point-pair selection.
    pub tool: &'a AlignTool,
    /// Zero-based indices of the pairs the last fit rejected.
    pub rejected: &'a [u32],
    /// Pointer position while the pending point waits for its partner.
    pub hover: Option<egui::Pos2>,
}

/// Paint the clicked pairs, the pending point, and the hover line to the pointer.
pub fn paint_pairs(painter: &egui::Painter, view: &PairPaint<'_>) {
    let theme = theme::ThemeTokens::from_painter(painter);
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
    let project = |layer: SceneMeshId, local: Vec3| -> Option<egui::Pos2> {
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
        // Head at the fixed point, the end the fit moves toward.
        let stroke = egui::Stroke::new(OVERLAY_STROKE_PX, ink.gamma_multiply(PAIR_LINE_OPACITY));
        painter.line_segment([moving, fixed], stroke);
        arrowhead(painter, moving, fixed, stroke);
        marker(painter, moving, ink, theme, index + 1);
        marker(painter, fixed, ink, theme, index + 1);
    }

    if let Some(pending) = tool.pending()
        && let Some(anchor) = project(pending.layer, pending.local)
    {
        if let Some(hover) = hover {
            painter.extend(egui::Shape::dashed_line(
                &[anchor, hover],
                egui::Stroke::new(OVERLAY_STROKE_PX, theme.accent()),
                PENDING_DASH_PX,
                theme::metrics::SPACE_XS,
            ));
        }
        draw::anchor_dot(painter, anchor);
    }
}

/// Paint the Ctrl-drag turn ball outline and centre dot.
pub fn paint_turn_ball(painter: &egui::Painter, centre: egui::Pos2, radius_px: f32) {
    painter.circle_stroke(
        centre,
        radius_px,
        egui::Stroke::new(
            OVERLAY_STROKE_PX,
            theme::ThemeTokens::from_painter(painter)
                .accent()
                .gamma_multiply(0.5),
        ),
    );
    draw::anchor_dot(painter, centre);
}

fn arrowhead(painter: &egui::Painter, from: egui::Pos2, to: egui::Pos2, stroke: egui::Stroke) {
    /// Length of each arrowhead barb in points.
    const BARB_PX: f32 = 7.0;

    /// Half-angle between the shaft and each barb, in radians.
    const SPREAD: f32 = 0.45;

    let along = to - from;
    let length = along.length();
    // Below this the head smears into the markers.
    if length < theme::metrics::RADIUS_CONTROL_PX * MIN_ARROW_MARKER_MULTIPLE {
        return;
    }
    let direction = along / length;
    let tip = to - direction * (theme::metrics::RADIUS_CONTROL_PX + 1.0);
    let (sin, cos) = SPREAD.sin_cos();
    for side in [1.0_f32, OPPOSITE_SIDE_SIGN] {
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
    theme: theme::ThemeTokens,
    number: usize,
) {
    painter.circle_filled(at, theme::metrics::RADIUS_CONTROL_PX, marker_fill(theme));
    painter.circle_stroke(
        at,
        theme::metrics::RADIUS_CONTROL_PX,
        egui::Stroke::new(MARKER_STROKE_PX, ink),
    );
    painter.text(
        at,
        egui::Align2::CENTER_CENTER,
        number.to_string(),
        egui::FontId::proportional(MARKER_LABEL_PX),
        ink,
    );
}

pub(in crate::align) const LEGEND_STEPS: usize = 64;

/// Value in millimeters at `step` of `steps` along the legend bar; `steps` below 2 are read as 2.
pub(in crate::align) fn legend_value_mm(
    step: usize,
    steps: usize,
    mode: RampMode,
    scale_mm: f64,
) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "Legend step indices are small integers converted for value interpolation."
    )]
    let fraction = step as f64 / (steps.max(2) - 1) as f64;
    match mode {
        RampMode::Magnitude => fraction * scale_mm,
        RampMode::Signed => fraction.mul_add(2.0, SIGNED_RAMP_MIN) * scale_mm,
    }
}

fn legend_bounds_with_suffix(
    mode: RampMode,
    scale_mm: f64,
    number_format: NumberFormat,
    mm_suffix: &str,
) -> (String, String) {
    match mode {
        RampMode::Magnitude if scale_mm <= 0.0 => (
            format!("{}{mm_suffix}", number_format.decimal(0.0, LEGEND_DECIMALS)),
            format!(
                "> {}{mm_suffix}",
                number_format.decimal(0.0, LEGEND_DECIMALS)
            ),
        ),
        RampMode::Magnitude => (
            format!("{}{mm_suffix}", number_format.decimal(0.0, LEGEND_DECIMALS)),
            format!(
                "≥ {}{mm_suffix}",
                number_format.decimal(scale_mm, LEGEND_DECIMALS)
            ),
        ),
        RampMode::Signed => (
            format!(
                "−{}{mm_suffix}",
                number_format.decimal(scale_mm, LEGEND_DECIMALS)
            ),
            format!(
                "+{}{mm_suffix}",
                number_format.decimal(scale_mm, LEGEND_DECIMALS)
            ),
        ),
    }
}

#[cfg(test)]
fn legend_bounds(mode: RampMode, scale_mm: f64, number_format: NumberFormat) -> (String, String) {
    legend_bounds_with_suffix(mode, scale_mm, number_format, " mm")
}

/// Color of one legend step; a non-positive scale maps to the unbounded stops.
fn legend_color_at(step: usize, steps: usize, ramp: &RampSettings) -> [u8; RGBA_CHANNELS] {
    if !(ramp.scale_mm.is_finite() && ramp.scale_mm > 0.0) {
        let value = match ramp.mode {
            RampMode::Magnitude => {
                if step == 0 {
                    0.0
                } else {
                    f64::INFINITY
                }
            }
            RampMode::Signed => {
                let centre = steps / 2;
                match step.cmp(&centre) {
                    Ordering::Less => f64::NEG_INFINITY,
                    Ordering::Equal => 0.0,
                    Ordering::Greater => f64::INFINITY,
                }
            }
        };
        return ramp_color(value, ramp);
    }
    let baseline = legend_value_mm(step, steps, ramp.mode, ramp.scale_mm);
    let value = match ramp.mode {
        RampMode::Magnitude => {
            // The same clamp the ramp applies; a NaN minimum comes out as zero.
            let low = ramp.min_mm.max(0.0).min(ramp.scale_mm);
            low + baseline / ramp.scale_mm * (ramp.scale_mm - low)
        }
        RampMode::Signed => baseline,
    };
    ramp_color(value, ramp)
}

/// Paint the deviation legend bar, its end labels, and the no-data key.
pub(in crate::align) fn paint_legend(
    ui: &mut egui::Ui,
    settings: AlignSettings,
    locale: &LocaleManager,
) {
    /// Width of the deviation legend bar in points.
    const WIDTH: f32 = 200.0;

    const STEPS: usize = LEGEND_STEPS;

    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(WIDTH, theme::metrics::SPACE_L),
        egui::Sense::hover(),
    );
    let painter = ui.painter();
    let ramp = settings.ramp();
    for step in 0..STEPS {
        let color = legend_color_at(step, STEPS, &ramp);
        #[expect(
            clippy::cast_precision_loss,
            reason = "Legend step indices are small integers converted for bar pixel offsets."
        )]
        let x0 = rect.left() + rect.width() * (step as f32 / STEPS as f32);
        #[expect(
            clippy::cast_precision_loss,
            reason = "Legend step indices are small integers converted for bar pixel offsets."
        )]
        let x1 = rect.left() + rect.width() * ((step + 1) as f32 / STEPS as f32);
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(x0, rect.top()),
                egui::pos2(x1 + 1.0, rect.bottom()),
            ),
            0.0,
            egui::Color32::from_rgba_unmultiplied(
                color[0],
                color[1],
                color[2],
                palette::OPAQUE_ALPHA,
            ),
        );
    }

    ui.horizontal(|ui| {
        let label = |ui: &mut egui::Ui, text: String| {
            ui.label(
                egui::RichText::new(text)
                    .size(theme::metrics::FONT_MICRO_PX)
                    .color(theme::ThemeTokens::from_ui(ui).text_muted()),
            );
        };
        let number_format = locale.number_format();
        let mm_suffix = format!(" {}", locale.tr(crate::i18n::message_id!("unit-mm-suffix")));
        let (mut low, high) =
            legend_bounds_with_suffix(ramp.mode, ramp.scale_mm, number_format, &mm_suffix);
        // The painted bar starts at the lower display bound, not at zero.
        if ramp.mode == RampMode::Magnitude {
            low = format!(
                "≤ {}{mm_suffix}",
                number_format.decimal(ramp.min_mm, LEGEND_DECIMALS)
            );
        }
        label(ui, low);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            label(ui, high);
        });
    });
    no_data_key(ui, locale);
}

fn no_data_key(ui: &mut egui::Ui, locale: &LocaleManager) {
    /// Edge length of the no-data color swatch in points.
    const SWATCH: f32 = 9.0;

    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(SWATCH, SWATCH), egui::Sense::hover());
        let grey = NO_DATA_COLOR;
        ui.painter().rect_filled(
            rect,
            theme::metrics::RADIUS_MARKER_PX,
            egui::Color32::from_rgb(grey[0], grey[1], grey[2]),
        );
        ui.label(
            egui::RichText::new(locale.tr(crate::i18n::message_id!("align-map-not-measured")))
                .size(theme::metrics::FONT_MICRO_PX)
                .color(theme::ThemeTokens::from_ui(ui).text_muted()),
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("align-map-not-measured-hint")));
    });
}

#[cfg(test)]
mod tests;
