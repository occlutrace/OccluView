//! Shared compact controls for floating windows and menus.

use std::ops::RangeInclusive;

use egui;

use crate::i18n::{LocaleManager, MessageId};
use crate::ui::accessibility;
use crate::ui::icons::{AppIcon, paint};

use super::{ThemeTokens, metrics, paint_disclosure_icon, paint_focus_ring};

/// A slider column or menu row never narrows below this, in points.
const MIN_CONTROL_WIDTH_PX: f32 = 48.0;
/// Share of a slider row given to its label.
const SLIDER_LABEL_SHARE: f32 = 0.42;
/// Share of a slider row given to its value.
const SLIDER_VALUE_SHARE: f32 = 0.25;
/// Width reserved for a slider value, in points.
const SLIDER_VALUE_WIDTH_PX: f32 = 56.0;
/// Inner margin of a floating toolbar, in points.
const FLOATING_MARGIN_PX: i8 = 6;
/// Corner radius of controls inside floating windows, in points.
const CONTROL_RADIUS: f32 = metrics::RADIUS_CONTROL_PX;
/// Opacity of a quiet hover fill.
const QUIET_HOVER_OPACITY: f32 = 0.08;
/// Opacity of a quiet selected fill.
const QUIET_SELECTED_OPACITY: f32 = 0.12;
/// Opacity of an inactive slider track.
const TRACK_OPACITY: f32 = 0.35;
/// Opacity of a disabled primary fill.
const DISABLED_PRIMARY_OPACITY: f32 = 0.45;
/// Vertical padding inside a wrapped segment cell, in points.
const SEGMENT_PAD_Y: f32 = metrics::SPACE_2XS;
/// Vertical padding added to a wrapped button label, in points.
const BUTTON_PAD_Y: f32 = metrics::SPACE_XS;
/// Horizontal padding inside a menu row, in points.
const MENU_PAD_X: f32 = metrics::SPACE_M;
/// Font used for segment labels and button labels.
pub(super) fn label_font() -> egui::FontId {
    egui::FontId::proportional(metrics::WINDOW_TEXT_PX)
}
/// Font used for secondary text and tabular values.
pub(super) fn secondary_font() -> egui::FontId {
    egui::FontId::monospace(metrics::WINDOW_SECONDARY_PX)
}

/// Visual treatment of a window action button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// Transparent action button.
    Quiet,
    /// Accent-filled main action button.
    Primary,
}

fn text_width(ui: &egui::Ui, label: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(label.to_owned(), label_font(), egui::Color32::WHITE)
        .size()
        .x
}

/// Widest word in `label`, used to keep wrapped cells from overrunning.
fn longest_word_width(ui: &egui::Ui, label: &str) -> f32 {
    label
        .split_whitespace()
        .map(|word| text_width(ui, word))
        .fold(0.0_f32, f32::max)
}

fn icon_block(icon: Option<AppIcon>) -> f32 {
    if icon.is_some() {
        metrics::WINDOW_ICON_PX + metrics::WINDOW_ICON_GAP_PX
    } else {
        0.0
    }
}

/// Intrinsic width of a window button with `icon` and `label`, in points.
pub fn button_width(ui: &egui::Ui, icon: Option<AppIcon>, label: &str) -> f32 {
    text_width(ui, label) + icon_block(icon) + metrics::WINDOW_CONTROL_PAD_X_PX * 2.0
}

/// Button with an optional 14 px icon beside its word, 26 high.
pub fn window_button(
    ui: &mut egui::Ui,
    icon: Option<AppIcon>,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
) -> egui::Response {
    let width = button_width(ui, icon, label).max(1.0);
    window_button_impl(ui, width, icon, label, kind, enabled, false)
}

/// Window button of a fixed width, wrapping its label when it does not fit.
#[expect(
    clippy::too_many_arguments,
    reason = "A fixed-width button needs its width, icon, label, kind and state."
)]
pub fn window_button_sized(
    ui: &mut egui::Ui,
    width: f32,
    icon: Option<AppIcon>,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
) -> egui::Response {
    window_button_impl(ui, width.max(1.0), icon, label, kind, enabled, true)
}

#[expect(
    clippy::too_many_arguments,
    reason = "Button layout needs its width, icon, label, kind, enabled state and wrapping."
)]
fn window_button_impl(
    ui: &mut egui::Ui,
    width: f32,
    icon: Option<AppIcon>,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    wrap: bool,
) -> egui::Response {
    let tokens = ThemeTokens::from_ui(ui);
    let primary = kind == ButtonKind::Primary;
    let ink = button_ink(tokens, primary, enabled);
    let max_text = (width - metrics::WINDOW_CONTROL_PAD_X_PX * 2.0 - icon_block(icon)).max(1.0);
    let galley = if wrap {
        ui.painter()
            .layout(label.to_owned(), label_font(), ink, max_text)
    } else {
        ui.painter()
            .layout_no_wrap(label.to_owned(), label_font(), ink)
    };
    let height = metrics::WINDOW_CONTROL_HEIGHT_PX.max(galley.size().y + BUTTON_PAD_Y * 2.0);
    let size = egui::vec2(width, height);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui
        .add_enabled_ui(enabled, |ui| ui.allocate_exact_size(size, sense))
        .inner;
    paint_button_surface(ui, rect, &response, tokens, primary, enabled);
    paint_button_content(ui.painter(), rect, icon, galley, ink);
    let ring_ink = if primary {
        tokens.on_accent()
    } else {
        tokens.accent()
    };
    paint_focus_ring(ui.painter(), &response, rect, CONTROL_RADIUS, ring_ink);
    accessibility::button(&response, label, enabled, None);
    keep_focused_visible(ui, &response);
    response
}

#[expect(
    clippy::too_many_arguments,
    reason = "Button painting needs the UI, geometry, state and theme tokens."
)]
fn paint_button_surface(
    ui: &egui::Ui,
    rect: egui::Rect,
    response: &egui::Response,
    tokens: ThemeTokens,
    primary: bool,
    enabled: bool,
) {
    let painter = ui.painter();
    if primary {
        let fill = if enabled {
            tokens.accent()
        } else {
            tokens.accent().gamma_multiply(DISABLED_PRIMARY_OPACITY)
        };
        painter.rect_filled(rect, CONTROL_RADIUS, fill);
    } else if enabled && response.hovered() {
        painter.rect_filled(
            rect,
            CONTROL_RADIUS,
            tokens.accent().gamma_multiply(QUIET_HOVER_OPACITY),
        );
    }
    if !primary {
        painter.rect_stroke(
            rect,
            CONTROL_RADIUS,
            egui::Stroke::new(1.0_f32, tokens.hairline()),
            egui::StrokeKind::Inside,
        );
    }
}

fn button_ink(tokens: ThemeTokens, primary: bool, enabled: bool) -> egui::Color32 {
    if primary {
        tokens.on_accent()
    } else if enabled {
        tokens.text()
    } else {
        tokens.text_muted()
    }
}

fn paint_button_content(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: Option<AppIcon>,
    galley: std::sync::Arc<egui::text::Galley>,
    ink: egui::Color32,
) {
    let block = icon_block(icon) + galley.size().x;
    let left = rect.center().x - block * 0.5;
    let mut text_left = left;
    if let Some(icon) = icon {
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(left + metrics::WINDOW_ICON_PX * 0.5, rect.center().y),
            egui::Vec2::splat(metrics::WINDOW_ICON_PX),
        );
        paint(painter, icon_rect, icon, ink);
        text_left = left + icon_block(Some(icon));
    }
    painter.galley(
        egui::pos2(text_left, rect.center().y - galley.size().y * 0.5),
        galley,
        ink,
    );
}

/// Scroll a newly focused control back inside its clipping area.
pub(super) fn keep_focused_visible(ui: &egui::Ui, response: &egui::Response) {
    if !response.gained_focus() {
        return;
    }
    let clip = ui.clip_rect();
    if response.rect.top() < clip.top() || response.rect.bottom() > clip.bottom() {
        response.scroll_to_me(Some(egui::Align::Center));
    }
}

/// Quiet text button, 26 high.
pub fn quiet_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    word_button(ui, label, ButtonKind::Quiet, enabled)
}

/// A button sized by its word alone, with room between the word and the border.
fn word_button(ui: &mut egui::Ui, label: &str, kind: ButtonKind, enabled: bool) -> egui::Response {
    let width = text_width(ui, label) + metrics::FITTED_PAD_X_PX * 2.0;
    window_button_sized(ui, width, None, label, kind, enabled)
}

/// Quiet icon-and-word button, 26 high.
pub fn quiet_icon_button(
    ui: &mut egui::Ui,
    icon: AppIcon,
    label: &str,
    enabled: bool,
) -> egui::Response {
    window_button(ui, Some(icon), label, ButtonKind::Quiet, enabled)
}

/// Filled primary button, 26 high.
pub fn primary_action_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    word_button(ui, label, ButtonKind::Primary, enabled)
}

/// Primary icon-and-word button, 26 high.
pub fn primary_icon_button(
    ui: &mut egui::Ui,
    icon: AppIcon,
    label: &str,
    enabled: bool,
) -> egui::Response {
    window_button(ui, Some(icon), label, ButtonKind::Primary, enabled)
}

/// The first line of `message` as a label; a message with more to say keeps all
/// of it in the tooltip. `style` sets the look of the visible line.
pub fn short_label(
    ui: &mut egui::Ui,
    message: &str,
    style: impl FnOnce(egui::RichText) -> egui::RichText,
) {
    let line = message.lines().next().unwrap_or_default();
    let label = ui.label(style(egui::RichText::new(line)));
    if line.len() < message.len() {
        label.on_hover_text(message);
    }
}

/// One option in a segmented choice row.
#[derive(Clone, Copy)]
pub struct Segment<'a> {
    /// Optional 14 px icon beside the word.
    pub icon: Option<AppIcon>,
    /// Visible word and accessible name.
    pub label: &'a str,
    /// Optional tooltip explaining the option.
    pub tooltip: Option<&'a str>,
    /// Whether the option accepts input.
    pub enabled: bool,
    /// Whether the option is active.
    pub active: bool,
}

impl<'a> Segment<'a> {
    /// Plain enabled segment.
    pub const fn new(label: &'a str, active: bool) -> Self {
        Self {
            icon: None,
            label,
            tooltip: None,
            enabled: true,
            active,
        }
    }

    /// Attach an icon.
    #[must_use]
    pub const fn with_icon(mut self, icon: AppIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Attach a tooltip.
    #[must_use]
    pub const fn with_tooltip(mut self, tooltip: &'a str) -> Self {
        self.tooltip = Some(tooltip);
        self
    }

    /// Set enabled state.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

fn segment_min_width(ui: &egui::Ui, segment: &Segment<'_>) -> f32 {
    (longest_word_width(ui, segment.label)
        + icon_block(segment.icon)
        + metrics::SEGMENT_PAD_X_PX * 2.0)
        .max(metrics::SPACE_2XL)
}

/// Width a segmented row needs to show its cells equally on one line.
#[expect(
    clippy::cast_precision_loss,
    reason = "A segmented row has only a handful of cells, exactly representable in f32."
)]
pub fn segmented_measure(ui: &egui::Ui, segments: &[Segment<'_>]) -> f32 {
    if segments.is_empty() {
        return 0.0;
    }
    let cell = segments
        .iter()
        .map(|segment| {
            text_width(ui, segment.label)
                + icon_block(segment.icon)
                + metrics::FITTED_PAD_X_PX * 2.0
        })
        .fold(0.0_f32, f32::max);
    let count = segments.len() as f32;
    cell * count + metrics::WINDOW_ROW_GAP_PX * (count - 1.0)
}

struct SegmentRow {
    start: usize,
    end: usize,
    height: f32,
}

#[expect(
    clippy::cast_precision_loss,
    reason = "A segmented row has only a handful of cells, exactly representable in f32."
)]
fn wrap_segments(ui: &egui::Ui, segments: &[Segment<'_>], available: f32) -> Vec<SegmentRow> {
    let gap = metrics::WINDOW_ROW_GAP_PX;
    let widths: Vec<f32> = segments
        .iter()
        .map(|segment| segment_min_width(ui, segment))
        .collect();
    let mut rows = Vec::new();
    let mut start = 0;
    while start < segments.len() {
        let mut end = start + 1;
        let mut widest = widths[start];
        while end < segments.len() {
            let count = end - start + 1;
            let next_widest = widest.max(widths[end]);
            let needed = next_widest * count as f32 + gap * (count as f32 - 1.0);
            if needed > available {
                break;
            }
            widest = next_widest;
            end += 1;
        }
        let count = end - start;
        let cell_width = ((available - gap * (count as f32 - 1.0)) / count as f32).max(1.0);
        let height = row_height(ui, &segments[start..end], cell_width);
        rows.push(SegmentRow { start, end, height });
        start = end;
    }
    rows
}

fn row_height(ui: &egui::Ui, segments: &[Segment<'_>], cell_width: f32) -> f32 {
    let tokens = ThemeTokens::from_ui(ui);
    let font = label_font();
    let mut height = metrics::SEGMENT_HEIGHT_PX;
    for segment in segments {
        let content_width =
            (cell_width - metrics::SEGMENT_PAD_X_PX * 2.0 - icon_block(segment.icon)).max(1.0);
        let galley = ui.painter().layout(
            segment.label.to_owned(),
            font.clone(),
            tokens.text(),
            content_width,
        );
        height = height.max(galley.size().y + SEGMENT_PAD_Y * 2.0);
    }
    height
}

/// Single icon-and-word segment cell, also shared with the mesh editor cells.
pub fn segment_cell(ui: &mut egui::Ui, size: egui::Vec2, segment: &Segment<'_>) -> egui::Response {
    let sense = if segment.enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui
        .add_enabled_ui(segment.enabled, |ui| ui.allocate_exact_size(size, sense))
        .inner;
    let tokens = ThemeTokens::from_ui(ui);
    paint_segment_surface(ui, rect, &response, tokens, segment);
    let ink = segment_ink(tokens, segment);
    paint_segment_content(ui.painter(), rect, segment, ink);
    let ring_ink = if segment.active {
        tokens.on_accent()
    } else {
        tokens.accent()
    };
    paint_focus_ring(ui.painter(), &response, rect, CONTROL_RADIUS, ring_ink);
    accessibility::button(
        &response,
        segment.label,
        segment.enabled,
        Some(segment.active),
    );
    keep_focused_visible(ui, &response);
    if let Some(tooltip) = segment.tooltip {
        response.on_hover_text(tooltip)
    } else {
        response
    }
}

fn segment_ink(tokens: ThemeTokens, segment: &Segment<'_>) -> egui::Color32 {
    if !segment.enabled {
        tokens.text_muted()
    } else if segment.active {
        tokens.on_accent()
    } else {
        tokens.text()
    }
}

fn paint_segment_surface(
    ui: &egui::Ui,
    rect: egui::Rect,
    response: &egui::Response,
    tokens: ThemeTokens,
    segment: &Segment<'_>,
) {
    let painter = ui.painter();
    if segment.active {
        let fill = if segment.enabled {
            tokens.accent()
        } else {
            tokens.accent().gamma_multiply(DISABLED_PRIMARY_OPACITY)
        };
        painter.rect_filled(rect, CONTROL_RADIUS, fill);
    } else if segment.enabled && response.hovered() {
        painter.rect_filled(
            rect,
            CONTROL_RADIUS,
            tokens.accent().gamma_multiply(QUIET_HOVER_OPACITY),
        );
    }
    painter.rect_stroke(
        rect,
        CONTROL_RADIUS,
        egui::Stroke::new(1.0_f32, tokens.hairline()),
        egui::StrokeKind::Inside,
    );
}

fn paint_segment_content(
    painter: &egui::Painter,
    rect: egui::Rect,
    segment: &Segment<'_>,
    ink: egui::Color32,
) {
    let font = label_font();
    let max_text =
        (rect.width() - metrics::SEGMENT_PAD_X_PX * 2.0 - icon_block(segment.icon)).max(1.0);
    let galley = painter.layout(segment.label.to_owned(), font, ink, max_text);
    let block = icon_block(segment.icon) + galley.size().x;
    let left = rect.center().x - block * 0.5;
    let mut text_left = left;
    if let Some(icon) = segment.icon {
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(left + metrics::WINDOW_ICON_PX * 0.5, rect.center().y),
            egui::Vec2::splat(metrics::WINDOW_ICON_PX),
        );
        paint(painter, icon_rect, icon, ink);
        text_left = left + icon_block(Some(icon));
    }
    painter.galley(
        egui::pos2(text_left, rect.center().y - galley.size().y * 0.5),
        galley,
        ink,
    );
}

/// Equal-cell segmented choice row, 26 high; wraps cells when words need room.
#[expect(
    clippy::cast_precision_loss,
    reason = "A segmented row has only a handful of cells, exactly representable in f32."
)]
pub fn segmented(ui: &mut egui::Ui, segments: &[Segment<'_>]) -> Option<usize> {
    if segments.is_empty() {
        return None;
    }
    let available = ui.available_width().max(1.0);
    let rows = wrap_segments(ui, segments, available);
    let gap = metrics::WINDOW_ROW_GAP_PX;
    let total_height: f32 =
        rows.iter().map(|row| row.height).sum::<f32>() + gap * (rows.len() as f32 - 1.0);
    let mut clicked = None;
    ui.allocate_ui_with_layout(
        egui::vec2(available, total_height),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            for (index, row) in rows.iter().enumerate() {
                if index > 0 {
                    ui.add_space(gap);
                }
                let count = row.end - row.start;
                let cell_width = ((available - gap * (count as f32 - 1.0)) / count as f32).max(1.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(available, row.height),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for (offset, segment) in segments[row.start..row.end].iter().enumerate() {
                            let response =
                                segment_cell(ui, egui::vec2(cell_width, row.height), segment);
                            if response.clicked() && segment.enabled {
                                clicked = Some(row.start + offset);
                            }
                        }
                    },
                );
            }
        },
    );
    clicked
}

/// Alias used by settings rows.
pub fn segmented_row(ui: &mut egui::Ui, segments: &[Segment<'_>]) -> Option<usize> {
    segmented(ui, segments)
}

/// Paint a quiet selectable surface: the selected state is a tint and an accent
/// outline, so a setting never competes with the window's one filled action.
fn paint_soft_surface(
    ui: &egui::Ui,
    rect: egui::Rect,
    response: &egui::Response,
    segment: &Segment<'_>,
) -> egui::Color32 {
    let tokens = ThemeTokens::from_ui(ui);
    let painter = ui.painter();
    let fill = if segment.active {
        Some(QUIET_SELECTED_OPACITY)
    } else if segment.enabled && response.hovered() {
        Some(QUIET_HOVER_OPACITY)
    } else {
        None
    };
    if let Some(opacity) = fill {
        painter.rect_filled(
            rect,
            CONTROL_RADIUS,
            tokens.accent().gamma_multiply(opacity),
        );
    }
    let outline = if segment.active && segment.enabled {
        egui::Stroke::new(metrics::FOCUS_STROKE_PX, tokens.accent())
    } else {
        egui::Stroke::new(1.0_f32, tokens.hairline())
    };
    painter.rect_stroke(rect, CONTROL_RADIUS, outline, egui::StrokeKind::Inside);
    if segment.enabled {
        tokens.text()
    } else {
        tokens.text_muted()
    }
}

fn soft_cell(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    segment: &Segment<'_>,
) -> (egui::Rect, egui::Response) {
    let sense = if segment.enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    ui.add_enabled_ui(segment.enabled, |ui| ui.allocate_exact_size(size, sense))
        .inner
}

fn finish_soft_cell(
    ui: &egui::Ui,
    rect: egui::Rect,
    response: egui::Response,
    segment: &Segment<'_>,
) -> egui::Response {
    let accent = ThemeTokens::from_ui(ui).accent();
    paint_focus_ring(ui.painter(), &response, rect, CONTROL_RADIUS, accent);
    accessibility::button(
        &response,
        segment.label,
        segment.enabled,
        Some(segment.active),
    );
    keep_focused_visible(ui, &response);
    match segment.tooltip {
        Some(tooltip) if segment.enabled => response.on_hover_text(tooltip),
        Some(tooltip) => response.on_disabled_hover_text(tooltip),
        None => response,
    }
}

/// A full-width row that opens a rare setting and shows its value while closed.
pub fn disclosure(ui: &mut egui::Ui, label: &str, value: &str, open: bool) -> egui::Response {
    let tokens = ThemeTokens::from_ui(ui);
    let width = ui.available_width().max(1.0);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(width, metrics::WINDOW_CONTROL_HEIGHT_PX),
        egui::Sense::click(),
    );
    let ink = if response.hovered() {
        tokens.text()
    } else {
        tokens.text_weak()
    };
    let triangle = ui.interact(
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + metrics::SPACE_S, rect.center().y),
            egui::Vec2::splat(metrics::SPACE_M),
        ),
        response.id.with("triangle"),
        egui::Sense::hover(),
    );
    paint_disclosure_icon(ui, if open { 1.0 } else { 0.0 }, &triangle);
    let painter = ui.painter();
    let font = egui::FontId::proportional(metrics::WINDOW_SECONDARY_PX);
    painter.text(
        egui::pos2(rect.left() + metrics::SPACE_XL, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font.clone(),
        ink,
    );
    if !open {
        painter.text(
            egui::pos2(rect.right(), rect.center().y),
            egui::Align2::RIGHT_CENTER,
            value,
            font,
            ink,
        );
    }
    paint_focus_ring(
        painter,
        &response,
        rect,
        metrics::RADIUS_CONTROL_PX,
        tokens.accent(),
    );
    accessibility::button(&response, label, true, Some(open));
    response
}

/// An on/off control with its icon beside one word, `width` wide.
pub fn toggle_cell(ui: &mut egui::Ui, width: f32, segment: &Segment<'_>) -> egui::Response {
    let size = egui::vec2(width.max(1.0), metrics::SEGMENT_HEIGHT_PX);
    let (rect, response) = soft_cell(ui, size, segment);
    let ink = paint_soft_surface(ui, rect, &response, segment);
    paint_segment_content(ui.painter(), rect, segment, ink);
    finish_soft_cell(ui, rect, response, segment)
}

/// One row of equal choices, each a picture over one word.
#[expect(
    clippy::cast_precision_loss,
    reason = "A choice row has only a handful of cells, exactly representable in f32."
)]
pub fn picture_choice(ui: &mut egui::Ui, segments: &[Segment<'_>]) -> Option<usize> {
    if segments.is_empty() {
        return None;
    }
    let gap = metrics::WINDOW_ROW_GAP_PX;
    let available = ui.available_width().max(1.0);
    let count = segments.len() as f32;
    let width = ((available - gap * (count - 1.0)) / count).max(1.0);
    let height = metrics::PICTURE_CELL_HEIGHT_PX;
    let mut clicked = None;
    ui.allocate_ui_with_layout(
        egui::vec2(available, height),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (index, segment) in segments.iter().enumerate() {
                let (rect, response) = soft_cell(ui, egui::vec2(width, height), segment);
                let ink = paint_soft_surface(ui, rect, &response, segment);
                if let Some(icon) = segment.icon {
                    let icon_rect = egui::Rect::from_center_size(
                        egui::pos2(
                            rect.center().x,
                            rect.top() + metrics::SPACE_XS + metrics::PICTURE_ICON_PX * 0.5,
                        ),
                        egui::Vec2::splat(metrics::PICTURE_ICON_PX),
                    );
                    paint(ui.painter(), icon_rect, icon, ink);
                }
                ui.painter().text(
                    egui::pos2(rect.center().x, rect.bottom() - metrics::SPACE_XS),
                    egui::Align2::CENTER_BOTTOM,
                    segment.label,
                    egui::FontId::proportional(metrics::WINDOW_SECONDARY_PX),
                    ink,
                );
                let response = finish_soft_cell(ui, rect, response, segment);
                if response.clicked() && segment.enabled {
                    clicked = Some(index);
                }
            }
        },
    );
    clicked
}

/// Slider track geometry, 24 high with a 3 px rail and 12 px handle.
pub struct SliderTrack<'a> {
    /// Accessible slider name.
    pub label: &'a str,
    /// Editable value.
    pub value: &'a mut f64,
    /// Inclusive range.
    pub range: RangeInclusive<f64>,
    /// Keyboard and drag step.
    pub step: f64,
    /// Width of the track area.
    pub width: f32,
    /// Whether the slider accepts input.
    pub enabled: bool,
}

fn handle_radius() -> f32 {
    metrics::SLIDER_HANDLE_PX * 0.5
}

fn slider_value_at(x: f32, left: f32, width: f32, range: &RangeInclusive<f64>) -> f64 {
    let min = *range.start();
    let max = *range.end();
    let travel = (width - metrics::SLIDER_HANDLE_PX).max(1.0);
    let ratio = ((x - left - handle_radius()) / travel).clamp(0.0, 1.0);
    min + f64::from(ratio) * (max - min)
}

fn stepped_value(value: f64, range: &RangeInclusive<f64>, step: f64) -> f64 {
    let min = *range.start();
    let max = *range.end();
    let raw = if step > 0.0 {
        ((value - min) / step).round() * step + min
    } else {
        value
    };
    raw.clamp(min, max)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "Keyboard presses are small counts, exactly representable in f64."
)]
#[expect(
    clippy::too_many_arguments,
    reason = "one call site; a struct would only rename these values"
)]
fn update_slider_value(
    ui: &egui::Ui,
    response: &egui::Response,
    rect: egui::Rect,
    range: &RangeInclusive<f64>,
    step: f64,
    value: f64,
) -> f64 {
    let mut next = value;
    let pointer = response.interact_pointer_pos().filter(|_| {
        response.is_pointer_button_down_on() || response.dragged() || response.clicked()
    });
    if let Some(pos) = pointer {
        next = stepped_value(
            slider_value_at(pos.x, rect.left(), rect.width(), range),
            range,
            step,
        );
    }
    if response.has_focus() {
        let presses = ui.input(|input| {
            let right = i64::try_from(input.num_presses(egui::Key::ArrowRight)).unwrap_or(0);
            let left = i64::try_from(input.num_presses(egui::Key::ArrowLeft)).unwrap_or(0);
            right - left
        });
        if presses != 0 {
            next = stepped_value(next + step * presses as f64, range, step);
        }
    }
    next
}

/// Shared slider track with a 3 px rail and 12 px round handle.
pub fn slider_track(ui: &mut egui::Ui, spec: SliderTrack<'_>) -> egui::Response {
    let size = egui::vec2(spec.width.max(1.0), metrics::SLIDER_ROW_HEIGHT_PX);
    let sense = if spec.enabled {
        egui::Sense::click_and_drag()
    } else {
        egui::Sense::hover()
    };
    let (rect, mut response) = ui
        .add_enabled_ui(spec.enabled, |ui| ui.allocate_exact_size(size, sense))
        .inner;
    let old = *spec.value;
    if spec.enabled {
        let next = update_slider_value(ui, &response, rect, &spec.range, spec.step, old);
        if (next - old).abs() > f64::EPSILON {
            *spec.value = next;
            response.mark_changed();
        }
    }
    let tokens = ThemeTokens::from_ui(ui);
    paint_slider_track(
        ui.painter(),
        rect,
        *spec.value,
        &spec.range,
        tokens,
        spec.enabled,
    );
    paint_focus_ring(
        ui.painter(),
        &response,
        rect,
        CONTROL_RADIUS,
        tokens.accent(),
    );
    accessibility::slider(&response, spec.label, spec.enabled, *spec.value);
    keep_focused_visible(ui, &response);
    response
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::too_many_arguments,
    reason = "Slider painting uses the normalized ratio and six geometry/theme arguments."
)]
fn paint_slider_track(
    painter: &egui::Painter,
    rect: egui::Rect,
    value: f64,
    range: &RangeInclusive<f64>,
    tokens: ThemeTokens,
    enabled: bool,
) {
    let track_h = metrics::SLIDER_TRACK_PX;
    let rail = egui::Rect::from_min_size(
        egui::pos2(
            rect.left() + handle_radius(),
            rect.center().y - track_h * 0.5,
        ),
        egui::vec2((rect.width() - metrics::SLIDER_HANDLE_PX).max(0.0), track_h),
    );
    let min = *range.start();
    let max = *range.end();
    let ratio = if (max - min).abs() > f64::EPSILON {
        ((value - min) / (max - min)).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let track_color = if enabled {
        tokens.text_muted().gamma_multiply(TRACK_OPACITY)
    } else {
        tokens.hairline()
    };
    painter.rect_filled(rail, track_h * 0.5, track_color);
    let handle_x = rail.left() + rail.width() * ratio;
    if enabled {
        let fill_rect = egui::Rect::from_min_max(rail.min, egui::pos2(handle_x, rail.max.y));
        painter.rect_filled(fill_rect, track_h * 0.5, tokens.accent());
    }
    let center = egui::pos2(handle_x, rect.center().y);
    let handle_fill = if enabled {
        tokens.accent()
    } else {
        tokens.text_muted()
    };
    painter.circle_filled(center, handle_radius(), handle_fill);
    painter.circle_stroke(
        center,
        handle_radius(),
        egui::Stroke::new(1.0_f32, tokens.panel_stroke()),
    );
}

/// One slider row: fixed name column, track, right-aligned tabular value.
pub struct SliderRow<'a> {
    /// Visible label and accessible name.
    pub label: &'a str,
    /// Editable value.
    pub value: &'a mut f64,
    /// Inclusive range.
    pub range: RangeInclusive<f64>,
    /// Step per drag and key press.
    pub step: f64,
    /// Formatted value readout.
    pub value_text: String,
    /// Whether the row accepts input.
    pub enabled: bool,
    /// Optional tooltip.
    pub tooltip: Option<&'a str>,
}

/// Outcome of one slider row frame.
pub struct SliderChange {
    /// Whether the value changed this frame.
    pub changed: bool,
    /// Response covering the whole row.
    pub response: egui::Response,
    /// Whether the pointer holds the track.
    pub pointer_down: bool,
    /// Whether a drag ended this frame.
    pub drag_stopped: bool,
}

fn slider_columns(total: f32, value_width: f32) -> (f32, f32, f32) {
    let gaps = metrics::WINDOW_ROW_GAP_PX * 2.0;
    let label = (total * SLIDER_LABEL_SHARE).max(MIN_CONTROL_WIDTH_PX);
    let value = (total * SLIDER_VALUE_SHARE)
        .max(MIN_CONTROL_WIDTH_PX)
        .max(value_width + 2.0);
    let track = (total - label - value - gaps).max(metrics::SPACE_2XL);
    (label, value, track)
}

fn painted_value_width(ui: &egui::Ui, text: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), secondary_font(), egui::Color32::WHITE)
        .size()
        .x
}

/// Draw the name column, 24-high track and tabular value column.
#[expect(
    clippy::too_many_lines,
    reason = "one row is laid out and painted in reading order"
)]
pub fn slider_row(ui: &mut egui::Ui, row: SliderRow<'_>) -> SliderChange {
    let SliderRow {
        label,
        value,
        range,
        step,
        value_text,
        enabled,
        tooltip,
    } = row;
    let tokens = ThemeTokens::from_ui(ui);
    let total = ui.available_width().max(1.0);
    let value_width = painted_value_width(ui, &value_text);
    let (label_w, value_w, track_w) = slider_columns(total, value_width);
    let label_galley = ui.painter().layout(
        label.to_owned(),
        label_font(),
        tokens.text(),
        label_w.max(1.0),
    );
    let row_h = metrics::SLIDER_ROW_HEIGHT_PX.max(label_galley.size().y + 2.0);
    let mut changed = false;
    let mut pointer_down = false;
    let mut drag_stopped = false;
    let mut response = ui
        .allocate_ui_with_layout(
            egui::vec2(total, row_h),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = metrics::WINDOW_ROW_GAP_PX;
                let (label_rect, label_response) =
                    ui.allocate_exact_size(egui::vec2(label_w, row_h), egui::Sense::hover());
                let label_ink = if enabled {
                    tokens.text()
                } else {
                    tokens.text_muted()
                };
                let galley = ui.painter().layout(
                    label.to_owned(),
                    label_font(),
                    label_ink,
                    label_w.max(1.0),
                );
                ui.painter().galley(
                    egui::pos2(
                        label_rect.left(),
                        label_rect.center().y - galley.size().y * 0.5,
                    ),
                    galley,
                    label_ink,
                );
                let track = slider_track(
                    ui,
                    SliderTrack {
                        label,
                        value,
                        range,
                        step,
                        width: track_w,
                        enabled,
                    },
                );
                changed = track.changed();
                pointer_down = track.is_pointer_button_down_on();
                drag_stopped = track.drag_stopped();
                if let Some(tooltip) = tooltip {
                    let _ = label_response.on_hover_text(tooltip);
                    let _ = track.on_hover_text(tooltip);
                }
                paint_value_column(ui, value_w, row_h, &value_text, enabled, tokens);
            },
        )
        .response;
    if changed {
        response.mark_changed();
    }
    SliderChange {
        changed,
        response,
        pointer_down,
        drag_stopped,
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "one call site; a struct would only rename these values"
)]
fn paint_value_column(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    text: &str,
    enabled: bool,
    tokens: ThemeTokens,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let ink = if enabled {
        tokens.text()
    } else {
        tokens.text_muted()
    };
    ui.painter().text(
        egui::pos2(rect.right(), rect.center().y),
        egui::Align2::RIGHT_CENTER,
        text,
        secondary_font(),
        ink,
    );
}

/// Editable slider row used where a numeric spin button is also required.
pub struct EditableSliderRow<'a> {
    /// Visible label and accessible name for both controls.
    pub label: &'a str,
    /// Editable value.
    pub value: &'a mut f64,
    /// Inclusive range.
    pub range: RangeInclusive<f64>,
    /// Step per drag and key press.
    pub step: f64,
    /// Drag speed of the numeric value field.
    pub speed: f64,
    /// Suffix of the numeric value field.
    pub suffix: &'a str,
    /// Number of fixed decimals in the numeric field.
    pub decimals: usize,
    /// Whether the row accepts input.
    pub enabled: bool,
    /// Optional tooltip.
    pub tooltip: Option<&'a str>,
}

/// Slider plus editable spin button in the right-aligned value column.
pub fn editable_slider_row(ui: &mut egui::Ui, row: EditableSliderRow<'_>) -> SliderChange {
    let EditableSliderRow {
        label,
        value,
        range,
        step,
        speed,
        suffix,
        decimals,
        enabled,
        tooltip,
    } = row;
    let tokens = ThemeTokens::from_ui(ui);
    let total = ui.available_width().max(1.0);
    let (label_w, value_w, track_w) = slider_columns(total, SLIDER_VALUE_WIDTH_PX);
    let label_galley = ui.painter().layout(
        label.to_owned(),
        label_font(),
        tokens.text(),
        label_w.max(1.0),
    );
    let row_h = metrics::SLIDER_ROW_HEIGHT_PX.max(label_galley.size().y + 2.0);
    let mut slider_changed = false;
    let mut drag_changed = false;
    let mut pointer_down = false;
    let mut drag_stopped = false;
    let mut response = ui
        .allocate_ui_with_layout(
            egui::vec2(total, row_h),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = metrics::WINDOW_ROW_GAP_PX;
                let (label_rect, label_response) =
                    ui.allocate_exact_size(egui::vec2(label_w, row_h), egui::Sense::hover());
                ui.painter().galley(
                    egui::pos2(
                        label_rect.left(),
                        label_rect.center().y - label_galley.size().y * 0.5,
                    ),
                    label_galley.clone(),
                    tokens.text(),
                );
                let track = slider_track(
                    ui,
                    SliderTrack {
                        label,
                        value: &mut *value,
                        range: range.clone(),
                        step,
                        width: track_w,
                        enabled,
                    },
                );
                slider_changed = track.changed();
                pointer_down = track.is_pointer_button_down_on();
                drag_stopped = track.drag_stopped();
                let drag = paint_editable_value(
                    ui, value_w, row_h, label, value, range, speed, suffix, decimals, enabled,
                );
                drag_changed = drag.changed();
                if let Some(tooltip) = tooltip {
                    let _ = label_response.on_hover_text(tooltip);
                    let _ = track.on_hover_text(tooltip);
                    let _ = drag.on_hover_text(tooltip);
                }
            },
        )
        .response;
    if slider_changed || drag_changed {
        response.mark_changed();
    }
    SliderChange {
        changed: slider_changed || drag_changed,
        response,
        pointer_down,
        drag_stopped,
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "The editable value field needs its label, range and formatting."
)]
fn paint_editable_value(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    label: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
    speed: f64,
    suffix: &str,
    decimals: usize,
    enabled: bool,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    let drag = child.add_enabled(
        enabled,
        egui::DragValue::new(value)
            .range(range)
            .speed(speed)
            .fixed_decimals(decimals)
            .suffix(suffix),
    );
    accessibility::spin_button(&drag, label, enabled);
    drag
}

/// Frame shared by menus and compact option strips.
pub fn menu_frame(theme: ThemeTokens) -> egui::Frame {
    egui::Frame::NONE
        .fill(theme.panel_fill())
        .stroke(egui::Stroke::new(1.0_f32, theme.panel_stroke()))
        .shadow(super::panel_shadow())
        .corner_radius(metrics::RADIUS_FLOATING_PX)
        .inner_margin(egui::Margin::same(FLOATING_MARGIN_PX))
}

/// Opacity of the hovered menu row fill.
pub const MENU_HOVER_FILL_OPACITY: f32 = QUIET_SELECTED_OPACITY;

/// One menu row, 26 high and as wide as its icon and word need.
pub fn menu_item(
    ui: &mut egui::Ui,
    icon: Option<AppIcon>,
    label: &str,
    enabled: bool,
    selected: Option<bool>,
) -> egui::Response {
    let tokens = ThemeTokens::from_ui(ui);
    let available = ui.available_width().max(MIN_CONTROL_WIDTH_PX);
    let natural_text = text_width(ui, label);
    let max_text = (available - MENU_PAD_X * 2.0 - icon_block(icon)).max(metrics::SPACE_2XL);
    let wrap = natural_text > max_text;
    let text_max = if wrap {
        max_text
    } else {
        natural_text.max(1.0)
    };
    let galley = ui
        .painter()
        .layout(label.to_owned(), label_font(), tokens.text(), text_max);
    let width = if wrap {
        available
    } else {
        (galley.size().x + icon_block(icon) + MENU_PAD_X * 2.0).max(MIN_CONTROL_WIDTH_PX)
    };
    let height = metrics::WINDOW_MENU_ROW_HEIGHT_PX.max(galley.size().y + metrics::SPACE_M);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui
        .add_enabled_ui(enabled, |ui| {
            ui.allocate_exact_size(egui::vec2(width, height), sense)
        })
        .inner;
    let hovered = enabled && response.hovered();
    let focused = enabled && response.has_focus();
    if hovered || focused {
        ui.painter().rect_filled(
            rect,
            CONTROL_RADIUS,
            tokens.accent().gamma_multiply(MENU_HOVER_FILL_OPACITY),
        );
    }
    paint_focus_ring(
        ui.painter(),
        &response,
        rect,
        CONTROL_RADIUS,
        tokens.accent(),
    );
    let ink = if !enabled {
        tokens.text_muted()
    } else if hovered || focused || selected == Some(true) {
        tokens.accent()
    } else {
        tokens.text()
    };
    paint_menu_content(ui.painter(), rect, icon, galley, ink);
    accessibility::button(&response, label, enabled, selected);
    keep_focused_visible(ui, &response);
    response
}

fn paint_menu_content(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: Option<AppIcon>,
    galley: std::sync::Arc<egui::text::Galley>,
    ink: egui::Color32,
) {
    let mut text_left = rect.left() + MENU_PAD_X;
    if let Some(icon) = icon {
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(
                rect.left() + MENU_PAD_X + metrics::WINDOW_ICON_PX * 0.5,
                rect.center().y,
            ),
            egui::Vec2::splat(metrics::WINDOW_ICON_PX),
        );
        paint(painter, icon_rect, icon, ink);
        text_left += icon_block(Some(icon));
    }
    painter.galley(
        egui::pos2(text_left, rect.center().y - galley.size().y * 0.5),
        galley,
        ink,
    );
}

/// Horizontal gap between menu groups.
pub fn menu_gap(ui: &mut egui::Ui) {
    ui.add_space(metrics::WINDOW_ROW_GAP_PX);
}

/// Group a section under its accessible caption, shown as a tooltip.
pub fn section<R>(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    title: MessageId,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let caption = locale.tr(title);
    let shown = ui.scope_builder(egui::UiBuilder::new().sense(egui::Sense::hover()), |ui| {
        let response = ui.response();
        let _ = response.on_hover_text(caption.as_str());
        add_contents(ui)
    });
    accessibility::panel(&shown.response, &caption);
    shown.inner
}

/// Checkbox row with its name at the left and the control at the right.
pub struct CheckboxRowSpec<'a> {
    /// Visible name and accessible name.
    pub label: &'a str,
    /// Editable checked value.
    pub checked: &'a mut bool,
    /// Whether the control accepts input.
    pub enabled: bool,
    /// Tooltip shown while enabled.
    pub tooltip: Option<&'a str>,
    /// Tooltip shown while disabled, falling back to `tooltip`.
    pub disabled_tooltip: Option<&'a str>,
}

/// Result of one checkbox row frame.
pub struct CheckboxRowResponse {
    /// Whether the value changed this frame.
    pub changed: bool,
    /// Response covering the whole row.
    pub response: egui::Response,
    /// Response of the checkbox itself.
    pub checkbox: egui::Response,
}

/// Draw a name-at-left, checkbox-at-right row and report changes.
#[expect(
    clippy::too_many_lines,
    reason = "one row is laid out and painted in reading order"
)]
pub fn checkbox_row(ui: &mut egui::Ui, spec: CheckboxRowSpec<'_>) -> CheckboxRowResponse {
    let CheckboxRowSpec {
        label,
        checked,
        enabled,
        tooltip,
        disabled_tooltip,
    } = spec;
    let tokens = ThemeTokens::from_ui(ui);
    let total = ui.available_width().max(1.0);
    let box_width = metrics::WINDOW_CONTROL_HEIGHT_PX;
    let gap = metrics::WINDOW_ROW_GAP_PX;
    let label_width = (total - box_width - gap).max(1.0);
    let label_ink = if enabled {
        tokens.text()
    } else {
        tokens.text_muted()
    };
    let galley = ui
        .painter()
        .layout(label.to_owned(), label_font(), label_ink, label_width);
    let row_height = metrics::WINDOW_CONTROL_HEIGHT_PX.max(galley.size().y + BUTTON_PAD_Y * 2.0);
    let (rect, mut row_response) =
        ui.allocate_exact_size(egui::vec2(total, row_height), egui::Sense::hover());
    ui.painter().galley(
        egui::pos2(rect.left(), rect.center().y - galley.size().y * 0.5),
        galley,
        label_ink,
    );
    let box_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - box_width * 0.5, rect.center().y),
        egui::Vec2::splat(box_width),
    );
    let label_rect = egui::Rect::from_min_max(
        rect.min,
        egui::pos2((box_rect.left() - gap).max(rect.left()), rect.max.y),
    );
    let label_sense = if enabled {
        egui::Sense::CLICK
    } else {
        egui::Sense::hover()
    };
    let label_id = row_response.id.with("label");
    let label_response = ui.interact(label_rect, label_id, label_sense);
    let mut value = *checked;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(box_rect).layout(
        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
    ));
    let checkbox = child.add_enabled(enabled, egui::Checkbox::without_text(&mut value));
    let label_clicked = label_response.clicked() && enabled;
    if label_clicked {
        value = !value;
    }
    let changed = checkbox.changed() || label_clicked;
    if changed {
        *checked = value;
    }
    checkbox.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, value, label)
    });
    if checkbox.has_focus() {
        paint_focus_ring(
            ui.painter(),
            &checkbox,
            box_rect,
            CONTROL_RADIUS,
            tokens.accent(),
        );
    }
    keep_focused_visible(ui, &checkbox);
    if let Some(hover) = if enabled {
        tooltip
    } else {
        disabled_tooltip.or(tooltip)
    } {
        row_response = row_response.on_hover_text(hover);
        let _ = label_response.on_hover_text(hover);
    }
    let checkbox = if enabled {
        match tooltip {
            Some(tip) => checkbox.on_hover_text(tip),
            None => checkbox,
        }
    } else {
        match disabled_tooltip.or(tooltip) {
            Some(tip) => checkbox.on_disabled_hover_text(tip),
            None => checkbox,
        }
    };
    CheckboxRowResponse {
        changed,
        response: row_response,
        checkbox,
    }
}
